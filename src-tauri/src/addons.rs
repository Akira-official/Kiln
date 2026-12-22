//! Plugins and mods, from Modrinth.
use crate::{
    catalog::Addons,
    run::Engine,
    mods::{self, Ready},
    sources::{download, json, Sum},
    store::{check_file, write_safely, Server},
    Res, Say,
};
use serde_json::{json, Map, Value};
use std::{collections::HashSet, fs, path::PathBuf, sync::Mutex};

const API: &str = "https://api.modrinth.com/v2";
const NOTES: &str = "kiln-addons.json"; // which project each file came from
pub(crate) const OFF: &str = ".disabled";
static NOTES_LOCK: Mutex<()> = Mutex::new(());

/// `what` picks between plugins and mods on kinds that take both.
pub(crate) fn place(e: &Engine, id: &str, what: &str) -> Res<(Server, &'static Addons, PathBuf)> {
    let s = e.store.get(id)?;
    let all = s.kind.egg().addons;
    let a = all.iter().find(|a| a.what == what).or(all.first()).ok_or("This kind of server cannot load add-ons.")?;
    let p = e.store.dir(id).join(a.dir);
    Ok((s, a, p))
}
fn is_addon(f: &str) -> bool { f.ends_with(".jar") || f.ends_with(".phar") }

pub(crate) fn notes(e: &Engine, id: &str) -> Map<String, Value> {
    fs::read(e.store.dir(id).join(NOTES)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Change what is remembered about the files, one change at a time.
pub(crate) fn note(e: &Engine, id: &str, change: impl FnOnce(&mut Map<String, Value>)) -> Res<()> {
    let _l = NOTES_LOCK.lock().unwrap();
    let mut k = notes(e, id);
    change(&mut k);
    write_safely(&e.store.dir(id).join(NOTES), &serde_json::to_vec_pretty(&k).say("Could not save")?)
}

/// What someone is looking for. Empty fields mean anything.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct Ask { pub query: String, pub kind: String, pub sort: String, pub from: u32 }

pub fn search(e: &Engine, id: &str, what: &str, ask: &Ask) -> Res<Value> {
    let (s, a, _) = place(e, id, what)?;
    let any: Vec<String> = a.loaders.iter().map(|l| format!("categories:{l}")).collect();
    let mut facets = vec![vec![format!("project_type:{}", a.what)], any, vec!["server_side:required".into(), "server_side:optional".into()]];
    if !s.game.is_empty() { facets.push(vec![format!("versions:{}", s.game)]) }
    if !ask.kind.is_empty() { if !ask.kind.chars().all(|c| c.is_ascii_lowercase() || c == '-') { return Err("There is no such kind.".into()) } facets.push(vec![format!("categories:{}", ask.kind)]) }
    let facets = json!(facets).to_string();
    let sort = match ask.sort.as_str() { s @ ("downloads" | "newest" | "updated" | "follows" | "relevance") => s, _ if ask.query.is_empty() => "downloads", _ => "relevance" };
    let from = ask.from.min(5000).to_string();
    let v = json(&format!("{API}/search"), &[("query", &ask.query), ("limit", "24"), ("offset", &from), ("index", sort), ("facets", &facets)])?;
    let hits: Vec<Value> = v["hits"].as_array().into_iter().flatten().map(|h| json!({
        "project": h["project_id"], "title": h["title"], "about": h["description"], "icon": h["icon_url"], "downloads": h["downloads"], "author": h["author"], "updated": h["date_modified"],
    })).collect();
    Ok(json!({ "hits": hits, "total": v["total_hits"] }))
}

pub fn list(e: &Engine, id: &str, what: &str) -> Res<Vec<Value>> {
    let (_, _, dir) = place(e, id, what)?;
    let known = notes(e, id);
    let mut v: Vec<Value> = fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|f| f.path().is_file()).filter_map(|f| f.file_name().into_string().ok())
        .filter_map(|file| {
            let base = file.strip_suffix(OFF).unwrap_or(&file);
            if !is_addon(base) { return None }
            let n = &known.get(base).cloned().unwrap_or_default();
            Some(json!({ "title": n["title"].as_str().unwrap_or(base.trim_end_matches(".jar")), "icon": n["icon"], "project": n["project"], "on": base == file, "file": file }))
        }).collect();
    v.sort_by_key(|x| x["title"].as_str().unwrap_or("").to_lowercase());
    Ok(v)
}

/// Install a project and whatever it cannot run without.
/// Everything is looked up before anything is downloaded, so a missing library changes nothing.
/// The version it had before, if any, can be brought back with `mods::undo`.
pub fn install(e: &Engine, id: &str, what: &str, project: &str) -> Res<Vec<String>> { install_version(e, id, what, project, "") }

/// The same with one exact version. Something that was off stays off then.
pub fn install_version(e: &Engine, id: &str, what: &str, project: &str, version: &str) -> Res<Vec<String>> {
    let _b = e.begin(id)?;
    let (s, a, dir) = place(e, id, what)?;
    let wanted = if s.game.is_empty() { s.kind.egg().name.to_string() } else { format!("Minecraft {}", s.game) };
    fs::create_dir_all(&dir).say("Could not make the add-on folder")?;
    let known = notes(e, id);
    let (mut todo, mut seen, mut plan, mut wake) = (vec![(project.to_string(), String::new())], HashSet::new(), vec![], vec![]);
    while let Some((p, needed_by)) = todo.pop() {
        if !seen.insert(p.clone()) || seen.len() > 25 { continue }
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) { return Err("That add-on does not exist.".into()) }
        // A needed library that is already here stays as it is, but it has to be on.
        let here: Vec<String> = known.iter().filter(|(f, n)| n["project"] == p.as_str() && (dir.join(f).exists() || dir.join(format!("{f}{OFF}")).exists())).map(|(f, _)| f.clone()).collect();
        if !needed_by.is_empty() && !here.is_empty() { if !here.iter().any(|f| dir.join(f).exists()) { wake.push(here[0].clone()) } continue }
        let about = json(&format!("{API}/project/{p}"), &[])?;
        let title = about["title"].as_str().unwrap_or(&p).to_string();
        let (l, g) = (json!(a.loaders).to_string(), json!([s.game]).to_string());
        let q = [("loaders", l.as_str()), ("game_versions", g.as_str())];
        let all = json(&format!("{API}/project/{p}/version"), if s.game.is_empty() { &q[..1] } else { &q })?;
        let all = all.as_array().cloned().unwrap_or_default();
        let exact = needed_by.is_empty() && !version.is_empty();
        let ver = if exact { all.iter().find(|v| v["id"] == version) } else { all.iter().find(|v| v["version_type"] == "release").or(all.first()) }
            .ok_or(if needed_by.is_empty() { format!("{title} has no version for {wanted}.") } else {
                format!("{needed_by} needs {title}, which has no version for {wanted} yet. Nothing was added.")
            })?;
        let files = ver["files"].as_array().cloned().unwrap_or_default();
        let f = files.iter().find(|f| f["primary"] == true).or(files.first()).ok_or(format!("{title} has nothing to download."))?;
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let (name, url, sha) = (text(&f["filename"]), text(&f["url"]), text(&f["hashes"]["sha1"]));
        check_file(&name)?;
        if !name.ends_with(".jar") { return Err(format!("{title} is not a .jar file, so Kiln cannot install it.")) }
        for d in ver["dependencies"].as_array().into_iter().flatten().filter(|d| d["dependency_type"] == "required") {
            if let Some(d) = d["project_id"].as_str() { todo.push((d.into(), title.clone())) }
        }
        plan.push((name, url, sha, here, title, about));
    }
    if plan.iter().any(|p| !p.3.is_empty()) { e.must_be_stopped(id)? }
    // Fetch under a name the server ignores, then switch all of them on together.
    let part = |name: &str| dir.join(format!("{name}.part"));
    let got = plan.iter().try_for_each(|(name, url, sha, ..)| download(url, &part(name), Sum::Sha1(sha.clone()), &|_, _| {}));
    let there = |f: &str| if dir.join(f).exists() { Some(f.to_string()) } else { Some(format!("{f}{OFF}")).filter(|o| dir.join(o).exists()) };
    let put = || -> Res<Vec<String>> {
        got?;
        let mut added = vec![];
        let mut ready = vec![];
        for (name, _, _, here, title, about) in &plan {
            // The one it takes the place of: the same project, or the same file added by hand.
            let old = here.iter().chain([name]).find_map(|f| there(f)).unwrap_or_default();
            let off = old.ends_with(OFF) && !version.is_empty();
            ready.push(Ready { title: title.clone(), old, new: if off { format!("{name}{OFF}") } else { name.clone() }, part: part(name), note: json!({ "project": about["id"], "title": title, "icon": about["icon_url"] }) });
            added.push(title.clone());
        }
        if ready.iter().any(|r| !r.old.is_empty()) { e.must_be_stopped(id)?; mods::swap(e, id, a.what, ready)? }
        else {
            let mut done: Vec<&Ready> = vec![];
            for r in &ready { if let Err(x) = crate::sources::rename(&r.part, &dir.join(&r.new)).say(HELD) { for d in done { let _ = fs::remove_file(dir.join(&d.new)); } return Err(x) } done.push(r) }
            note(e, id, |k| for r in &ready { k.insert(r.new.clone(), r.note.clone()); })?;
        }
        for f in &wake { let _ = fs::rename(dir.join(format!("{f}{OFF}")), dir.join(f)); added.push(known[f]["title"].as_str().unwrap_or(f).into()) }
        Ok(added)
    };
    let r = put();
    for (name, ..) in &plan { let _ = fs::remove_file(part(name)); }
    r
}

/// Add files the user already has.
pub fn bring_in(e: &Engine, id: &str, what: &str, files: &[PathBuf]) -> Res<()> {
    let _b = e.begin(id)?;
    let (_, _, dir) = place(e, id, what)?;
    fs::create_dir_all(&dir).say("Could not make the add-on folder")?;
    for f in files {
        let n = f.file_name().and_then(|n| n.to_str()).filter(|n| is_addon(n)).ok_or("Only .jar and .phar files can be add-ons.")?;
        fs::copy(f, dir.join(n)).say(HELD)?;
    }
    Ok(())
}

pub(crate) fn jar(e: &Engine, id: &str, what: &str, file: &str) -> Res<PathBuf> {
    check_file(file)?;
    if !is_addon(file.strip_suffix(OFF).unwrap_or(file)) { return Err("That is not an add-on.".into()) }
    let p = place(e, id, what)?.2.join(file);
    if p.is_file() { Ok(p) } else { Err("That add-on is gone.".into()) }
}

const HELD: &str = "Could not change it. If the server is on, stop it first";

pub fn toggle(e: &Engine, id: &str, what: &str, file: &str) -> Res<()> {
    let _b = e.begin(id)?;
    let p = jar(e, id, what, file)?;
    let to = match file.strip_suffix(OFF) { Some(f) => f.to_string(), None => format!("{file}{OFF}") };
    let to = p.with_file_name(to);
    if to.exists() { return Err("Both an on and an off copy of this add-on exist. Remove one first.".into()) }
    fs::rename(&p, to).say(HELD)
}

pub fn remove(e: &Engine, id: &str, what: &str, file: &str) -> Res<String> {
    let _b = e.begin(id)?;
    crate::bin::put(e, jar(e, id, what, file)?, HELD)
}
