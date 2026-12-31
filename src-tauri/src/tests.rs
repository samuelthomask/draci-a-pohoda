use super::*;
use std::net::TcpListener;

fn sha(b: &[u8]) -> String {
    hex(&Sha512::digest(b))
}
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("krcma-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("mods")).unwrap();
        Dir(d)
    }
    fn put(&self, p: &str, b: &str) {
        let p = self.0.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }
    fn read(&self, p: &str) -> Option<String> {
        fs::read_to_string(self.0.join(p)).ok()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// Server, který na každou adresu vrátí její název bez lomítka.
fn server() -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let mut b = [0; 2048];
            let n = c.read(&mut b).unwrap_or(0);
            let body = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    url
}
fn item(base: &str, id: &str, path: &str, body: &str) -> Item {
    Item { id: id.into(), name: id.into(), path: path.into(), size: body.len() as u64, sha512: sha(body.as_bytes()), url: Some(format!("{base}{body}")), ..Default::default() }
}
fn pack(items: Vec<Item>) -> Pack {
    Pack { format: 1, name: "t".into(), version: "2".into(), minecraft: "".into(), forge: "".into(), app: App { version: "1".into(), url: "".into(), file: None }, history: vec![], items, configs: vec![], presets: vec![], fresh: None, removed: vec![] }
}
fn run(d: &Dir, p: &Pack) -> Res<Vec<Step>> {
    update(&d.0, p, &agent().unwrap(), None, &AtomicBool::new(false), &|_| {})
}

#[test]
fn updates_everything_and_keeps_players_files() {
    let (d, u) = (Dir::new("all"), server());
    d.put("mods/same.jar", "same");
    d.put("mods/twin.jar", "twin-old-zip");
    d.put("mods/up-1.jar", "up1");
    d.put("mods/off-1.jar.disabled", "off1");
    d.put("mods/gone.jar", "gone");
    d.put("mods/muj-vlastni.jar", "muj");
    d.put("config/a.toml", "a1");
    d.put("config/b.toml", "hrac si to zmenil");
    let mut p = pack(vec![item(&u, "same", "mods/same.jar", "same"), item(&u, "twin", "mods/twin.jar", "twin"), item(&u, "up", "mods/up-2.jar", "up2"), item(&u, "off", "mods/off-2.jar", "off2"), item(&u, "new", "mods/new.jar", "new")]);
    p.items[1].accept = vec![sha(b"twin-old-zip")];
    p.items[2].replaces = vec!["mods/up-1.jar".into()];
    p.items[3].replaces = vec!["mods/off-1.jar".into()];
    p.configs = vec![item(&u, "a", "config/a.toml", "a2"), item(&u, "b", "config/b.toml", "b2")];
    p.configs[0].old = vec![sha(b"a1")];
    p.configs[1].old = vec![sha(b"b1")];
    p.removed = vec!["mods/gone.jar".into()];
    assert_eq!(run(&d, &p).unwrap().len(), 5);
    for (f, want) in [("mods/same.jar", Some("same")), ("mods/twin.jar", Some("twin-old-zip")), ("mods/up-1.jar", None), ("mods/up-2.jar", Some("up2")), ("mods/off-1.jar.disabled", None), ("mods/off-2.jar.disabled", Some("off2")), ("mods/off-2.jar", None), ("mods/new.jar", Some("new")), ("mods/gone.jar", None), ("mods/muj-vlastni.jar", Some("muj")), ("config/a.toml", Some("a2")), ("config/b.toml", Some("hrac si to zmenil"))] {
        assert_eq!(d.read(f).as_deref(), want, "{f}");
    }
    assert!(plan(&d.0, &p, None).unwrap().is_empty(), "podruhé už není co měnit");
}

#[test]
fn bad_download_changes_nothing() {
    let (d, u) = (Dir::new("hash"), server());
    d.put("mods/up-1.jar", "up1");
    let mut p = pack(vec![item(&u, "up", "mods/up-2.jar", "up2"), item(&u, "bad", "mods/bad.jar", "bad")]);
    p.items[0].replaces = vec!["mods/up-1.jar".into()];
    p.items[1].sha512 = sha(b"neco jineho");
    assert_eq!(run(&d, &p).unwrap_err().code, "hash");
    assert_eq!(d.read("mods/up-1.jar").as_deref(), Some("up1"));
    assert!(d.read("mods/up-2.jar").is_none());
}

#[cfg(windows)]
#[test]
fn running_game_rolls_back() {
    use std::os::windows::fs::OpenOptionsExt;
    let (d, u) = (Dir::new("lock"), server());
    d.put("mods/a-1.jar", "a1");
    d.put("mods/b-1.jar", "b1");
    let mut p = pack(vec![item(&u, "a", "mods/a-2.jar", "a2"), item(&u, "b", "mods/b-2.jar", "b2")]);
    p.items[0].replaces = vec!["mods/a-1.jar".into()];
    p.items[1].replaces = vec!["mods/b-1.jar".into()];
    // Stejně drží mody spuštěná Java: číst jde, přejmenovat ne.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(d.0.join("mods/b-1.jar")).unwrap();
    assert_eq!(run(&d, &p).unwrap_err().code, "locked");
    drop(held);
    assert_eq!((d.read("mods/a-1.jar").as_deref(), d.read("mods/b-1.jar").as_deref()), (Some("a1"), Some("b1")));
    assert!(d.read("mods/a-2.jar").is_none());
    assert!(run(&d, &p).is_ok());
}

#[test]
fn manual_mod_is_taken_from_downloads() {
    let (d, dl) = (Dir::new("man"), Dir::new("dl"));
    let mut i = item("", "ruc", "mods/ruc.jar", "ruc");
    i.url = None;
    let p = pack(vec![i]);
    assert_eq!(plan(&d.0, &p, Some(&dl.0)).unwrap()[0].kind, Kind::Manual);
    dl.put("ruc (1).jar", "ruc");
    update(&d.0, &p, &agent().unwrap(), Some(&dl.0), &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!((d.read("mods/ruc.jar").as_deref(), dl.read("ruc (1).jar").as_deref()), (Some("ruc"), Some("ruc")));
}

#[test]
fn hostile_pack_is_refused() {
    for (path, url) in [("../x.jar", HOSTS[0]), ("mods/../../x.jar", HOSTS[0]), ("C:/x.jar", HOSTS[0]), ("mods\\x.jar", HOSTS[0]), ("saves/x", HOSTS[0]), ("mods/x.jar", "https://evil.example/"), ("mods/x.jar", "http://cdn.modrinth.com/")] {
        let json = serde_json::to_string(&pack(vec![item(url, "x", path, "x")])).unwrap();
        assert!(parse(&json, None).is_err(), "{path} {url}");
    }
    let mut p = pack(vec![]);
    p.removed = vec!["mods/../saves/svet".into()];
    assert!(parse(&serde_json::to_string(&p).unwrap(), None).is_err());
}

#[test]
fn real_pack_is_valid() {
    let p = parse(include_str!("../../pack/pack.json"), None).unwrap();
    assert!(p.items.len() > 200);
}

#[test]
fn different_modpack_is_not_touched() {
    let d = Dir::new("other");
    for n in 0..60 {
        d.put(&format!("mods/cizi-{n}.jar"), "x");
    }
    d.put("mods/a.jar", "a");
    let p = pack(vec![item(HOSTS[0], "a", "mods/a.jar", "a"), item(HOSTS[0], "b", "mods/b.jar", "b")]);
    assert_eq!(plan(&d.0, &p, None).unwrap_err().code, "otherpack");
}

#[test]
fn preset_applies_and_gives_back_the_original() {
    let (d, u) = (Dir::new("preset"), server());
    let original = "version:3465\r\nkey_key.jump:key.keyboard.space\r\nfov:0.7\r\n";
    d.put("options.txt", original);
    d.put("config/ma.json", "moje");
    let p = Preset {
        id: "zkouska".into(),
        files: vec![item(&u, "a", "config/ma.json", "nove"), item(&u, "b", "config/x/nema.json", "nove2")],
        options: [("key_key.jump".to_string(), "key.keyboard.j".to_string()), ("key_key.mod".into(), "key.keyboard.k".into())].into(),
        ..Default::default()
    };
    let mut all = pack(vec![]);
    all.presets = vec![p.clone()];
    let state = || { let s = &presets(&d.0, &all)[0]; (s.applied, s.backup) };
    assert_eq!(state(), (false, false));
    apply_preset(&d.0, &p, &agent().unwrap()).unwrap();
    assert_eq!(state(), (true, true));
    assert_eq!(d.read("options.txt").unwrap(), "version:3465\r\nkey_key.jump:key.keyboard.j\r\nfov:0.7\r\nkey_key.mod:key.keyboard.k\r\n");
    apply_preset(&d.0, &p, &agent().unwrap()).unwrap();
    restore_preset(&d.0, &p).unwrap();
    assert_eq!((d.read("options.txt").as_deref(), d.read("config/ma.json").as_deref(), d.read("config/x/nema.json")), (Some(original), Some("moje"), None));
    assert_eq!(state(), (false, false));
}

#[test]
fn preset_needs_options_and_safe_paths() {
    let d = Dir::new("preset2");
    let mut p = Preset { id: "a".into(), options: [("fov".to_string(), "1".to_string())].into(), ..Default::default() };
    assert_eq!(apply_preset(&d.0, &p, &agent().unwrap()).unwrap_err().code, "nooptions");
    let refused = |p: &Preset| { let mut all = pack(vec![]); all.presets = vec![p.clone()]; parse(&serde_json::to_string(&all).unwrap(), None).is_err() };
    assert!(!refused(&p));
    p.options.insert("a".into(), "1\nlang:x".into());
    assert!(refused(&p));
    p.options.clear();
    p.files = vec![item(HOSTS[0], "x", "mods/x.jar", "x")];
    assert!(refused(&p));
    p.files.clear();
    p.id = "../x".into();
    assert!(refused(&p));
}

#[cfg(windows)]
#[test]
fn preset_waits_for_closed_game() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = Dir::new("preset3");
    d.put("mods/a.jar", "a");
    d.put("options.txt", "fov:0\n");
    let p = Preset { id: "a".into(), options: [("fov".to_string(), "1".to_string())].into(), ..Default::default() };
    // Java otevírá jary pro sdílené čtení i zápis, ale ne pro přejmenování.
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(d.0.join("mods/a.jar")).unwrap();
    assert_eq!(apply_preset(&d.0, &p, &agent().unwrap()).unwrap_err().code, "locked");
    drop(held);
    apply_preset(&d.0, &p, &agent().unwrap()).unwrap();
    assert_eq!(d.read("options.txt").as_deref(), Some("fov:1\n"));
}

#[test]
fn rebuilt_zip_loses_only_dropped_files() {
    // Dva uložené soubory: a\x.txt a b.txt.
    let entry = |name: &[u8], body: &[u8]| {
        let mut mid = vec![0u8; 20];
        mid[12..16].copy_from_slice(&(body.len() as u32).to_le_bytes());
        mid[16..20].copy_from_slice(&(body.len() as u32).to_le_bytes());
        (name.to_vec(), mid, body.to_vec())
    };
    let build = |list: &[(Vec<u8>, Vec<u8>, Vec<u8>)]| {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, mid, body) in list {
            let (at, len) = ((out.len() as u32).to_le_bytes(), (name.len() as u32).to_le_bytes());
            out.extend([&b"PK\x03\x04\x14\0"[..], mid, &len, name, body].concat());
            dir.extend([&b"PK\x01\x02\x14\0\x14\0"[..], mid, &len, &[0; 10], &at, name].concat());
        }
        let n = (list.len() as u16).to_le_bytes();
        let tail = [&b"PK\x05\x06\0\0\0\0"[..], &n, &n, &(dir.len() as u32).to_le_bytes(), &(out.len() as u32).to_le_bytes(), &[0; 2]].concat();
        [out, dir, tail].concat()
    };
    let before = build(&[entry(b"a\\x.txt", b"ahoj"), entry(b"b.txt", b"pryc")]);
    assert_eq!(rebuild(&before, &["b.txt".into()]).unwrap(), build(&[entry(b"a/x.txt", b"ahoj")]));
    assert!(rebuild(b"tohle neni zip", &[]).is_none());
    assert!(rebuild(&before[before.len() - 60..], &[]).is_none());
}

#[test]
fn every_file_of_the_pack_has_a_source() {
    let pack = parse(include_str!("../../pack/pack.json"), None).unwrap();
    for i in &pack.items {
        assert!(i.url.is_some() || i.make.is_some() || i.page.is_some(), "{}", i.path);
    }
    let mut bad = pack.clone();
    bad.items.iter_mut().find_map(|i| i.make.as_mut()).unwrap().url = "https://example.com/x.zip".into();
    assert!(parse(&serde_json::to_string(&bad).unwrap(), None).is_err());
}

#[test]
fn updater_downloads_only_from_our_releases() {
    let mut pack = parse(include_str!("../../pack/pack.json"), None).unwrap();
    let mut file = pack.items[0].clone();
    file.url = Some("https://github.com/samuelthomask/draci-a-pohoda/releases/download/v1/x.exe".into());
    pack.app.file = Some(file.clone());
    assert!(parse(&serde_json::to_string(&pack).unwrap(), None).is_ok());
    file.url = Some("https://github.com/nekdo/draci-a-pohoda/releases/download/v1/x.exe".into());
    pack.app.file = Some(file);
    assert!(parse(&serde_json::to_string(&pack).unwrap(), None).is_err());
}
