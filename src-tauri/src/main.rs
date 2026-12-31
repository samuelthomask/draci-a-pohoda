#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;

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
    pack: Mutex<Option<Pack>>,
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
    let pack = engine::fetch(&engine::agent()?, &url, local)?;
    *s.pack.lock().unwrap() = Some(pack.clone());
    Ok(pack)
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
    if s.busy.swap(true, Relaxed) {
        return Err(Fail { code: "busy", detail: String::new() });
    }
    s.stop.store(false, Relaxed);
    let last = Mutex::new(Instant::now() - Duration::from_secs(1));
    let report = |p: engine::Progress| {
        let mut last = last.lock().unwrap();
        if p.ready.is_some() || last.elapsed() > Duration::from_millis(60) {
            *last = Instant::now();
            let _ = app.emit("progress", p);
        }
    };
    let result = pack(&s).and_then(|p| engine::update(Path::new(&folder), &p, &engine::agent()?, app.path().download_dir().ok().as_deref(), &s.stop, &report));
    s.busy.store(false, Relaxed);
    result
}

#[tauri::command(async)]
fn presets(s: State<Shared>, folder: String) -> Res<Vec<PresetState>> {
    Ok(engine::presets(Path::new(&folder), &pack(&s)?))
}

fn with_preset(s: &Shared, id: &str, work: impl FnOnce(&Preset) -> Res<()>) -> Res<()> {
    let pack = pack(s)?;
    let preset = pack.presets.iter().find(|p| p.id == id).ok_or(Fail { code: "pack", detail: id.into() })?;
    if s.busy.swap(true, Relaxed) {
        return Err(Fail { code: "busy", detail: String::new() });
    }
    let result = work(preset);
    s.busy.store(false, Relaxed);
    result
}

#[tauri::command(async)]
fn preset_apply(s: State<Shared>, folder: String, id: String) -> Res<()> {
    with_preset(&s, &id, |p| engine::apply_preset(Path::new(&folder), p, &engine::agent()?))
}

#[tauri::command(async)]
fn preset_restore(s: State<Shared>, folder: String, id: String) -> Res<()> {
    with_preset(&s, &id, |p| engine::restore_preset(Path::new(&folder), p))
}

#[tauri::command]
fn version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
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
    if web || Path::new(&target).join("mods").is_dir() {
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
            app.manage(Shared { file, pack: Mutex::new(None), stop: AtomicBool::new(false), busy: AtomicBool::new(false) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load, save, fetch, find, pick, check, update, presets, preset_apply, preset_restore, version, stop, open, setup_info, setup_pick, setup_run, setup_launch])
        .run(tauri::generate_context!())
        .expect("okno se nepodařilo otevřít");
}
