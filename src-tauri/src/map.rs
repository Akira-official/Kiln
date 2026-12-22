//! The world map: pictures from above for the flat map, and shapes for the 3D view.
//! It only ever reads a world. What it works out is kept in `maps`, so the next look is quick.
use crate::{blocks::{self, mat, Tint}, run::Engine, store::{check_id, now, prop}, world::{unpack, Cells, Chunk, Region, Tag, KNOWN}, Res, Say};
use serde_json::{json, Value};
use std::{collections::{HashMap, VecDeque}, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc, Mutex, RwLock}, time::{Duration, Instant, UNIX_EPOCH}};

const EDGE: usize = 512;
const NONE: i16 = i16::MIN;
type Spot = (String, [f64; 3], Instant);
type Shelf = VecDeque<((PathBuf, i32, i32), u32, Option<Arc<Chunk>>)>;
/// Held while a world is read or drawn, and alone while everything known about blocks is let go. Chunks from before are then worthless.
static INSIDE: RwLock<()> = RwLock::new(());
static AGE: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
pub struct Maps {
    /// One region at a time, whichever server it is for, so a big map never takes over the PC.
    work: Mutex<()>,
    shelf: Mutex<Shelf>,
    tops: Mutex<VecDeque<(PathBuf, u64, Arc<Top>)>>,
    /// Where people are right now, by server: name, then world and place.
    spots: Mutex<HashMap<String, (HashMap<String, Spot>, Instant)>>,
    /// When the map last asked a server to save, and whether it has yet to answer.
    saving: Mutex<HashMap<String, (Instant, bool)>>,
    growing: Mutex<HashMap<String, Grow>>,
}

/// Land being made around the start. `undo` lets go of the part being worked on.
#[derive(Default)]
struct Grow { world: String, done: usize, of: usize, free: Option<bool>, undo: String, stop: bool, seen: Option<Instant> }

// ---- which worlds a server has ---------------------------------------------------

pub struct Dim { pub key: String, pub name: String, pub region: PathBuf, roof: bool, dark: bool }
fn regions(dir: &Path) -> Vec<(i32, i32, u64)> {
    fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| {
        let n = f.file_name().into_string().ok()?;
        let mut p = n.strip_prefix("r.")?.strip_suffix(".mca")?.split('.');
        let (x, z) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        // Asked of the file itself: Windows keeps an old time in the folder's list while a server holds the file open.
        let m = fs::metadata(f.path()).ok()?;
        // Minecraft's own edge is at 30 million blocks.
        if m.len() <= 8192 || p.next().is_some() || !(-60_000..60_000).contains(&x) || !(-60_000..60_000).contains(&z) { return None }
        Some((x, z, m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64))
    }).collect()
}
pub(crate) fn level(dir: &Path) -> String { prop(dir, "level-name").filter(|l| !l.is_empty() && !l.contains("..") && !l.contains(':') && !l.starts_with(['/', '\\'])).unwrap_or_else(|| "world".into()) }
/// Minecraft 26.1 moved every world into `dimensions`, and Paper used to keep three folders side by side.
pub fn dims(dir: &Path) -> Vec<Dim> {
    let lv = level(dir);
    // Servers for plugins can be told to keep their worlds in a folder of their own.
    let own = fs::read_to_string(dir.join("bukkit.yml")).ok().and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("world-container:").map(|v| v.trim().trim_matches(['"', '\'']).trim_start_matches("./").to_string()))).filter(|v| !v.is_empty() && !v.contains("..") && !v.contains(':') && !v.starts_with(['/', '\\'])).map(|v| dir.join(v)).filter(|d| d.is_dir());
    let dir = own.as_deref().unwrap_or(dir);
    let w = dir.join(&lv);
    let mut out: Vec<Dim> = vec![];
    let mut add = |key: &str, name: &str, spots: Vec<PathBuf>| {
        if let Some(region) = spots.into_iter().find(|p| !regions(p).is_empty()) { if !out.iter().any(|d| d.region == region || d.key == key) { out.push(Dim { key: key.into(), name: name.into(), roof: key.contains("nether"), dark: key.contains("the_end"), region }) } }
    };
    let new = w.join("dimensions");
    add("minecraft:overworld", "Overworld", vec![new.join("minecraft/overworld/region"), w.join("region")]);
    add("minecraft:the_nether", "Nether", vec![new.join("minecraft/the_nether/region"), w.join("DIM-1/region"), dir.join(format!("{lv}_nether/DIM-1/region")), dir.join(format!("{lv}_nether/region"))]);
    add("minecraft:the_end", "End", vec![new.join("minecraft/the_end/region"), w.join("DIM1/region"), dir.join(format!("{lv}_the_end/DIM1/region")), dir.join(format!("{lv}_the_end/region"))]);
    fn more(at: &Path, key: String, deep: u8, found: &mut Vec<(String, PathBuf)>) {
        for f in fs::read_dir(at).into_iter().flatten().flatten().filter(|f| f.path().is_dir()) {
            let n = f.file_name().to_string_lossy().to_string();
            if n == "region" { if !key.is_empty() { found.push((key.clone(), f.path())) } } else if deep < 5 && !matches!(n.as_str(), "data" | "entities" | "poi") { more(&f.path(), if key.is_empty() { n } else if deep == 1 { format!("{key}:{n}") } else { format!("{key}/{n}") }, deep + 1, found) }
        }
    }
    let mut found = vec![];
    more(&new, String::new(), 0, &mut found);
    // Worlds added by plugins sit beside the main one.
    for f in fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.path().join("level.dat").is_file()) { let n = f.file_name().to_string_lossy().to_string(); if n != lv && !n.starts_with(&format!("{lv}_")) { for p in ["region", "DIM-1/region", "DIM1/region"] { found.push((format!("folder:{n}{}", if p == "DIM-1/region" { "/nether" } else if p == "DIM1/region" { "/the_end" } else { "" }), f.path().join(p))) } } }
    found.sort();
    for (key, p) in found.into_iter().take(40) { let name = nice(key.rsplit([':', '/']).next().unwrap_or(&key)); add(&key, &name, vec![p]) }
    out
}
pub fn nice(n: &str) -> String { let n = n.rsplit(':').next().unwrap_or(n).replace('_', " "); let mut c = n.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
fn dim(e: &Engine, id: &str, key: &str) -> Res<Dim> { e.store.get(id)?; dims(&e.store.dir(id)).into_iter().find(|d| d.key == key).ok_or_else(|| "That world is not there any more.".into()) }

/// Where new players appear.
pub(crate) fn start(w: &Path) -> Option<[i64; 3]> {
    let raw = unpack(&fs::read(w.join("level.dat")).ok()?, 32 << 20)?;
    let t = Tag::read(&raw)?;
    let d = t.get("Data")?;
    if let Some(s) = d.get("spawn") { let p = s.get("pos")?.ints(); return (p.len() == 3).then(|| [p[0] as i64, p[1] as i64, p[2] as i64]) }
    Some([d.get("SpawnX")?.int()?, d.get("SpawnY")?.int()?, d.get("SpawnZ")?.int()?])
}

/// Everything the map needs to start: worlds, their pieces, the spawn and the players.
pub fn view(e: &Engine, id: &str) -> Res<Value> {
    e.store.get(id)?;
    let dir = e.store.dir(id);
    let w = dir.join(level(&dir));
    if let Some(g) = e.maps.growing.lock().unwrap().get_mut(id) { g.seen = Some(Instant::now()) }
    let list: Vec<Value> = dims(&dir).iter().map(|d| json!({ "key": d.key, "name": d.name, "roof": d.roof, "dark": d.dark, "regions": regions(&d.region) })).collect();
    let spawn = start(&w).map(|p| json!(p));
    Ok(json!({ "worlds": list, "spawn": spawn, "players": players(e, id, &dir, &w), "growing": e.maps.growing.lock().unwrap().get(id).map(|g| json!({ "world": g.world, "done": g.done, "of": g.of, "stopping": g.stop })) }))
}
fn online(e: &Engine, id: &str) -> Vec<Value> { e.store.get(id).ok().and_then(|s| e.view(&s)["players"].as_array().cloned()).unwrap_or_default() }
fn players(e: &Engine, id: &str, dir: &Path, w: &Path) -> Vec<Value> {
    let names: HashMap<String, String> = fs::read(dir.join("usercache.json")).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default().iter().filter_map(|u| Some((u["uuid"].as_str()?.to_lowercase(), u["name"].as_str()?.to_string()))).collect();
    let on = online(e, id);
    let on = |n: &str| on.iter().any(|p| p == n);
    let spots = e.maps.spots.lock().unwrap();
    let live = spots.get(id).map(|s| &s.0);
    let mut out: Vec<Value> = live.into_iter().flatten().filter(|(n, s)| on(n) && s.2.elapsed() < Duration::from_secs(20)).map(|(n, s)| json!({ "name": n, "world": s.0, "at": s.1, "on": true, "live": true })).collect();
    let mut files: Vec<_> = ["players/data", "playerdata"].iter().flat_map(|p| fs::read_dir(w.join(p)).into_iter().flatten().flatten()).filter(|f| f.path().extension().is_some_and(|x| x == "dat")).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    files.sort_by(|a, b| b.cmp(a));
    for (when, f) in files.into_iter().take(60) {
        let Some(name) = f.file_stem().and_then(|s| names.get(&s.to_string_lossy().to_lowercase())) else { continue };
        if out.iter().any(|p| p["name"] == **name) { continue }
        let Some(raw) = fs::read(&f).ok().and_then(|b| unpack(&b, 32 << 20)) else { continue };
        let Some(t) = Tag::read(&raw) else { continue };
        let at: Vec<f64> = t.get("Pos").or(t.get("pos")).map(|p| p.list().iter().filter_map(Tag::float).collect()).unwrap_or_default();
        if at.len() != 3 || at.iter().any(|v| !v.is_finite()) { continue }
        let world = match t.get("Dimension").or(t.get("dimension")) { Some(Tag::Str(s)) => String::from_utf8_lossy(s).to_string(), Some(t) => match t.int() { Some(-1) => "minecraft:the_nether", Some(1) => "minecraft:the_end", _ => "minecraft:overworld" }.into(), None => "minecraft:overworld".into() };
        out.push(json!({ "name": name, "world": world, "at": at, "on": on(name), "live": false, "seen": when.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }));
    }
    out
}

/// Ask the running server where everyone is. Its answers are kept out of the console.
pub fn ask(e: &Engine, id: &str) -> Res<()> {
    if e.phase(id) != crate::run::Phase::Running { return Ok(()) }
    let nobody = online(e, id).is_empty();
    // New land reaches the disk only every few minutes by itself. While somebody watches the map, once a minute is kinder.
    if e.store.get(id)?.kind.can_hold_saves() {
        let all = e.maps.saving.lock().unwrap();
        let due = all.get(id).is_none_or(|s| !nobody && s.0.elapsed() > Duration::from_secs(60));
        drop(all);
        if due { save(e, id)? }
    }
    if nobody { return Ok(()) }
    { let mut s = e.maps.spots.lock().unwrap(); let s = s.entry(id.into()).or_insert_with(|| (HashMap::new(), Instant::now())); s.1 = Instant::now(); }
    e.send(id, "execute as @a run data get entity @s Dimension")?;
    e.send(id, "execute as @a run data get entity @s Pos")
}
/// Never while something else has the server busy, such as a backup that needs the files left alone.
pub(crate) fn save(e: &Engine, id: &str) -> Res<()> {
    let mut all = e.maps.saving.lock().unwrap();
    if e.is_busy(id) || all.get(id).is_some_and(|s| s.1 && s.0.elapsed() < Duration::from_secs(60)) { return Ok(()) }
    all.insert(id.into(), (Instant::now(), true));
    drop(all);
    e.send(id, "save-all")
}

/// Squares of 16 by 16 chunks around a corner point, nearest ring first. Ring r holds 8r - 4 of them.
fn ring(r: i32) -> Vec<(i32, i32)> { (-r..r).flat_map(|z| (-r..r).map(move |x| (x, z))).filter(|(x, z)| r == 1 || *x == -r || *x == r - 1 || *z == -r || *z == r - 1).collect() }
const ROOM: u64 = 5 << 30;

/// Has Minecraft make land around the start, or around a place, a square of 16 by 16 chunks at a time, by holding it loaded until it is on the disk.
/// `rings` is how far to go: 1 makes 512 blocks across, 2 makes 1024. With 0 it goes on for as long as somebody has the map open.
pub fn grow(e: &Arc<Engine>, id: &str, world: &str, place: Option<[i32; 2]>, rings: u32) -> Res<()> {
    if rings > 8 { return Err("That is too much at once.".into()) }
    if e.phase(id) != crate::run::Phase::Running { return Err("Start the server first.".into()) }
    let d = dim(e, id, world)?;
    if world.starts_with("folder:") || !world.contains(':') || !world.bytes().all(|b| b.is_ascii_alphanumeric() || b":_-./".contains(&b)) { return Err("Minecraft can only do this in its own worlds.".into()) }
    let dir = e.store.dir(id);
    let at = if let Some([x, z]) = place { [x as i64, 0, z as i64] } else if world == "minecraft:overworld" { start(&dir.join(level(&dir))).unwrap_or_default() } else { [0; 3] };
    if at[0].abs() > 29_000_000 || at[2].abs() > 29_000_000 { return Err("That is too close to the edge of the world.".into()) }
    if crate::run::free_disk(&dir) < ROOM { return Err("There is less than 5 GB free on this drive, so Kiln will not make more land.".into()) }
    let of = (rings as usize * 2).pow(2) * 256;
    {
        let mut g = e.maps.growing.lock().unwrap();
        if g.contains_key(id) { return Err("It is already making land.".into()) }
        g.insert(id.into(), Grow { world: world.into(), of, seen: Some(Instant::now()), ..Default::default() });
    }
    let end = |x: &str| -> Res<()> { e.maps.growing.lock().unwrap().remove(id); Err(x.into()) };
    // Places somebody chose to keep loaded must stay so, and letting go of ours could undo them.
    if e.send(id, &format!("execute in {world} run forceload query")).is_err() { return end("The server did not take the command.") }
    let from = Instant::now();
    let free = loop {
        if let Some(f) = e.maps.growing.lock().unwrap().get(id).and_then(|g| g.free) { break f }
        if from.elapsed() > Duration::from_secs(12) { return end("The server did not answer. This needs Minecraft 1.13.1 or newer.") }
        std::thread::sleep(Duration::from_millis(40));
    };
    if !free { return end("This world already keeps some places loaded, and Kiln will not touch those. Explore to fill in the map.") }
    let (e, id, world) = (e.clone(), id.to_string(), world.to_string());
    std::thread::spawn(move || {
        quietly();
        let (cx, cz) = ((at[0] >> 4) as i32, (at[2] >> 4) as i32);
        let note = e.store.home.join("maps").join(&id).join("letgo.txt");
        let up = || e.phase(&id) == crate::run::Phase::Running;
        // Asked to stop, or endless with nobody looking at the map any more.
        let enough = || e.maps.growing.lock().unwrap().get(&id).is_none_or(|g| g.stop || (rings == 0 && g.seen.is_some_and(|s| s.elapsed() > Duration::from_secs(90))));
        // Endless still has an end: a square of 32,000 blocks.
        for (n, (x, z)) in (1..=if rings == 0 { 63 } else { rings as i32 }).flat_map(ring).map(|(x, z)| (cx + x * 16, cz + z * 16)).enumerate() {
            if enough() || !up() || crate::run::free_disk(&d.region) < ROOM { break }
            let mut left: Vec<(i32, i32)> = (0..256).map(|i| (x + i % 16, z + i / 16)).collect();
            let look = |left: &mut Vec<(i32, i32)>| {
                let _in = INSIDE.read().unwrap_or_else(|p| p.into_inner());
                let mut open: HashMap<(i32, i32), Option<Region>> = HashMap::new();
                left.retain(|(x, z)| open.entry((x >> 5, z >> 5)).or_insert_with(|| Region::open(&d.region, x >> 5, z >> 5)).as_mut().and_then(|r| r.chunk(((z & 31) * 32 + (x & 31)) as usize)).is_none());
                if let Some(g) = e.maps.growing.lock().unwrap().get_mut(&id) { g.done = n * 256 + 256 - left.len() }
            };
            look(&mut left);
            if left.is_empty() { continue }
            let area = format!("{} {} {} {}", x * 16, z * 16, x * 16 + 255, z * 16 + 255);
            let undo = format!("execute in {world} run forceload remove {area}");
            // Written down first, so that a crash cannot leave the area loaded for good.
            let _ = fs::create_dir_all(note.parent().unwrap());
            if fs::write(&note, &undo).is_err() || !up() { break }
            if let Some(g) = e.maps.growing.lock().unwrap().get_mut(&id) { g.undo = undo.clone() }
            if e.send(&id, &format!("execute in {world} run forceload add {area}")).is_err() { break }
            let from = Instant::now();
            let before = left.len();
            while up() && !left.is_empty() && from.elapsed() < Duration::from_secs(150) {
                std::thread::sleep(Duration::from_millis(if cfg!(debug_assertions) { 300 } else { 2500 }));
                let _ = save(&e, &id);
                look(&mut left);
            }
            if !up() { break }
            if e.send(&id, &undo).is_ok() { let _ = fs::remove_file(&note); }
            if let Some(g) = e.maps.growing.lock().unwrap().get_mut(&id) { g.undo.clear() }
            // Nothing at all came of it, such as past a world's edge. The next square would only be the same.
            if left.len() == before { break }
        }
        // Its last answers are still on their way to the console.
        std::thread::sleep(Duration::from_millis(400));
        e.maps.growing.lock().unwrap().remove(&id);
        e.emit("map", json!({ "id": id }));
    });
    Ok(())
}
/// Makes no more land after the square being worked on is let go.
pub fn halt(e: &Engine, id: &str) { if let Some(g) = e.maps.growing.lock().unwrap().get_mut(id) { g.stop = true } }
/// Before a server stops: areas held for the map must not stay loaded next time.
pub fn let_go(e: &Engine, id: &str) {
    let undo = e.maps.growing.lock().unwrap().get(id).map(|g| g.undo.clone()).unwrap_or_default();
    if !undo.is_empty() && e.send(id, &undo).is_ok() { let _ = fs::remove_file(e.store.home.join("maps").join(id).join("letgo.txt")); }
}
/// After a start: finish what a crash cut short.
pub fn woke(e: &Engine, id: &str) {
    let f = e.store.home.join("maps").join(id).join("letgo.txt");
    if let Ok(c) = fs::read_to_string(&f) { if !c.starts_with("execute in ") || !c.contains(" run forceload remove ") || e.send(id, &c).is_ok() { let _ = fs::remove_file(f); } }
}

/// A backup waits here until a save the map asked for is done, so that it never mistakes that one for its own.
pub fn settle(e: &Engine, id: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end && e.maps.saving.lock().unwrap().get(id).is_some_and(|s| s.1) && e.phase(id).is_up() { std::thread::sleep(Duration::from_millis(30)) }
    if let Some(s) = e.maps.saving.lock().unwrap().get_mut(id) { s.1 = false }
}
/// True for a line that answers something the map asked.
pub fn heard(e: &Engine, id: &str, line: &str) -> bool {
    if line.contains("force load") { if let Some(g) = e.maps.growing.lock().unwrap().get_mut(id) {
        if g.free.is_none() && line.contains("found in") { g.free = Some(line.contains("No force loaded")) }
        return true
    } }
    if let Some(s) = e.maps.saving.lock().unwrap().get_mut(id).filter(|s| s.1) {
        if s.0.elapsed() > Duration::from_secs(60) { s.1 = false }
        else if line.ends_with("Saved the game") { s.1 = false; return true }
        else if line.contains("Saving the game (this may take a moment") { return true }
    }
    let mut all = e.maps.spots.lock().unwrap();
    let Some((spots, asked)) = all.get_mut(id) else { return false };
    if asked.elapsed() > Duration::from_secs(12) { return false }
    let Some((who, what)) = line.split_once(" has the following entity data: ") else { return line.ends_with("No entity was found") };
    let Some(who) = who.rsplit(' ').next().filter(|w| !w.is_empty() && w.len() <= 40) else { return false };
    if let Some(w) = what.strip_prefix('"').and_then(|w| w.strip_suffix('"')) { spots.entry(who.into()).or_insert_with(|| (String::new(), [f64::NAN; 3], Instant::now() - Duration::from_secs(60))).0 = w.into(); return true }
    let n: Vec<f64> = what.trim_start_matches('[').trim_end_matches(']').split(", ").filter_map(|n| n.trim_end_matches('d').parse().ok()).filter(|n: &f64| n.is_finite()).collect();
    if !what.starts_with('[') || n.len() != 3 { return false }
    let s = spots.entry(who.into()).or_insert_with(|| ("minecraft:overworld".into(), [0.0; 3], Instant::now()));
    (s.1, s.2) = ([n[0], n[1], n[2]], Instant::now());
    true
}

// ---- seen from above -------------------------------------------------------------

/// The top of every column in one region, before light and biome colours, so only changed chunks need work.
pub struct Top { stamps: Vec<u32>, rgb: Vec<u8>, kind: Vec<u8>, high: Vec<i16>, deep: Vec<u8>, tints: Vec<u8> }
impl Top {
    fn new() -> Top { Top { stamps: vec![0; 1024], rgb: vec![0; EDGE * EDGE * 3], kind: vec![0; EDGE * EDGE], high: vec![NONE; EDGE * EDGE], deep: vec![0; EDGE * EDGE], tints: vec![0; 128 * 128 * 9] } }
    fn save(&self, f: &Path) -> Option<()> {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(b"KM2").ok()?;
        for s in &self.stamps { z.write_all(&s.to_le_bytes()).ok()? }
        for p in [&self.rgb, &self.kind, &self.deep, &self.tints] { z.write_all(p).ok()? }
        z.write_all(&self.high.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<_>>()).ok()?;
        fs::create_dir_all(f.parent()?).ok()?;
        crate::store::write_safely(f, &z.finish().ok()?).ok()
    }
    fn load(f: &Path) -> Option<Top> {
        let mut b = vec![];
        flate2::read::ZlibDecoder::new(fs::File::open(f).ok()?).take(16 << 20).read_to_end(&mut b).ok()?;
        let mut t = Top::new();
        if b.len() != 3 + 4096 + EDGE * EDGE * 7 + t.tints.len() || &b[..3] != b"KM2" { return None }
        let mut r = &b[3..];
        for s in &mut t.stamps { let mut x = [0; 4]; r.read_exact(&mut x).ok()?; *s = u32::from_le_bytes(x) }
        for p in [&mut t.rgb, &mut t.kind, &mut t.deep, &mut t.tints] { r.read_exact(p).ok()? }
        for (h, c) in t.high.iter_mut().zip(r.chunks_exact(2)) { *h = i16::from_le_bytes([c[0], c[1]]) }
        Some(t)
    }
}
struct Slab { rgb: [[u8; 3]; 256], kind: [u8; 256], high: [i16; 256], deep: [u8; 256], tints: [[u8; 9]; 16] }
/// Look down on one chunk. Under a roof, like the Nether's, start below it.
fn from_above(c: &Chunk, roof: bool) -> Slab {
    let known = KNOWN.read().unwrap();
    let mut o = Slab { rgb: [[0; 3]; 256], kind: [0; 256], high: [NONE; 256], deep: [0; 256], tints: std::array::from_fn(|i| { let b = blocks::biome(&c.biomes[i]); std::array::from_fn(|k| b[k / 3][k % 3]) }) };
    let tops: Vec<_> = c.sections.iter().rev().filter(|s| !(roof && s.y >= 8) && !matches!(s.cells, Cells::One(n) if known.looks[n as usize].air)).collect();
    for i in 0..256 {
        let (mut under, mut depth, mut water, mut over) = (roof, 0u32, NONE, None::<([u8; 3], u8, f32)>);
        'down: for s in &tops {
            for y in (0..16usize).rev() {
                let n = match &s.cells { Cells::One(n) => *n, Cells::Many(c) => c[y << 8 | i] };
                let l = &known.looks[n as usize];
                if under { if l.solid { continue } under = false }
                if l.air { continue }
                let h = (s.y * 16 + y as i32) as i16;
                if l.wet { if water == NONE { water = h } depth += 1; if l.only_water() || l.plant() { if depth > 60 { o.high[i] = h; break 'down } continue } }
                let k = match l.tint { Tint::Grass => 1, Tint::Leaf => 2, _ => 0 };
                if l.plant() || l.mat == mat::GLASS || l.boxes.first().is_some_and(|b| l.boxes.len() == 1 && (b[3] - b[0] < 5 || b[5] - b[2] < 5)) {
                    // Small things colour the ground they stand on.
                    if over.is_none() && l.tint == Tint::No { over = Some((l.rgb, k, if l.mat == mat::PLANT { 0.35 } else { 0.55 })) }
                    continue;
                }
                o.rgb[i] = l.rgb; o.kind[i] = k; o.high[i] = h;
                if let Some((c, _, t)) = over { if water == NONE { let base = if k == 0 { l.rgb } else { let t = &o.tints[i / 64 * 4 + i % 16 / 4]; let a = (k as usize - 1) * 3; [t[a], t[a + 1], t[a + 2]] }; for j in 0..3 { o.rgb[i][j] = (base[j] as f32 * (1.0 - t) + c[j] as f32 * t) as u8 } o.kind[i] = 0 } }
                break 'down;
            }
        }
        if water != NONE { o.deep[i] = depth.clamp(1, 255) as u8; o.high[i] = water }
    }
    o
}
fn quietly() { unsafe { use windows_sys::Win32::System::Threading::*; SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); } }
fn cache_file(e: &Engine, id: &str, d: &Dim, x: i32, z: i32) -> PathBuf {
    let safe: String = d.key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let mark = d.region.to_string_lossy().bytes().fold(5381u32, |a, b| a.wrapping_mul(33) ^ b as u32);
    e.store.home.join("maps").join(id).join(format!("{safe}-{mark:08x}")).join(format!("{x}.{z}.map"))
}
fn top(e: &Engine, id: &str, d: &Dim, x: i32, z: i32) -> Res<Arc<Top>> {
    check_id(id)?;
    let gone = "That part of the world has not been made yet.";
    let stamp = fs::metadata(d.region.join(format!("r.{x}.{z}.mca"))).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).ok_or(gone)?.as_millis() as u64;
    let f = cache_file(e, id, d, x, z);
    let ready = |e: &Engine| { let mut t = e.maps.tops.lock().unwrap(); let i = t.iter().position(|t| t.0 == f && t.1 == stamp)?; let x = t.remove(i)?; let a = x.2.clone(); t.push_back(x); Some(a) };
    if let Some(t) = ready(e) { return Ok(t) }
    let _one = e.maps.work.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(t) = ready(e) { return Ok(t) }
    let r = Region::open(&d.region, x, z).ok_or(gone)?;
    let mut t = Top::load(&f).unwrap_or_else(Top::new);
    let new: Vec<(usize, u32)> = (0..1024).map(|i| (i, r.stamp(i))).filter(|(i, s)| t.stamps[*i] != *s).collect();
    if !new.is_empty() {
        let n = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            for _ in 0..n {
                let (tx, new, next) = (tx.clone(), &new, &next);
                s.spawn(move || {
                    quietly();
                    let Some(mut r) = Region::open(&d.region, x, z) else { return };
                    while let Some(&(i, st)) = new.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let c = if st == 0 { None } else { r.chunk(i) };
                        if tx.send((i, st, c.map(|c| from_above(&c, d.roof)))).is_err() { return }
                    }
                });
            }
            drop(tx);
            for (i, st, c) in rx {
                t.stamps[i] = st;
                let (cx, cz) = (i % 32, i / 32);
                // A chunk that could not be read keeps what was known about it.
                let Some(c) = c else { if st == 0 { for k in 0..256 { t.high[(cz * 16 + k / 16) * EDGE + cx * 16 + k % 16] = NONE } } continue };
                for k in 0..256 { let p = (cz * 16 + k / 16) * EDGE + cx * 16 + k % 16; t.rgb[p * 3..p * 3 + 3].copy_from_slice(&c.rgb[k]); t.kind[p] = c.kind[k]; t.high[p] = c.high[k]; t.deep[p] = c.deep[k] }
                for k in 0..16 { let p = (cz * 4 + k / 4) * 128 + cx * 4 + k % 4; t.tints[p * 9..p * 9 + 9].copy_from_slice(&c.tints[k]) }
            }
        });
        t.save(&f);
    }
    let t = Arc::new(t);
    let mut all = e.maps.tops.lock().unwrap();
    all.retain(|t| t.0 != f);
    all.push_back((f, stamp, t.clone()));
    // About 2 MB each.
    while all.len() > 24 { all.pop_front(); }
    Ok(t)
}
/// Soften the edges between biomes: the average of a small patch around each spot.
fn soften(src: &[u8], w: usize, used: &dyn Fn(usize) -> bool) -> Vec<f32> {
    let mut o = vec![0f32; w * w * 9];
    for z in 0..w { for x in 0..w {
        let (mut sum, mut n) = ([0f32; 9], 0f32);
        for dz in z.saturating_sub(2)..(z + 3).min(w) { for dx in x.saturating_sub(2)..(x + 3).min(w) { let p = dz * w + dx; if used(p) { n += 1.0; for k in 0..9 { sum[k] += src[p * 9 + k] as f32 } } } }
        if n > 0.0 { for k in 0..9 { o[(z * w + x) * 9 + k] = sum[k] / n } }
    } }
    o
}
fn tint_at(soft: &[f32], w: usize, x: f32, z: f32, kind: usize) -> [f32; 3] {
    let (x, z) = ((x / 4.0 - 0.5).clamp(0.0, w as f32 - 1.001), (z / 4.0 - 0.5).clamp(0.0, w as f32 - 1.001));
    let (ix, iz) = (x as usize, z as usize);
    let (fx, fz) = (x - ix as f32, z - iz as f32);
    std::array::from_fn(|k| { let g = |x: usize, z: usize| soft[(z * w + x) * 9 + kind * 3 + k]; let v = [(g(ix, iz), (1.0 - fx) * (1.0 - fz)), (g(ix + 1, iz), fx * (1.0 - fz)), (g(ix, iz + 1), (1.0 - fx) * fz), (g(ix + 1, iz + 1), fx * fz)]; let n: f32 = v.iter().filter(|v| v.0 > 0.0).map(|v| v.1).sum(); if n == 0.0 { 120.0 } else { v.iter().map(|v| v.0 * v.1).sum::<f32>() / n } })
}
/// Four bytes a block, or a smaller picture with one for every 4 or 16 blocks. `lit` adds the shade of slopes.
fn paint(t: &Top, step: usize, lit: bool) -> Vec<u8> {
    let soft = soften(&t.tints, 128, &|p| t.high[(p / 128 * 4) * EDGE + p % 128 * 4] != NONE);
    let mut full = vec![0u8; EDGE * EDGE * 4];
    for z in 0..EDGE { for x in 0..EDGE {
        let p = z * EDGE + x;
        let h = t.high[p];
        if h == NONE { continue }
        let mut c: [f32; 3] = match t.kind[p] { 0 => std::array::from_fn(|k| t.rgb[p * 3 + k] as f32), k => tint_at(&soft, 128, x as f32 + 0.5, z as f32 + 0.5, k as usize - 1).map(|c| c * if k == 2 { 0.8 } else { 0.86 }) };
        let near = |a: usize| { let n = t.high[a]; if n == NONE { h } else { n } };
        if t.deep[p] > 0 {
            let (w, d) = (tint_at(&soft, 128, x as f32 + 0.5, z as f32 + 0.5, 2), t.deep[p] as f32);
            let (a, dim) = (0.5 + 0.42 * (1.0 - (-d / 7.0).exp()), 1.0 - 0.42 * (1.0 - (-d / 16.0).exp()));
            for k in 0..3 { c[k] = (c[k] * (1.0 - a) * 0.8 + w[k] * a) * dim }
        } else if lit {
            let dz = if z > 0 { h - near(p - EDGE) } else { near(p + EDGE) - h } as f32;
            let dx = if x > 0 { h - near(p - 1) } else { near(p + 1) - h } as f32;
            let s = 1.0 + ((dz * 0.6 + dx * 0.4) * 0.11).clamp(-0.3, 0.2);
            // The same tiny grain on every block, so large flat places are not one dead colour.
            let g = 1.0 + (((x.wrapping_mul(73_856_093) ^ z.wrapping_mul(19_349_663)) >> 4 & 15) as f32 / 15.0 - 0.5) * 0.045;
            for c in &mut c { *c *= s * g }
        }
        for k in 0..3 { full[p * 4 + k] = c[k].clamp(0.0, 255.0) as u8 }
        full[p * 4 + 3] = 255;
    } }
    if step == 1 { return full }
    let w = EDGE / step;
    let mut o = vec![0u8; w * w * 4];
    for z in 0..w { for x in 0..w {
        let (mut s, mut n) = ([0u32; 3], 0u32);
        for dz in 0..step { for dx in 0..step { let p = ((z * step + dz) * EDGE + x * step + dx) * 4; if full[p + 3] > 0 { n += 1; for k in 0..3 { s[k] += full[p + k] as u32 } } } }
        if n > 0 { for k in 0..3 { o[(z * w + x) * 4 + k] = (s[k] / n) as u8 } o[(z * w + x) * 4 + 3] = (n * 255 / (step * step) as u32) as u8 }
    } }
    o
}
pub fn tile(e: &Engine, id: &str, key: &str, x: i32, z: i32, step: usize) -> Res<Vec<u8>> {
    let _in = INSIDE.read().unwrap_or_else(|p| p.into_inner());
    if ![1, 4, 16].contains(&step) { return Err("Unknown size.".into()) }
    Ok(paint(&*top(e, id, &dim(e, id, key)?, x, z)?, step, true))
}
/// The land far away in the 3D view: 128 by 128 colours, then as many heights.
pub fn far(e: &Engine, id: &str, key: &str, x: i32, z: i32) -> Res<Vec<u8>> {
    let _in = INSIDE.read().unwrap_or_else(|p| p.into_inner());
    let t = top(e, id, &dim(e, id, key)?, x, z)?;
    let mut o = paint(&t, 4, false);
    for z in 0..128 { for x in 0..128 {
        let mut h: Vec<i16> = (0..16).map(|i| t.high[(z * 4 + i / 4) * EDGE + x * 4 + i % 4]).filter(|h| *h != NONE).collect();
        h.sort_unstable();
        o.extend(h.get(h.len() / 2).copied().unwrap_or(NONE).to_le_bytes());
    } }
    Ok(o)
}

// ---- one place -------------------------------------------------------------------

fn chunk(e: &Engine, d: &Dim, open: &mut Option<((i32, i32), Option<Region>)>, x: i32, z: i32) -> Option<Arc<Chunk>> {
    let at = (x >> 5, z >> 5);
    if open.as_ref().is_none_or(|o| o.0 != at) { *open = Some((at, Region::open(&d.region, at.0, at.1))) }
    let r = open.as_mut()?.1.as_mut()?;
    let i = ((z & 31) * 32 + (x & 31)) as usize;
    // A chunk read before the last clearing out does not count.
    let st = r.stamp(i).wrapping_add(AGE.load(SeqCst).wrapping_mul(0x9e37_79b9));
    let key = (d.region.clone(), x, z);
    { let mut s = e.maps.shelf.lock().unwrap(); if let Some(p) = s.iter().position(|c| c.0 == key && c.1 == st) { let c = s.remove(p).unwrap(); let out = c.2.clone(); s.push_back(c); return out } }
    let c = r.chunk(i).map(Arc::new);
    let mut s = e.maps.shelf.lock().unwrap();
    s.retain(|c| c.0 != key);
    s.push_back((key, st, c.clone()));
    while s.len() > 260 { s.pop_front(); }
    c
}
/// What is at one spot, seen from above.
pub fn spot(e: &Engine, id: &str, key: &str, x: i32, z: i32) -> Res<Value> {
    let _in = INSIDE.read().unwrap_or_else(|p| p.into_inner());
    let d = dim(e, id, key)?;
    let Some(c) = chunk(e, &d, &mut None, x >> 4, z >> 4) else { return Ok(Value::Null) };
    let (known, i) = (KNOWN.read().unwrap(), ((z & 15) << 4 | (x & 15)) as usize);
    let mut under = d.roof;
    for s in c.sections.iter().rev().filter(|s| !(d.roof && s.y >= 8)) { for y in (0..16usize).rev() {
        let l = &known.looks[match &s.cells { Cells::One(n) => *n, Cells::Many(c) => c[y << 8 | i] } as usize];
        if under { if l.solid { continue } under = false }
        if !l.air && !l.name.ends_with("grass") { return Ok(json!({ "block": nice(&l.name), "y": s.y * 16 + y as i32, "biome": nice(&c.biomes[((z & 15) / 4 * 4 + (x & 15) / 4) as usize]) })) }
    } }
    Ok(Value::Null)
}
/// Forget what is only needed while someone looks at a map.
pub fn rest(e: &Engine) {
    e.maps.shelf.lock().unwrap().clear(); e.maps.tops.lock().unwrap().clear(); e.maps.spots.lock().unwrap().clear();
    // Blocks and pictures go too, unless something is still being drawn. Then the next map to close takes them along.
    if let Ok(_alone) = INSIDE.try_write() {
        crate::world::forget_blocks();
        crate::paint::drop_all();
        AGE.fetch_add(1, SeqCst);
    }
}
/// Kept pictures of servers that are gone.
pub fn forget(e: &Engine, id: &str) {
    if check_id(id).is_err() { return }
    rest(e);
    e.maps.saving.lock().unwrap().remove(id);
    e.maps.spots.lock().unwrap().remove(id);
    let _ = fs::remove_dir_all(e.store.home.join("maps").join(id));
}
pub fn tidy(e: &Engine) { for f in fs::read_dir(e.store.home.join("maps")).into_iter().flatten().flatten() { if e.store.get(&f.file_name().to_string_lossy()).is_err() && f.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 86400) { let _ = fs::remove_dir_all(f.path()); } } }

/// A picture of the map, saved where the owner will look for it.
pub fn keep_picture(e: &Engine, id: &str, png: &[u8], pictures: &Path) -> Res<PathBuf> {
    if !png.starts_with(b"\x89PNG\r\n") || png.len() > 64 << 20 { return Err("That is not a picture.".into()) }
    let name: String = e.store.get(id)?.name.chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    let dir = pictures.join("Kiln");
    fs::create_dir_all(&dir).say("Could not make the folder")?;
    let f = dir.join(format!("{} {}.png", if name.trim().is_empty() { "World" } else { name.trim() }, now()));
    fs::write(&f, png).say("Could not save the picture")?;
    Ok(f)
}

// ---- 3D --------------------------------------------------------------------------

const PATCH: usize = 32;
const PAD: usize = 16;
const WIDE: usize = PATCH + PAD * 2;
/// Which way each side looks, then its two edges, all in the order the page's shader uses.
const SIDES: [([i32; 3], [i32; 3], [i32; 3]); 6] = [([1, 0, 0], [0, 0, -1], [0, 1, 0]), ([-1, 0, 0], [0, 0, 1], [0, 1, 0]), ([0, 1, 0], [1, 0, 0], [0, 0, -1]), ([0, -1, 0], [1, 0, 0], [0, 0, 1]), ([0, 0, 1], [1, 0, 0], [0, 1, 0]), ([0, 0, -1], [-1, 0, 0], [0, 1, 0])];

/// The visible sides of a 32 by 32 patch, 16 bytes each, or 32 for slanted ones. Only what daylight can reach is drawn, which leaves out
/// the caves under everyone's feet and keeps the rest true to the block.
pub fn patch(e: &Engine, id: &str, key: &str, px: i32, pz: i32) -> Res<Vec<u8>> {
    let _in = INSIDE.read().unwrap_or_else(|p| p.into_inner());
    if px.abs() > 1_000_000 || pz.abs() > 1_000_000 { return Err("Too far away.".into()) }
    let d = dim(e, id, key)?;
    quietly();
    let mut open = None;
    let chunks: Vec<Option<Arc<Chunk>>> = (0..16).map(|i| chunk(e, &d, &mut open, px * 2 - 1 + i % 4, pz * 2 - 1 + i / 4)).collect();
    if [5, 6, 9, 10].iter().all(|i| chunks[*i].is_none()) { return Ok(vec![0; 16]) }
    let known = KNOWN.read().unwrap();
    let looks = &known.looks;
    // Find how high and how low this patch goes.
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    let mut ground = vec![i32::MIN; WIDE * WIDE];
    for (ci, c) in chunks.iter().enumerate() { let Some(c) = c else { continue }; for i in 0..256 {
        let mut under = d.roof;
        'down: for s in c.sections.iter().rev().filter(|s| !(d.roof && s.y >= 8)) {
            if let Cells::One(n) = s.cells { if looks[n as usize].air { under = false; continue } }
            for y in (0..16usize).rev() {
                let l = &looks[match &s.cells { Cells::One(n) => *n, Cells::Many(c) => c[y << 8 | i] } as usize];
                if under { if l.solid { continue } under = false }
                if l.air { continue }
                let h = s.y * 16 + y as i32;
                hi = hi.max(h);
                if l.solid { ground[(ci / 4 * 16 + i / 16) * WIDE + ci % 4 * 16 + i % 16] = h; lo = lo.min(h); break 'down }
            }
        }
    } }
    if hi == i32::MIN { return Ok(vec![0; 16]) }
    let lo = lo.min(hi) - 17;
    let hi = hi + 2;
    // Heights are kept in 14 bits. Very few worlds are this tall.
    let lo = lo.max(hi - 1000);
    let tall = (hi - lo) as usize;
    let size = WIDE * WIDE;
    // Every cell of the volume. Where nothing was ever made, a wall of nothing: it is never drawn and lets no light in.
    const VOID: u16 = u16::MAX;
    let mut cells = vec![VOID; size * tall];
    let air = looks.iter().position(|l| l.air).unwrap_or(0) as u16;
    for (ci, c) in chunks.iter().enumerate() { let Some(c) = c else { continue }; let (ox, oz) = (ci % 4 * 16, ci / 4 * 16);
        for y in 0..tall { let wy = lo + y as i32; let s = c.sections.iter().find(|s| s.y == wy >> 4 && !(d.roof && s.y >= 8)); for z in 0..16 { let at = y * size + (oz + z) * WIDE + ox; match s.map(|s| &s.cells) { None => cells[at..at + 16].fill(air), Some(Cells::One(n)) => cells[at..at + 16].fill(*n), Some(Cells::Many(c)) => { let f = ((wy & 15) as usize) << 8 | z << 4; cells[at..at + 16].copy_from_slice(&c[f..f + 16]) } } } }
        // Lift the lid off the Nether.
        if d.roof { for i in 0..256 { let col = (oz + i / 16) * WIDE + ox + i % 16; for y in (0..tall).rev() { let n = cells[y * size + col]; if looks[n as usize].solid { cells[y * size + col] = air } else { break } } } }
    }
    let info: Vec<(bool, bool, bool, u8)> = looks.iter().map(|l| (l.solid, l.air, l.wet, l.glow)).collect();
    let solid = |c: u16| c == VOID || info[c as usize].0;
    // Daylight falls straight down, then spreads and fades. Lamps do the same on their own.
    let mut sky = vec![0u8; cells.len()];
    let mut lamp = vec![0u8; cells.len()];
    let mut wave: Vec<Vec<u32>> = vec![vec![]; 16];
    for col in 0..size { let mut v = 15u8; for y in (0..tall).rev() { let at = y * size + col; let c = cells[at]; if solid(c) { break } if info[c as usize].2 { if y & 1 == 0 { v = v.saturating_sub(1).max(1) } } else if looks[c as usize].mat == mat::LEAVES { v = v.saturating_sub(2).max(2) } sky[at] = v; } }
    let step = |at: usize, k: usize| -> Option<usize> { let (x, z, y) = (at % WIDE, at / WIDE % WIDE, at / size); match k { 0 => (x + 1 < WIDE).then(|| at + 1), 1 => (x > 0).then(|| at - 1), 2 => (y + 1 < tall).then(|| at + size), 3 => (y > 0).then(|| at - size), 4 => (z + 1 < WIDE).then(|| at + WIDE), _ => (z > 0).then(|| at - WIDE) } };
    for at in 0..cells.len() { let v = sky[at]; if v > 1 && (0..6).filter(|k| *k != 2).any(|k| step(at, k).is_some_and(|n| sky[n] + 1 < v && !solid(cells[n]))) { wave[v as usize].push(at as u32) } }
    let flood = |light: &mut Vec<u8>, wave: &mut Vec<Vec<u32>>| for v in (2..16u8).rev() { let mut i = 0; while i < wave[v as usize].len() { let at = wave[v as usize][i] as usize; i += 1; if light[at] != v { continue } for k in 0..6 { if let Some(n) = step(at, k) { if light[n] + 1 < v && !solid(cells[n]) { light[n] = v - 1; wave[v as usize - 1].push(n as u32) } } } } };
    flood(&mut sky, &mut wave);
    for w in &mut wave { w.clear() }
    for (at, c) in cells.iter().enumerate() { if *c != VOID && info[*c as usize].3 > 0 { let g = info[*c as usize].3; lamp[at] = g; wave[g as usize].push(at as u32) } }
    // Glowstone is solid, yet its own light still leaves it.
    flood(&mut lamp, &mut wave);

    let mut raw = vec![0u8; 16 * 16 * 9];
    let mut used = [false; 256];
    for (ci, c) in chunks.iter().enumerate() { if let Some(c) = c { for k in 0..16 { let p = (ci / 4 * 4 + k / 4) * 16 + ci % 4 * 4 + k % 4; used[p] = true; let b = blocks::biome(&c.biomes[k]); for j in 0..9 { raw[p * 9 + j] = b[j / 3][j % 3] } } } }
    let soft = soften(&raw, 16, &|p| used[p]);
    let tint: Vec<[[u8; 3]; 3]> = (0..PATCH * PATCH).map(|i| std::array::from_fn(|k| tint_at(&soft, 16, (i % PATCH + PAD) as f32 + 0.5, (i / PATCH + PAD) as f32 + 0.5, k).map(|c| c as u8 & !3 | 2))).collect();

    // Solid sides, clear ones, and plants, which the window draws on their own.
    let mut out: [Vec<u8>; 3] = [Vec::with_capacity(1 << 17), vec![], vec![]];
    let mut put = |clear: usize, p: [i32; 3], w: i32, h: i32, dir: u32, m: u8, light: u8, day: u8, rgb: [u8; 3], ao: u8, skin: u32| {
        let o = &mut out[clear];
        o.extend((p[0] as u32 | (p[2] as u32) << 10 | (w as u32) << 20 | (h as u32) << 26).to_le_bytes());
        o.extend((p[1] as u32 | dir << 14 | (m as u32) << 18 | (light as u32) << 22 | (day as u32) << 26).to_le_bytes());
        o.extend([rgb[0], rgb[1], rgb[2], ao]);
        o.extend(skin.to_le_bytes());
    };
    let mut slanted: Vec<u8> = vec![];
    // Whole block sides of one look are joined into larger ones afterwards.
    let mut flat: [Vec<u16>; 6] = std::array::from_fn(|_| vec![0u16; tall * PATCH * PATCH]);
    let mut kinds: Vec<(u8, u8, u8, [u8; 3], u32)> = vec![(0, 0, 0, [0; 3], 0)];
    let mut known: HashMap<(u8, u8, u8, [u8; 3], u32), u16> = HashMap::new();
    for y in 1..tall - 1 { for z in 0..PATCH { for x in 0..PATCH {
        let at = y * size + (z + PAD) * WIDE + x + PAD;
        let c = cells[at];
        if c == VOID || info[c as usize].1 { continue }
        let near: [usize; 6] = [at + 1, at - 1, at + size, at - size, at + WIDE, at - WIDE];
        if solid(c) && near.iter().enumerate().all(|(k, n)| solid(cells[*n]) && (cells[*n] != VOID || k == 2 || k == 3)) { continue }
        let l = &looks[c as usize];
        let t = tint[z * PATCH + x];
        let base = [x as i32 * 16, y as i32 * 16, z as i32 * 16];
        if l.wet {
            let above = cells[near[2]];
            let top = if above != VOID && info[above as usize].2 { 16 } else { 14 };
            for (k, n) in near.iter().enumerate() { let nc = cells[*n]; if nc == VOID && k != 2 && k != 3 { let (p, w, h) = side(base, [0, 0, 0, 16, top, 16], k); put(1, p, w, h, k as u32, mat::WATER, lamp[at], sky[at].max(6), t[2], 0, 0); continue }
                if k == 3 || nc == VOID || info[nc as usize].2 || (info[nc as usize].0 && !(k == 2 && top == 14)) || (k == 2 && top == 16) || sky[*n].max(lamp[*n]) == 0 { continue }
                let (p, w, h) = side(base, [0, 0, 0, 16, top, 16], k); put(1, p, w, h, k as u32, mat::WATER, lamp[*n], sky[*n], t[2], 0, 0) }
        }
        if l.boxes.is_empty() { continue }
        let rgb = match l.tint { Tint::Grass => t[0].map(|c| (c as u32 * 66 / 100) as u8), Tint::Leaf => t[1].map(|c| (c as u32 * 82 / 100) as u8), _ => match l.tone { Some(c) => c.map(|c| (c as u32 * if l.mat == mat::LEAVES { 82 } else { 66 } / 100) as u8), None => l.rgb } };
        // How dark each corner of a side is, from the blocks that crowd it.
        let corner = |k: usize| -> u8 {
            let (nrm, u, v) = SIDES[k];
            let hit = |a: i32, b: i32| { let d: [i32; 3] = std::array::from_fn(|i| nrm[i] + u[i] * a + v[i] * b); let q = at as i64 + d[0] as i64 + d[1] as i64 * size as i64 + d[2] as i64 * WIDE as i64; let c = cells[q as usize]; c != VOID && (info[c as usize].0 || looks[c as usize].mat == mat::LEAVES) };
            let mut ao = 0;
            for (i, (a, b)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() { let (s, t) = (hit(a, 0), hit(0, b)); ao |= (if s && t { 3 } else { s as u8 + t as u8 + hit(a, b) as u8 }) << (i * 2) }
            ao
        };
        if l.cross > 0 || (l.plant() && l.quads.is_empty()) { if sky[at].max(lamp[at]) == 0 { continue } let h = if l.cross > 0 { 16 } else { l.boxes[0][4] as i32 }; for (dir, p) in [(6, [0, 0, 0]), (7, [16, 0, 0]), (8, [16, 0, 16]), (9, [0, 0, 16])] { put(2, [base[0] + p[0], base[1], base[2] + p[2]], 16, h, dir, l.mat, lamp[at].max(l.glow), sky[at], rgb, 0, l.cross) } continue }
        // The exact sides of the block, with the game's own pictures on them.
        if !l.quads.is_empty() {
            for q in &l.quads {
                let k = q.dir as usize;
                let (nc, n) = if q.edge { (cells[near[k]], near[k]) } else { (c, at) };
                if q.edge && nc != VOID && (solid(nc) || (q.full && nc == c && l.quads.iter().any(|o| o.full && o.dir == q.dir ^ 1)) || (l.mat == mat::LEAVES && looks[nc as usize].mat == mat::LEAVES)) { continue }
                let cut = q.edge && k != 3 && k != 2 && nc == VOID;
                if !cut && sky[n].max(lamp[n]) == 0 { continue }
                let clear = q.clear || l.mat == mat::GLASS;
                let m = if clear { mat::GLASS } else if l.mat == mat::TURF && k == 2 { mat::ROUGH } else { l.mat };
                let col = if l.mat == mat::TURF && k == 3 { [134, 96, 67] } else { rgb };
                let (glow, day) = (lamp[n].max(l.glow), if cut { 11 } else { sky[n] });
                if !q.small {
                    let p: [i32; 3] = std::array::from_fn(|i| (base[i] as f32 + q.p[i]).round().max(0.) as i32);
                    let o = &mut slanted;
                    o.extend((p[0] as u32 | (p[2] as u32) << 10 | (q.shown[0] as u32) << 20 | (q.shown[1] as u32) << 26).to_le_bytes());
                    o.extend((p[1] as u32 | (q.dir.min(5) as u32) << 14 | (m as u32) << 18 | (glow as u32) << 22 | (day as u32) << 26).to_le_bytes());
                    o.extend([col[0], col[1], col[2], 0]); o.extend(q.skin.to_le_bytes());
                    for v in q.u.iter().chain(&q.v) { o.extend(((v * 256.) as i16).to_le_bytes()) }
                    o.extend((0..3).fold(0u32, |w, i| w | (((base[i] as f32 + q.p[i] - p[i] as f32) * 32.).round().clamp(-511., 511.) as i32 as u32 & 1023) << (i * 10)).to_le_bytes());
                    continue;
                }
                let mut ao = 0;
                if q.full { ao = corner(k) }
                if q.full && ao == 0 && !clear && kinds.len() < 65000 { let key = (m, glow, day, col, q.skin); flat[k][(y * PATCH + z) * PATCH + x] = *known.entry(key).or_insert_with(|| { kinds.push(key); kinds.len() as u16 - 1 }); continue }
                let (w, h) = ((q.u[0] + q.u[1] + q.u[2]).abs().round() as i32, (q.v[0] + q.v[1] + q.v[2]).abs().round() as i32);
                put(clear as usize, std::array::from_fn(|i| base[i] + q.p[i].round() as i32), w, h, k as u32, m, glow, day, col, ao, q.skin);
            }
            continue;
        }
        let whole = l.boxes.len() == 1 && l.boxes[0] == [0, 0, 0, 16, 16, 16];
        for b in &l.boxes { for k in 0..6 {
            // A side in the middle of the block looks at its own cell, one at the edge at its neighbour.
            let edge = match k { 0 => b[3] == 16, 1 => b[0] == 0, 2 => b[4] == 16, 3 => b[1] == 0, 4 => b[5] == 16, _ => b[2] == 0 };
            let (nc, n) = if edge { (cells[near[k]], near[k]) } else { (c, at) };
            if edge && ((solid(nc) && nc != VOID) || (whole && nc == c && l.mat != mat::PLAIN) || (l.mat == mat::LEAVES && nc != VOID && looks[nc as usize].mat == mat::LEAVES)) { continue }
            // Where the world ends, its cut edge is shown, or you would look in under the ground.
            let cut = edge && k != 3 && k != 2 && nc == VOID;
            if !cut && sky[n].max(lamp[n]) == 0 && !(k == 2 && !edge) { continue }
            let ao = if whole { corner(k) } else { 0 };
            let (p, w, h) = side(base, *b, k);
            // Only the sides of grass blocks need the brown part, and only the top is purely green.
            let m = if l.mat == mat::TURF && k == 2 { mat::ROUGH } else { l.mat };
            let c = if l.mat == mat::TURF && k == 3 { [134, 96, 67] } else { rgb };
            let glow = lamp[n].max(l.glow); let day = if cut { 11 } else { sky[n] };
            if whole && ao == 0 && m != mat::GLASS && kinds.len() < 65000 { let key = (m, glow, day, c, 0); flat[k][(y * PATCH + z) * PATCH + x] = *known.entry(key).or_insert_with(|| { kinds.push(key); kinds.len() as u16 - 1 }); continue }
            put((m == mat::GLASS) as usize, p, w, h, k as u32, m, glow, day, c, ao, 0);
        } }
    } } }
    const P: usize = PATCH;
    for (k, f) in flat.iter_mut().enumerate() {
        // Steps in the list for: across, along, and from slice to slice.
        let (du, dv, ds, nv, ns) = match k { 0 | 1 => (P, P * P, 1, tall, P), 2 | 3 => (1, P, P * P, P, tall), _ => (1, P * P, P, tall, P) };
        for s in 0..ns { for v in 0..nv { let mut u = 0; while u < P {
            let at = s * ds + v * dv + u * du; let id = f[at];
            if id == 0 { u += 1; continue }
            let mut w = 1; while u + w < P && f[at + w * du] == id { w += 1 }
            let mut h = 1; while v + h < nv && h < 32 && (0..w).all(|i| f[at + h * dv + i * du] == id) { h += 1 }
            for j in 0..h { for i in 0..w { f[at + j * dv + i * du] = 0 } }
            let (w, h, s, v, u16_) = (w as i32, h as i32, s as i32 * 16, v as i32 * 16, u as i32 * 16);
            let p = match k { 0 => [s + 16, v, u16_ + w * 16], 1 => [s, v, u16_], 2 => [u16_, s + 16, v + h * 16], 3 => [u16_, s, v], 4 => [u16_, v, s + 16], _ => [u16_ + w * 16, v, s] };
            let (m, glow, day, c, skin) = kinds[id as usize];
            put(0, p, w, h, k as u32 + 10, m, glow, day, c, 0, skin);
            u += w as usize;
        } } }
    }
    let more = std::mem::take(&mut out[2]); out[0].extend(more);
    let mut o = Vec::with_capacity(16 + out[0].len() + out[1].len() + slanted.len());
    for v in [(out[0].len() / 16) as i32, (out[1].len() / 16) as i32, lo, (slanted.len() / 32) as i32] { o.extend(v.to_le_bytes()) }
    o.extend(&out[0]); o.extend(&out[1]); o.extend(&slanted);
    Ok(o)
}
/// Where a side of a box starts, and how wide and high it is, in sixteenths.
fn side(b: [i32; 3], c: blocks::Cuboid, k: usize) -> ([i32; 3], i32, i32) {
    let [x0, y0, z0, x1, y1, z1] = c.map(|v| v as i32);
    let (p, w, h) = match k { 0 => ([x1, y0, z1], z1 - z0, y1 - y0), 1 => ([x0, y0, z0], z1 - z0, y1 - y0), 2 => ([x0, y1, z1], x1 - x0, z1 - z0), 3 => ([x0, y0, z0], x1 - x0, z1 - z0), 4 => ([x0, y0, z1], x1 - x0, y1 - y0), _ => ([x1, y0, z0], x1 - x0, y1 - y0) };
    ([b[0] + p[0], b[1] + p[1], b[2] + p[2]], w, h)
}
