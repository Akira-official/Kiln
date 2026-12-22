//! Looking at and changing a server's files, never outside its own folder.
use crate::{install::{copy_tree, safe_path}, run::Engine, sources, store::write_safely, Res, Say};
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}, time::UNIX_EPOCH};

const EDIT_LIMIT: u64 = 2 << 20;
/// Kiln's own notes about the server. Changing them by hand would confuse it.
fn ours(rel: &str) -> bool { let r = rel.replace('\\', "/").to_lowercase(); let r = r.trim_matches('/'); r == "kiln.json" || r.starts_with(".kiln-") }

fn at(e: &Engine, id: &str, rel: &str) -> Res<PathBuf> {
    e.store.get(id)?;
    if ours(rel) { return Err("Kiln looks after that file itself.".into()) }
    safe_path(&e.store.dir(id), rel)
}
fn inside(e: &Engine, id: &str, rel: &str) -> Res<PathBuf> {
    let p = at(e, id, rel)?;
    if p == e.store.dir(id) { Err("Pick a file or folder first.".into()) } else { Ok(p) }
}

pub fn list(e: &Engine, id: &str, rel: &str) -> Res<Vec<Value>> {
    let mut v: Vec<(bool, String, Value)> = fs::read_dir(at(e, id, rel)?).say("Could not open the folder")?.flatten().filter_map(|f| {
        let (n, m) = (f.file_name().into_string().ok()?, f.metadata().ok()?);
        if rel.trim_matches('/').is_empty() && ours(&n) { return None }
        let when = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
        Some((!m.is_dir(), n.to_lowercase(), json!({ "name": n, "dir": m.is_dir(), "size": m.len(), "at": when })))
    }).collect();
    v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Ok(v.into_iter().map(|x| x.2).collect())
}

pub fn read(e: &Engine, id: &str, rel: &str) -> Res<String> {
    let p = inside(e, id, rel)?;
    if fs::metadata(&p).say("Could not open the file")?.len() > EDIT_LIMIT { return Err("That file is too big to edit here. Use Open folder instead.".into()) }
    let b = fs::read(p).say("Could not open the file")?;
    if b.contains(&0) { return Err("That is not a text file.".into()) }
    String::from_utf8(b).map_err(|_| "That file is not plain text Kiln can edit safely.".into())
}

pub fn write(e: &Engine, id: &str, rel: &str, text: &str) -> Res<()> {
    if text.len() as u64 > EDIT_LIMIT { return Err("That is too much text for one file here.".into()) }
    write_safely(&inside(e, id, rel)?, text.as_bytes())
}

pub fn make(e: &Engine, id: &str, rel: &str, dir: bool) -> Res<()> {
    let p = inside(e, id, rel)?;
    if p.exists() { return Err("Something with that name is already there.".into()) }
    if dir { fs::create_dir(p).say("Could not make the folder") } else { fs::write(p, "").say("Could not make the file") }
}

pub fn rename(e: &Engine, id: &str, from: &str, to: &str) -> Res<()> {
    let (a, b) = (inside(e, id, from)?, inside(e, id, to)?);
    // Changing only the case of a name points at the same file.
    if b.exists() && a.to_string_lossy().to_lowercase() != b.to_string_lossy().to_lowercase() { return Err("Something with that name is already there.".into()) }
    fs::rename(a, b).say("Could not rename it. If the server is on, stop it first")
}

pub fn delete(e: &Engine, id: &str, rel: &str) -> Res<String> {
    crate::bin::put(e, inside(e, id, rel)?, "Could not move it to the Recycle Bin. If the server is on, stop it first")
}

/// Copy files or folders the user picked into the server. Nothing is replaced.
pub fn bring_in(e: &Engine, id: &str, rel: &str, from: &[PathBuf]) -> Res<()> {
    let to = at(e, id, rel)?;
    for f in from {
        let name = f.file_name().and_then(|n| n.to_str()).ok_or("That file has a name Kiln cannot use.")?;
        let target = inside(e, id, &format!("{rel}/{name}"))?;
        if target.exists() { return Err(format!("\"{name}\" is already there. Rename or delete it first.")) }
        if f.is_dir() {
            if to.starts_with(f) { return Err("A folder cannot be copied into itself.".into()) }
            copy_tree(f, &target)?
        } else { fs::copy(f, target).say("Could not copy the file")?; }
    }
    Ok(())
}

/// What was dropped on the window: a jar, a world, a whole server or something else.
pub fn look(p: &Path) -> &'static str {
    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    if p.is_dir() { return if p.join("level.dat").is_file() { "world" } else if p.join("server.properties").is_file() { "server" } else { "folder" } }
    match ext.as_str() { "jar" | "phar" => "jar", "zip" => if crate::backup::world_in(p).is_some() { "world" } else { "file" }, _ => "file" }
}

/// Unpack a .zip into a new folder beside it.
pub fn extract(e: &Engine, id: &str, rel: &str) -> Res<()> {
    let p = inside(e, id, rel)?;
    if !p.is_file() || p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("zip")) { return Err("Only .zip files can be unpacked.".into()) }
    let to = p.with_extension("");
    if to.exists() { return Err("A folder with that name is already there.".into()) }
    let r = sources::unzip(&p, &to, false);
    if r.is_err() { let _ = fs::remove_dir_all(&to); } // the folder made just above
    r
}

/// Names from the lists Minecraft keeps beside the server.
pub fn player_lists(dir: &Path) -> Value {
    let names = |f: &str| -> Vec<String> {
        fs::read(dir.join(f)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default()
            .iter().filter_map(|p| p["name"].as_str().or(p["ip"].as_str()).map(String::from)).collect()
    };
    let guests = if dir.join("whitelist.json").exists() { names("whitelist.json") } else { names("allowlist.json") };
    json!({ "guests": guests, "ops": names("ops.json"), "banned": names("banned-players.json"), "addresses": names("banned-ips.json") })
}
