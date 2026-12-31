//! Instalace od nuly: vytvoří instanci v launcheru hráče, dá do ní nastavení a umí ji spustit.
use crate::engine::{disk, fail, fetch_item, Fail, Pack, Progress, Res, WORK};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};

const NAME: &str = "Draci a pohoda";
const PROFILES: [&str; 2] = ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"];
const STORE: &str = "Microsoft.4297127D64EC6_8wekyb3d8bbwe";

/// Kde má Windows data programů. V testech ukazuje do dočasné složky.
pub struct Env {
    pub roaming: PathBuf,
    pub local: PathBuf,
    pub programs: Vec<PathBuf>,
}

impl Env {
    fn mc(&self) -> PathBuf {
        self.roaming.join(".minecraft")
    }
    fn exe(&self, kind: &str) -> Option<PathBuf> {
        let (dir, file) = match kind {
            "prism" => ("PrismLauncher", "prismlauncher.exe"),
            "modrinth" => ("Modrinth App", "Modrinth App.exe"),
            _ => ("Minecraft Launcher", "MinecraftLauncher.exe"),
        };
        [self.local.clone(), self.local.join("Programs")].iter().chain(&self.programs).map(|p| p.join(dir).join(file)).find(|p| p.is_file())
    }
    fn store(&self) -> bool {
        self.local.join("Packages").join(STORE).is_dir()
    }
    fn modrinth_dirs(&self) -> [PathBuf; 2] {
        ["ModrinthApp", "com.modrinth.theseus"].map(|d| self.roaming.join(d).join("profiles"))
    }
}

pub fn launchers(env: &Env) -> Vec<&'static str> {
    let mut out: Vec<&str> = ["modrinth", "prism"].into_iter().filter(|k| env.exe(k).is_some()).collect();
    if (env.store() || env.exe("vanilla").is_some()) && PROFILES.iter().any(|p| env.mc().join(p).is_file()) {
        out.push("vanilla");
    }
    out
}

/// Kterému launcheru složka patří, podle toho se pozná, jak hru spustit.
pub fn owner(env: &Env, root: &Path) -> Option<&'static str> {
    if root.parent().is_some_and(|p| env.modrinth_dirs().iter().any(|d| same(d, p))) {
        return Some("modrinth");
    }
    if root.parent().is_some_and(|p| p.join("mmc-pack.json").is_file()) {
        return Some("prism");
    }
    let ours = |p: &Value| p["gameDir"].as_str().is_some_and(|d| same(Path::new(d), root));
    let listed = PROFILES.iter().filter_map(|f| read_json(&env.mc().join(f))).any(|j| j["profiles"].as_object().is_some_and(|o| o.values().any(ours)));
    listed.then_some("vanilla")
}
fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.components().collect::<PathBuf>().to_string_lossy().to_lowercase();
    n(a) == n(b)
}
fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
}

/// Modrinth App spouští instance podle svého ID, to je jen v její databázi. Čte se knihovnou z Windows.
#[cfg(windows)]
fn modrinth_id(db: &Path, folder: &str) -> Option<(String, bool)> {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    #[link(name = "winsqlite3", kind = "raw-dylib")]
    extern "C" {
        fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
        fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
        fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: c_int, out: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
        fn sqlite3_bind_text(st: *mut c_void, at: c_int, text: *const c_char, len: c_int, free: *const c_void) -> c_int;
        fn sqlite3_step(st: *mut c_void) -> c_int;
        fn sqlite3_column_text(st: *mut c_void, at: c_int) -> *const c_char;
        fn sqlite3_finalize(st: *mut c_void) -> c_int;
        fn sqlite3_close(db: *mut c_void) -> c_int;
    }
    if !db.is_file() {
        return None;
    }
    let (file, name) = (CString::new(db.to_str()?).ok()?, CString::new(folder).ok()?);
    let sql = c"select id, install_stage from instances where path = ?1";
    let (mut h, mut st, mut out) = (std::ptr::null_mut(), std::ptr::null_mut(), None);
    // SAFETY: ukazatele žijí celou dobu volání, texty se kopírují před finalize.
    unsafe {
        if sqlite3_open_v2(file.as_ptr(), &mut h, 1, std::ptr::null()) == 0 {
            sqlite3_busy_timeout(h, 2000);
            if sqlite3_prepare_v2(h, sql.as_ptr(), -1, &mut st, std::ptr::null_mut()) == 0 {
                sqlite3_bind_text(st, 1, name.as_ptr(), -1, std::ptr::null());
                if sqlite3_step(st) == 100 {
                    let text = |n| { let p = sqlite3_column_text(st, n); (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned()) };
                    out = text(0).map(|id| (id, text(1).as_deref() == Some("installed")));
                }
            }
            sqlite3_finalize(st);
        }
        sqlite3_close(h);
    }
    out
}

/// Program a parametry, které hru spustí. Oficiální launcher přímé spuštění neumí, jen se otevře s vybraným profilem.
pub fn play(env: &Env, root: &Path) -> Res<(PathBuf, Vec<String>)> {
    let missing = || Fail { code: "launcher", detail: root.display().to_string() };
    let name = |p: Option<&Path>| p.and_then(|p| Some(p.file_name()?.to_str()?.to_string())).ok_or_else(missing);
    match owner(env, root).ok_or_else(missing)? {
        "modrinth" => {
            let db = root.ancestors().nth(2).ok_or_else(missing)?.join("app.db");
            let args = match modrinth_id(&db, &name(Some(root))?) {
                Some((_, false)) => return fail("notready", "Modrinth App"),
                Some((id, true)) => vec![format!("modrinth://launch/instance/{id}")],
                None => vec![], // starší verze aplikace, aspoň ji otevřeme
            };
            Ok((env.exe("modrinth").ok_or_else(missing)?, args))
        }
        "prism" => Ok((env.exe("prism").ok_or_else(missing)?, vec!["--launch".into(), name(root.parent())?])),
        _ if env.store() => Ok(("explorer.exe".into(), vec![format!("shell:AppsFolder\\{STORE}!Minecraft")])),
        _ => Ok((env.exe("vanilla").ok_or_else(missing)?, vec![])),
    }
}

/// Připraví prázdnou složku hry. Značka říká, že ještě chybí základní nastavení. Složku, kde už se hrálo, nechá být.
fn mark(root: &Path) -> Res<()> {
    if root.join("mods").is_dir() {
        return Ok(());
    }
    fs::create_dir_all(root.join("mods")).and_then(|_| fs::create_dir_all(root.join(WORK))).and_then(|_| fs::write(root.join(WORK).join("novy"), "novy")).map_err(disk)
}

pub fn create_prism(env: &Env, pack: &Pack, memory: u32) -> Res<PathBuf> {
    let data = env.roaming.join("PrismLauncher");
    let cfg = fs::read_to_string(data.join("prismlauncher.cfg")).unwrap_or_default();
    let dir = data.join(cfg.lines().find_map(|l| l.strip_prefix("InstanceDir=")).unwrap_or("instances"));
    let at = (1..).map(|n| dir.join(if n == 1 { NAME.to_string() } else { format!("{NAME} {n}") })).find(|p| !p.exists()).unwrap();
    let root = at.join(".minecraft");
    mark(&root)?;
    let components = json!({ "formatVersion": 1, "components": [
        { "uid": "net.minecraft", "version": pack.minecraft, "important": true },
        { "uid": "net.minecraftforge", "version": pack.forge },
    ]});
    let title = at.file_name().unwrap().to_string_lossy();
    fs::write(at.join("mmc-pack.json"), components.to_string())
        .and_then(|_| fs::write(at.join("instance.cfg"), format!("[General]\nConfigVersion=1.2\nInstanceType=OneSix\nname={title}\nOverrideMemory=true\nMinMemAlloc=1024\nMaxMemAlloc={memory}\n")))
        .map_err(disk)?;
    Ok(root)
}

/// Modrinth App si instance vede v databázi, vytvořit ji proto musí sama z malého balíčku.
pub fn start_modrinth(env: &Env, pack: &Pack, agent: &ureq::Agent) -> Res<()> {
    let (Some(exe), Some(f)) = (env.exe("modrinth"), &pack.fresh) else { return fail("launcher", "Modrinth App") };
    if find_new(env).is_some() {
        return Ok(());
    }
    let file = std::env::temp_dir().join("Draci a pohoda.mrpack");
    fetch_item(agent, &f.starter, &file, &AtomicBool::new(false), &|_| {})?;
    Command::new(exe).arg(file).spawn().map(|_| ()).map_err(disk)
}

/// Instance, kterou Modrinth App právě vytvořila, nebo která čeká na dokončení.
pub fn find_new(env: &Env) -> Option<PathBuf> {
    let new = env.modrinth_dirs().iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).find(|p| p.join(WORK).join("novy").is_file())?;
    fs::create_dir_all(new.join("mods")).ok()?;
    Some(new)
}

fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

fn untar(zip: &Path, to: &Path, only: &[String]) -> Res<()> {
    fs::create_dir_all(to).map_err(disk)?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe");
    let mut c = quiet(&tar);
    c.arg("-xf").arg(zip).arg("-C").arg(to);
    if !only.is_empty() {
        let list = to.join("seznam.txt");
        fs::write(&list, only.join("\n")).map_err(disk)?;
        c.arg("-T").arg(list);
    }
    let out = c.output().map_err(disk)?;
    if out.status.success() { Ok(()) } else { fail("disk", String::from_utf8_lossy(&out.stderr)) }
}

/// Oficiální launcher: nainstaluje Forge a přidá profil s vlastní složkou hry.
pub fn create_vanilla(env: &Env, pack: &Pack, memory: u32, agent: &ureq::Agent, stop: &AtomicBool, report: &(impl Fn(Progress) + Sync)) -> Res<PathBuf> {
    let Some(f) = &pack.fresh else { return fail("launcher", "Forge") };
    let (mc, root) = (env.mc(), env.roaming.join(".draci-a-pohoda"));
    let id = format!("{}-forge-{}", pack.minecraft, pack.forge);
    mark(&root)?;
    if !mc.join("versions").join(&id).join(format!("{id}.json")).is_file() {
        let work = root.join(WORK).join("forge");
        fs::create_dir_all(&work).map_err(disk)?;
        let own = java(env);
        let total = f.installer.size + if own.is_none() { f.java.size } else { 0 };
        let done = AtomicU64::new(0);
        let tick = |n: u64| report(Progress { done: done.fetch_add(n, Relaxed).wrapping_add(n), total, files: 0, count: 1, name: "Forge".into(), ready: None });
        let jar = work.join("forge.jar");
        fetch_item(agent, &f.installer, &jar, stop, &tick)?;
        let java = match own {
            Some(j) => j,
            None => {
                let zip = work.join("java.zip");
                fetch_item(agent, &f.java, &zip, stop, &tick)?;
                untar(&zip, &work.join("java"), &[])?;
                let dirs = fs::read_dir(work.join("java")).map_err(disk)?;
                dirs.flatten().map(|d| d.path().join("bin/java.exe")).find(|j| j.is_file()).ok_or(Fail { code: "disk", detail: "java.exe".into() })?
            }
        };
        let out = quiet(&java).arg("-jar").arg(&jar).arg("--installClient").arg(&mc).current_dir(&work).output().map_err(disk)?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            return fail("forge", text.lines().rev().take(3).collect::<Vec<_>>().join(" "));
        }
        let _ = fs::remove_dir_all(&work);
    }
    let now = iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    for p in PROFILES.map(|p| mc.join(p)) {
        let Some(mut j) = read_json(&p) else { continue };
        fs::copy(&p, p.with_extension("json.draci-zaloha")).map_err(disk)?;
        if !j["profiles"].is_object() {
            j["profiles"] = json!({});
        }
        j["profiles"]["draci-a-pohoda"] = json!({ "name": NAME, "type": "custom", "icon": "Lectern_Book", "created": now, "lastUsed": now, "lastVersionId": id, "gameDir": root, "javaArgs": format!("-Xmx{memory}M -Xms1024M") });
        crate::engine::write_whole(&p, &serde_json::to_string_pretty(&j).unwrap_or_default())?;
    }
    Ok(root)
}

/// Java, kterou má oficiální launcher vždy s sebou.
fn java(env: &Env) -> Option<PathBuf> {
    let tail = "java-runtime-gamma/windows-x64/java-runtime-gamma/bin/java.exe";
    [env.local.join("Packages").join(STORE).join("LocalCache/Local/runtime"), env.mc().join("runtime")]
        .into_iter()
        .chain(env.programs.iter().map(|p| p.join("Minecraft Launcher/runtime")))
        .map(|d| d.join(tail))
        .find(|j| j.is_file())
}

pub fn today() -> String {
    iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()))[..10].into()
}

fn iso(secs: u64) -> String {
    let (days, s) = ((secs / 86400) as i64 + 719_468, secs % 86400);
    let era = days / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}.000Z", doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

/// Nastavení do nové instance. Běží jen dokud je v ní značka, hráčovo nastavení tedy nepřepíše.
pub fn base(root: &Path, pack: &Pack, agent: &ureq::Agent, stop: &AtomicBool, report: &(impl Fn(Progress) + Sync)) -> Res<()> {
    let marker = root.join(WORK).join("novy");
    let (true, Some(f)) = (marker.is_file(), &pack.fresh) else { return Ok(()) };
    let work = root.join(WORK).join("zaklad");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(disk)?;
    let (total, done) = (f.archives.iter().map(|a| a.item.size).sum(), AtomicU64::new(0));
    for (n, a) in f.archives.iter().enumerate() {
        let zip = work.join(format!("{n}.zip"));
        let tick = |x: u64| report(Progress { done: done.fetch_add(x, Relaxed).wrapping_add(x), total, files: n, count: f.archives.len(), name: a.item.name.clone(), ready: None });
        fetch_item(agent, &a.item, &zip, stop, &tick)?;
        let out = work.join(n.to_string());
        let wanted: Vec<String> = a.paths.iter().map(|p| format!("{}{p}", a.strip)).collect();
        untar(&zip, &out, &wanted)?;
        let from = out.join(&a.strip);
        for part in ["config", "options.txt"] {
            merge(&from.join(part), &root.join(part)).map_err(disk)?;
        }
    }
    let _ = fs::remove_dir_all(&work);
    fs::remove_file(&marker).map_err(disk)
}

fn merge(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() {
            merge(&e.path(), &to.join(e.file_name()))?;
        }
    } else if from.is_file() {
        fs::rename(from, to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(name: &str) -> Env {
        let d = std::env::temp_dir().join(format!("draci-fresh-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        Env { roaming: d.join("Roaming"), local: d.join("Local"), programs: vec![d.join("Programs")] }
    }
    fn touch(p: PathBuf, body: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    fn pack() -> Pack {
        crate::engine::parse(include_str!("../../pack/pack.json"), None).unwrap()
    }

    #[test]
    fn dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_709_210_096), "2024-02-29T12:34:56.000Z");
    }

    #[test]
    fn prism_instance_is_new_and_playable() {
        let e = env("prism");
        assert!(launchers(&e).is_empty());
        touch(e.local.join("Programs/PrismLauncher/prismlauncher.exe"), "");
        touch(e.roaming.join("PrismLauncher/prismlauncher.cfg"), "[General]\nInstanceDir=jinde\n");
        assert_eq!(launchers(&e), ["prism"]);
        let a = create_prism(&e, &pack(), 8192).unwrap();
        let b = create_prism(&e, &pack(), 8192).unwrap();
        assert!(a.ends_with("jinde/Draci a pohoda/.minecraft") && b.ends_with("Draci a pohoda 2/.minecraft") && a.join("mods").is_dir());
        assert_eq!(play(&e, &b).unwrap().1, ["--launch", "Draci a pohoda 2"]);
        fs::remove_dir_all(e.roaming.parent().unwrap()).unwrap();
    }

    #[test]
    fn reinstall_keeps_players_settings() {
        let root = env("znovu").roaming;
        mark(&root).unwrap();
        assert!(root.join(WORK).join("novy").is_file());
        fs::remove_file(root.join(WORK).join("novy")).unwrap();
        mark(&root).unwrap();
        assert!(!root.join(WORK).join("novy").exists());
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[test]
    fn modrinth_waits_for_marker() {
        let e = env("modrinth");
        touch(e.local.join("Modrinth App/Modrinth App.exe"), "");
        touch(e.roaming.join("ModrinthApp/profiles/Stary/options.txt"), "");
        assert!(find_new(&e).is_none());
        touch(e.roaming.join("ModrinthApp/profiles/Draci a pohoda/.draci-updater/novy"), "");
        let root = find_new(&e).unwrap();
        assert!(play(&e, &root).unwrap().1.is_empty());
        assert_eq!(play(&e, &e.roaming).err().unwrap().code, "launcher");
        fs::remove_dir_all(e.roaming.parent().unwrap()).unwrap();
    }
}
