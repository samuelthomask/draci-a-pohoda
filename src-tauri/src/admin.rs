//! Správa packu: změny z katalogu, přihlášení přes GitHub a vydání nové verze všem.
use crate::engine::{fail, Fail, Item, Res};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};

const REPO: &str = "samuelthomask/draci-a-pohoda";
const FILE: &str = "pack/pack.json";
/// Veřejné označení updateru na GitHubu, není to tajný údaj.
const CLIENT_ID: &str = "Iv23liEIvVD4VJrw2eKK";
const CATALOG: [&str; 3] = ["mods/", "resourcepacks/", "shaderpacks/"];

/// Rozpracované změny správce.
#[derive(Deserialize)]
pub struct Draft {
    pub add: Vec<Item>,
    /// Id souborů, které mají z packu pryč.
    pub remove: Vec<String>,
    /// Soubory z dřívější zkoušky, které už v návrhu nejsou a mají zmizet i ze složky hry.
    #[serde(default)]
    pub undo: Vec<String>,
}

fn list<'a>(pack: &'a mut Value, key: &str) -> Res<&'a mut Vec<Value>> {
    pack.as_object_mut().and_then(|o| o.entry(key).or_insert_with(|| json!([])).as_array_mut()).ok_or(Fail { code: "pack", detail: key.into() })
}
fn paths(item: &Value) -> Vec<String> {
    item["path"].as_str().into_iter().chain(item["replaces"].as_array().into_iter().flatten().filter_map(Value::as_str)).map(String::from).collect()
}

/// Promítne změny do seznamu packu. Pracuje nad celým JSON, aby nic neznámého nezmizelo.
pub fn apply(base: &Value, draft: &Draft) -> Res<Value> {
    let mut pack = base.clone();
    let (mut gone, mut dropped) = (draft.undo.clone(), Vec::new());
    let items = list(&mut pack, "items")?;
    for id in &draft.remove {
        if let Some(at) = items.iter().position(|i| i["id"] == id.as_str()) {
            gone.extend(paths(&items.remove(at)));
            dropped.push(json!(id));
        }
    }
    for new in &draft.add {
        let (Some(url), true) = (&new.url, CATALOG.iter().any(|d| new.path.starts_with(d))) else { return fail("pack", &new.path) };
        if items.iter().any(|i| i["path"] == new.path.as_str() && i["id"] != new.id.as_str()) {
            return fail("duplicate", &new.name);
        }
        let mut item = json!({ "id": new.id, "path": new.path, "size": new.size, "sha512": new.sha512, "url": url, "name": new.name, "catalog": true });
        for (key, value) in [("icon", &new.icon), ("page", &new.page)] {
            if let Some(v) = value {
                item[key] = json!(v);
            }
        }
        match items.iter().position(|i| i["id"] == new.id.as_str()) {
            Some(at) => {
                let old: Vec<String> = paths(&items[at]).into_iter().filter(|p| *p != new.path).collect();
                if !old.is_empty() {
                    item["replaces"] = json!(old);
                }
                items[at] = item;
            }
            None => items.push(item),
        }
    }
    let used: Vec<String> = items.iter().flat_map(paths).collect();
    let added: Vec<Value> = draft.add.iter().map(|i| json!(i.id)).collect();
    let removed = list(&mut pack, "removed")?;
    removed.extend(gone.into_iter().map(Value::from));
    removed.retain(|r| r.as_str().is_some_and(|r| !used.iter().any(|u| u == r)));
    let mut seen = std::collections::HashSet::new();
    removed.retain(|r| seen.insert(r.to_string()));
    // Co správce odebral, to nesmí vrátit ani příští sestavení packu ze složky.
    let all = list(&mut pack, "dropped")?;
    all.extend(dropped);
    all.retain(|d| !added.contains(d));
    Ok(pack)
}

/// Nová verze: o jedničku vyšší číslo a záznam v novinkách.
pub fn release(base: &Value, draft: &Draft, date: &str, cs: &[String], en: &[String]) -> Res<Value> {
    if draft.add.is_empty() && draft.remove.is_empty() {
        return fail("pack", "prázdné vydání");
    }
    let mut pack = apply(base, &Draft { undo: vec![], add: draft.add.clone(), remove: draft.remove.clone() })?;
    let version = next(base["version"].as_str().unwrap_or_default()).ok_or(Fail { code: "pack", detail: "version".into() })?;
    pack["version"] = json!(version);
    list(&mut pack, "history")?.insert(0, json!({ "version": version, "date": date, "cs": cs, "en": en }));
    Ok(pack)
}
fn next(version: &str) -> Option<String> {
    let (head, last) = version.rsplit_once('.')?;
    Some(format!("{head}.{}", last.parse::<u32>().ok()? + 1))
}

/// Stejné odsazení jako tools/pack.mjs, ať jsou v historii vidět jen skutečné změny.
pub fn pretty(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    let _ = serde::Serialize::serialize(v, &mut ser);
    out
}

/// Spojení s GitHubem. Jen pro zkoušení jde nasměrovat na tento počítač.
pub struct GitHub {
    agent: ureq::Agent,
    web: String,
    api: String,
    id: String,
    slot: &'static str,
}

impl GitHub {
    pub fn new(agent: ureq::Agent) -> Self {
        match std::env::var("DRACI_GITHUB") {
            Ok(u) if u.starts_with("http://127.0.0.1:") => Self { agent, web: u.clone(), api: u, id: "zkouska".into(), slot: "Draci a pohoda updater zkouska" },
            _ => Self { agent, web: "https://github.com".into(), api: "https://api.github.com".into(), id: CLIENT_ID.into(), slot: "Draci a pohoda updater" },
        }
    }
    pub fn ready(&self) -> bool {
        !self.id.is_empty()
    }
    pub fn token(&self) -> Option<String> {
        vault::read(self.slot)
    }
    pub fn forget(&self) {
        vault::delete(self.slot);
    }

    fn answer(r: Result<ureq::Response, ureq::Error>) -> Res<Value> {
        match r {
            Ok(r) => serde_json::from_str(&r.into_string().or_else(|e| fail("offline", e))?).or_else(|e| fail("github", e)),
            Err(ureq::Error::Status(code, _)) => match code {
                401 => fail("login", code),
                403 | 404 => fail("rights", code),
                409 | 422 => fail("conflict", code),
                _ => fail("github", code),
            },
            Err(e) => fail("offline", e),
        }
    }
    fn call(&self, method: &str, path: &str, token: &str, body: Option<Value>) -> Res<Value> {
        let req = self.agent.request(method, &format!("{}{path}", self.api)).set("Accept", "application/vnd.github+json").set("X-GitHub-Api-Version", "2022-11-28").set("Authorization", &format!("Bearer {token}"));
        Self::answer(match body {
            Some(b) => req.set("Content-Type", "application/json").send_string(&b.to_string()),
            None => req.call(),
        })
    }

    /// Začátek přihlášení: kód pro hráče a tajný kód, kterým se updater ptá, jestli už ho potvrdil.
    pub fn start(&self) -> Res<(String, String, u64)> {
        let r = Self::answer(self.agent.post(&format!("{}/login/device/code", self.web)).set("Accept", "application/json").send_form(&[("client_id", &self.id)]))?;
        match (r["user_code"].as_str(), r["device_code"].as_str()) {
            (Some(u), Some(d)) => Ok((u.into(), d.into(), r["interval"].as_u64().unwrap_or(5))),
            _ => fail("github", r["error"].as_str().unwrap_or("?")),
        }
    }
    /// Jeden dotaz. Ok(None) znamená, že se ještě čeká.
    pub fn poll(&self, device: &str) -> Res<Option<String>> {
        let form = [("client_id", self.id.as_str()), ("device_code", device), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")];
        let r = Self::answer(self.agent.post(&format!("{}/login/oauth/access_token", self.web)).set("Accept", "application/json").send_form(&form))?;
        match (r["access_token"].as_str(), r["error"].as_str()) {
            (Some(token), _) => {
                let name = self.user(token)?;
                vault::write(self.slot, token)?;
                Ok(Some(name))
            }
            (_, Some("authorization_pending" | "slow_down")) => Ok(None),
            (_, Some("expired_token" | "access_denied")) => fail("denied", ""),
            (_, e) => fail("github", e.unwrap_or("?")),
        }
    }
    /// Jméno účtu, pokud smí měnit náš pack.
    pub fn user(&self, token: &str) -> Res<String> {
        let name = self.call("GET", "/user", token, None)?["login"].as_str().unwrap_or_default().to_string();
        if self.call("GET", &format!("/repos/{REPO}"), token, None)?["permissions"]["push"] != true {
            return fail("rights", name);
        }
        if self.call("GET", "/user/installations", token, None)?["total_count"] == 0 {
            return fail("noinstall", "");
        }
        Ok(name)
    }

    /// Změní pack.json na GitHubu. Vychází vždy z toho, co tam je právě teď.
    pub fn publish(&self, make: impl Fn(&Value) -> Res<Value>) -> Res<Value> {
        let token = self.token().ok_or(Fail { code: "login", detail: String::new() })?;
        let path = format!("/repos/{REPO}/contents/{FILE}");
        let mut last = Fail { code: "conflict", detail: String::new() };
        for _ in 0..3 {
            let now = self.call("GET", &format!("{path}?ref=main"), &token, None)?;
            let text: String = now["content"].as_str().unwrap_or_default().split_whitespace().collect();
            let raw = STANDARD.decode(text).or_else(|e| fail("github", e))?;
            let new = make(&serde_json::from_slice(&raw).or_else(|e| fail("pack", e))?)?;
            let body = json!({ "message": format!("Pack {}", new["version"].as_str().unwrap_or_default()), "branch": "main", "sha": now["sha"], "content": STANDARD.encode(pretty(&new)) });
            match self.call("PUT", &path, &token, Some(body)) {
                Ok(_) => return Ok(new),
                Err(e) if e.code == "conflict" => last = e, // mezitím to změnil někdo jiný
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }
}

/// Přihlášení si pamatuje Správce přihlašovacích údajů Windows, ne soubor updateru.
#[cfg(windows)]
mod vault {
    use crate::engine::{fail, Res};
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    pub fn write(slot: &str, secret: &str) -> Res<()> {
        let (mut target, mut user, mut blob) = (wide(slot), wide("GitHub"), secret.as_bytes().to_vec());
        // SAFETY: nulová struktura je platná, ukazatele žijí po celé volání.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = target.as_mut_ptr();
            c.UserName = user.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0)
        };
        if ok == 0 { fail("disk", "Správce přihlašovacích údajů") } else { Ok(()) }
    }
    pub fn read(slot: &str) -> Option<String> {
        let (target, mut p) = (wide(slot), std::ptr::null_mut::<CREDENTIALW>());
        // SAFETY: po úspěchu ukazuje p na platnou strukturu, uvolní se až po zkopírování.
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
                return None;
            }
            let c = &*p;
            let secret = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p.cast());
            String::from_utf8(secret).ok()
        }
    }
    pub fn delete(slot: &str) {
        // SAFETY: text je ukončený nulou.
        unsafe { CredDeleteW(wide(slot).as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::parse;

    fn base() -> Value {
        serde_json::from_str(include_str!("../../pack/pack.json")).unwrap()
    }
    fn item(id: &str, path: &str) -> Item {
        Item { id: id.into(), name: id.into(), path: path.into(), size: 1, sha512: "0".repeat(128), url: Some("https://cdn.modrinth.com/data/x/y.jar".into()), ..Default::default() }
    }
    fn draft(add: Vec<Item>, remove: &[&str]) -> Draft {
        Draft { add, remove: remove.iter().map(|s| s.to_string()).collect(), undo: vec![] }
    }

    #[test]
    fn untouched_pack_is_written_the_same() {
        assert_eq!(String::from_utf8(pretty(&base())).unwrap(), include_str!("../../pack/pack.json").trim_end());
    }

    #[test]
    fn release_adds_updates_and_removes() {
        let b = base();
        let (first, second) = (&b["items"][5], &b["items"][6]);
        let (id, old, gone) = (first["id"].as_str().unwrap(), first["path"].as_str().unwrap(), second["path"].as_str().unwrap());
        let d = draft(vec![item("novyNovy", "mods/novy.jar"), item(id, "mods/jina-verze.jar")], &[second["id"].as_str().unwrap()]);
        let new = release(&b, &d, "2027-01-01", &["Nový mod".into()], &[]).unwrap();
        let p = parse(&new.to_string(), None).unwrap();
        assert_eq!((p.items.len(), p.version.as_str(), p.history[0].cs[0].as_str()), (b["items"].as_array().unwrap().len(), next(b["version"].as_str().unwrap()).unwrap().as_str(), "Nový mod"));
        assert!(p.items.iter().find(|i| i.id == id).unwrap().replaces.iter().any(|r| r == old));
        assert!(p.removed.iter().any(|r| r == gone) && new["dropped"].as_array().unwrap().last() == Some(&second["id"]));
        // Znovu přidaný mod už se nesmí mazat.
        let back = apply(&new, &draft(vec![item(second["id"].as_str().unwrap(), gone)], &[])).unwrap();
        assert!(back["removed"].as_array().unwrap().iter().all(|r| r != gone) && back["dropped"] == b["dropped"]);
    }

    #[test]
    fn bad_changes_are_refused() {
        let b = base();
        let taken = b["items"][5]["path"].as_str().unwrap();
        assert_eq!(apply(&b, &draft(vec![item("jinyJiny", taken)], &[])).err().unwrap().code, "duplicate");
        assert!(apply(&b, &draft(vec![item("jinyJiny", "config/x.toml")], &[])).is_err());
        assert!(release(&b, &draft(vec![], &[]), "", &[], &[]).is_err());
        let out = apply(&b, &draft(vec![item("jinyJiny", "mods/../../x.jar")], &[])).unwrap();
        assert!(parse(&out.to_string(), None).is_err());
    }

    #[test]
    fn undo_never_touches_pack_files() {
        let b = base();
        let kept = b["items"][5]["path"].as_str().unwrap().to_string();
        let d = Draft { add: vec![], remove: vec![], undo: vec![kept.clone(), "mods/zkusmo.jar".into()] };
        let removed = apply(&b, &d).unwrap()["removed"].clone();
        assert!(removed.as_array().unwrap().iter().any(|r| r == "mods/zkusmo.jar") && removed.as_array().unwrap().iter().all(|r| *r != kept));
    }

    #[test]
    fn vault_keeps_and_forgets() {
        let slot = "Draci a pohoda updater test";
        vault::write(slot, "tajne").unwrap();
        assert_eq!(vault::read(slot).as_deref(), Some("tajne"));
        vault::delete(slot);
        assert!(vault::read(slot).is_none());
    }
}
