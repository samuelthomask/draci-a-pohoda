//! Porovnání složky s packem, stažení a bezpečná výměna souborů. Bez okna, aby šlo testovat.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};

pub const WORK: &str = ".draci-updater";
const DIRS: [&str; 6] = ["mods", "resourcepacks", "shaderpacks", "datapacks", "BODGeneticsPacks", "config"];
const HOSTS: [&str; 6] = ["https://github.com/samuelthomask/draci-a-pohoda/releases/download/", "https://cdn.modrinth.com/", "https://edge.forgecdn.net/", "https://maven.minecraftforge.net/net/minecraftforge/forge/", "https://github.com/adoptium/", "https://raw.githubusercontent.com/samuelthomask/"];

#[derive(Debug, Clone, Serialize)]
pub struct Fail {
    pub code: &'static str,
    pub detail: String,
}
pub type Res<T> = Result<T, Fail>;
pub fn fail<T>(code: &'static str, detail: impl ToString) -> Res<T> {
    Err(Fail { code, detail: detail.to_string() })
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub date: String,
    #[serde(default)]
    pub cs: Vec<String>,
    #[serde(default)]
    pub en: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub sha512: String,
    pub url: Option<String>,
    pub page: Option<String>,
    pub icon: Option<String>,
    /// Jinak zabalené kopie téže verze, které se nemusí měnit.
    #[serde(default)]
    pub accept: Vec<String>,
    /// Starší soubory téhož modu.
    #[serde(default)]
    pub replaces: Vec<String>,
    /// Jen nastavení: dřívější podoby z packu. Jiný obsah znamená, že si ho hráč upravil.
    #[serde(default)]
    pub old: Vec<String>,
    /// Náš soubor vznikne z originálu od autora vyhozením několika souborů.
    pub make: Option<Make>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Make {
    pub url: String,
    pub size: u64,
    pub sha512: String,
    pub drop: Vec<String>,
}

/// Věci pro instalaci od nuly.
#[derive(Clone, Serialize, Deserialize)]
pub struct Fresh {
    pub archives: Vec<Archive>,
    pub starter: Item,
    pub installer: Item,
    pub java: Item,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Archive {
    #[serde(flatten)]
    pub item: Item,
    pub strip: String,
    /// Prázdný seznam znamená celý archiv.
    pub paths: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct App {
    pub version: String,
    pub url: String,
    /// Instalátor, kterým se updater umí aktualizovat sám.
    pub file: Option<Item>,
}

/// Sada nastavení na jedno kliknutí: celé soubory v config a řádky v options.txt.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: HashMap<String, String>,
    pub text: HashMap<String, String>,
    #[serde(default)]
    pub files: Vec<Item>,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Pack {
    pub format: u32,
    pub name: String,
    pub version: String,
    pub minecraft: String,
    pub forge: String,
    pub app: App,
    pub history: Vec<Release>,
    pub items: Vec<Item>,
    #[serde(default)]
    pub configs: Vec<Item>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    pub fresh: Option<Fresh>,
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Add,
    Update,
    Remove,
    Config,
    /// Nemá přímý odkaz, hráč ho musí stáhnout sám.
    Manual,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub path: String,
    pub from: Vec<String>,
    pub size: u64,
    pub page: Option<String>,
    #[serde(skip)]
    disabled: bool,
    #[serde(skip)]
    local: Option<PathBuf>,
}

fn safe_path(p: &str) -> bool {
    let path = Path::new(p);
    !p.contains(['\\', ':'])
        && path.components().count() > 1
        && path.components().all(|c| matches!(c, Component::Normal(_)))
        && DIRS.iter().any(|d| p.starts_with(&format!("{d}/")))
}

/// Seznam přichází z internetu: nesmí sáhnout mimo složky hry ani stahovat odjinud.
pub fn parse(json: &str, local: Option<&str>) -> Res<Pack> {
    let pack: Pack = serde_json::from_str(json).or_else(|e| fail("pack", e))?;
    if pack.format != 1 {
        return fail("newer", pack.format);
    }
    let fresh = pack.fresh.iter().flat_map(|f| f.archives.iter().map(|a| &a.item).chain([&f.starter, &f.installer, &f.java]));
    for i in pack.items.iter().chain(&pack.configs).chain(pack.presets.iter().flat_map(|p| &p.files)).chain(fresh).chain(&pack.app.file) {
        let url_ok = i.url.iter().chain(i.make.iter().map(|m| &m.url)).all(|u| HOSTS.iter().any(|h| u.starts_with(h)) || local.is_some_and(|l| u.starts_with(l)));
        if !url_ok || !safe_path(&i.path) || !i.replaces.iter().all(|r| safe_path(r)) {
            return fail("pack", &i.path);
        }
    }
    for a in pack.fresh.iter().flat_map(|f| &f.archives) {
        if !matches!(a.strip.as_str(), "" | "overrides/") || !a.paths.iter().all(|p| safe_path(p) && !p.contains(['\n', '\r'])) {
            return fail("pack", &a.item.id);
        }
    }
    for p in &pack.presets {
        let id_ok = !p.id.is_empty() && p.id.chars().all(|c| c.is_ascii_alphanumeric());
        let options_ok = p.options.iter().all(|(k, v)| !k.is_empty() && !k.contains([':', '\n', '\r']) && !v.contains(['\n', '\r']));
        if !id_ok || !options_ok || !p.files.iter().all(|f| f.path.starts_with("config/") && f.url.is_some()) {
            return fail("pack", &p.id);
        }
    }
    match pack.removed.iter().find(|r| !safe_path(r)) {
        Some(r) => fail("pack", r),
        None => Ok(pack),
    }
}

pub fn agent() -> Res<ureq::Agent> {
    let tls = native_tls::TlsConnector::new().or_else(|e| fail("offline", e))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .user_agent("pack-updater/1.0")
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(Duration::from_secs(30))
        .build())
}

pub fn fetch(agent: &ureq::Agent, url: &str) -> Res<String> {
    agent.get(url).call().or_else(|e| fail("offline", e))?.into_string().or_else(|e| fail("offline", e))
}

/// Připraví soubor packu do jiné složky: vezme ho ze hry, a když tam není, stáhne ho.
pub fn export(agent: &ureq::Agent, root: &Path, item: &Item, dir: &Path) -> Res<()> {
    let (from, to) = (root.join(&item.path), dir.join(&item.path));
    fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(disk)?;
    if hash(&from).is_ok_and(|h| h == item.sha512) {
        return fs::copy(from, to).map(|_| ()).map_err(disk);
    }
    fetch_item(agent, item, &to, &AtomicBool::new(false), &|_| {})
}

fn hash(path: &Path) -> std::io::Result<String> {
    let (mut file, mut sha, mut buf) = (fs::File::open(path)?, Sha512::new(), vec![0; 1 << 18]);
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex(&sha.finalize())),
            n => sha.update(&buf[..n]),
        }
    }
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Spustí práci nad všemi prvky na několika vláknech a zachová pořadí.
fn parallel<T: Sync, R: Send>(threads: usize, list: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..threads.min(list.len()) {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Relaxed);
                let Some(x) = list.get(n) else { break };
                let r = work(x);
                out.lock().unwrap().push((n, r));
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

fn off(p: &str) -> String {
    format!("{p}.disabled")
}

pub fn plan(root: &Path, pack: &Pack, downloads: Option<&Path>) -> Res<Vec<Step>> {
    if !root.join("mods").is_dir() {
        return fail("nofolder", root.display());
    }
    if is_other(count(root, &names(pack)), pack) {
        return fail("otherpack", root.display());
    }
    let has = |p: &str| root.join(p).is_file();
    let step = |kind, i: &Item, from| Step { kind, id: i.id.clone(), name: i.name.clone(), path: i.path.clone(), from, size: i.make.as_ref().map_or(i.size, |m| m.size), page: i.page.clone(), disabled: false, local: None };

    let mut steps: Vec<Step> = parallel(8, &pack.items, |i| -> Res<Option<Step>> {
        // Vypnutý mod necháme vypnutý, hráč to tak chtěl.
        let mut from: Vec<String> = i.replaces.iter().flat_map(|r| [r.clone(), off(r)]).filter(|r| has(r)).collect();
        let disabled = !has(&i.path) && (has(&off(&i.path)) || (!from.is_empty() && from.iter().all(|f| f.ends_with(".disabled"))));
        let target = if disabled { off(&i.path) } else { i.path.clone() };
        let present = has(&target);
        if present {
            let h = hash(&root.join(&target)).or_else(|e| fail("disk", format!("{target}: {e}")))?;
            if h == i.sha512 || i.accept.contains(&h) {
                return Ok((!from.is_empty()).then(|| step(Kind::Remove, i, from)));
            }
            from.push(target);
        }
        let mut s = step(if from.is_empty() { Kind::Add } else { Kind::Update }, i, from);
        s.disabled = disabled;
        if i.url.is_none() && i.make.is_none() {
            // Některé rozbalovací programy pokazí v názvu diakritiku, obsah je ale správný.
            if find_download(root.join(&i.path).parent().unwrap(), i).is_some() {
                return Ok(None);
            }
            s.local = downloads.and_then(|d| find_download(d, i));
            if s.local.is_none() {
                s.kind = Kind::Manual;
            }
        }
        Ok(Some(s))
    })
    .into_iter()
    .collect::<Res<Vec<_>>>()?
    .into_iter()
    .flatten()
    .collect();

    for c in &pack.configs {
        match hash(&root.join(&c.path)) {
            Ok(h) if c.old.contains(&h) => steps.push(step(Kind::Config, c, vec![c.path.clone()])),
            Err(_) if !has(&c.path) => steps.push(step(Kind::Config, c, vec![])),
            _ => {}
        }
    }
    for r in &pack.removed {
        for p in [r.clone(), off(r)] {
            if has(&p) {
                let name = p.rsplit('/').next().unwrap_or(&p).to_string();
                steps.push(Step { kind: Kind::Remove, id: p.clone(), name, path: p.clone(), from: vec![p], size: 0, page: None, disabled: false, local: None });
            }
        }
    }
    Ok(steps)
}

/// Soubor, který si hráč stáhl ze stránky autora, i když ho prohlížeč přejmenoval.
fn find_download(dir: &Path, i: &Item) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().find(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() == i.size) && hash(&e.path()).is_ok_and(|h| h == i.sha512)).map(|e| e.path())
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub files: usize,
    pub count: usize,
    pub name: String,
    /// Cesta souboru, který se právě dostahoval.
    pub ready: Option<String>,
}

fn download(agent: &ureq::Agent, url: &str, to: &Path, item: &Item, stop: &AtomicBool, tick: &(impl Fn(u64) + Sync)) -> Res<()> {
    let mut body = agent.get(url).call().or_else(|e| fail("download", format!("{}: {e}", item.name)))?.into_reader().take(item.size + 1);
    let mut file = fs::File::create(to).or_else(|e| fail("disk", e))?;
    let (mut sha, mut buf, mut got) = (Sha512::new(), vec![0; 1 << 16], 0u64);
    loop {
        if stop.load(Relaxed) {
            return fail("stopped", "");
        }
        let n = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                tick(got.wrapping_neg());
                return fail("download", format!("{}: {e}", item.name));
            }
        };
        sha.update(&buf[..n]);
        file.write_all(&buf[..n]).or_else(|e| fail("disk", e))?;
        got += n as u64;
        tick(n as u64);
    }
    if hex(&sha.finalize()) != item.sha512 {
        tick(got.wrapping_neg());
        return fail("hash", &item.name);
    }
    Ok(())
}

/// Stáhne soubor na několik pokusů, a když je potřeba, upraví ho.
pub fn fetch_item(agent: &ureq::Agent, item: &Item, to: &Path, stop: &AtomicBool, tick: &(impl Fn(u64) + Sync)) -> Res<()> {
    let url = item.make.as_ref().map(|m| &m.url).or(item.url.as_ref()).map_or("", |u| u.as_str());
    let mut raw = item.clone();
    if let Some(m) = &item.make {
        (raw.size, raw.sha512) = (m.size, m.sha512.clone());
    }
    let mut r = download(agent, url, to, &raw, stop, tick);
    for _ in 0..2 {
        if !matches!(&r, Err(f) if f.code == "download" || f.code == "hash") {
            break;
        }
        r = download(agent, url, to, &raw, stop, tick);
    }
    r?;
    if let Some(m) = &item.make {
        let made = rebuild(&fs::read(to).map_err(disk)?, &m.drop).ok_or(Fail { code: "hash", detail: item.name.clone() })?;
        if hex(&Sha512::digest(&made)) != item.sha512 {
            return fail("hash", &item.name);
        }
        fs::write(to, made).map_err(disk)?;
    }
    Ok(())
}

/// Přepíše zip bez vybraných souborů a s normálními lomítky. Dělá přesně totéž co tools/zip.mjs.
fn rebuild(b: &[u8], drop: &[String]) -> Option<Vec<u8>> {
    let u16 = |p: usize| Some(u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) as usize);
    let u32 = |p: usize| Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize);
    let end = b.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (mut p, mut out, mut dir, mut count) = (u32(end + 16)?, Vec::new(), Vec::new(), 0u16);
    for _ in 0..u16(end + 10)? {
        let len = u16(p + 28)?;
        let name: Vec<u8> = b.get(p + 46..p + 46 + len)?.iter().map(|&c| if c == b'\\' { b'/' } else { c }).collect();
        if !drop.iter().any(|d| d.as_bytes() == name) {
            let (local, size) = (u32(p + 42)?, u32(p + 20)?);
            let from = local + 30 + u16(local + 26)? + u16(local + 28)?;
            let mut mid = b.get(p + 8..p + 28)?.to_vec();
            mid[0] &= !8;
            let at = (out.len() as u32).to_le_bytes();
            let len = [(len as u16).to_le_bytes(), [0; 2]].concat();
            for part in [&b"PK\x03\x04\x14\0"[..], &mid, &len, &name, b.get(from..from + size)?] {
                out.extend_from_slice(part);
            }
            for part in [&b"PK\x01\x02\x14\0\x14\0"[..], &mid, &len, &[0; 10], &at, &name] {
                dir.extend_from_slice(part);
            }
            count += 1;
        }
        p += 46 + len + u16(p + 30)? + u16(p + 32)?;
    }
    let (start, size, n) = (out.len() as u32, dir.len() as u32, count.to_le_bytes());
    out.extend(dir);
    for part in [&b"PK\x05\x06\0\0\0\0"[..], &n, &n, &size.to_le_bytes(), &start.to_le_bytes(), &[0; 2]] {
        out.extend_from_slice(part);
    }
    Some(out)
}

/// Ručně stahované soubory, které už čekají ve Stažených souborech.
pub fn arrived(root: &Path, pack: &Pack, downloads: &Path) -> Vec<String> {
    let waiting = pack.items.iter().filter(|i| i.url.is_none() && i.make.is_none() && !root.join(&i.path).is_file() && !root.join(off(&i.path)).is_file());
    waiting.filter(|i| find_download(downloads, i).is_some()).map(|i| i.id.clone()).collect()
}

pub fn update(root: &Path, pack: &Pack, agent: &ureq::Agent, downloads: Option<&Path>, stop: &AtomicBool, report: &(impl Fn(Progress) + Sync)) -> Res<Vec<Step>> {
    let steps: Vec<Step> = plan(root, pack, downloads)?.into_iter().filter(|s| s.kind != Kind::Manual).collect();
    let items: HashMap<&str, &Item> = pack.items.iter().chain(&pack.configs).map(|i| (i.path.as_str(), i)).collect();
    let work = root.join(WORK);
    let temp = work.join("stahuji");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(disk)?;

    // 1) Všechno nejdřív stáhnout a ověřit stranou, hry se zatím nedotkneme.
    let get: Vec<(usize, &Step)> = steps.iter().enumerate().filter(|(_, s)| s.kind != Kind::Remove).collect();
    let (total, done, files) = (get.iter().map(|x| x.1.size).sum(), AtomicU64::new(0), AtomicUsize::new(0));
    let results = parallel(6, &get, |(n, s)| {
        let (item, to) = (items[s.path.as_str()], temp.join(n.to_string()));
        let tell = |add: u64, ready: Option<String>| {
            let done = done.fetch_add(add, Relaxed).wrapping_add(add);
            report(Progress { done, total, files: files.load(Relaxed), count: get.len(), name: s.name.clone(), ready });
        };
        let tick = |add: u64| tell(add, None);
        let r = match (&s.local, &item.url) {
            (Some(l), _) => fs::copy(l, &to).map(&tick).map_err(disk),
            _ if item.url.is_some() || item.make.is_some() => fetch_item(agent, item, &to, stop, &tick),
            _ => fail("pack", &s.path),
        };
        match &r {
            Ok(_) => {
                files.fetch_add(1, Relaxed);
                tell(0, Some(s.path.clone()));
            }
            // Jedna chyba zastaví i ostatní vlákna.
            Err(_) => stop.store(true, Relaxed),
        }
        r
    });
    if let Some(e) = results.iter().filter_map(|r| r.as_ref().err()).min_by_key(|e| e.code == "stopped") {
        let _ = fs::remove_dir_all(&temp);
        return Err(e.clone());
    }

    // 2) Výměna. Když se něco nepovede, vrátí se vše zpátky.
    let backups = work.join("zaloha");
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()).to_string();
    let backup = backups.join(&stamp);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut mv = |from: PathBuf, to: PathBuf| -> std::io::Result<()> {
        fs::create_dir_all(to.parent().unwrap())?;
        fs::rename(&from, &to)?;
        moved.push((from, to));
        Ok(())
    };
    let swap = steps.iter().enumerate().try_for_each(|(n, s)| {
        for f in &s.from {
            mv(root.join(f), backup.join(f)).map_err(|e| (f.clone(), e))?;
        }
        if s.kind != Kind::Remove {
            let to = if s.disabled { off(&s.path) } else { s.path.clone() };
            mv(temp.join(n.to_string()), root.join(&to)).map_err(|e| (to, e))?;
        }
        Ok::<_, (String, std::io::Error)>(())
    });
    if let Err((file, e)) = swap {
        for (from, to) in moved.iter().rev() {
            // Když nejde vrátit ani jeden soubor, záloha musí zůstat na disku.
            if let Err(e) = fs::rename(to, from) {
                return fail("restore", format!("{}: {e}", backup.display()));
            }
        }
        let _ = fs::remove_dir_all(&temp);
        let _ = fs::remove_dir_all(&backup);
        // 5 a 32: soubor drží spuštěná hra.
        let code = if matches!(e.raw_os_error(), Some(5 | 32)) { "locked" } else { "disk" };
        return fail(code, format!("{file}: {e}"));
    }
    let _ = fs::remove_dir_all(&temp);
    if backup.is_dir() {
        for old in fs::read_dir(&backups).into_iter().flatten().flatten().filter(|d| d.file_name() != *stamp) {
            let _ = fs::remove_dir_all(old.path());
        }
    }
    Ok(steps)
}

#[derive(Clone, Serialize)]
pub struct PresetState {
    pub id: String,
    /// Hra už má přesně tohle nastavení.
    pub applied: bool,
    /// Máme schované původní nastavení hráče.
    pub backup: bool,
}

/// Původní nastavení hráče, None znamená, že soubor nebo řádek neexistoval.
#[derive(Default, Serialize, Deserialize)]
struct Before {
    files: BTreeMap<String, Option<String>>,
    options: BTreeMap<String, Option<String>>,
}

fn option<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
}

/// Změní jen uvedené řádky, zbytek options.txt nechá na místě.
fn with_options(text: &str, set: &BTreeMap<String, Option<String>>) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut left = set.clone();
    let mut out = String::new();
    for l in text.lines() {
        match l.split_once(':').and_then(|(k, _)| left.remove_entry(k)) {
            Some((k, Some(v))) => out += &format!("{k}:{v}{nl}"),
            Some((_, None)) => {}
            None => out += &format!("{l}{nl}"),
        }
    }
    for (k, v) in left {
        if let Some(v) = v {
            out += &format!("{k}:{v}{nl}");
        }
    }
    out
}

fn before_path(root: &Path, id: &str) -> PathBuf {
    root.join(WORK).join("nastaveni").join(format!("{id}.json"))
}

pub fn disk(e: std::io::Error) -> Fail {
    Fail { code: "disk", detail: e.to_string() }
}

pub fn write_whole(to: &Path, body: &str) -> Res<()> {
    fs::create_dir_all(to.parent().unwrap()).map_err(disk)?;
    let temp = to.with_extension("draci-tmp");
    fs::write(&temp, body).and_then(|_| fs::rename(&temp, to)).map_err(disk)
}

/// Spuštěná hra drží mody otevřené a při vypnutí by options.txt přepsala.
fn closed_game(root: &Path) -> Res<()> {
    let jars = fs::read_dir(root.join("mods")).map_err(|_| Fail { code: "nofolder", detail: root.display().to_string() })?;
    for p in jars.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jar")).take(3) {
        if matches!(fs::rename(&p, &p), Err(e) if e.raw_os_error() == Some(32)) {
            return fail("locked", p.display());
        }
    }
    Ok(())
}

pub fn presets(root: &Path, pack: &Pack) -> Vec<PresetState> {
    let text = fs::read_to_string(root.join("options.txt")).unwrap_or_default();
    pack.presets
        .iter()
        .map(|p| PresetState {
            id: p.id.clone(),
            applied: p.options.iter().all(|(k, v)| option(&text, k) == Some(v)) && p.files.iter().all(|f| hash(&root.join(&f.path)).is_ok_and(|h| h == f.sha512)),
            backup: before_path(root, &p.id).is_file(),
        })
        .collect()
}

pub fn apply_preset(root: &Path, p: &Preset, agent: &ureq::Agent) -> Res<()> {
    closed_game(root)?;
    let options = root.join("options.txt");
    let text = match fs::read_to_string(&options) {
        Ok(t) => t,
        Err(_) if p.options.is_empty() => String::new(),
        Err(_) => return fail("nooptions", options.display()),
    };
    // Nejdřív stáhnout všechno, teprve potom sahat na soubory hráče.
    let temp = root.join(WORK).join("stahuji-nastaveni");
    fs::create_dir_all(root.join(WORK)).map_err(disk)?;
    let mut bodies = Vec::new();
    for f in &p.files {
        download(agent, f.url.as_deref().unwrap_or(""), &temp, f, &AtomicBool::new(false), &|_| {})?;
        bodies.push(fs::read_to_string(&temp).map_err(disk)?);
    }
    let _ = fs::remove_file(&temp);
    let saved = before_path(root, &p.id);
    // Druhé použití nesmí přepsat původní zálohu.
    if !saved.is_file() {
        let mut b = Before::default();
        for f in &p.files {
            let at = root.join(&f.path);
            b.files.insert(f.path.clone(), if at.exists() { Some(fs::read_to_string(&at).map_err(disk)?) } else { None });
        }
        b.options = p.options.keys().map(|k| (k.clone(), option(&text, k).map(Into::into))).collect();
        write_whole(&saved, &serde_json::to_string(&b).unwrap_or_default())?;
    }
    for (f, body) in p.files.iter().zip(&bodies) {
        write_whole(&root.join(&f.path), body)?;
    }
    if !p.options.is_empty() {
        write_whole(&options, &with_options(&text, &p.options.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect()))?;
    }
    Ok(())
}

pub fn restore_preset(root: &Path, p: &Preset) -> Res<()> {
    closed_game(root)?;
    let saved = before_path(root, &p.id);
    let b: Before = serde_json::from_str(&fs::read_to_string(&saved).map_err(disk)?).or_else(|e| fail("disk", e))?;
    // Jen cesty z téhle sady, i kdyby někdo zálohu upravil.
    for f in &p.files {
        match b.files.get(&f.path) {
            Some(Some(body)) => write_whole(&root.join(&f.path), body)?,
            Some(None) => { let _ = fs::remove_file(root.join(&f.path)); }
            None => {}
        }
    }
    if !b.options.is_empty() {
        let at = root.join("options.txt");
        write_whole(&at, &with_options(&fs::read_to_string(&at).map_err(disk)?, &b.options))?;
    }
    fs::remove_file(&saved).map_err(disk)
}

#[derive(Clone, Serialize)]
pub struct Found {
    pub path: String,
    pub name: String,
    pub launcher: &'static str,
    pub mods: usize,
}

fn mods(pack: &Pack) -> usize {
    pack.items.iter().filter(|i| i.path.starts_with("mods/")).count()
}
/// Jiný modpack: chybí mu přes čtvrtinu našich modů a má hodně vlastních.
fn is_other((ours, foreign): (usize, usize), pack: &Pack) -> bool {
    foreign > 30 && ours * 4 < mods(pack) * 3
}
type Names<'a> = std::collections::HashSet<&'a str>;
/// Jména všech modů, které v packu jsou nebo kdy byly.
fn names(pack: &Pack) -> Names<'_> {
    pack.items.iter().flat_map(|i| i.replaces.iter().chain([&i.path])).chain(&pack.removed).filter_map(|p| p.strip_prefix("mods/")).collect()
}
/// Kolik modů ve složce je z packu a kolik cizích. Podle toho se pozná úplně jiný modpack.
fn count(dir: &Path, names: &Names) -> (usize, usize) {
    let (ours, foreign): (Vec<String>, Vec<String>) = fs::read_dir(dir.join("mods")).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.trim_end_matches(".disabled").ends_with(".jar")).partition(|n| names.contains(n.trim_end_matches(".disabled")));
    (ours.len(), foreign.len())
}

/// Projde obvyklá místa launcherů a vrátí složky, které vypadají jako náš pack.
pub fn find(pack: &Pack, roaming: &Path, home: &Path) -> Vec<Found> {
    let names = names(pack);
    let mc = roaming.join(".minecraft");
    let mut dirs = vec![("Minecraft", mc.clone()), ("Minecraft", roaming.join(".draci-a-pohoda"))];
    let mut sub = |launcher, dir: PathBuf, inner: &[&str]| {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            dirs.extend(inner.iter().map(|i| (launcher, if i.is_empty() { e.path() } else { e.path().join(i) })));
        }
    };
    sub("Modrinth App", roaming.join("ModrinthApp/profiles"), &[""]);
    sub("Modrinth App", roaming.join("com.modrinth.theseus/profiles"), &[""]);
    sub("Prism Launcher", roaming.join("PrismLauncher/instances"), &[".minecraft", "minecraft"]);
    sub("CurseForge", home.join("curseforge/minecraft/Instances"), &[""]);
    sub("Minecraft", mc.join("versions"), &[""]);
    sub("Minecraft", mc.join("home"), &[""]);
    let min = mods(pack) / 4;
    let mut found: Vec<Found> = dirs
        .into_iter()
        .map(|(launcher, d)| (launcher, d.components().collect::<PathBuf>()))
        .filter(|(_, d)| {
            let c = count(d, &names);
            c.0 > min && !is_other(c, pack)
        })
        .map(|(launcher, d)| Found { mods: count(&d, &names).0, name: d.components().rev().filter_map(|c| c.as_os_str().to_str()).find(|n| !n.ends_with("minecraft")).unwrap_or("").into(), path: d.display().to_string(), launcher })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.mods));
    found
}

/// Hráč může vybrat i samotné mods nebo složku instance o patro výš.
pub fn normalize(picked: &Path) -> Option<PathBuf> {
    let parent = picked.parent().unwrap_or(picked);
    [picked.to_path_buf(), picked.join(".minecraft"), picked.join("minecraft")]
        .into_iter()
        .chain((picked.file_name().is_some_and(|n| n == "mods")).then(|| parent.to_path_buf()))
        .find(|d| d.join("mods").is_dir())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
