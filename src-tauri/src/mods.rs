//! More about plugins and mods: what needs what, what has a newer version, and updating with a way back.
use crate::{
    addons::{self, OFF},
    run::Engine,
    sources::{download, json, post_json, rename, Sum},
    store::{check_file, now, write_safely},
    Res, Say,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::{HashMap, HashSet}, fs, io::Read, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Arc, Mutex}, time::{Duration, Instant, UNIX_EPOCH}};

const API: &str = "https://api.modrinth.com/v2";
const CDN: &str = "https://cdn.modrinth.com/";
const HELD: &str = "Could not change a file. Something else is using it";
/// What the game and the loaders bring along themselves.
const GIVEN: &[&str] = &["minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "quilt_base", "forge", "neoforge", "javafml", "lowcodefml", "fml", "mcp", "mixinextras", "spongeapi", "spongevanilla", "sponge", "velocity", "bungeecord"];

fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn base(file: &str) -> &str { file.strip_suffix(OFF).unwrap_or(file) }

// ---- inside a file --------------------------------------------------------------

/// What a plugin or mod says about itself.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Inside { pub ids: Vec<String>, pub inner: HashSet<String>, pub needs: Vec<String>, pub version: String, pub name: String }

fn quoted(line: &str) -> String {
    let v = line.split_once('=').map_or("", |x| x.1).trim();
    match v.chars().next() { Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").into(), _ => v.split('#').next().unwrap_or("").trim().into() }
}
fn bare(s: &str) -> String {
    let s = s.trim();
    match s.chars().next() { Some(q @ ('"' | '\'')) => s[1..].split(q).next().unwrap_or("").into(), _ => s.split(" #").next().unwrap_or("").trim().into() }
}
/// One key of a plugin.yml, as a list, however it was written.
fn yaml(t: &str, key: &str) -> Vec<String> {
    let mut out = vec![];
    let mut inside = false;
    for l in t.lines() {
        if let Some(v) = l.strip_prefix(key).and_then(|r| r.strip_prefix(':')) {
            let v = v.trim();
            if v.is_empty() || v.starts_with('#') { inside = true; continue }
            let v = v.strip_prefix('[').map_or(v, |v| v.split(']').next().unwrap_or(""));
            return if l.contains('[') { v.split(',').map(bare).filter(|s| !s.is_empty()).collect() } else { vec![bare(v)] };
        }
        if inside {
            let s = l.trim();
            if s.is_empty() || s.starts_with('#') { continue }
            match s.strip_prefix('-') { Some(v) => out.push(bare(v)), None => break }
        }
    }
    out.retain(|s| !s.is_empty());
    out
}
/// The plugins a paper-plugin.yml cannot do without.
fn paper_needs(t: &str) -> Vec<String> {
    let mut out: Vec<(String, bool)> = vec![];
    let (mut inside, mut server, mut part, mut names) = (false, false, 0, 0);
    for l in t.lines() {
        let (deep, s) = (l.len() - l.trim_start().len(), l.trim());
        if s.is_empty() || s.starts_with('#') { continue }
        if deep == 0 { inside = s.starts_with("dependencies:"); part = 0; continue }
        if !inside { continue }
        if part == 0 { part = deep }
        if deep <= part { server = s.starts_with("server:"); names = 0; continue }
        if !server { continue }
        if names == 0 { names = deep }
        if deep == names { out.push((bare(s.split(':').next().unwrap_or("")), !s.replace(' ', "").contains("required:false"))) }
        else if let (Some(v), Some(o)) = (s.strip_prefix("required:"), out.last_mut()) { o.1 = v.trim() != "false" }
    }
    out.into_iter().filter(|o| o.1 && !o.0.is_empty()).map(|o| o.0).collect()
}

fn open_up(z: &mut zip::ZipArchive<impl Read + std::io::Seek>, loaders: &[&str], deep: u8) -> Inside {
    let mut x = Inside::default();
    let mut take = |n: &str, most: u64| -> Option<Vec<u8>> { let mut t = vec![]; z.by_name(n).ok()?.take(most).read_to_end(&mut t).ok()?; Some(t) };
    let mut say = |n: &str| take(n, 1 << 20).map(|t| String::from_utf8_lossy(&t).into_owned());
    let is = |l: &[&str]| loaders.iter().any(|x| l.contains(x));
    let (fabric, forge) = (is(&["fabric", "quilt"]), is(&["forge", "neoforge"]));
    let plug = !fabric && !forge && !loaders.is_empty();
    let mut boxes: Vec<String> = vec![];
    if fabric || (!forge && !plug) {
        for f in ["quilt.mod.json", "fabric.mod.json"] {
            if !x.ids.is_empty() { break }
            let Some(v) = say(f).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            let quilt = f.starts_with('q');
            let v = if quilt { &v["quilt_loader"] } else { &v };
            x.ids.extend(v["id"].as_str().map(String::from));
            for p in v["provides"].as_array().into_iter().flatten() { x.ids.extend(p.as_str().or(p["id"].as_str()).map(String::from)) }
            x.version = text(&v["version"]);
            x.name = v["name"].as_str().or(v["metadata"]["name"].as_str()).unwrap_or("").into();
            match &v["depends"] {
                Value::Object(o) => x.needs.extend(o.keys().cloned()),
                Value::Array(a) => x.needs.extend(a.iter().filter(|d| d["optional"] != true && d["unless"].is_null()).filter_map(|d| d.as_str().or(d["id"].as_str())).map(|d| d.rsplit(':').next().unwrap_or(d).to_string())),
                _ => {}
            }
            for j in v["jars"].as_array().into_iter().flatten() { boxes.extend(j.as_str().or(j["file"].as_str()).map(String::from)) }
        }
    }
    if x.ids.is_empty() && (forge || (!fabric && !plug)) {
        let own = if loaders.contains(&"neoforge") { ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] } else { ["META-INF/mods.toml", "META-INF/neoforge.mods.toml"] };
        if let Some(t) = own.into_iter().find_map(&mut say) {
            let mut at = "";
            let mut dep: Option<(String, bool)> = None;
            for l in t.lines().map(str::trim).chain(["[end]"]) {
                if l.starts_with('[') {
                    if let Some((id, true)) = dep.take() { if !id.is_empty() { x.needs.push(id) } }
                    at = if l.starts_with("[[mods]]") { "mods" } else if l.starts_with("[[dependencies") { dep = Some((String::new(), true)); "dep" } else { "" };
                    continue;
                }
                let key = l.split('=').next().unwrap_or("").trim();
                match (at, key) {
                    ("mods", "modId") => x.ids.push(quoted(l)),
                    ("mods", "displayName") if x.name.is_empty() => x.name = quoted(l),
                    ("mods", "version") if x.version.is_empty() => x.version = quoted(l),
                    ("dep", "modId") => if let Some(d) = &mut dep { d.0 = quoted(l) },
                    ("dep", "mandatory") => if let Some(d) = &mut dep { d.1 &= quoted(l) == "true" },
                    ("dep", "type") => if let Some(d) = &mut dep { d.1 &= quoted(l).eq_ignore_ascii_case("required") },
                    ("dep", "side") => if let Some(d) = &mut dep { d.1 &= !quoted(l).eq_ignore_ascii_case("client") },
                    _ => {}
                }
            }
            if x.version.contains("${") { x.version = say("META-INF/MANIFEST.MF").and_then(|m| m.lines().find_map(|l| l.strip_prefix("Implementation-Version:").map(|v| v.trim().to_string()))).unwrap_or_default() }
        }
    }
    // Also when the outer file is nothing but a box around the real one.
    if forge || (!fabric && !plug) {
    if let Some(v) = say("META-INF/jarjar/metadata.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) { for j in v["jars"].as_array().into_iter().flatten() { boxes.extend(j["path"].as_str().map(String::from)) } }
    }
    if x.ids.is_empty() {
        if let Some(v) = say("velocity-plugin.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            (x.ids, x.version, x.name) = (vec![text(&v["id"])], text(&v["version"]), text(&v["name"]));
            x.needs = v["dependencies"].as_array().into_iter().flatten().filter(|d| d["optional"] != true).map(|d| text(&d["id"])).collect();
        }
        else if let Some(v) = say("META-INF/sponge_plugins.json").filter(|_| is(&["sponge"])).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            for p in v["plugins"].as_array().into_iter().flatten() {
                x.ids.extend(p["id"].as_str().map(String::from));
                if x.name.is_empty() { x.name = text(&p["name"]) }
                x.version = p["version"].as_str().or(v["global"]["version"].as_str()).unwrap_or("").into();
                x.needs.extend(p["dependencies"].as_array().into_iter().flatten().filter(|d| d["optional"] != true).map(|d| text(&d["id"])));
            }
        }
        let own: &[(&str, &str)] = if is(&["bungeecord", "waterfall"]) { &[("bungee.yml", "depends"), ("plugin.yml", "depends")] } else if is(&["paper", "folia", "purpur"]) { &[("paper-plugin.yml", ""), ("plugin.yml", "depend")] } else { &[("plugin.yml", "depend")] };
        if x.ids.is_empty() { for (f, key) in own.iter().copied() {
            let Some(t) = say(f) else { continue };
            let one = |k: &str| yaml(&t, k).into_iter().next().unwrap_or_default();
            x = Inside { ids: vec![one("name")], version: one("version"), name: one("name"), needs: if key.is_empty() { paper_needs(&t) } else { yaml(&t, key) }, ..x };
            x.ids.extend(yaml(&t, "provides"));
            break;
        } }
    }
    x.ids.retain(|i| !i.is_empty());
    x.needs.retain(|n| !n.is_empty() && !GIVEN.iter().any(|g| g.eq_ignore_ascii_case(n)));
    if x.version.contains("${") || x.version.len() > 60 { x.version.clear() }
    if x.name.contains("${") { x.name.clear() }
    // Mods carry others inside them. Those count as being here.
    if deep > 0 { for b in boxes.iter().take(150) { if let Some(mut n) = take(b, 24 << 20).and_then(|b| zip::ZipArchive::new(std::io::Cursor::new(b)).ok()) { let i = open_up(&mut n, loaders, deep - 1); x.inner.extend(i.ids); x.inner.extend(i.inner) } } }
    x
}

type Mark = (u64, u128);
fn mark(p: &Path) -> Mark { fs::metadata(p).map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos()))).unwrap_or_default() }

/// Read once, then again only when the file changes.
fn inside(p: &Path, loaders: &[&str]) -> Arc<Inside> {
    static SEEN: Mutex<Option<HashMap<PathBuf, (Mark, Arc<Inside>)>>> = Mutex::new(None);
    let m = mark(p);
    if let Some((k, v)) = SEEN.lock().unwrap().get_or_insert_default().get(p) { if *k == m { return v.clone() } }
    let v = Arc::new(fs::File::open(p).ok().and_then(|f| zip::ZipArchive::new(std::io::BufReader::new(f)).ok()).map(|mut z| open_up(&mut z, loaders, 2)).unwrap_or_default());
    let mut s = SEEN.lock().unwrap();
    let s = s.get_or_insert_default();
    if s.len() > 2000 { s.clear() }
    s.insert(p.into(), (m, v.clone()));
    v
}
fn sha1(p: &Path) -> Option<String> {
    static SEEN: Mutex<Option<HashMap<PathBuf, (Mark, String)>>> = Mutex::new(None);
    let m = mark(p);
    if let Some((k, v)) = SEEN.lock().unwrap().get_or_insert_default().get(p) { if *k == m { return Some(v.clone()) } }
    let mut h = <sha1::Sha1 as sha1::Digest>::new();
    std::io::copy(&mut fs::File::open(p).ok()?, &mut h).ok()?;
    let v: String = sha1::Digest::finalize(h).iter().map(|b| format!("{b:02x}")).collect();
    SEEN.lock().unwrap().get_or_insert_default().insert(p.into(), (m, v.clone()));
    Some(v)
}

// ---- what needs what --------------------------------------------------------------

/// For each one: who would be stuck without it, everybody who would go down with it, and what it is missing itself.
fn ties(all: &[(bool, Arc<Inside>)]) -> Vec<(Vec<usize>, Vec<usize>, Vec<String>)> {
    let low = |s: &String| s.to_lowercase();
    let gives: Vec<HashSet<String>> = all.iter().map(|(_, i)| i.ids.iter().chain(&i.inner).map(low).collect()).collect();
    let needs: Vec<Vec<String>> = all.iter().map(|(_, i)| i.needs.iter().map(low).collect()).collect();
    let fall = |gone: &HashSet<usize>, n: usize| all[n].0 && !gone.contains(&n) && needs[n].iter().any(|r| {
        let had = |k: usize| all[k].0 && gives[k].contains(r);
        gone.iter().any(|g| gives[*g].contains(r)) && !(0..all.len()).any(|k| !gone.contains(&k) && had(k))
    });
    (0..all.len()).map(|i| {
        let mut gone = HashSet::from([i]);
        let direct: Vec<usize> = (0..all.len()).filter(|n| fall(&gone, *n)).collect();
        let mut chain = vec![];
        let mut next = direct.clone();
        while !next.is_empty() { gone.extend(next.iter().copied()); chain.append(&mut next); next = (0..all.len()).filter(|n| fall(&gone, *n)).collect(); }
        let misses = all[i].1.needs.iter().filter(|r| { let r = r.to_lowercase(); !(0..all.len()).any(|k| (all[k].0 || k == i) && gives[k].contains(&r)) }).cloned().collect();
        (direct, chain, misses)
    }).collect()
}

/// Everything installed, with what ties them together. Nothing is asked of the internet.
pub fn view(e: &Engine, id: &str, what: &str) -> Res<Value> {
    let (s, a, dir) = addons::place(e, id, what)?;
    let mut list = addons::list(e, id, what)?;
    let known = addons::notes(e, id);
    let all: Vec<(bool, Arc<Inside>)> = list.iter().map(|x| (x["on"] == true, inside(&dir.join(x["file"].as_str().unwrap_or("")), a.loaders))).collect();
    let ties = ties(&all);
    let own_name = |x: &Value, i: &Inside| if x["project"].is_null() && !i.name.is_empty() { i.name.chars().take(60).collect() } else { text(&x["title"]) };
    let names: Vec<String> = list.iter().zip(&all).map(|(x, (_, i))| own_name(x, i)).collect();
    let files: Vec<String> = list.iter().map(|x| text(&x["file"])).collect();
    for (n, x) in list.iter_mut().enumerate() {
        let (on, i) = &all[n];
        let twin = *on && all.iter().enumerate().any(|(k, (o, j))| k != n && *o && i.ids.first().is_some_and(|a| j.ids.first().is_some_and(|b| a.eq_ignore_ascii_case(b))));
        let (direct, chain, misses) = &ties[n];
        x["title"] = json!(names[n]);
        x["version"] = json!(i.version);
        x["neededBy"] = json!(direct.iter().map(|k| &names[*k]).collect::<Vec<_>>());
        x["chain"] = json!(chain.iter().map(|k| json!({ "file": files[*k], "title": names[*k] })).collect::<Vec<_>>());
        // Each with the file that would solve it, if that is only turned off.
        x["misses"] = json!(misses.iter().filter(|_| *on).map(|m| { let k = all.iter().position(|(o, j)| !o && j.ids.iter().chain(&j.inner).any(|i| i.eq_ignore_ascii_case(m))); json!({ "id": m, "file": k.map(|k| &files[k]), "title": k.map(|k| &names[k]) }) }).collect::<Vec<_>>());
        x["twin"] = json!(twin);
        x["held"] = json!(known.get(base(&files[n])).is_some_and(|k| k["hold"] == true));
    }
    list.sort_by_key(|x| text(&x["title"]).to_lowercase());
    // Nobody takes back an update after a month, so its files can go.
    if last(e, id).is_some_and(|l| now().saturating_sub(l.at) > 30 * 86400) { forget(e, id) }
    let last = last(e, id).filter(|l| l.what == a.what).map(|l| json!({ "at": l.at, "names": l.moves.iter().map(|m| &m.title).collect::<Vec<_>>() }));
    Ok(json!({ "list": list, "undo": last, "pack": s.pack }))
}

/// Leave one at the version it has, or stop doing that.
pub fn hold(e: &Engine, id: &str, what: &str, file: &str, on: bool) -> Res<()> {
    addons::jar(e, id, what, file)?;
    addons::note(e, id, |k| { let n = k.entry(base(file)).or_insert_with(|| json!({})); n["hold"] = json!(on); })
}

/// Turn several off together, or none of them.
pub fn off(e: &Engine, id: &str, what: &str, files: &[String]) -> Res<()> {
    let mut done: Vec<&String> = vec![];
    for f in files.iter().filter(|f| !f.ends_with(OFF)) {
        if let Err(x) = addons::toggle(e, id, what, f) { for d in done { let _ = addons::toggle(e, id, what, &format!("{d}{OFF}")); } return Err(x) }
        done.push(f);
    }
    Ok(())
}

// ---- newer versions --------------------------------------------------------------

fn good_url(u: &str) -> bool { u.starts_with(CDN) }
/// The numbers of a version, and everything around them.
fn numbers(v: &str) -> (String, Vec<u64>) {
    let (mut frame, mut nums, mut open) = (String::new(), vec![], false);
    for c in v.chars() { match c.to_digit(10) { Some(d) => { if !open { nums.push(0u64); frame.push('#') } open = true; if let Some(n) = nums.last_mut() { *n = n.saturating_mul(10).saturating_add(d as u64) } } None => { open = false; frame.push(c) } } }
    (frame, nums)
}
fn rank(kind: &str) -> u8 { match kind { "release" => 0, "beta" => 1, _ => 2 } }

/// The newest version that is really a step up from `cur`: just as finished, for the same loader, and not an older line with a newer date.
fn step_up<'a>(cur: &Value, all: &'a [Value], loaders: &[&str]) -> Option<&'a Value> {
    let list = |v: &Value| -> Vec<String> { v["loaders"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).filter(|l| loaders.contains(l)).map(String::from).collect() };
    let mine = list(cur);
    let (at, number) = (text(&cur["date_published"]), text(&cur["version_number"]));
    let (frame, nums) = numbers(&number);
    let fits: Vec<&Value> = all.iter().filter(|v| v["id"] != cur["id"] && text(&v["date_published"]) > at && text(&v["version_number"]) != number)
        .filter(|v| rank(v["version_type"].as_str().unwrap_or("")) <= rank(cur["version_type"].as_str().unwrap_or("")))
        .filter(|v| mine.is_empty() || list(v).iter().any(|l| mine.contains(l)))
        .filter(|v| { let (f, n) = numbers(v["version_number"].as_str().unwrap_or("")); if f == frame { n > nums } else { n != nums || rank(v["version_type"].as_str().unwrap_or("")) < rank(cur["version_type"].as_str().unwrap_or("")) } })
        .collect();
    let best = fits.iter().max_by_key(|v| text(&v["date_published"]))?;
    // Some put out one file for each kind of server. Stay with the kind that is here.
    let same = |v: &&&Value| { let (f, n) = numbers(v["version_number"].as_str().unwrap_or("")); f == frame && n == numbers(best["version_number"].as_str().unwrap_or("")).1 };
    Some(fits.iter().find(same).unwrap_or(best))
}
/// The file that takes the place of the one with this checksum.
fn same_part<'a>(cur: &Value, sha: &str, new: &'a Value) -> Option<&'a Value> {
    let all = |v: &'a Value| v["files"].as_array().into_iter().flatten();
    let jar = |f: &&Value| f["filename"].as_str().is_some_and(|n| n.ends_with(".jar") && check_file(n).is_ok()) && f["url"].as_str().is_some_and(good_url);
    let old: Vec<&Value> = cur["files"].as_array().into_iter().flatten().collect();
    let mine = old.iter().find(|f| f["hashes"]["sha1"] == sha)?;
    if mine["primary"] == true || old.len() == 1 { return all(new).filter(jar).find(|f| f["primary"] == true).or_else(|| all(new).find(jar)) }
    let shape = |f: &Value| numbers(f["filename"].as_str().unwrap_or("")).0;
    let want = shape(mine);
    all(new).filter(jar).find(|f| shape(f) == want)
}

#[derive(Clone)]
struct News { version: Value, file: Value, from: String }
type Found = (String, Instant, Arc<HashMap<String, News>>);
static FOUND: Mutex<Option<HashMap<PathBuf, Found>>> = Mutex::new(None);

fn encoded(l: &[&str]) -> String { json!(l).to_string() }
fn versions(project: &str, loaders: &[&str], game: &str) -> Res<Vec<Value>> {
    if project.is_empty() || !project.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) { return Err("That add-on does not exist.".into()) }
    let (l, g) = (encoded(loaders), encoded(&[game]));
    let q = [("loaders", l.as_str()), ("game_versions", g.as_str())];
    Ok(json(&format!("{API}/project/{project}/version"), if game.is_empty() { &q[..1] } else { &q })?.as_array().cloned().unwrap_or_default())
}

/// Look for newer versions of everything, by checksum. That also finds the ones the user added by hand.
fn look(e: &Engine, id: &str, what: &str, fresh: bool) -> Res<Arc<HashMap<String, News>>> {
    let (s, a, dir) = addons::place(e, id, what)?;
    if a.loaders.is_empty() { return Ok(Default::default()) }
    let files: Vec<String> = addons::list(e, id, what)?.iter().map(|x| text(&x["file"])).collect();
    let sig = format!("{} {:?}", s.game, files.iter().map(|f| (f, mark(&dir.join(f)))).collect::<Vec<_>>());
    if let Some((k, at, v)) = FOUND.lock().unwrap().get_or_insert_default().get(&dir) { if !fresh && *k == sig && at.elapsed() < Duration::from_secs(1800) { return Ok(v.clone()) } }
    let sums: Vec<(String, String)> = files.iter().filter_map(|f| Some((f.clone(), sha1(&dir.join(f))?))).collect();
    let mut now_at: Map<String, Value> = Map::new();
    let mut maybe: HashSet<String> = HashSet::new();
    for part in sums.chunks(100) {
        let h: Vec<&String> = part.iter().map(|x| &x.1).collect();
        if let Value::Object(o) = post_json(&format!("{API}/version_files"), &json!({ "hashes": h, "algorithm": "sha1" }))? { now_at.extend(o) }
        if s.game.is_empty() { maybe.extend(h.into_iter().cloned()); continue }
        let up = post_json(&format!("{API}/version_files/update"), &json!({ "hashes": h, "algorithm": "sha1", "loaders": a.loaders, "game_versions": [s.game] }))?;
        for h in h { if up[h]["id"].is_string() && up[h]["id"] != now_at.get(h).map_or(Value::Null, |v| v["id"].clone()) { maybe.insert(h.clone()); } }
    }
    // Put names and pictures to files Kiln did not install itself.
    let known = addons::notes(e, id);
    let new: Vec<(String, String)> = sums.iter().filter(|(f, _)| known.get(base(f)).is_none_or(|n| n["project"].is_null())).filter_map(|(f, h)| Some((base(f).to_string(), text(&now_at.get(h)?["project_id"])))).filter(|x| !x.1.is_empty()).collect();
    if !new.is_empty() {
        let mut about: HashMap<String, Value> = HashMap::new();
        for part in new.chunks(100) { let ids = json!(part.iter().map(|x| &x.1).collect::<HashSet<_>>()).to_string(); for p in json(&format!("{API}/projects"), &[("ids", &ids)])?.as_array().into_iter().flatten() { about.insert(text(&p["id"]), p.clone()); } }
        addons::note(e, id, |k| for (f, p) in &new { if let Some(p) = about.get(p) { let n = k.entry(f.clone()).or_insert_with(|| json!({})); (n["project"], n["title"], n["icon"]) = (p["id"].clone(), p["title"].clone(), p["icon_url"].clone()) } })?;
    }
    let jobs: Vec<(String, String, Value)> = sums.into_iter().filter(|(_, h)| maybe.contains(h)).filter_map(|(f, h)| { let c = now_at.get(&h)?.clone(); Some((f, h, c)) }).collect();
    let (next, out, failed) = (AtomicUsize::new(0), Mutex::new(HashMap::new()), Mutex::new(None));
    std::thread::scope(|t| for _ in 0..jobs.len().min(6) { t.spawn(|| while let Some((f, h, cur)) = jobs.get(next.fetch_add(1, SeqCst)) {
        match versions(&text(&cur["project_id"]), a.loaders, &s.game) {
            Err(x) => { *failed.lock().unwrap() = Some(x); break }
            Ok(all) => if let Some(v) = step_up(cur, &all, a.loaders) { if let Some(p) = same_part(cur, h, v) { out.lock().unwrap().insert(f.clone(), News { version: v.clone(), file: p.clone(), from: text(&cur["version_number"]) }); } }
        }
    }); });
    if let Some(x) = failed.into_inner().unwrap() { return Err(x) }
    let out = Arc::new(out.into_inner().unwrap());
    FOUND.lock().unwrap().get_or_insert_default().insert(dir, (sig, Instant::now(), out.clone()));
    Ok(out)
}

/// file -> what it could become. Ones the user wants left alone are not in it.
pub fn updates(e: &Engine, id: &str, what: &str, fresh: bool) -> Res<Value> {
    let found = look(e, id, what, fresh)?;
    let dir = addons::place(e, id, what)?.2;
    let known = addons::notes(e, id);
    Ok(Value::Object(found.iter().filter(|(f, _)| known.get(base(f)).is_none_or(|k| k["hold"] != true)).filter(|(f, n)| { let new = n.file["filename"].as_str().unwrap_or(""); new == base(f) || !(dir.join(new).exists() || dir.join(format!("{new}{OFF}")).exists()) }).map(|(f, n)| (f.clone(), json!({
        "from": n.from, "to": n.version["version_number"], "kind": n.version["version_type"], "date": n.version["date_published"], "size": n.file["size"], "notes": cut(n.version["changelog"].as_str().unwrap_or(""), 6000),
    }))).collect()))
}
fn cut(s: &str, most: usize) -> String { if s.chars().count() <= most { s.into() } else { s.chars().take(most).chain(['…']).collect() } }

// ---- changing files, with a way back ----------------------------------------------

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Move { pub title: String, pub old: String, pub new: String, note: Value }
/// The last update of a server. It lies next to the files it replaced, so it can be taken back after Kiln or the PC restarts.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Last { what: String, at: u64, moves: Vec<Move> }

fn shed(e: &Engine, id: &str) -> PathBuf { e.store.home.join("updates").join(id) }
fn last(e: &Engine, id: &str) -> Option<Last> { serde_json::from_slice(&fs::read(shed(e, id).join("update.json")).ok()?).ok() }
/// A deleted server takes its old files along.
pub fn forget(e: &Engine, id: &str) { let _ = fs::remove_dir_all(shed(e, id)); }

/// A file ready to go in, still under a name the server ignores.
pub struct Ready { pub title: String, pub old: String, pub new: String, pub part: PathBuf, pub note: Value }

/// Put all the new files in place of the old ones. If one of them cannot be moved, everything is as before.
pub fn swap(e: &Engine, id: &str, what: &str, ready: Vec<Ready>) -> Res<()> {
    let (_, _, dir) = addons::place(e, id, what)?;
    let shed = shed(e, id);
    let known = addons::notes(e, id);
    for r in &ready { if base(&r.new) != base(&r.old) && (dir.join(&r.new).exists() || dir.join(format!("{}{OFF}", base(&r.new))).exists()) { return Err(format!("There is already a file called {}. Remove it first.", base(&r.new))) } }
    if shed.exists() { fs::remove_dir_all(&shed).say("Could not clear out the files of an earlier update")? }
    fs::create_dir_all(&shed).say("Could not make a folder for the old files")?;
    let moves: Vec<Move> = ready.iter().map(|r| Move { title: r.title.clone(), old: r.old.clone(), new: r.new.clone(), note: known.get(base(&r.old)).cloned().unwrap_or(Value::Null) }).collect();
    write_safely(&shed.join("update.json"), &serde_json::to_vec_pretty(&Last { what: what.into(), at: now(), moves: moves.clone() }).say("Could not save")?)?;
    let put = || -> Res<()> {
        for r in &ready {
            if !r.old.is_empty() { rename(&dir.join(&r.old), &shed.join(&r.old)).say(HELD)? }
            rename(&r.part, &dir.join(&r.new)).say(HELD)?;
        }
        addons::note(e, id, |k| for r in &ready { if !r.old.is_empty() { k.remove(base(&r.old)); } k.insert(base(&r.new).into(), r.note.clone()); })
    };
    if let Err(x) = put() {
        for m in moves.iter().rev() {
            if m.old.is_empty() { let _ = fs::remove_file(dir.join(&m.new)); }
            else if shed.join(&m.old).exists() { let _ = fs::remove_file(dir.join(&m.new)); let _ = rename(&shed.join(&m.old), &dir.join(&m.old)); }
        }
        let _ = addons::note(e, id, |k| *k = known);
        if !moves.iter().any(|m| !m.old.is_empty() && shed.join(&m.old).exists()) { let _ = fs::remove_dir_all(&shed); }
        return Err(x);
    }
    Ok(())
}

/// Take the last update back.
pub fn undo(e: &Engine, id: &str) -> Res<Vec<String>> {
    let _b = e.begin(id)?;
    e.must_be_stopped(id)?;
    let l = last(e, id).ok_or("There is no update to take back.")?;
    let (_, _, dir) = addons::place(e, id, &l.what)?;
    let shed = shed(e, id);
    // If the PC went off halfway, some were never replaced. Those stay as they are.
    let changed = |m: &&Move| m.old.is_empty() || shed.join(&m.old).is_file();
    if l.moves.iter().any(|m| check_file(&m.new).is_err() || (!m.old.is_empty() && (check_file(&m.old).is_err() || !(shed.join(&m.old).is_file() || dir.join(&m.old).is_file())))) { return Err("Some of the old files are gone, so nothing was changed.".into()) }
    // First everything new goes aside, then the old comes back. A file in use stops it before anything is lost.
    let aside = shed.join("new");
    fs::create_dir_all(&aside).say("Could not make a folder")?;
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let r = (|| -> Res<()> {
        for m in l.moves.iter().filter(changed) { for f in [base(&m.new).to_string(), format!("{}{OFF}", base(&m.new))] { let (from, to) = (dir.join(&f), aside.join(&f)); if from.exists() { rename(&from, &to).say(HELD)?; moved.push((from, to)) } } }
        for m in l.moves.iter().filter(|m| !m.old.is_empty() && shed.join(&m.old).is_file()) { let (from, to) = (shed.join(&m.old), dir.join(&m.old)); if to.exists() { return Err(format!("{} is there again, so nothing was changed.", m.old)) } rename(&from, &to).say(HELD)?; moved.push((from, to)) }
        addons::note(e, id, |k| for m in &l.moves { k.remove(base(&m.new)); if !m.note.is_null() { k.insert(base(&m.old).into(), m.note.clone()); } })
    })();
    if let Err(x) = r { for (from, to) in moved.iter().rev() { let _ = rename(to, from); } return Err(x) }
    let _ = fs::remove_dir_all(&shed);
    Ok(l.moves.into_iter().filter(|m| !m.old.is_empty()).map(|m| m.title).collect())
}

/// Update these, together with anything new they cannot run without. Nothing changes until every file is here and checked.
pub fn update(e: &Engine, id: &str, what: &str, files: &[String]) -> Res<Vec<String>> {
    let _b = e.begin(id)?;
    e.must_be_stopped(id)?;
    let (s, a, dir) = addons::place(e, id, what)?;
    let found = look(e, id, what, false)?;
    let known = addons::notes(e, id);
    let here: HashSet<String> = addons::list(e, id, what)?.iter().filter_map(|x| x["project"].as_str().map(String::from)).collect();
    struct Get { ready: Ready, url: String, sha: String }
    let get = |title: String, old: &str, project: &Value, icon: &Value, f: &Value| -> Res<Get> {
        let (name, url) = (text(&f["filename"]), text(&f["url"]));
        check_file(&name)?;
        if !name.ends_with(".jar") || !good_url(&url) { return Err(format!("{title} is not in a form Kiln can install.")) }
        let new = if old.ends_with(OFF) { format!("{name}{OFF}") } else { name.clone() };
        Ok(Get { ready: Ready { part: dir.join(format!("{name}.part")), note: json!({ "project": project, "title": title, "icon": icon }), title, old: old.into(), new }, url, sha: text(&f["hashes"]["sha1"]) })
    };
    let (mut plan, mut need): (Vec<Get>, Vec<(String, String)>) = (vec![], vec![]);
    let wants = |v: &Value, by: &str| v["dependencies"].as_array().into_iter().flatten().filter(|d| d["dependency_type"] == "required").filter_map(|d| Some((d["project_id"].as_str()?.to_string(), by.to_string()))).collect::<Vec<_>>();
    for f in files {
        let n = found.get(f).ok_or("That has no newer version any more. Check again.")?;
        let k = known.get(base(f)).cloned().unwrap_or_default();
        let title = k["title"].as_str().unwrap_or(base(f)).to_string();
        if !f.ends_with(OFF) { need.extend(wants(&n.version, &title)) }
        // Two copies of the same one: the second is left for the user to remove.
        if plan.iter().any(|g: &Get| n.file["filename"].as_str() == Some(base(&g.ready.new))) { continue }
        plan.push(get(title, f, &n.version["project_id"], &k["icon"], &n.file)?);
    }
    if plan.is_empty() { return Ok(vec![]) }
    let mut seen = here;
    while let Some((p, by)) = need.pop() {
        if !seen.insert(p.clone()) { continue }
        if seen.len() > 1000 { return Err("These need too many other files.".into()) }
        let all = versions(&p, a.loaders, &s.game)?;
        let about = json(&format!("{API}/project/{p}"), &[])?;
        let title = about["title"].as_str().unwrap_or(&p).to_string();
        let v = all.iter().find(|v| v["version_type"] == "release").or(all.first()).ok_or(format!("The new {by} needs {title}, which has no version for this server yet. Nothing was changed."))?;
        need.extend(wants(v, &title));
        let fs = v["files"].as_array().cloned().unwrap_or_default();
        let f = fs.iter().find(|f| f["primary"] == true).or(fs.first()).ok_or(format!("{title} has nothing to download."))?;
        plan.push(get(title, "", &about["id"], &about["icon_url"], f)?);
    }
    let (next, done, failed) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(None::<String>));
    let tell = |n: usize| e.emit("mods", json!({ "id": id, "done": n, "of": plan.len() }));
    tell(0);
    std::thread::scope(|t| for _ in 0..plan.len().min(4) { t.spawn(|| while let Some(g) = plan.get(next.fetch_add(1, SeqCst)) {
        if failed.lock().unwrap().is_some() { break }
        match download(&g.url, &g.ready.part, Sum::Sha1(g.sha.clone()), &|_, _| {}) { Ok(()) => tell(done.fetch_add(1, SeqCst) + 1), Err(x) => { failed.lock().unwrap().get_or_insert(format!("{}: {x}", g.ready.title)); } }
    }); });
    let parts: Vec<PathBuf> = plan.iter().map(|g| g.ready.part.clone()).collect();
    let names: Vec<String> = plan.iter().map(|g| g.ready.title.clone()).collect();
    let r = match failed.into_inner().unwrap() { Some(x) => Err(x), None => swap(e, id, a.what, plan.into_iter().map(|g| g.ready).collect()) };
    for p in parts { let _ = fs::remove_file(p); }
    r.map(|_| names)
}

// ---- reading about one --------------------------------------------------------------

/// Everything the page about one shows. Only versions that fit this server are listed.
pub fn detail(e: &Engine, id: &str, what: &str, project: &str) -> Res<Value> {
    let (s, a, _) = addons::place(e, id, what)?;
    let all = versions(project, a.loaders, &s.game)?;
    let p = json(&format!("{API}/project/{project}"), &[])?;
    let link = |k: &str| p[k].as_str().filter(|u| u.starts_with("https://")).map(String::from);
    Ok(json!({
        "project": p["id"], "title": p["title"], "about": p["description"], "icon": p["icon_url"], "body": cut(p["body"].as_str().unwrap_or(""), 60_000),
        "downloads": p["downloads"], "followers": p["followers"], "updated": p["updated"], "license": p["license"]["name"].as_str().filter(|n| !n.is_empty()).or(p["license"]["id"].as_str()),
        "client": p["client_side"], "server": p["server_side"], "categories": p["categories"],
        "links": { "page": format!("https://modrinth.com/{}/{}", a.what, p["slug"].as_str().unwrap_or(project)), "source": link("source_url"), "issues": link("issues_url"), "wiki": link("wiki_url"), "discord": link("discord_url") },
        "pictures": p["gallery"].as_array().into_iter().flatten().filter(|g| g["url"].as_str().is_some_and(good_url)).take(12).map(|g| json!({ "url": g["url"], "title": g["title"] })).collect::<Vec<_>>(),
        "total": all.len(),
        "versions": all.iter().take(40).map(|v| json!({ "id": v["id"], "number": v["version_number"], "kind": v["version_type"], "date": v["date_published"], "downloads": v["downloads"], "notes": cut(v["changelog"].as_str().unwrap_or(""), 5000) })).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in files { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(b).unwrap(); }
        z.finish().unwrap().into_inner()
    }
    fn read(b: Vec<u8>, l: &[&str]) -> Inside { open_up(&mut zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap(), l, 2) }

    #[test]
    fn files_say_what_they_need() {
        let small = jar(&[("fabric.mod.json", br#"{"id":"fabric-api-base","version":"1"}"#)]);
        let api = read(jar(&[("fabric.mod.json", br#"{"id":"fabric-api","provides":["fabric"],"version":"0.9","jars":[{"file":"META-INF/jars/b.jar"}],"depends":{"minecraft":"*","java":">=21"}}"#), ("META-INF/jars/b.jar", &small)]), &["fabric"]);
        assert_eq!((api.ids.len(), api.needs.len(), api.inner.contains("fabric-api-base")), (2, 0, true));
        let toml = b"modLoader=\"javafml\"\n[[mods]]\nmodId=\"create\" # me\nversion=\"6.0\"\ndisplayName=\"Create\"\n[[dependencies.create]]\nmodId=\"flywheel\"\ntype=\"required\"\nside=\"BOTH\"\n[[dependencies.create]]\nmodId=\"jei\"\nmandatory=false\n[[dependencies.create]]\nmodId=\"sodium\"\ntype=\"required\"\nside=\"CLIENT\"\n[[dependencies.create]]\nmodId=\"neoforge\"\ntype=\"required\"";
        let c = read(jar(&[("META-INF/neoforge.mods.toml", toml), ("fabric.mod.json", br#"{"id":"wrong"}"#)]), &["neoforge"]);
        assert_eq!((c.ids, c.needs, c.version.as_str()), (vec!["create".to_string()], vec!["flywheel".to_string()], "6.0"));
        for t in ["name: Shop\nversion: '1.2'\ndepend: [Vault, \"ProtocolLib\"]\nsoftdepend: [Essentials]\n", "name: \"Shop\"\nversion: 1.2\ndepend:\n  - Vault\n  - ProtocolLib\ncommands:\n  shop:\n    depend: x\n"] {
            let p = read(jar(&[("plugin.yml", t.as_bytes())]), &["bukkit"]);
            assert_eq!((p.ids, p.needs, p.version), (vec!["Shop".to_string()], vec!["Vault".to_string(), "ProtocolLib".into()], "1.2".to_string()));
        }
        let paper = b"name: Nice\nversion: '3'\ndependencies:\n  bootstrap:\n    Early:\n      required: true\n  server:\n    LuckPerms:\n      load: BEFORE\n    Maybe:\n      required: false\nauthor: x\n";
        assert_eq!(read(jar(&[("paper-plugin.yml", paper), ("plugin.yml", b"name: Old\ndepend: [Nope]")]), &["paper"]).needs, ["LuckPerms"]);
        assert_eq!(read(jar(&[("velocity-plugin.json", br#"{"id":"a","version":"1","dependencies":[{"id":"b"},{"id":"c","optional":true}]}"#)]), &["velocity"]).needs, ["b"]);
        assert_eq!(read(jar(&[("readme.txt", b"x")]), &["fabric"]), Inside::default());
    }

    #[test]
    fn ties_are_followed() {
        let m = |id: &str, needs: &[&str]| (true, Arc::new(Inside { ids: vec![id.into()], needs: needs.iter().map(|s| s.to_string()).collect(), ..Default::default() }));
        let mut all = vec![m("lib", &[]), m("create", &["LIB"]), m("addon", &["create"]), m("alone", &["gone"])];
        let t = ties(&all);
        assert_eq!((t[0].0.clone(), t[0].1.clone()), (vec![1], vec![1, 2]));
        assert_eq!((t[2].1.len(), t[3].2.clone()), (0, vec!["gone".to_string()]));
        // A second copy of the library means nobody is stuck, and something that is off needs nothing.
        all.push(m("lib", &[])); assert!(ties(&all)[0].0.is_empty()); all.pop();
        all[1].0 = false; assert!(ties(&all)[0].0.is_empty());
        // Two that need each other do not go round in circles.
        let two = vec![m("a", &["b"]), m("b", &["a"])]; assert_eq!(ties(&two)[0].1, [1]);
    }

    #[test]
    fn only_real_steps_up_count() {
        let v = |id: &str, n: &str, kind: &str, day: u32, l: &[&str]| json!({ "id": id, "version_number": n, "version_type": kind, "date_published": format!("2026-01-{day:02}T00:00:00Z"), "loaders": l });
        let cur = v("a", "2.1.0", "release", 5, &["paper"]);
        let pick = |all: &[Value]| step_up(&cur, all, &["paper", "bukkit"]).map(|v| text(&v["id"]));
        assert_eq!(pick(&[v("b", "2.2.0", "release", 9, &["paper"]), v("c", "2.10.0", "release", 12, &["paper", "bukkit"])]).as_deref(), Some("c"));
        for no in [v("b", "3.0.0", "beta", 9, &["paper"]), v("b", "2.1.0", "release", 9, &["paper"]), v("b", "2.0.9", "release", 9, &["paper"]), v("b", "2.2.0", "release", 3, &["paper"]), v("b", "2.2.0", "release", 9, &["bukkit"])] { assert_eq!(pick(&[no.clone()]), None, "{no}") }
        assert_eq!(numbers("mc1.21-0.15").1, [1, 21, 0, 15]);
        let f = |n: &str, h: &str, p: bool| json!({ "filename": n, "primary": p, "url": format!("{CDN}{n}"), "hashes": { "sha1": h } });
        let (old, new) = (json!({ "files": [f("a-1.jar", "1", true), f("a-api-1.jar", "2", false)] }), json!({ "files": [f("a-api-2.jar", "4", false), f("a-2.jar", "3", true)] }));
        assert_eq!((same_part(&old, "1", &new).unwrap()["filename"].as_str(), same_part(&old, "2", &new).unwrap()["filename"].as_str()), (Some("a-2.jar"), Some("a-api-2.jar")));
    }
}
