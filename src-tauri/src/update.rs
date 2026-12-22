//! Kiln's own updates, from the GitHub releases named in updates.json. Nothing runs unless it carries
//! the publisher's signature, so not even someone who takes over the releases page can slip in a program.
use crate::{run::Engine, sources::{self, Sum}, store::write_safely, Res, Say};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, thread, time::Duration};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source { repo: String, public_key: String }
fn source() -> &'static Source {
    static S: OnceLock<Source> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../updates.json")).expect("updates.json"))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choice { /// auto, ask or off
    pub mode: String, pub skip: String }
impl Default for Choice { fn default() -> Self { Choice { mode: "auto".into(), skip: String::new() } } }

/// latest.json, next to the installer on the releases page.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct News { pub version: String, pub notes: String, pub date: String, pub file: String, pub signature: String }

#[derive(Default, Clone)]
struct Now { state: &'static str, news: News, percent: u64, error: String, ready: Option<PathBuf> }
fn now() -> &'static Mutex<Now> { static N: OnceLock<Mutex<Now>> = OnceLock::new(); N.get_or_init(|| Mutex::new(Now { state: "idle", ..Default::default() })) }

fn choice(e: &Engine) -> Choice { fs::read(e.store.home.join("updates.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
pub fn choose(e: &Engine, mode: Option<String>, skip: Option<String>) -> Res<()> {
    let mut c = choice(e);
    if let Some(m) = mode { if !["auto", "ask", "off"].contains(&m.as_str()) { return Err("Unknown choice.".into()) } c.mode = m }
    if let Some(s) = skip { c.skip = s }
    let _ = fs::create_dir_all(&e.store.home);
    write_safely(&e.store.home.join("updates.json"), &serde_json::to_vec_pretty(&c).say("Could not save")?)?;
    tell(e);
    Ok(())
}
pub fn view(e: &Engine) -> Value {
    let (n, c) = (now().lock().unwrap().clone(), choice(e));
    json!({ "state": if source().repo.is_empty() { "unset" } else { n.state }, "version": n.news.version, "notes": n.news.notes, "date": n.news.date, "percent": n.percent, "error": n.error, "mode": c.mode, "skipped": !c.skip.is_empty() && c.skip == n.news.version })
}
fn tell(e: &Engine) { e.emit("update", view(e)) }
fn put(e: &Engine, f: impl FnOnce(&mut Now)) { f(&mut now().lock().unwrap()); tell(e) }

fn number(v: &str) -> Option<[u32; 3]> { let p: Vec<u32> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?; p.try_into().ok() }
pub fn newer(a: &str, than: &str) -> bool { matches!((number(a), number(than)), (Some(a), Some(b)) if a > b) }

/// The signature also covers the file's name, so an old signed installer cannot pose as a new one.
pub fn genuine(bytes: &[u8], signature: &str, key: &str, version: &str) -> Res<()> {
    let bad = |_| "This update is not signed by Kiln's publisher, so it was thrown away.".to_string();
    let key = minisign_verify::PublicKey::decode(key).map_err(bad)?;
    let sig = minisign_verify::Signature::decode(signature).map_err(bad)?;
    key.verify(bytes, &sig, false).map_err(bad)?;
    if sig.trusted_comment().split('\t').any(|p| p == format!("file:Kiln_{version}_x64-setup.exe")) { Ok(()) } else { Err("This update is for another version, so it was thrown away.".into()) }
}

fn folder(e: &Engine) -> PathBuf { e.store.home.join("update") }

/// Ask the releases page. In "auto", also fetch what is new.
pub fn check(e: &Arc<Engine>) -> Res<()> {
    if source().repo.is_empty() { return Ok(()) }
    if matches!(now().lock().unwrap().state, "checking" | "downloading" | "ready") { return Ok(()) }
    put(e, |n| { n.state = "checking"; n.error.clear() });
    let r = sources::json(&format!("https://github.com/{}/releases/latest/download/latest.json", source().repo), &[])
        .map_err(|_| "Could not look for updates. Check your internet connection.".to_string())
        .and_then(|v| serde_json::from_value::<News>(v).say("The update list is damaged"));
    match r {
        Err(x) => { put(e, |n| { n.state = "error"; n.error = x.clone() }); Err(x) }
        Ok(w) if !newer(&w.version, env!("CARGO_PKG_VERSION")) => { let _ = fs::remove_dir_all(folder(e)); put(e, |n| n.state = "current"); Ok(()) }
        Ok(w) => {
            let c = choice(e);
            let fetch = c.mode == "auto" && c.skip != w.version;
            put(e, |n| { n.state = "available"; n.news = w });
            if fetch { get(e)? }
            Ok(())
        }
    }
}

pub fn get(e: &Arc<Engine>) -> Res<()> {
    let w = { let mut n = now().lock().unwrap(); if !matches!(n.state, "available" | "error") || n.news.version.is_empty() { return Ok(()) } n.state = "downloading"; n.percent = 0; n.news.clone() };
    tell(e);
    let r = (|| {
        let to = folder(e).join(format!("Kiln_{}_x64-setup.exe", w.version));
        fs::create_dir_all(folder(e)).say("Could not make a folder for the update")?;
        let step = |d: u64, t: u64| { let p = d * 100 / t.max(1); let mut n = now().lock().unwrap(); if n.percent != p { n.percent = p; drop(n); tell(e) } };
        sources::download(&format!("https://github.com/{}/releases/download/v{}/Kiln_{}_x64-setup.exe", source().repo, w.version, w.version), &to, Sum::None, &step)?;
        if let Err(x) = verify(&to, &w) { let _ = fs::remove_file(&to); return Err(x) }
        Ok::<_, String>(to)
    })();
    match r {
        Ok(p) => { put(e, |n| { n.state = "ready"; n.ready = Some(p) }); Ok(()) }
        Err(x) => { put(e, |n| { n.state = "error"; n.error = x.clone() }); Err(x) }
    }
}
fn verify(file: &Path, w: &News) -> Res<()> { genuine(&fs::read(file).say("Could not read the update")?, &w.signature, &source().public_key, &w.version) }

/// Start the installer. Kiln has to end right after, so it can be replaced.
/// `again` opens the new Kiln when done.
fn install(again: bool) -> Res<()> {
    let n = now().lock().unwrap().clone();
    let file = n.ready.ok_or("The update is not downloaded yet.")?;
    // Checked again right before it runs: it may have waited on the disk for days.
    verify(&file, &n.news)?;
    let mut c = std::process::Command::new(file);
    c.args(if again { &["/P", "/UPDATE", "/R"][..] } else { &["/S", "/UPDATE"][..] });
    c.creation_flags(0x0000_0008).spawn().map(|_| ()).say("Could not start the update")
}

/// Save every world, update, open again and put the same servers back on.
pub fn install_now(e: &Arc<Engine>) -> Res<()> {
    if now().lock().unwrap().state != "ready" { return Err("The update is not downloaded yet.".into()) }
    let on = e.up_ids();
    if !e.stop_all(Duration::from_secs(120)) { return Err("A server is not answering, so nothing was updated. Force it to stop, then try again.".into()) }
    let list = e.store.home.join("resume.json");
    let _ = write_safely(&list, json!(on).to_string().as_bytes());
    let r = install(true);
    if r.is_err() { let _ = fs::remove_file(&list); for id in on { let _ = e.start(&id); } }
    r
}
/// In "auto", a downloaded update goes in when Kiln closes anyway.
pub fn on_exit(e: &Engine) { if choice(e).mode == "auto" { let _ = install(false); } }

pub fn watch(e: Arc<Engine>) {
    let list = e.store.home.join("resume.json");
    if let Some(ids) = fs::read(&list).ok().and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()) {
        let _ = fs::remove_file(&list);
        for id in ids { let _ = e.start(&id); }
    }
    thread::sleep(Duration::from_secs(8));
    loop {
        if choice(&e).mode != "off" { let _ = check(&e); }
        thread::sleep(Duration::from_secs(6 * 3600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_signed_updates_of_the_right_version_pass() {
        let (key, sig) = (include_str!("../tests/update.pub").trim(), include_str!("../tests/update.sig").trim());
        genuine(b"pretend installer", sig, key, "9.9.9").unwrap();
        assert!(genuine(b"pretend installeR", sig, key, "9.9.9").is_err(), "changed file");
        assert!(genuine(b"pretend installer", sig, key, "9.9.8").is_err(), "wrong version");
        assert!(newer("0.10.0", "0.9.9") && !newer("0.2.0", "0.2.0") && !newer("0.1.9", "0.2.0") && !newer("junk", "0.2.0"));
    }
}
