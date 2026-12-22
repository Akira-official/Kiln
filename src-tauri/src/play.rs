//! Getting friends' Minecraft ready for a modded server, from the one link they join with.
//!
//! The host only sends fingerprints of its mods. The friend's Kiln asks Modrinth what they are and downloads them
//! from there, so a host can never send a program of its own. Mods Modrinth does not know are named, for the friend to get by hand.
use crate::{
    install::{self, safe_path},
    run::Engine,
    sources::{self, download, json, post_json, Sum},
    store::{check_file, now, write_safely, Server},
    tunnel::Link,
    Res, Say,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::Mutex};

const API: &str = "https://api.modrinth.com/v2";
const LOADERS: [&str; 4] = ["fabric", "quilt", "neoforge", "forge"];
const MOST: usize = 1000;

/// What a friend needs, as the host says it.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Need {
    /// Stays the same for one server, so its mods land in the same folder next time.
    pub id: String,
    pub name: String,
    pub host: String,
    pub game: String,
    /// Empty when Minecraft needs nothing added.
    pub loader: String,
    pub loader_version: String,
    /// The Modrinth modpack the server was made from.
    pub pack: String,
    pub pack_name: String,
    /// Fingerprints of mods that are not in the pack, or of all of them.
    pub mods: Vec<String>,
    /// Fingerprints of the pack's mods the host took out.
    pub without: Vec<String>,
    /// Mods Modrinth does not know.
    pub by_hand: Vec<String>,
}

#[derive(Clone)]
struct File { path: String, url: String, sha1: String, sha512: String, size: u64, title: String }

fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn sha1_of(b: &[u8]) -> String { use sha1::Digest; sha1::Sha1::digest(b).iter().map(|x| format!("{x:02x}")).collect() }
fn is_sha1(s: &str) -> bool { s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

/// Ask Modrinth what these files are. Files a player has no use for are marked by `None`.
fn known(hashes: &[String]) -> Res<HashMap<String, Option<File>>> {
    let mut out = HashMap::new();
    for part in hashes.chunks(200) {
        let v = post_json(&format!("{API}/version_files"), &json!({ "hashes": part, "algorithm": "sha1" }))?;
        let ids: HashSet<String> = v.as_object().into_iter().flatten().map(|(_, x)| text(&x["project_id"])).collect();
        let mut about = HashMap::new();
        if !ids.is_empty() { for p in json(&format!("{API}/projects"), &[("ids", &json!(ids).to_string())])?.as_array().into_iter().flatten() { about.insert(text(&p["id"]), p.clone()); } }
        for h in part {
            let Some(f) = v[h]["files"].as_array().into_iter().flatten().find(|f| f["hashes"]["sha1"].as_str() == Some(h)) else { continue };
            let p = about.get(&text(&v[h]["project_id"])).cloned().unwrap_or_default();
            let (name, url) = (text(&f["filename"]), text(&f["url"]));
            if check_file(&name).is_err() || !name.ends_with(".jar") || !url.starts_with("https://cdn.modrinth.com/") { continue }
            let title = p["title"].as_str().unwrap_or(&name).to_string();
            out.insert(h.clone(), (p["client_side"] != "unsupported").then(|| File { path: format!("mods/{name}"), url, sha1: h.clone(), sha512: text(&f["hashes"]["sha512"]), size: f["size"].as_u64().unwrap_or(0), title }));
        }
    }
    Ok(out)
}

/// A pack from Modrinth, kept for next time, with its list of files.
fn pack(home: &Path, version: &str) -> Res<(PathBuf, Value)> {
    sources::check_version(version)?;
    let to = home.join("cache").join(format!("{version}.mrpack"));
    if !to.exists() {
        let v = json(&format!("{API}/version/{version}"), &[])?;
        let files = v["files"].as_array().cloned().unwrap_or_default();
        let f = files.iter().find(|f| f["primary"] == true).or(files.first()).ok_or("That pack has nothing to download.")?;
        let url = text(&f["url"]);
        if !text(&f["filename"]).ends_with(".mrpack") || !url.starts_with("https://cdn.modrinth.com/") { return Err("That pack is not in a form Kiln can read.".into()) }
        fs::create_dir_all(home.join("cache")).say("Could not make a folder")?;
        download(&url, &to, Sum::Sha1(text(&f["hashes"]["sha1"])), &|_, _| {})?;
    }
    let mut z = zip::ZipArchive::new(fs::File::open(&to).say("Could not open the pack")?).say("The pack is damaged")?;
    let mut s = String::new();
    z.by_name("modrinth.index.json").say("The pack has no list of files")?.take(16 << 20).read_to_string(&mut s).say("The pack is damaged")?;
    Ok((to, serde_json::from_str(&s).say("The pack's list of files is damaged")?))
}
fn pack_files(index: &Value) -> impl Iterator<Item = (File, bool, bool)> + '_ {
    index["files"].as_array().into_iter().flatten().map(|f| {
        let path = text(&f["path"]);
        let title = path.rsplit('/').next().unwrap_or("").trim_end_matches(".jar").to_string();
        (File { url: text(&f["downloads"][0]), sha1: text(&f["hashes"]["sha1"]), sha512: text(&f["hashes"]["sha512"]), size: f["fileSize"].as_u64().unwrap_or(0), path, title }, f["env"]["client"] != "unsupported", f["env"]["server"] != "unsupported")
    })
}

// ---- the host's end -----------------------------------------------------------

/// The mods folder and loader a player has to match, if this server has one.
fn modded(e: &Engine, s: &Server) -> Option<(PathBuf, &'static str)> {
    let a = s.kind.egg().addons.iter().find(|a| a.what == "mod")?;
    Some((e.store.dir(&s.id).join(a.dir), a.loaders.iter().copied().find(|l| LOADERS.contains(l))?))
}
pub fn is_modded(e: &Engine, s: &Server) -> bool { modded(e, s).is_some() }

/// A mod that says it only runs on servers, or what to call it.
fn own_words(jar: &[u8]) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(jar)).ok()?;
    let mut s = String::new();
    z.by_name("fabric.mod.json").ok()?.take(1 << 20).read_to_string(&mut s).ok()?;
    let v: Value = serde_json::from_str(&s).ok()?;
    if v["environment"] == "server" { return Some(String::new()) }
    v["name"].as_str().map(String::from)
}

/// What friends need for this server. Worked out again only when the mods folder changes.
pub fn need(e: &Engine, id: &str) -> Res<Need> {
    static KEPT: Mutex<Option<HashMap<PathBuf, (String, Need)>>> = Mutex::new(None);
    let s = e.store.get(id)?;
    let mut n = Need { id: sha1_of(format!("{}/{}", s.id, s.created).as_bytes())[..16].into(), name: s.name.clone(), host: e.people.host_name(), game: s.game.clone(), ..Default::default() };
    let Some((dir, loader)) = modded(e, &s) else { return Ok(n) };
    let mut files: Vec<(String, u64, u64)> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|f| {
        let (name, m) = (f.file_name().into_string().ok()?, f.metadata().ok()?);
        (m.is_file() && name.ends_with(".jar")).then(|| (name, m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)))
    }).collect();
    files.sort();
    files.truncate(MOST);
    let mark = format!("{files:?}{}{}{}", s.version, s.build, s.pack_id);
    let old = KEPT.lock().unwrap().get_or_insert_default().get(&dir).filter(|k| k.0 == mark).map(|k| k.1.clone());
    if let Some(o) = old { return Ok(Need { name: n.name, host: n.host, ..o }) }

    n.loader = loader.into();
    // Forge and NeoForge keep their number bare, the others after a word.
    let own = matches!(s.kind.egg().id, "fabric" | "quilt" | "neoforge" | "forge");
    n.loader_version = if own { s.build.rsplit(' ').next().unwrap_or("").into() } else { String::new() };
    if n.loader_version.is_empty() { n.loader_version = install::newest_loader(loader, &s.game)? }
    let mut here = vec![];
    for (name, ..) in &files { let b = fs::read(dir.join(name)).say("Could not read a mod")?; here.push((sha1_of(&b), name.clone(), own_words(&b))) }
    let mut in_pack = HashSet::new();
    if !s.pack_id.is_empty() {
        let (_, index) = pack(&e.store.home, &s.pack_id)?;
        let have: HashSet<&str> = here.iter().map(|h| h.0.as_str()).collect();
        for (f, client, server) in pack_files(&index) {
            if client && server && f.path.starts_with("mods/") && !have.contains(f.sha1.as_str()) { n.without.push(f.sha1.clone()) }
            in_pack.insert(f.sha1);
        }
        (n.pack, n.pack_name) = (s.pack_id.clone(), s.pack.clone());
    }
    here.retain(|h| !in_pack.contains(&h.0));
    let k = known(&here.iter().map(|h| h.0.clone()).collect::<Vec<_>>())?;
    for (sha, file, words) in here {
        match (k.get(&sha), words) {
            (Some(Some(_)), _) => n.mods.push(sha),
            (Some(None), _) => {}
            (None, Some(w)) if w.is_empty() => {}
            (None, w) => n.by_hand.push(w.unwrap_or_else(|| file.trim_end_matches(".jar").into())),
        }
    }
    KEPT.lock().unwrap().get_or_insert_default().insert(dir, (mark, n.clone()));
    Ok(n)
}

/// Every file a player needs, checked against Modrinth on this PC, whatever the host claimed.
fn resolve(home: &Path, n: &Need) -> Res<(Vec<File>, Option<PathBuf>)> {
    let (mut files, mut base) = (vec![], None);
    if !n.pack.is_empty() {
        let (at, index) = pack(home, &n.pack)?;
        for (f, client, _) in pack_files(&index) {
            if !client || n.without.contains(&f.sha1) { continue }
            if !install::PACK_SITES.iter().any(|h| f.url.starts_with(h)) { return Err("The pack points to a download site that is not allowed.".into()) }
            files.push(f);
        }
        base = Some(at);
    }
    let k = known(&n.mods)?;
    for h in &n.mods {
        match k.get(h) { Some(Some(f)) => if !files.iter().any(|x| x.path == f.path) { files.push(f.clone()) }, Some(None) => {}, None => return Err("The host listed a mod that is not on Modrinth, so nothing was installed.".into()) }
    }
    Ok((files, base))
}

/// The same thing as a file that the Modrinth App, Prism and others open.
pub fn mrpack(e: &Engine, id: &str) -> Res<Vec<u8>> {
    let n = need(e, id)?;
    if n.loader.is_empty() { return Err("This server needs no mods.".into()) }
    let (files, base) = resolve(&e.store.home, &n)?;
    let dep = match n.loader.as_str() { "fabric" => "fabric-loader", "quilt" => "quilt-loader", l => l };
    let index = json!({ "formatVersion": 1, "game": "minecraft", "versionId": now().to_string(), "name": n.name, "summary": format!("The mods for {}", n.name),
        "files": files.iter().map(|f| json!({ "path": f.path, "hashes": { "sha1": f.sha1, "sha512": f.sha512 }, "env": { "client": "required", "server": "optional" }, "downloads": [f.url], "fileSize": f.size })).collect::<Vec<_>>(),
        "dependencies": { "minecraft": n.game, dep: n.loader_version } });
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("modrinth.index.json", o).say("Could not make the pack")?;
    z.write_all(index.to_string().as_bytes()).say("Could not make the pack")?;
    if let Some(b) = base {
        let mut from = zip::ZipArchive::new(fs::File::open(b).say("Could not open the pack")?).say("The pack is damaged")?;
        for i in 0..from.len() {
            let f = from.by_index_raw(i).say("The pack is damaged")?;
            if f.is_file() && (f.name().starts_with("overrides/") || f.name().starts_with("client-overrides/")) { z.raw_copy_file(f).say("Could not make the pack")? }
        }
    }
    Ok(z.finish().say("Could not make the pack")?.into_inner())
}

// ---- the friend's end -----------------------------------------------------------

/// Kiln's own memory of a set-up Minecraft.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept { need: Need, files: Vec<String> }

fn check(n: Need) -> Res<Need> {
    let bad = || "The host's list of mods could not be read.".to_string();
    let plain = |s: &str| s.chars().count() <= 80 && !s.chars().any(|c| c.is_control());
    if n.id.len() != 16 || !n.id.bytes().all(|b| b.is_ascii_hexdigit()) || n.name.is_empty() || ![&n.name, &n.host, &n.pack_name].into_iter().all(|s| plain(s)) { return Err(bad()) }
    if n.mods.len() > MOST || n.without.len() > MOST || n.by_hand.len() > MOST || !n.mods.iter().chain(&n.without).all(|h| is_sha1(h)) || !n.by_hand.iter().all(|s| plain(s)) { return Err(bad()) }
    if !n.loader.is_empty() {
        if !LOADERS.contains(&n.loader.as_str()) { return Err("This server uses a mod loader Kiln does not know.".into()) }
        sources::check_version(&n.game)?;
        sources::check_version(&n.loader_version)?;
        if !n.pack.is_empty() { sources::check_version(&n.pack)? }
    }
    Ok(n)
}
/// Ask the other end of a link what it needs. Hosts that only have the TunnelCraft mod know nothing of this.
pub fn ask(link: &str) -> Res<Option<Need>> {
    let l = Link::parse(link)?;
    let Some(v) = l.fetch("/api/need") else { return Ok(None) };
    if v.get("id").is_none() { return Ok(None) }
    check(serde_json::from_value(v).say("The host's list of mods could not be read")?).map(Some)
}

fn place(home: &Path, n: &Need) -> PathBuf { home.join("play").join(&n.id) }
fn kept(home: &Path, n: &Need) -> Option<Kept> { serde_json::from_slice(&fs::read(place(home, n).join("kiln-play.json")).ok()?).ok() }

/// What the app shows before anything is installed.
pub fn look(home: &Path, minecraft: &Path, link: &str) -> Res<Value> {
    let Some(n) = ask(link)? else { return Ok(Value::Null) };
    if n.loader.is_empty() { return Ok(json!({ "name": n.name, "host": n.host, "game": n.game, "loader": "" })) }
    let (files, _) = resolve(home, &n)?;
    let old = kept(home, &n);
    // Names change without the mods changing.
    let same = old.as_ref().is_some_and(|k| Need { name: n.name.clone(), host: n.host.clone(), ..k.need.clone() } == n && k.files.iter().all(|f| place(home, &n).join(f).exists()));
    let mut titles: Vec<&str> = files.iter().filter(|f| f.path.starts_with("mods/")).map(|f| f.title.as_str()).collect();
    titles.sort_by_key(|t| t.to_lowercase());
    Ok(json!({ "name": n.name, "host": n.host, "game": n.game, "loader": n.loader, "loaderVersion": n.loader_version, "pack": n.pack_name, "mods": titles, "size": files.iter().map(|f| f.size).sum::<u64>(),
        "byHand": n.by_hand, "state": if same { "ready" } else if old.is_some() { "changed" } else { "new" }, "launcher": launchers(minecraft).next().is_some() }))
}

fn launchers(minecraft: &Path) -> impl Iterator<Item = PathBuf> { ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"].map(|f| minecraft.join(f)).into_iter().filter(|p| p.is_file()) }

type Step<'a> = &'a dyn Fn(&str, u64, u64, &str);

/// Put the loader and mods in place, in a folder of their own, and add it to the Minecraft Launcher.
/// Nothing of the player's own Minecraft is changed.
pub fn set_up(home: &Path, minecraft: &Path, link: &str, port: u16, step: Step) -> Res<Value> {
    let n = ask(link)?.filter(|n| !n.loader.is_empty()).ok_or("This server needs no mods.")?;
    if launchers(minecraft).next().is_none() { return Err("Install the Minecraft Launcher from minecraft.net and open it once, then try again.".into()) }
    step("mods", 0, 1, "");
    let (files, base) = resolve(home, &n)?;
    let dir = place(home, &n);
    let old = kept(home, &n).unwrap_or_default();
    fs::create_dir_all(dir.join("mods")).say("Could not make a folder")?;
    for (i, f) in files.iter().enumerate() {
        step("mods", i as u64, files.len() as u64, &f.title);
        let to = safe_path(&dir, &f.path)?;
        if fs::read(&to).is_ok_and(|b| sha1_of(&b) == f.sha1) { continue }
        if let Some(p) = to.parent() { fs::create_dir_all(p).say("Could not make a folder")? }
        download(&f.url, &to, Sum::Sha1(f.sha1.clone()), &|_, _| {}).map_err(|x| format!("{}: {x}", f.title))?;
    }
    // Only what Kiln put there itself goes away. Mods the player added stay.
    let wanted: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for f in old.files.iter().filter(|f| !wanted.contains(f.as_str())) { if let Ok(p) = safe_path(&dir, f) { let _ = fs::remove_file(p); } }
    if let Some(b) = base { if old.need.pack != n.pack { overrides(&b, &dir)? } }
    // The player's own keys and sound settings, to start with.
    if !dir.join("options.txt").exists() { let _ = fs::copy(minecraft.join("options.txt"), dir.join("options.txt")); }
    if !dir.join("servers.dat").exists() { let _ = fs::write(dir.join("servers.dat"), server_list(&n.name, port)); }
    step("install", 0, 0, "");
    let version = install::client_loader(home, minecraft, &n.loader, &n.loader_version, &n.game, &|s| step("install", 0, 0, s))?;
    let label = format!("{} (Kiln)", n.name);
    for p in launchers(minecraft) { add_profile(&p, &n, &label, &version, &dir)? }
    let k = Kept { files: files.iter().map(|f| f.path.clone()).collect(), need: n };
    write_safely(&dir.join("kiln-play.json"), &serde_json::to_vec(&k).map_err(|x| x.to_string())?)?;
    Ok(json!({ "profile": label, "folder": dir }))
}

/// The pack's own settings files. A player's changed files are left alone.
fn overrides(pack: &Path, dir: &Path) -> Res<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(pack).say("Could not open the pack")?).say("The pack is damaged")?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).say("The pack is damaged")?;
        let Some(rel) = f.name().strip_prefix("overrides/").or(f.name().strip_prefix("client-overrides/")).map(String::from) else { continue };
        if !f.is_file() || rel.is_empty() { continue }
        let to = safe_path(dir, &rel)?;
        if to.exists() { continue }
        if let Some(p) = to.parent() { fs::create_dir_all(p).say("Could not make a folder")? }
        std::io::copy(&mut f, &mut fs::File::create(&to).say("Could not save a file")?).say("Could not save a file")?;
    }
    Ok(())
}

/// Minecraft's list of servers with this one in it, in the game's own format.
fn server_list(name: &str, port: u16) -> Vec<u8> {
    // The game's text format differs from UTF-8 for characters outside this range, so those are left out.
    let name: String = name.chars().filter(|c| *c != '\0' && (*c as u32) < 0x10000).collect();
    let mut b = vec![10, 0, 0];
    let put = |b: &mut Vec<u8>, s: &str| { b.extend((s.len() as u16).to_be_bytes()); b.extend(s.as_bytes()) };
    b.push(9); put(&mut b, "servers"); b.push(10); b.extend(1u32.to_be_bytes());
    b.push(8); put(&mut b, "name"); put(&mut b, &name);
    b.push(8); put(&mut b, "ip"); put(&mut b, &format!("127.0.0.1:{port}"));
    b.extend([0, 0]);
    b
}

fn add_profile(file: &Path, n: &Need, label: &str, version: &str, dir: &Path) -> Res<()> {
    let old = fs::read(file).say("Could not read the launcher's list")?;
    let mut v: Value = serde_json::from_slice(&old).say("The launcher's list could not be read, so it was left alone")?;
    let keep = file.with_extension("json.before-kiln");
    if !keep.exists() { let _ = fs::write(&keep, &old); }
    let all = v.as_object_mut().ok_or("The launcher's list could not be read, so it was left alone.")?.entry("profiles").or_insert_with(|| json!({})).as_object_mut().ok_or("The launcher's list could not be read, so it was left alone.")?;
    let p = all.entry(format!("kiln-{}", n.id)).or_insert_with(|| json!({ "type": "custom", "icon": "Furnace", "created": stamp(now()) }));
    p["name"] = json!(label);
    p["lastVersionId"] = json!(version);
    p["gameDir"] = json!(dir);
    // The launcher shows the one used last first.
    p["lastUsed"] = json!(stamp(now()));
    if n.mods.len() + if n.pack.is_empty() { 0 } else { 60 } > 40 && p["javaArgs"].is_null() { p["javaArgs"] = json!("-Xmx4G") }
    write_safely(file, &serde_json::to_vec_pretty(&v).map_err(|x| x.to_string())?)
}
/// Seconds since 1970 the way the launcher writes them.
fn stamp(t: u64) -> String {
    let (z, s) = ((t / 86400) as i64 + 719_468, t % 86400);
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", yoe + era * 400 + (m <= 2) as i64, s / 3600, s / 60 % 60, s % 60)
}

/// How much of a web page's request a server's own link answers.
pub(crate) fn page(e: &Engine, id: &str, r: &crate::phone::Ask, known: bool) -> crate::phone::Answer {
    use crate::phone::{data, ok};
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => return ok("text/html; charset=utf-8", include_bytes!("../phone/friend.html"), false),
        ("GET", "/phone.css") => return ok("text/css", include_bytes!("../phone/phone.css"), false),
        ("GET", "/friend.js") => return ok("text/javascript", include_bytes!("../phone/friend.js"), false),
        ("GET", "/icon.png") => return ok("image/png", include_bytes!("../icons/128x128.png"), true),
        _ => {}
    }
    if !known { return data(401, json!({ "error": "This link is no longer valid. Ask the host for the current one." })) }
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/need") => match need(e, id) { Ok(n) => data(200, json!(n)), Err(x) => data(503, json!({ "error": x })) },
        ("GET", "/api/pack") => match mrpack(e, id) { Ok(b) => ok("application/x-modrinth-modpack+zip", &b, false), Err(x) => data(503, json!({ "error": x })) },
        _ => data(404, json!({ "error": "Not found." })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_host_cannot_ask_for_anything_odd() {
        let good = Need { id: "0123456789abcdef".into(), name: "Ann's server".into(), game: "1.21.1".into(), loader: "fabric".into(), loader_version: "0.16.9".into(), mods: vec!["a".repeat(40)], ..Default::default() };
        assert!(check(good.clone()).is_ok());
        for bad in [Need { id: "../../x".into(), ..good.clone() }, Need { id: "..\\..\\..\\..\\abcd".into(), ..good.clone() }, Need { loader: "evil".into(), ..good.clone() }, Need { loader_version: "1/../..".into(), ..good.clone() },
            Need { game: "a b".into(), ..good.clone() }, Need { mods: vec!["https://x".into()], ..good.clone() }, Need { pack: "../x".into(), ..good.clone() }, Need { name: "a\nb".into(), ..good.clone() }, Need { by_hand: vec!["x".repeat(99)], ..good.clone() }] { assert!(check(bad.clone()).is_err(), "{bad:?}") }
    }
    #[test]
    fn the_launcher_keeps_what_it_had() {
        assert_eq!(stamp(1_797_918_000), "2026-12-22T05:40:00.000Z");
        assert_eq!(stamp(951_782_400), "2000-02-29T00:00:00.000Z");
        let f = std::env::temp_dir().join(format!("kiln-launcher-{}.json", std::process::id()));
        fs::write(&f, r#"{"profiles":{"mine":{"name":"Mine","lastVersionId":"latest-release"}},"settings":{"keepLauncherOpen":true},"version":3}"#).unwrap();
        let n = Need { id: "0123456789abcdef".into(), ..Default::default() };
        for v in ["one", "two"] { add_profile(&f, &n, "A (Kiln)", v, Path::new("C:\\x")).unwrap(); }
        let v: Value = serde_json::from_slice(&fs::read(&f).unwrap()).unwrap();
        assert!(v["profiles"]["mine"]["name"] == "Mine" && v["settings"]["keepLauncherOpen"] == true && v["profiles"]["kiln-0123456789abcdef"]["lastVersionId"] == "two" && v["profiles"].as_object().unwrap().len() == 2);
        fs::write(&f, "not json").unwrap();
        assert!(add_profile(&f, &n, "A", "v", Path::new("x")).is_err() && fs::read_to_string(&f).unwrap() == "not json");
        let _ = fs::remove_file(f.with_extension("json.before-kiln"));
        let _ = fs::remove_file(f);
    }
}
