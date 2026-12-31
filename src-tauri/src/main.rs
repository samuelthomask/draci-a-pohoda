#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod admin;
mod engine;
mod fresh;

use admin::{Draft, GitHub};
use engine::{Fail, Found, Pack, Preset, PresetState, Res, Step};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex},
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State, Window};

const PACK_URL: &str = "https://raw.githubusercontent.com/samuelthomask/draci-a-pohoda/main/pack/pack.json";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    folder: Option<String>,
    lang: Option<String>,
    /// Naposledy viděná verze packu, aby novinky vyskočily jen jednou.
    seen: Option<String>,
}

struct Shared {
    file: PathBuf,
    /// Seznam přesně tak, jak přišel z GitHubu.
    base: Mutex<serde_json::Value>,
    /// Seznam, podle kterého se pracuje. U správce může mít navíc zkoušené změny.
    pack: Mutex<Option<Pack>>,
    device: Mutex<String>,
    stop: AtomicBool,
    busy: AtomicBool,
}

/// Jen pro zkoušení: seznam z tohoto počítače, nikdy z jiné adresy.
fn source() -> (String, Option<&'static str>) {
    match std::env::var("DRACI_PACK_URL") {
        Ok(u) if u.starts_with("http://127.0.0.1:") => (u, Some("http://127.0.0.1:")),
        _ => (PACK_URL.into(), None),
    }
}

#[tauri::command]
fn load(s: State<Shared>) -> Settings {
    std::fs::read_to_string(&s.file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[tauri::command]
fn save(s: State<Shared>, settings: Settings) -> Res<()> {
    let write = || {
        std::fs::create_dir_all(s.file.parent().unwrap())?;
        std::fs::write(&s.file, serde_json::to_string(&settings)?)
    };
    write().map_err(|e| Fail { code: "disk", detail: e.to_string() })
}

#[tauri::command(async)]
fn fetch(s: State<Shared>) -> Res<Pack> {
    let (url, local) = source();
    let text = engine::fetch(&engine::agent()?, &url)?;
    let pack = engine::parse(&text, local)?;
    *s.base.lock().unwrap() = serde_json::from_str(&text).unwrap_or_default();
    *s.pack.lock().unwrap() = Some(pack.clone());
    Ok(pack)
}

/// Přepne na pack se změnami správce. Prázdný návrh vrátí pack z GitHubu.
#[tauri::command(async)]
fn draft(s: State<Shared>, draft: Draft) -> Res<Pack> {
    let new = admin::apply(&s.base.lock().unwrap(), &draft)?;
    let pack = engine::parse(&new.to_string(), source().1)?;
    *s.pack.lock().unwrap() = Some(pack.clone());
    Ok(pack)
}

fn github() -> Res<GitHub> {
    Ok(GitHub::new(engine::agent()?))
}

#[derive(Serialize)]
struct Account {
    ready: bool,
    user: Option<String>,
}

#[tauri::command(async)]
fn github_user() -> Res<Account> {
    let g = github()?;
    let user = match g.token() {
        None => None,
        Some(t) => match g.user(&t) {
            Err(e) if e.code == "login" => { g.forget(); None } // přihlášení na GitHubu někdo zrušil
            r => Some(r?),
        },
    };
    Ok(Account { ready: g.ready(), user })
}

#[derive(Serialize)]
struct Login {
    code: String,
    interval: u64,
}

#[tauri::command(async)]
fn github_start(s: State<Shared>) -> Res<Login> {
    let (code, device, interval) = github()?.start()?;
    *s.device.lock().unwrap() = device;
    Ok(Login { code, interval })
}

#[tauri::command(async)]
fn github_poll(s: State<Shared>) -> Res<Option<String>> {
    let device = s.device.lock().unwrap().clone();
    github()?.poll(&device)
}

#[tauri::command(async)]
fn github_logout() -> Res<()> {
    github()?.forget();
    Ok(())
}

/// Vydá změny jako novou verzi packu pro všechny.
#[tauri::command(async)]
fn publish(s: State<Shared>, draft: Draft, cs: Vec<String>, en: Vec<String>) -> Res<Pack> {
    let local = source().1;
    let new = exclusive(&s, || {
        github()?.publish(|now| {
            let new = admin::release(now, &draft, &fresh::today(), &cs, &en)?;
            engine::parse(&new.to_string(), local).map(|_| new)
        })
    })?;
    let pack = engine::parse(&new.to_string(), local)?;
    *s.base.lock().unwrap() = new;
    *s.pack.lock().unwrap() = Some(pack.clone());
    Ok(pack)
}

/// Mody, které musí i na server, nachystá do Stažených souborů a vrátí jejich složku.
#[tauri::command(async)]
fn server_files(app: tauri::AppHandle, s: State<Shared>, folder: String, ids: Vec<String>) -> Res<String> {
    let (pack, agent) = (pack(&s)?, engine::agent()?);
    let dir = app.path().download_dir().map_err(|e| Fail { code: "disk", detail: e.to_string() })?.join(format!("Draci a pohoda server {}", pack.version));
    for i in pack.items.iter().filter(|i| ids.contains(&i.id) && i.path.starts_with("mods/")) {
        engine::export(&agent, Path::new(&folder), i, &dir)?;
    }
    Ok(dir.display().to_string())
}

fn pack(s: &Shared) -> Res<Pack> {
    s.pack.lock().unwrap().clone().ok_or(Fail { code: "offline", detail: String::new() })
}

#[tauri::command(async)]
fn find(app: tauri::AppHandle, s: State<Shared>) -> Res<Vec<Found>> {
    let p = app.path();
    let dir = |r: tauri::Result<PathBuf>| r.map_err(|e| Fail { code: "disk", detail: e.to_string() });
    Ok(engine::find(&pack(&s)?, &dir(p.data_dir())?, &dir(p.home_dir())?))
}

#[tauri::command(async)]
fn pick(window: Window) -> Res<Option<String>> {
    let Some(dir) = rfd::FileDialog::new().set_parent(&window).pick_folder() else { return Ok(None) };
    match engine::normalize(&dir) {
        Some(d) => Ok(Some(d.display().to_string())),
        None => Err(Fail { code: "nofolder", detail: dir.display().to_string() }),
    }
}

#[tauri::command(async)]
fn check(app: tauri::AppHandle, s: State<Shared>, folder: String) -> Res<Vec<Step>> {
    engine::plan(Path::new(&folder), &pack(&s)?, app.path().download_dir().ok().as_deref())
}

#[tauri::command(async)]
fn update(app: tauri::AppHandle, s: State<Shared>, folder: String) -> Res<Vec<Step>> {
    let pack = pack(&s)?;
    exclusive(&s, || engine::update(Path::new(&folder), &pack, &engine::agent()?, app.path().download_dir().ok().as_deref(), &s.stop, &reporter(&app)))
}

#[tauri::command(async)]
fn presets(s: State<Shared>, folder: String) -> Res<Vec<PresetState>> {
    Ok(engine::presets(Path::new(&folder), &pack(&s)?))
}

fn with_preset(s: &Shared, id: &str, work: impl FnOnce(&Preset) -> Res<()>) -> Res<()> {
    let pack = pack(s)?;
    let preset = pack.presets.iter().find(|p| p.id == id).ok_or(Fail { code: "pack", detail: id.into() })?;
    exclusive(s, || work(preset))
}

#[tauri::command(async)]
fn preset_apply(s: State<Shared>, folder: String, id: String) -> Res<()> {
    with_preset(&s, &id, |p| engine::apply_preset(Path::new(&folder), p, &engine::agent()?))
}

#[tauri::command(async)]
fn preset_restore(s: State<Shared>, folder: String, id: String) -> Res<()> {
    with_preset(&s, &id, |p| engine::restore_preset(Path::new(&folder), p))
}

fn env(app: &tauri::AppHandle) -> Res<fresh::Env> {
    let dir = |r: tauri::Result<PathBuf>| r.map_err(|e| Fail { code: "disk", detail: e.to_string() });
    let programs = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    Ok(fresh::Env { roaming: dir(app.path().data_dir())?, local: dir(app.path().local_data_dir())?, programs })
}

/// Paměť pro hru: 8 GB, na slabším počítači polovina toho, co má.
fn memory() -> u32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let mb = if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 { 16384 } else { m.ullTotalPhys >> 20 };
    (mb / 2).clamp(4096, 8192) as u32 / 512 * 512
}

fn reporter(app: &tauri::AppHandle) -> impl Fn(engine::Progress) + Sync + '_ {
    let last = Mutex::new(Instant::now() - Duration::from_secs(1));
    move |p| {
        let mut last = last.lock().unwrap();
        if p.ready.is_some() || last.elapsed() > Duration::from_millis(60) {
            *last = Instant::now();
            let _ = app.emit("progress", p);
        }
    }
}

fn exclusive<T>(s: &Shared, work: impl FnOnce() -> Res<T>) -> Res<T> {
    if s.busy.swap(true, Relaxed) {
        return Err(Fail { code: "busy", detail: String::new() });
    }
    s.stop.store(false, Relaxed);
    let r = work();
    s.busy.store(false, Relaxed);
    r
}

#[tauri::command(async)]
fn launchers(app: tauri::AppHandle) -> Res<Vec<&'static str>> {
    Ok(fresh::launchers(&env(&app)?))
}

/// Vytvoří instanci. U Modrinth App vrátí None, tu vytváří ona a čeká se na ni přes modrinth_new.
#[tauri::command(async)]
fn create(app: tauri::AppHandle, s: State<Shared>, kind: String) -> Res<Option<String>> {
    let (env, pack) = (env(&app)?, pack(&s)?);
    exclusive(&s, || match kind.as_str() {
        "prism" => fresh::create_prism(&env, &pack, memory()).map(Some),
        "vanilla" => fresh::create_vanilla(&env, &pack, memory(), &engine::agent()?, &s.stop, &reporter(&app)).map(Some),
        _ => fresh::start_modrinth(&env, &pack, &engine::agent()?).map(|_| None),
    })
    .map(|p| p.map(|p| p.display().to_string()))
}

#[tauri::command(async)]
fn modrinth_new(app: tauri::AppHandle) -> Res<Option<String>> {
    Ok(fresh::find_new(&env(&app)?).map(|p| p.display().to_string()))
}

#[tauri::command(async)]
fn base(app: tauri::AppHandle, s: State<Shared>, folder: String) -> Res<()> {
    let pack = pack(&s)?;
    exclusive(&s, || fresh::base(Path::new(&folder), &pack, &engine::agent()?, &s.stop, &reporter(&app)))
}

#[tauri::command(async)]
fn arrived(app: tauri::AppHandle, s: State<Shared>, folder: String) -> Res<Vec<String>> {
    Ok(match app.path().download_dir() {
        Ok(d) => engine::arrived(Path::new(&folder), &pack(&s)?, &d),
        Err(_) => vec![],
    })
}

#[tauri::command(async)]
fn launcher(app: tauri::AppHandle, folder: String) -> Res<Option<&'static str>> {
    Ok(fresh::owner(&env(&app)?, Path::new(&folder)))
}

#[tauri::command(async)]
fn play(app: tauri::AppHandle, folder: String) -> Res<()> {
    let (exe, args) = fresh::play(&env(&app)?, Path::new(&folder))?;
    std::process::Command::new(exe).args(args).spawn().map(|_| ()).map_err(engine::disk)
}

#[tauri::command]
fn version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Kam se při aktualizaci odsune běžící program. Přejmenovat ho Windows dovolí, přepsat ne.
fn aside(exe: &Path) -> PathBuf {
    exe.with_extension("stary")
}

/// Stáhne nový instalátor, nainstaluje ho přes sebe a znovu se otevře. Když to nevyjde, vrátí původní program.
#[tauri::command(async)]
fn self_update(app: tauri::AppHandle, s: State<Shared>) -> Res<()> {
    use std::os::windows::process::CommandExt;
    let file = pack(&s)?.app.file.ok_or(Fail { code: "selfupdate", detail: String::new() })?;
    let exe = std::env::current_exe().map_err(engine::disk)?;
    let dir = exe.parent().filter(|d| d.join("uninstall.exe").is_file()).ok_or(Fail { code: "selfupdate", detail: String::new() })?;
    exclusive(&s, || {
        let setup = std::env::temp_dir().join(format!("draci-a-pohoda-{}.exe", std::process::id()));
        engine::fetch_item(&engine::agent()?, &file, &setup, &s.stop, &|_| {})?;
        let old = aside(&exe);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old).map_err(engine::disk)?;
        let done = std::process::Command::new(&setup).raw_arg(format!("/PROVED /D={}", dir.display())).status();
        let _ = std::fs::remove_file(&setup);
        if done.is_ok_and(|c| c.success()) && exe.is_file() && std::process::Command::new(&exe).current_dir(dir).spawn().is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&exe);
        std::fs::rename(&old, &exe).map_err(engine::disk)?;
        Err(Fail { code: "selfupdate", detail: String::new() })
    })?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn stop(s: State<Shared>) {
    s.stop.store(true, Relaxed);
}

#[derive(Clone, Serialize)]
struct Setup {
    #[serde(skip)]
    exe: PathBuf,
    dir: String,
}

/// Instalátor spouští aplikaci jako své okno: --install <instalátor> <výchozí složka>.
fn setup() -> Option<Setup> {
    let a: Vec<String> = std::env::args().collect();
    (a.len() == 4 && a[1] == "--install").then(|| Setup { exe: a[2].clone().into(), dir: a[3].clone() })
}

#[tauri::command]
fn setup_info() -> Option<Setup> {
    setup()
}

#[tauri::command(async)]
fn setup_pick(window: Window) -> Option<String> {
    let dir = rfd::FileDialog::new().set_parent(&window).pick_folder()?;
    Some(if dir.ends_with("Draci a pohoda") { dir } else { dir.join("Draci a pohoda") }.display().to_string())
}

#[tauri::command(async)]
fn setup_run(dir: String, desktop: bool) -> Res<()> {
    use std::os::windows::process::CommandExt;
    let err = |code, detail: String| Fail { code, detail };
    let s = setup().ok_or(err("setup", String::new()))?;
    if dir.contains('"') || !Path::new(&dir).is_absolute() {
        return Err(err("setup", dir));
    }
    // NSIS chce /D= jako poslední a bez uvozovek.
    let args = format!("/PROVED {} /D={dir}", if desktop { "/PLOCHA" } else { "" });
    match std::process::Command::new(s.exe).raw_arg(args).status() {
        Ok(c) if c.success() => Ok(()),
        Ok(c) => Err(err(if c.code() == Some(2) { "setuplocked" } else { "setup" }, dir)),
        Err(e) => Err(err("setup", e.to_string())),
    }
}

#[tauri::command]
fn setup_launch(app: tauri::AppHandle, dir: String) {
    if setup().is_some() {
        let _ = std::process::Command::new(Path::new(&dir).join("draci-a-pohoda-updater.exe")).current_dir(&dir).spawn();
        app.exit(0);
    }
}

/// Otevře stránku v prohlížeči, nebo složku hry v Průzkumníku.
#[tauri::command]
fn open(target: String) {
    let web = ["https://modrinth.com/", "https://www.curseforge.com/", "https://github.com/samuelthomask/"].iter().any(|h| target.starts_with(h));
    if web || target == "https://github.com/login/device" || Path::new(&target).join("mods").is_dir() {
        let _ = std::process::Command::new("explorer.exe").arg(target).spawn();
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let file = app.path().app_config_dir()?.join("nastaveni.json");
            if setup().is_some() {
                let w = app.get_webview_window("main").ok_or("chybí okno")?;
                w.set_title("Draci a pohoda, instalace")?;
                w.set_size(tauri::LogicalSize::new(880.0, 580.0))?;
                w.center()?;
            }
            // Zbytek po aktualizaci, starý program se může ještě chvíli zavírat.
            std::thread::spawn(|| {
                let Ok(old) = std::env::current_exe().map(|e| aside(&e)) else { return };
                for _ in 0..40 {
                    if !old.exists() || std::fs::remove_file(&old).is_ok() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
            app.manage(Shared { file, base: Mutex::default(), pack: Mutex::new(None), device: Mutex::default(), stop: AtomicBool::new(false), busy: AtomicBool::new(false) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load, save, fetch, find, pick, check, update, presets, preset_apply, preset_restore, launchers, create, modrinth_new, base, arrived, launcher, play, draft, github_user, github_start, github_poll, github_logout, publish, server_files, version, self_update, stop, open, setup_info, setup_pick, setup_run, setup_launch])
        .run(tauri::generate_context!())
        .expect("okno se nepodařilo otevřít");
}
