//! Says why a server crashed in plain words, and offers fixes that can be undone.
//! Everything is read on this PC: the console, the crash report and the add-ons themselves.
use crate::{
    addons, backup,
    launch::{java_choices, java_of},
    run::{free_disk, total_mb, Change, Engine},
    sources,
    store::{now, write_safely, Server},
    Res, Say,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, fs, io::Read, net::{TcpListener, UdpSocket}, path::{Path, PathBuf}, sync::Arc, thread, time::{Duration, Instant}};

/// One thing Kiln can do. Doing it gives back the act that undoes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Act {
    Off { what: String, files: Vec<String> },
    On { what: String, files: Vec<String> },
    /// Mods by the ids they call each other by.
    Add { what: String, ids: Vec<String> },
    Update { what: String, project: String },
    /// Bring replaced files back and turn off what came instead.
    Back { what: String, kept: Vec<String>, off: Vec<String> },
    Java { major: u32 },
    Memory { mb: u32 },
    Port { port: u16 },
    Flags { flags: String, preset: String },
    Start,
    /// Nothing Kiln should do by itself: open the tab where the person can.
    Go { tab: String },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fix { pub label: String, pub act: Act }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub time: u64, pub title: String, pub why: String,
    /// False when this is only a good guess.
    pub sure: bool,
    pub proof: Vec<String>, pub changed: Vec<String>, pub fixes: Vec<Fix>, pub times: usize,
    /// The label of the fix that was tried.
    pub tried: String,
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Shape { addons: Vec<String>, memory: u32, java: u32, software: String }
#[derive(Clone, Serialize, Deserialize)]
struct Undo { label: String, act: Act }
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book { good: Option<Shape>, report: Option<Report>, undo: Option<Undo>, past: Vec<(u64, String)> }

fn page(e: &Engine, id: &str) -> PathBuf { e.store.home.join("doctor").join(format!("{id}.json")) }
fn open(e: &Engine, id: &str) -> Book { fs::read(page(e, id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn save(e: &Engine, id: &str, b: &Book) -> Res<()> {
    let _ = fs::create_dir_all(e.store.home.join("doctor"));
    write_safely(&page(e, id), &serde_json::to_vec_pretty(b).say("Could not save")?)
}
pub fn forget(e: &Engine, id: &str) { let _ = fs::remove_file(page(e, id)); let _ = fs::remove_dir_all(kept(e, id)); }
fn kept(e: &Engine, id: &str) -> PathBuf { e.store.home.join("doctor").join(format!("{id}-kept")) }

/// What the window and phones are shown. Fixes are chosen by number, so a page can only pick what is offered.
pub fn view(e: &Engine, id: &str) -> Value {
    let b = open(e, id);
    json!({ "undo": b.undo.map(|u| u.label), "report": b.report.map(|r| json!({
        "time": r.time, "title": r.title, "why": r.why, "sure": r.sure, "proof": r.proof, "changed": r.changed, "times": r.times, "tried": r.tried,
        "fixes": r.fixes.iter().map(|f| json!({ "label": f.label, "go": if let Act::Go { tab } = &f.act { tab.as_str() } else { "" } })).collect::<Vec<_>>(),
    })) })
}

// ---- what is installed --------------------------------------------------------

#[derive(Default)]
pub struct Jar { pub what: String, pub file: String, pub name: String, pub ids: Vec<String>, pub project: String, pub classes: HashSet<String> }
impl Jar { fn is(&self, id: &str) -> bool { self.ids.iter().any(|i| i.eq_ignore_ascii_case(id)) } }

fn quoted(line: &str) -> Option<String> {
    let v = line.split_once('=')?.1.trim();
    let q = v.chars().next().filter(|c| "\"'".contains(*c))?;
    Some(v[1..].split(q).next()?.to_string())
}
fn read_jar(path: &Path, jar: &mut Jar) -> Option<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    jar.classes = z.file_names().filter_map(|n| n.strip_suffix(".class")).map(String::from).collect();
    let mut text = |n: &str| { let mut t = vec![]; z.by_name(n).ok()?.take(1 << 20).read_to_end(&mut t).ok()?; Some(String::from_utf8_lossy(&t).into_owned()) };
    let mut name = None;
    for f in ["fabric.mod.json", "quilt.mod.json"] {
        let Some(v) = text(f).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        let v = if f.starts_with('q') { &v["quilt_loader"] } else { &v };
        jar.ids.extend(v["id"].as_str().map(String::from));
        for p in v["provides"].as_array().into_iter().flatten() { jar.ids.extend(p.as_str().or(p["id"].as_str()).map(String::from)) }
        name = name.or(v["name"].as_str().or(v["metadata"]["name"].as_str()).map(String::from));
    }
    for f in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        let (t, mut mods) = (text(f).unwrap_or_default(), false);
        for l in t.lines().map(str::trim) {
            if l.starts_with('[') { mods = l.starts_with("[[mods]]") }
            if !mods { continue }
            if l.starts_with("modId") { jar.ids.extend(quoted(l)) }
            if l.starts_with("displayName") && name.is_none() { name = quoted(l) }
        }
    }
    for f in ["paper-plugin.yml", "plugin.yml", "bungee.yml"] {
        if let Some(n) = text(f).and_then(|t| t.lines().find_map(|l| l.strip_prefix("name:").map(|n| n.trim().trim_matches(['"', '\'']).to_string()))) { jar.ids.push(n.clone()); name = name.or(Some(n)) }
    }
    if let Some(n) = name.filter(|n| !n.is_empty() && !n.contains("${")) { jar.name = n.chars().take(60).collect() }
    Some(())
}
fn jars(e: &Engine, s: &Server) -> Vec<Jar> {
    let mut out = vec![];
    for a in s.kind.egg().addons {
        for x in addons::list(e, &s.id, a.what).unwrap_or_default() {
            if x["on"] != true { continue }
            let t = |k: &str| x[k].as_str().unwrap_or("").to_string();
            let mut j = Jar { what: a.what.into(), file: t("file"), name: t("title"), project: t("project"), ..Default::default() };
            read_jar(&e.store.dir(&s.id).join(a.dir).join(&j.file), &mut j);
            out.push(j);
        }
    }
    out
}
fn shape(e: &Engine, s: &Server) -> Shape {
    let addons = s.kind.egg().addons.iter().flat_map(|a| addons::list(e, &s.id, a.what).unwrap_or_default().into_iter().filter(|x| x["on"] == true).filter_map(move |x| Some(format!("{}/{}", a.what, x["file"].as_str()?)))).collect();
    Shape { addons, memory: s.memory_mb, java: java_of(s), software: format!("{} {}", s.kind.egg().name, s.version) }
}

// ---- reading a crash ----------------------------------------------------------

/// Everything the diagnosis is made from.
#[derive(Default)]
pub struct Facts {
    pub console: Vec<String>,
    /// The crash report, or Java's own. Empty when none was written.
    pub report: String,
    /// It had finished starting.
    pub started: bool,
    pub code: Option<i32>,
    pub jars: Vec<Jar>,
    pub java: u32, pub java_picked: bool, pub java_choices: Vec<u32>,
    pub memory: u32, pub total: u32, pub port: u16, pub free_port: u16,
    pub flags: bool, pub disk: u64, pub java_game: bool,
    pub changed: Vec<String>,
    /// what/file of add-ons that were not there when it last ran well.
    pub added: Vec<String>,
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> { let t = s.split_once(a)?.1; Some(t.split_once(b)?.0) }
fn plain(s: &str) -> String { let mut o = String::new(); let mut it = s.chars(); while let Some(c) = it.next() { if c == '§' { it.next(); } else { o.push(c) } } o }
fn fix(label: impl Into<String>, act: Act) -> Fix { Fix { label: label.into(), act } }
fn off(j: &Jar) -> Fix { fix(format!("Turn off {} and start", j.name), Act::Off { what: j.what.clone(), files: vec![j.file.clone()] }) }
fn go(label: &str, tab: &str) -> Fix { fix(label, Act::Go { tab: tab.into() }) }
fn again() -> Fix { fix("Start again", Act::Start) }
fn gb(mb: u32) -> String { if mb % 1024 == 0 { format!("{} GB", mb / 1024) } else { format!("{:.1} GB", mb as f32 / 1024.0) } }

/// Who needs what: (mod, its needed id, true when it is missing rather than the wrong version).
fn needs(lines: &[&str]) -> Vec<(String, String, bool)> {
    let mut out: Vec<(String, String, bool)> = vec![];
    for (i, l) in lines.iter().enumerate() {
        let l = plain(l);
        // Forge: Mod ID: 'flywheel', Requested by: 'create', Expected range: '[1.0,)', Actual version: '[MISSING]'
        let found = if let (Some(n), Some(by)) = (between(&l, "Mod ID: '", "'"), between(&l, "Requested by: '", "'")) {
            Some((by.to_string(), n.to_string(), l.contains("[MISSING]")))
        // Fabric: Mod 'Create' (create) 1.0 requires any version of flywheel, which is missing!
        } else if let (Some(by), Some((_, r))) = (between(&l, "Mod '", "'").and_then(|n| between(&l, &format!("'{n}' ("), ")")), l.split_once(" requires ")) {
            let r = r.split(", which").next().unwrap_or(r).split(", but").next().unwrap_or(r);
            let t = r.rsplit_once(" of ").map(|x| x.1).unwrap_or(r).trim().trim_start_matches("mod ").trim_end_matches(['!', '.']);
            let n = t.rsplit_once('(').and_then(|x| x.1.split(')').next()).unwrap_or(t);
            Some((by.to_string(), n.to_string(), l.contains("is missing")))
        // NeoForge: Mod create requires flywheel 1.0 or above, then: Currently, flywheel is not installed
        } else if let Some((a, b)) = l.split_once(" requires ").filter(|(a, b)| a.contains("Mod ") && (b.contains("or above") || b.contains("between") || lines.get(i + 1).is_some_and(|n| n.contains("Currently,")))) {
            let (by, n) = (a.rsplit(' ').next().unwrap_or(""), b.split(' ').next().unwrap_or(""));
            Some((by.to_string(), n.to_string(), [Some(&l.as_str()), lines.get(i + 1)].into_iter().flatten().any(|n| n.contains("not installed"))))
        } else { None };
        if let Some(f) = found.filter(|f| !f.1.is_empty() && f.1.len() < 65 && f.1.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))) { if !out.iter().any(|o| o.0 == f.0 && o.1 == f.1) { out.push(f) } }
    }
    out
}

/// The add-on whose code is nearest to where it went wrong.
fn culprit<'a>(lines: &[&str], jars: &'a [Jar]) -> Option<(&'a Jar, String)> {
    let id = |x: &str| jars.iter().find(|j| j.is(x));
    for l in lines {
        if let Some(t) = l.split_once("Suspected Mod").map(|x| x.1) { if let Some(j) = t.split('(').skip(1).filter_map(|p| p.split(')').next()).find_map(id) { return Some((j, l.to_string())) } }
        if l.contains("provided by '") { if let Some(j) = between(l, "provided by '", "'").and_then(id) { return Some((j, l.to_string())) } }
        if l.contains("Mixin apply for mod ") { if let Some(j) = between(l, "Mixin apply for mod ", " ").and_then(id) { return Some((j, l.to_string())) } }
        if l.contains("has failed to load correctly") { if let Some(j) = l.split('(').skip(1).filter_map(|p| p.split(')').next()).find_map(id) { return Some((j, l.to_string())) } }
    }
    for l in lines {
        let Some(t) = l.trim_start().strip_prefix("at ") else { continue };
        if let Some(j) = jars.iter().find(|j| l.contains(&format!("[{}:", j.file)) || t.starts_with(&format!("{}//", j.file))) { return Some((j, l.to_string())) }
        let Some((path, _)) = t.split_once('(') else { continue };
        let path = path.rsplit('/').next().unwrap_or(path);
        let Some((class, method)) = path.rsplit_once('.') else { continue };
        // Code a mod put into the game itself keeps the mod's id in its name.
        if let Some(j) = method.split('$').skip(1).find_map(id) { return Some((j, l.to_string())) }
        let class = class.replace('.', "/");
        if let Some(j) = jars.iter().find(|j| j.classes.contains(&class)) { return Some((j, l.to_string())) }
    }
    None
}

pub fn read(f: &Facts) -> Report {
    // A server that ran for days has old, harmless errors far above the one that matters.
    let from = if f.started { f.console.len().saturating_sub(250) } else { 0 };
    let console: Vec<&str> = f.console[from..].iter().map(String::as_str).collect();
    let report: Vec<&str> = f.report.lines().collect();
    let all: Vec<&str> = report.iter().chain(&console).copied().collect();
    let hit = |w: &[&str]| all.iter().find(|l| w.iter().any(|w| l.contains(w))).map(|l| l.trim().to_string());
    let say = |title: String, why: String, proof: Vec<String>, fixes: Vec<Fix>| Report { title, why, sure: true, proof, fixes, ..Default::default() };
    let name = |id: &str| f.jars.iter().find(|j| j.is(id)).map(|j| j.name.clone()).unwrap_or(id.to_string());

    // ---- this PC
    if let Some(l) = hit(&["There is not enough space on the disk", "No space left on device"]) {
        return say("The disk is full".into(), format!("The server could not save, because the drive it is on has {} MB left. Free some space, then start it again.", f.disk >> 20), vec![l], vec![again(), go("See old backups", "backups")]);
    }
    if let Some(l) = hit(&["Could not reserve enough space", "insufficient memory for the Java Runtime", "os::commit_memory", "unable to create native thread", "paging file is too small"]) {
        let less = (f.memory * 3 / 4 / 512 * 512).max(1024);
        let mut fixes = vec![again()];
        if less < f.memory { fixes.insert(0, fix(format!("Use {} and start", gb(less)), Act::Memory { mb: less })) }
        return say("This PC ran out of memory".into(), format!("The server may use {}, but Windows could not give it that much. Close other programs, or let the server use less.", gb(f.memory)), vec![l], fixes);
    }
    if let Some(l) = hit(&["java.lang.OutOfMemoryError", "GC overhead limit exceeded"]) {
        let more = ((f.memory + f.memory / 2) / 512 * 512).max(2048).min(f.total * 3 / 4 / 512 * 512);
        return if more > f.memory { say("The server ran out of memory".into(), format!("It may use {}, and that was not enough. If it keeps happening with more, a mod or plugin may be wasting memory.", gb(f.memory)), vec![l], vec![fix(format!("Use {} and start", gb(more)), Act::Memory { mb: more })]) }
        else { say("The server ran out of memory".into(), format!("It already uses {}, about as much as this PC can spare. Turn off some mods or plugins, or lower the view distance.", gb(f.memory)), vec![l], vec![go("Open game settings", "game"), again()]) };
    }

    // ---- Java and starting up
    if !f.started {
        if let Some(l) = hit(&["Unrecognized VM option", "Unrecognized option:", "Conflicting collector combinations", "Invalid maximum heap size", "Error: Could not find or load main class", "must be enabled via -XX:+UnlockExperimentalVMOptions"]) {
            if f.flags { return say("A Java option is wrong".into(), "Java refused the start options set for this server, so it never started.".into(), vec![l], vec![fix("Clear the Java options and start", Act::Flags { flags: String::new(), preset: String::new() }), go("Look at the options", "settings")]) }
            return say("The server's files are damaged".into(), "Java could not find the program to run. Put fresh copies in place with Settings, Software. Your world stays.".into(), vec![l], vec![go("Open settings", "settings")]);
        }
        let need = hit(&["class file version"]).filter(|l| l.contains("more recent version of the Java Runtime")).and_then(|l| Some((between(&l, "(class file version ", ".")?.parse::<u32>().ok()?.checked_sub(44)?, l.clone())))
            .or_else(|| all.iter().find(|l| l.contains(" requires ") && l.contains("(java)")).and_then(|l| Some((l.split_once("version ")?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?, l.trim().to_string()))));
        if let Some((need, l)) = need.filter(|n| n.0 > f.java) {
            let who = culprit(&all, &f.jars);
            let mut fixes = vec![];
            if let Some(j) = f.java_choices.iter().copied().filter(|j| *j >= need).min() { fixes.push(fix(format!("Use Java {j} and start"), Act::Java { major: j })) }
            if let Some((j, _)) = &who { fixes.push(off(j)) }
            if fixes.is_empty() { fixes.push(go("Open settings", "settings")) }
            return say(format!("It needs Java {need}"), format!("{} was made for Java {need} or newer, and this server runs on Java {}.", who.map(|w| w.0.name.clone()).unwrap_or("Something in it".into()), f.java), vec![l], fixes);
        }
        if let Some(l) = hit(&["Unsupported class file major version", "InaccessibleObjectException"]).filter(|_| f.java_picked) {
            return say("This Java is too new for it".into(), format!("The server was set to Java {}, which its software does not know yet.", f.java), vec![l], vec![fix("Use the usual Java and start", Act::Java { major: 0 })]);
        }
        if let Some(l) = hit(&["FAILED TO BIND TO PORT"]).or_else(|| if f.java_game { None } else { hit(&["Address already in use"]) }) {
            return say(format!("Port {} is taken", f.port), "Another program, maybe another server, already uses this server's port.".into(), vec![l], vec![fix(format!("Use port {} and start", f.free_port), Act::Port { port: f.free_port }), again()]);
        }
        if let Some(l) = hit(&["session.lock", "already locked (possibly by other Minecraft instance"]) {
            return say("The world is open somewhere else".into(), "Another server or Minecraft itself has this world open. Close it, then start again. If nothing is open, restart your PC.".into(), vec![l], vec![again()]);
        }

        // ---- mods that do not fit together
        let n = needs(&all);
        let what = f.jars.iter().find(|j| j.what == "mod").or(f.jars.first()).map(|j| j.what.clone()).unwrap_or("mod".into());
        let proof: Vec<String> = all.iter().filter(|l| l.contains(" requires ") || l.contains("Requested by:") || l.contains("Currently,")).map(|l| plain(l.trim())).take(6).collect();
        const BASE: [&str; 9] = ["minecraft", "forge", "neoforge", "fabricloader", "fabric-loader", "quilt_loader", "java", "fml", "javafml"];
        if let Some((by, base, _)) = n.iter().find(|x| BASE.contains(&x.1.as_str())) {
            let j = f.jars.iter().find(|j| j.is(by));
            let mut fixes = vec![];
            if base != "minecraft" && base != "java" { fixes.push(go("Update the mod loader", "settings")) }
            if let Some(j) = j { if !j.project.is_empty() { fixes.push(fix(format!("Get the right {} and start", j.name), Act::Update { what: j.what.clone(), project: j.project.clone() })) } fixes.push(off(j)) }
            if fixes.is_empty() { fixes.push(go("Open mods", "addons")) }
            return say(format!("{} is for another version", name(by)), if base == "minecraft" { "It was made for a different version of Minecraft than this server runs.".into() } else { "It needs a different version of the mod loader than this server has.".into() }, proof, fixes);
        }
        if !n.is_empty() {
            let mut ids: Vec<String> = n.iter().map(|x| x.1.clone()).collect(); ids.sort(); ids.dedup();
            let mut by: Vec<String> = n.iter().map(|x| x.0.clone()).collect(); by.sort(); by.dedup();
            let missing = n.iter().all(|x| x.2);
            let title = match (&by[..], missing) { ([b], true) => format!("{} is missing a mod it needs", name(b)), ([b], false) => format!("{} needs another version of a mod", name(b)), (_, true) => format!("{} mods are missing something they need", by.len()), _ => format!("{} mods need other versions", by.len()) };
            let list = ids.iter().map(|i| name(i)).collect::<Vec<_>>().join(", ");
            let files: Vec<String> = f.jars.iter().filter(|j| j.what == what && by.iter().any(|b| j.is(b))).map(|j| j.file.clone()).collect();
            let mut fixes = vec![];
            if ids.len() <= 10 { fixes.push(fix(if ids.len() == 1 { format!("Install {} and start", name(&ids[0])) } else { format!("Install all {} and start", ids.len()) }, Act::Add { what: what.clone(), ids })) }
            if !files.is_empty() { fixes.push(fix(if by.len() == 1 { format!("Turn off {} and start", name(&by[0])) } else { format!("Turn off those {} mods and start", by.len()) }, Act::Off { what, files })) }
            return say(title, if missing { format!("Not installed: {list}.") } else { format!("The wrong version is installed, or none: {list}.") }, proof, fixes);
        }
        if let Some(l) = all.iter().map(|l| plain(l)).find(|l| l.contains("Mod '") && l.contains(" is incompatible with ")) {
            let (a, b) = l.split_once(" is incompatible with ").unwrap();
            let pick = |t: &str| t.split('(').skip(1).filter_map(|p| p.split(')').next()).find_map(|i| f.jars.iter().find(|j| j.is(i)));
            let both: Vec<&Jar> = [pick(a), pick(b)].into_iter().flatten().collect();
            let title = if let [a, b] = both[..] { format!("{} and {} don't work together", a.name, b.name) } else { "Two mods don't work together".into() };
            let mut fixes: Vec<Fix> = both.iter().rev().map(|j| off(j)).collect();
            if fixes.is_empty() { fixes.push(go("Open mods", "addons")) }
            return say(title, "One of them says it can't run next to the other. Keep the one you like more.".into(), vec![l.trim().into()], fixes);
        }
        if let Some(l) = hit(&["Found duplicate mods", "Duplicate mods found", "DuplicateModsFoundException"]) {
            let mut twice = None;
            for (i, a) in f.jars.iter().enumerate() { if let Some(b) = f.jars[i + 1..].iter().find(|b| b.what == a.what && a.ids.iter().any(|x| b.is(x))) { twice = Some((a, b)); break } }
            if let Some((a, b)) = twice {
                return say(format!("{} is installed twice", a.name), "Two copies of one mod can't load together.".into(), vec![l], [b, a].iter().map(|j| fix(format!("Turn off {} and start", j.file), Act::Off { what: j.what.clone(), files: vec![j.file.clone()] })).collect());
            }
        }
        if let Some(l) = all.iter().find(|l| (l.contains("invalid dist DEDICATED_SERVER") || l.contains("in environment type SERVER")) || (l.contains("NoClassDefFoundError") && l.contains("net/minecraft/client/"))) {
            let l = l.trim().to_string();
            return if let Some((j, p)) = culprit(&all, &f.jars) { say(format!("{} is only for players", j.name), "It changes the game's screen, so it belongs in the players' own Minecraft and not on a server.".into(), vec![l, p], vec![off(j)]) }
            else { let mut r = say("A mod here is only for players".into(), "Something tried to use the game's screen, which a server does not have. Kiln could not tell which mod it was.".into(), vec![l], vec![]); recent(f, &mut r, "addons"); r };
        }
        if let Some(l) = hit(&["saved with newer version of minecraft", "saved in a newer version", "was last played in version"]) {
            return say("The world is from a newer Minecraft".into(), "Worlds can't go back to an older version. Change this server to the newer version, or restore a backup from before.".into(), vec![l], vec![go("Change the version", "settings"), go("Open backups", "backups")]);
        }
        if let Some(l) = all.iter().find(|l| l.contains("level.dat") && (l.contains("Exception") || l.contains("Failed") || l.contains("ERROR"))) {
            return say("The world's main file is damaged".into(), "level.dat could not be read. This can happen when a PC loses power while saving. A backup brings it back.".into(), vec![l.trim().into()], vec![go("Open backups", "backups"), again()]);
        }
        if let Some(l) = all.iter().find(|l| ["ParsingException", "MalformedJsonException", "JsonSyntaxException", "InvalidConfigurationException", "Failed loading config", "Failed to load config", "Couldn't parse config"].iter().any(|w| l.contains(w))) {
            let file = all.iter().filter(|l| l.contains("onfig")).find_map(|l| l.split(|c: char| c.is_whitespace() || "'\"()[]".contains(c)).map(|w| w.trim_end_matches([',', ':', '.'])).find(|w| [".toml", ".json", ".json5", ".yml", ".yaml"].iter().any(|x| w.ends_with(x) && w.len() > x.len())));
            let short = file.map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p).to_string());
            return Report { sure: short.is_some(), ..say(short.map(|p| format!("{p} has a mistake in it")).unwrap_or("A settings file has a mistake in it".into()), "A settings file could not be read. Correct it in Files. Or rename it, and the server makes a fresh one with the usual settings.".into(), vec![l.trim().into()], vec![go("Open files", "files"), again()]) };
        }
    }

    // ---- while playing
    if let Some(l) = hit(&["A single server tick took", "Watching Server", "ServerHangWatchdog"]) {
        let mut r = say("The server froze".into(), "One moment of the game took so long that the server shut itself down.".into(), vec![l], vec![]);
        if let Some((j, p)) = culprit(&all, &f.jars) { r.sure = false; r.why += &format!(" {} was busy at that time.", j.name); r.proof.push(p); r.fixes.push(off(j)) }
        r.fixes.insert(0, again());
        return r;
    }
    let field = |k: &str| report.iter().find_map(|l| l.trim().strip_prefix(k)).map(|v| v.trim().to_string());
    if let Some(d) = field("Description:").filter(|d| d.starts_with("Ticking") || d.contains("ticking")) {
        let thing = field("Entity Type:").or(field("Name:")).map(|t| t.split([' ', '/']).next().unwrap_or("").to_string()).filter(|t| !t.is_empty());
        let at = field("Entity's Exact location:").or(field("Block location:").or(field("Entity's Block location:")).and_then(|l| Some(between(&l, "World: (", ")")?.to_string())));
        let title = match &thing { Some(t) => format!("Something in the world breaks it: {t}"), None => "Something in the world breaks it".into() };
        let mut r = say(title, format!("The server crashed while moving it{}.", at.map(|a| format!(", at {a}")).unwrap_or_default()), vec![format!("Description: {d}")], vec![]);
        let owner = thing.as_deref().and_then(|t| t.split_once(':')).and_then(|(m, _)| f.jars.iter().find(|j| j.is(m)));
        if let Some((j, p)) = culprit(&report, &f.jars).or(owner.map(|j| (j, format!("It belongs to {}.", j.name)))) { r.why += &format!(" {} is part of it. Turning it off also removes its blocks and creatures, so Kiln backs up the world first.", j.name); r.proof.push(p); r.fixes.push(off(j)) }
        r.fixes.push(go("Open backups", "backups")); r.fixes.push(again());
        return r;
    }
    if f.report.contains("A fatal error has been detected by the Java Runtime Environment") {
        let at = report.iter().skip_while(|l| !l.contains("Problematic frame")).nth(1).map(|l| l.trim_start_matches('#').trim().to_string());
        let mut r = Report { sure: false, ..say("Java itself crashed".into(), "This is rarely the world's fault. Usual causes are special Java options, a mod with its own Windows files, or faulty memory in the PC.".into(), at.into_iter().collect(), vec![again()]) };
        if f.flags { r.fixes.insert(0, fix("Clear the Java options and start", Act::Flags { flags: String::new(), preset: String::new() })) }
        return r;
    }

    // ---- whatever the error itself points to
    let tail = &console[console.len().saturating_sub(200)..];
    let trace: &[&str] = if report.is_empty() { tail } else { &report };
    let error = trace.iter().find(|l| !l.trim_start().starts_with("at ") && (l.contains("Exception") || l.contains("Error:"))).map(|l| l.trim().to_string());
    if let Some((j, p)) = culprit(trace, &f.jars) {
        let mut fixes = vec![off(j)];
        if !j.project.is_empty() { fixes.push(fix(format!("Get the newest {} and start", j.name), Act::Update { what: j.what.clone(), project: j.project.clone() })) }
        fixes.push(again());
        let new = f.added.contains(&format!("{}/{}", j.what, j.file));
        return Report { sure: new && !report.is_empty(), ..say(format!("{} {} broke it", j.name, if new { "very likely" } else { "probably" }), format!("The error happened in its code{}.", if new { ", and it was added since the server last ran well" } else { "" }), error.into_iter().chain([p]).collect(), fixes) };
    }
    let mut r = Report { proof: error.into_iter().collect(), ..Default::default() };
    if f.changed.is_empty() {
        r.title = if f.started { "It stopped unexpectedly".into() } else { "It could not start".into() };
        r.why = format!("Kiln could not find the cause{}. The last lines of the console may help.", f.code.map(|c| format!(" (exit code {c})")).unwrap_or_default());
        if r.proof.is_empty() { r.proof = tail.iter().rev().filter(|l| !l.trim().is_empty()).take(4).map(|l| l.trim().to_string()).collect(); r.proof.reverse() }
        r.fixes = vec![again()];
    } else {
        r.title = "Something you changed may have broken it".into();
        r.why = "The error does not name a cause, but this is different from when the server last ran well.".into();
        recent(f, &mut r, "settings");
    }
    r
}
/// Offer to take back what is new, or at least say where to look.
fn recent(f: &Facts, r: &mut Report, tab: &str) {
    r.sure = false;
    let what = f.added.first().and_then(|a| a.split_once('/')).map(|a| a.0.to_string()).unwrap_or_default();
    let files: Vec<String> = f.added.iter().filter_map(|a| a.split_once('/')).filter(|a| a.0 == what).map(|a| a.1.to_string()).collect();
    if !files.is_empty() { r.fixes.push(fix(if files.len() == 1 { format!("Turn off the new {what} and start") } else { format!("Turn off the {} new {what}s and start", files.len()) }, Act::Off { what, files })) }
    else { r.fixes.push(go(if tab == "addons" { "Open mods" } else { "Open settings" }, tab)) }
    r.fixes.push(again());
}

// ---- from the engine ----------------------------------------------------------

fn newest(dir: &Path, after: u64, is: impl Fn(&str) -> bool) -> Option<String> {
    let f = fs::read_dir(dir).ok()?.flatten().filter(|f| is(&f.file_name().to_string_lossy()))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs(), f.path()))).filter(|f| f.0 >= after).max()?;
    let mut b = vec![];
    fs::File::open(f.1).ok()?.take(512 << 10).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
fn free_port(e: &Engine, s: &Server) -> u16 {
    let used: Vec<u16> = e.store.list().iter().map(|o| o.port).collect();
    (s.port.max(1024)..u16::MAX).step_by(if s.kind.udp() { 2 } else { 1 }).skip(1).find(|p| !used.contains(p) && if s.kind.udp() { UdpSocket::bind(("0.0.0.0", *p)).is_ok() } else { TcpListener::bind(("0.0.0.0", *p)).is_ok() }).unwrap_or(s.kind.default_port())
}
fn differences(old: &Shape, new: &Shape) -> (Vec<String>, Vec<String>) {
    let file = |a: &String| a.split_once('/').map(|x| x.1.to_string()).unwrap_or_default();
    let added: Vec<String> = new.addons.iter().filter(|a| !old.addons.contains(a)).cloned().collect();
    let mut c: Vec<String> = added.iter().map(|a| format!("Added {}", file(a))).chain(old.addons.iter().filter(|a| !new.addons.contains(a)).map(|a| format!("Removed or turned off {}", file(a)))).collect();
    if old.memory != new.memory { c.push(format!("Memory went from {} to {}", gb(old.memory), gb(new.memory))) }
    if old.java != new.java { c.push(format!("Java went from {} to {}", old.java, new.java)) }
    if old.software != new.software { c.push(format!("Software went from {} to {}", old.software, new.software)) }
    (c, added)
}

/// Called when a server ended by itself. False when nothing was wrong after all.
pub fn look(e: &Engine, id: &str, console: Vec<String>, since: u64, started: bool, code: Option<i32>) -> bool {
    let Ok(s) = e.store.get(id) else { return false };
    let dir = e.store.dir(id);
    let mut b = open(e, id);
    let shape = shape(e, &s);
    // Ten good minutes mean the setup itself is sound.
    if started && now().saturating_sub(since) >= 600 { b.good = Some(shape.clone()) }
    let (changed, added) = b.good.as_ref().map(|g| differences(g, &shape)).unwrap_or_default();
    let report = newest(&dir.join("crash-reports"), since, |n| n.ends_with(".txt")).or_else(|| newest(&dir, since, |n| n.starts_with("hs_err_pid"))).unwrap_or_default();
    let mut r = read(&Facts {
        console, report, started, code, jars: jars(e, &s), java: java_of(&s), java_picked: s.start.java > 0 && s.start.java != s.java, java_choices: java_choices(&s), memory: s.memory_mb, total: total_mb(), port: s.port, free_port: free_port(e, &s),
        flags: !s.start.java_flags.trim().is_empty() || !s.start.preset.is_empty(), disk: free_disk(&dir), java_game: s.kind.egg().family == crate::catalog::Family::Java, changed: changed.clone(), added,
    });
    // Some servers give up on starting without calling it an error.
    if code == Some(0) && !r.sure { return false }
    r.time = now();
    r.changed = changed.into_iter().take(12).collect();
    for l in &mut r.proof { *l = l.chars().take(300).collect() }
    b.past.push((r.time, r.title.clone()));
    let extra = b.past.len().saturating_sub(30);
    b.past.drain(..extra);
    r.times = b.past.iter().filter(|p| p.1 == r.title && r.time.saturating_sub(p.0) < 7 * 86400).count();
    b.report = Some(r);
    let _ = save(e, id, &b);
    true
}
/// It stopped the way it should, so this setup works.
pub fn went_well(e: &Engine, id: &str) { if let Ok(s) = e.store.get(id) { let mut b = open(e, id); b.good = Some(shape(e, &s)); let _ = save(e, id, &b); } }
/// It is up. After a fix, that means the fix worked.
pub fn is_up(e: &Engine, id: &str) { let mut b = open(e, id); if b.report.as_ref().is_some_and(|r| !r.tried.is_empty()) { b.report = None; let _ = save(e, id, &b); } }
pub fn sure_why(e: &Engine, id: &str) -> Option<String> { open(e, id).report.filter(|r| r.sure).map(|r| r.title) }

pub fn dismiss(e: &Engine, id: &str) -> Res<()> { e.store.get(id)?; let mut b = open(e, id); if b.report.take().is_none() { b.undo = None } save(e, id, &b)?; e.changed(id); Ok(()) }

/// Do the chosen fix, then start the server.
pub fn apply(e: &Arc<Engine>, id: &str, time: u64, n: usize) -> Res<()> {
    e.must_be_stopped(id)?;
    let r = open(e, id).report.filter(|r| r.time == time).ok_or("This was about an older crash. Look again.")?;
    let f = r.fixes.get(n).ok_or("That fix is gone.")?.clone();
    if matches!(f.act, Act::Go { .. }) { return Err("Open that tab to do this one yourself.".into()) }
    // A world loses the blocks of a mod that is gone, so keep a copy from before.
    if matches!(f.act, Act::Off { .. } | Act::Update { .. }) { backup::create_if_any(e, id, "before-change")? }
    let back = act(e, id, &f.act)?;
    let mut b = open(e, id);
    if back != Act::Start { b.undo = Some(Undo { label: f.label.trim_end_matches(" and start").into(), act: back }) }
    if let Some(r) = &mut b.report { r.tried = f.label }
    save(e, id, &b)?;
    e.changed(id);
    e.start(id)
}
/// Take the last fix back. A running server is saved, stopped and started again.
pub fn undo(e: &Arc<Engine>, id: &str) -> Res<()> {
    let u = open(e, id).undo.ok_or("There is nothing to undo.")?;
    let up = e.phase(id).is_up();
    if up {
        e.stop(id)?;
        let t = Instant::now();
        while e.phase(id).is_up() { if t.elapsed() > Duration::from_secs(120) { return Err("The server is taking too long to stop, so nothing was undone.".into()) } thread::sleep(Duration::from_millis(150)) }
    }
    act(e, id, &u.act)?;
    let mut b = open(e, id);
    b.undo = None;
    save(e, id, &b)?;
    e.changed(id);
    if up { e.start(id) } else { Ok(()) }
}

fn act(e: &Engine, id: &str, a: &Act) -> Res<Act> {
    let s = e.store.get(id)?;
    let start = |f: &dyn Fn(&mut crate::store::Startup)| { let mut n = s.start.clone(); f(&mut n); e.change(id, Change { start: Some(n), ..Default::default() }).map(|_| ()) };
    Ok(match a {
        Act::Off { what, files } => {
            let mut done = vec![];
            for f in files { if let Err(x) = addons::toggle(e, id, what, f) { for d in &done { let _ = addons::toggle(e, id, what, &format!("{d}.disabled")); } return Err(x) } done.push(f.clone()) }
            Act::On { what: what.clone(), files: done }
        }
        Act::On { what, files } => { for f in files { addons::toggle(e, id, what, &format!("{f}.disabled"))? } Act::Off { what: what.clone(), files: files.clone() } }
        Act::Add { what, ids } => swap(e, id, what, |jars| {
            for i in ids {
                if jars().iter().any(|j| j.is(i)) && ids.len() > 1 && !s.kind.egg().addons.is_empty() && added_now(e, id, what, i) { continue }
                let p = project(i)?;
                let before: HashSet<String> = jars().into_iter().map(|j| j.file).collect();
                addons::install(e, id, what, &p)?;
                // Ids are not owned by anyone, so make sure this really is the mod that was asked for.
                if !jars().iter().any(|j| j.is(i)) { return Err(format!("Kiln could not find the right download for \"{i}\". Search for it in Mods.")) }
                // An older copy Kiln did not install itself would now be there twice.
                for old in jars().iter().filter(|j| j.is(i) && before.contains(&j.file)) { if jars().iter().filter(|j| j.is(i)).count() > 1 { addons::toggle(e, id, what, &old.file)? } }
            }
            Ok(())
        })?,
        Act::Update { what, project } => swap(e, id, what, |_| addons::install(e, id, what, project).map(|_| ()))?,
        Act::Back { what, kept: names, off } => {
            let dir = folder(e, &s, what)?;
            for f in off { let _ = addons::toggle(e, id, what, f); }
            for f in names { fs::copy(kept(e, id).join(f), dir.join(f)).say("Could not bring the old file back")?; let _ = fs::remove_file(dir.join(format!("{f}.disabled"))); }
            // The same change must not be taken back twice.
            crate::mods::forget(e, id);
            Act::Start
        }
        Act::Java { major } => { let old = s.start.java; start(&|n| n.java = *major)?; Act::Java { major: old } }
        Act::Memory { mb } => { e.change(id, Change { memory_mb: Some(*mb), ..Default::default() })?; Act::Memory { mb: s.memory_mb } }
        Act::Port { port } => { e.change(id, Change { port: Some(*port), ..Default::default() })?; Act::Port { port: s.port } }
        Act::Flags { flags, preset } => { start(&|n| { n.java_flags = flags.clone(); n.preset = preset.clone() })?; Act::Flags { flags: s.start.java_flags.clone(), preset: s.start.preset.clone() } }
        Act::Start | Act::Go { .. } => Act::Start,
    })
}
/// A dependency may have come along with one installed a moment ago.
fn added_now(e: &Engine, id: &str, what: &str, mod_id: &str) -> bool { let Ok(s) = e.store.get(id) else { return false }; let had: HashSet<String> = fs::read_dir(kept(e, id)).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).collect(); jars(e, &s).iter().any(|j| j.what == what && j.is(mod_id) && !had.contains(&j.file)) }
fn folder(e: &Engine, s: &Server, what: &str) -> Res<PathBuf> { Ok(e.store.dir(&s.id).join(s.kind.egg().addons.iter().find(|a| a.what == what).ok_or("This kind of server cannot load add-ons.")?.dir)) }

/// Run an install with copies of every add-on kept, so it can be taken back exactly.
fn swap(e: &Engine, id: &str, what: &str, job: impl Fn(&dyn Fn() -> Vec<Jar>) -> Res<()>) -> Res<Act> {
    let s = e.store.get(id)?;
    let (dir, keep) = (folder(e, &s, what)?, kept(e, id));
    let here = || jars(e, &s).into_iter().filter(|j| j.what == what).collect::<Vec<Jar>>();
    let _ = fs::remove_dir_all(&keep);
    fs::create_dir_all(&keep).say("Could not make a folder for the old files")?;
    let before: Vec<String> = here().into_iter().map(|j| j.file).collect();
    // Hard links take no space and survive the original being replaced.
    for f in &before { if fs::hard_link(dir.join(f), keep.join(f)).is_err() { fs::copy(dir.join(f), keep.join(f)).say("Could not keep a copy of the old files")?; } }
    let r = job(&here);
    let after: Vec<String> = here().into_iter().map(|j| j.file).collect();
    let back = Act::Back { what: what.into(), kept: before.iter().filter(|f| !after.contains(f)).cloned().collect(), off: after.into_iter().filter(|f| !before.contains(f)).collect() };
    if let Err(x) = r { let _ = act(e, id, &back); return Err(x) }
    Ok(back)
}

/// Mods call each other by ids that often differ from their name on Modrinth.
pub fn project(id: &str) -> Res<String> {
    let slug = match id { "fabric" | "fabric-api-base" => "fabric-api", "cloth-config2" | "cloth_config" => "cloth-config", "architectury" => "architectury-api", "kotlinforforge" => "kotlin-for-forge", "yet_another_config_lib_v3" | "yet_another_config_lib" => "yacl", "cardinal-components-base" => "cardinal-components-api", "puzzleslib" => "puzzles-lib", "forgeconfigapiport" => "forge-config-api-port", "resourcefullib" => "resourceful-lib", "playeranimator" => "playeranimator", x => x };
    let ways = [slug.to_string(), slug.replace('_', "-")];
    for w in &ways { if let Ok(v) = sources::json(&format!("https://api.modrinth.com/v2/project/{w}"), &[]) { if let Some(i) = v["id"].as_str() { return Ok(i.into()) } } }
    Err(format!("Modrinth has no mod called \"{id}\". Search for it in Mods, or get it from its maker."))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jar(id: &str, name: &str, class: &str) -> Jar { Jar { what: "mod".into(), file: format!("{id}-1.jar"), name: name.into(), ids: vec![id.into()], classes: [class.to_string()].into(), ..Default::default() } }
    fn facts(text: &str) -> Facts { Facts { console: text.lines().map(String::from).collect(), java: 17, java_choices: vec![17, 21, 25], memory: 2048, total: 16384, port: 25565, free_port: 25566, java_game: true, jars: vec![jar("create", "Create", "com/simi/Train"), jar("sodium", "Sodium", "me/jelly/Sodium")], ..Default::default() } }
    fn check(f: Facts, title: &str, first: &str) { let r = read(&f); assert!(r.title.contains(title) && r.fixes[0].label.contains(first), "wanted {title:?} / {first:?}, got {r:#?}"); }

    #[test]
    fn known_failures_are_explained() {
        for (text, title, first) in [
            ("	 - Mod 'Create' (create) 6.0 requires any version of flywheel, which is missing!", "Create is missing a mod", "Install flywheel"),
            ("	 - Mod 'Create' (create) 6.0 requires version 0.90 or later of mod 'Fabric API' (fabric-api), but only the wrong version is present: 0.80!", "Create needs another version", "Install fabric-api"),
            ("	 - Mod 'Create' (create) 6.0 requires version 1.21.1 of 'Minecraft' (minecraft), but only the wrong version is present: 26.4.1!", "Create is for another version", "Turn off Create"),
            ("	 - Mod 'Create' (create) 6.0 requires version 21 or later of 'OpenJDK 64-Bit Server VM' (java), but only the wrong version is present: 17!", "needs Java 21", "Use Java 21"),
            ("	Mod ID: 'flywheel', Requested by: 'create', Expected range: '[1.0,)', Actual version: '[MISSING]'", "Create is missing a mod", "Install flywheel"),
            ("	Failure message: Mod §ecreate§r requires §6flywheel§r §o1.0 or above§r\n	§7Currently, §6flywheel§r§7 is §onot installed", "Create is missing a mod", "Install flywheel"),
            ("	 - Mod 'Create' (create) 6.0 is incompatible with any version of mod 'Sodium' (sodium), but a matching version is present: 1!", "Create and Sodium don't work", "Turn off Sodium"),
            ("java.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'sodium'!\nCaused by: java.lang.RuntimeException: Cannot load class net.minecraft.client.Foo in environment type SERVER", "Sodium is only for players", "Turn off Sodium"),
            ("Exception in thread \"main\" java.lang.UnsupportedClassVersionError: x/Main has been compiled by a more recent version of the Java Runtime (class file version 69.0), this version of the Java Runtime only recognizes class file versions up to 61.0", "needs Java 25", "Use Java 25"),
            ("[Server thread/WARN]: **** FAILED TO BIND TO PORT!", "Port 25565 is taken", "Use port 25566"),
            ("java.lang.OutOfMemoryError: Java heap space", "ran out of memory", "Use 3 GB"),
            ("Error occurred during initialization of VM\nCould not reserve enough space for 2097152KB object heap", "This PC ran out", "Use 1.5 GB"),
            ("java.lang.IllegalStateException: Failed to start\n	at com.simi.Train.go(Train.java:3) ~[create-1.jar:?]", "Create probably broke it", "Turn off Create"),
            ("java.lang.NullPointerException: x\n	at TRANSFORMER/minecraft@1.21/net.minecraft.world.Level.handler$zza000$sodium$draw(Level.java:9)", "Sodium probably", "Turn off Sodium"),
            ("hello", "It could not start", "Start again"), ("", "It could not start", "Start again"),
        ] { check(facts(text), title, first) }
    }
    #[test]
    fn doubts_are_not_hidden_and_old_lines_do_not_mislead() {
        assert!(!read(&facts("hello")).sure);
        let mut f = facts("[Server thread/WARN]: **** FAILED TO BIND TO PORT!");
        f.started = true;
        assert!(read(&f).title.starts_with("It stopped"), "a port problem cannot end a running server");
        let mut f = facts("x"); f.changed = vec!["Added a.jar".into()]; f.added = vec!["mod/a.jar".into()];
        let r = read(&f);
        assert!(!r.sure && r.fixes[0].act == Act::Off { what: "mod".into(), files: vec!["a.jar".into()] });
        let mut f = facts(""); f.flags = true; f.console = vec!["Unrecognized VM option 'UseFoo'".into()];
        check(f, "Java option is wrong", "Clear the Java options");
        let mut f = facts(""); f.started = true;
        f.report = "Description: Ticking entity\n\njava.lang.NullPointerException: x\n	at com.simi.Train.tick(Train.java:1)\n	Entity Type: create:train (com.simi.Train)\n	Entity's Exact location: 10.5, 64.0, -3.5".into();
        let r = read(&f);
        assert!(r.title.contains("create:train") && r.why.contains("10.5, 64.0") && r.fixes[0].label.contains("Turn off Create"), "{r:#?}");
    }
}
