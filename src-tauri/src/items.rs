//! What items are called and what they look like. Names come from the server's own files and its mods, pictures from the copy of
//! the game already on this PC. Kiln ships none of them. Without the game, items show their first letter.
use crate::{paint::{self, Sheet}, run::Engine, Res};
use serde_json::{json, Map, Value};
use std::{collections::{HashMap, HashSet}, fs, io::Read, path::{Path, PathBuf}, sync::{Arc, Mutex}};

type Zip = zip::ZipArchive<std::io::BufReader<fs::File>>;
fn zip(p: &Path) -> Option<Zip> { zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(p).ok()?)).ok() }
fn read(z: &mut Zip, name: &str) -> Option<Vec<u8>> { let mut b = vec![]; z.by_name(name).ok()?.take(8 << 20).read_to_end(&mut b).ok()?; Some(b) }
fn parse(z: &mut Zip, name: &str) -> Option<Value> { serde_json::from_slice(&read(z, name)?).ok() }

pub fn data_url(kind: &str, b: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = format!("data:image/{kind};base64,");
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for (i, s) in [18, 12, 6, 0].iter().enumerate() { out.push(if i > c.len() { '=' } else { ABC[(n >> s & 63) as usize] as char }) }
    }
    out
}

// ---- names ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Book { words: HashMap<String, String>, pub items: Vec<(String, String)>, /// Which file holds the pictures of a mod.
    from: HashMap<String, PathBuf>, game: Option<PathBuf> }
impl Book {
    pub fn word(&self, key: &str) -> Option<&str> { self.words.get(key).map(String::as_str) }
    /// The name of something Minecraft calls `minecraft:oak_log`.
    pub fn name(&self, sort: &[&str], id: &str) -> String {
        let (ns, n) = id.split_once(':').unwrap_or(("minecraft", id));
        sort.iter().find_map(|k| self.word(&format!("{k}.{ns}.{}", n.replace('/', ".")))).map(String::from).unwrap_or_else(|| crate::map::nice(n))
    }
}
static BOOK: Mutex<Option<(String, Arc<Book>)>> = Mutex::new(None);

fn jars(dir: &Path, deep: u8, out: &mut Vec<PathBuf>) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() { let p = f.path(); if p.is_dir() { if deep > 0 { jars(&p, deep - 1, out) } } else if p.extension().is_some_and(|x| x == "jar") { out.push(p) } }
}
/// Blocks that exist only in the world, never in a hand.
fn no_item(n: &str) -> bool {
    ["water", "lava", "fire", "soul_fire", "air", "cave_air", "void_air", "piston_head", "moving_piston", "frosted_ice", "bubble_column", "end_portal", "nether_portal", "end_gateway", "tripwire", "redstone_wire", "sweet_berry_bush", "cocoa", "carrots", "potatoes", "beetroots", "powder_snow", "tall_seagrass", "torchflower_crop", "pitcher_crop", "bamboo_sapling", "melon_stem", "pumpkin_stem", "set_spawn"].contains(&n)
        || n.starts_with("potted_") || n.starts_with("attached_") || n.contains("wall_torch") || n.ends_with("_wall_sign") || n.ends_with("_wall_hanging_sign") || n.ends_with("_wall_banner") || n.ends_with("_wall_fan") || n.ends_with("_wall_head") || n.ends_with("_wall_skull") || n.ends_with("candle_cake") || n.ends_with("_cauldron") || ["kelp_plant", "cave_vines", "cave_vines_plant", "twisting_vines_plant", "weeping_vines_plant", "big_dripleaf_stem"].contains(&n)
}

/// Kept for the last server asked about, and read again when its version or mods change.
pub fn book(e: &Engine, id: &str) -> Res<Arc<Book>> {
    let s = e.store.get(id)?;
    let dir = e.store.dir(id);
    let mut mods = vec![];
    for d in ["mods", "plugins"] { if d == "mods" { jars(&dir.join(d), 0, &mut mods) } }
    mods.sort(); mods.truncate(600);
    let key = format!("{id} {} {} {:?}", s.version, s.build, mods);
    if let Some((k, b)) = &*BOOK.lock().unwrap() { if *k == key { return Ok(b.clone()) } }
    let mut own = vec![];
    for (d, deep) in [("versions", 1), (".fabric/server", 0), ("libraries/net/minecraft/server", 1), ("libraries/net/minecraft", 2)] { jars(&dir.join(d), deep, &mut own) }
    own.push(dir.join("server.jar"));
    const LANG: &str = "assets/minecraft/lang/en_us.json";
    let same = |v: &str| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(format!(".minecraft/versions/{v}/{v}.jar"))).filter(|f| fs::metadata(f).is_ok_and(|m| m.len() > 4 << 20));
    let game = if paint::told() { paint::game() } else { same(&s.game).or_else(paint::game) };
    let mut b = Book { game: game.clone(), ..Default::default() };
    let take = |b: &mut Book, v: Value, only: Option<&str>| if let Value::Object(m) = v {
        for (k, v) in m { if let Value::String(v) = v { if only.is_none_or(|_| ["item.", "block.", "entity.", "enchantment.", "advancements."].iter().any(|p| k.starts_with(p))) { b.words.insert(k, v); } } }
    };
    for f in own.iter().chain(game.iter()) { if let Some(v) = zip(f).as_mut().and_then(|z| parse(z, LANG)) { take(&mut b, v, Some("")); break } }
    for f in &mods {
        let Some(mut z) = zip(f) else { continue };
        let all: Vec<String> = z.file_names().filter(|n| n.starts_with("assets/") && n.ends_with("/lang/en_us.json")).map(String::from).collect();
        for n in all { let ns = n.split('/').nth(1).unwrap_or("").to_string(); if ns == "minecraft" { continue } if let Some(v) = parse(&mut z, &n) { take(&mut b, v, Some("")) } b.from.entry(ns).or_insert_with(|| f.clone()); }
    }
    // The game itself lists what can be held, but may be older than the server.
    let (mut held, mut blocks) = (HashSet::new(), HashSet::new());
    if let Some(z) = game.as_deref().and_then(zip) { for n in z.file_names() { if let Some(n) = n.strip_prefix("assets/minecraft/items/").and_then(|n| n.strip_suffix(".json")) { held.insert(n.to_string()); } if let Some(n) = n.strip_prefix("assets/minecraft/blockstates/").and_then(|n| n.strip_suffix(".json")) { blocks.insert(n.to_string()); } } }
    // What the game here names but cannot hold is an old name for something else.
    let named: HashSet<String> = if held.is_empty() { HashSet::new() } else { game.as_deref().and_then(zip).as_mut().and_then(|z| parse(z, LANG)).and_then(|v| v.as_object().map(|m| m.keys().cloned().collect())).unwrap_or_default() };
    let mut seen = HashMap::new();
    for (k, v) in &b.words {
        let p: Vec<&str> = k.split('.').collect();
        if p.len() != 3 || !matches!(p[0], "item" | "block") || v.is_empty() { continue }
        let (ns, n) = (p[1], p[2]);
        if !n.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') { continue }
        if ns != "minecraft" && !b.from.contains_key(ns) { continue }
        if ns == "minecraft" && (no_item(n) || (n.ends_with("_map") && n != "filled_map") || (!held.is_empty() && !held.contains(n) && (blocks.contains(n) || named.contains(k)))) { continue }
        if p[0] == "item" || !seen.contains_key(&format!("{ns}:{n}")) { seen.insert(format!("{ns}:{n}"), v.clone()); }
    }
    b.items = seen.into_iter().collect();
    b.items.sort_by(|a, z| a.1.to_lowercase().cmp(&z.1.to_lowercase()).then(a.0.cmp(&z.0)));
    let b = Arc::new(b);
    *BOOK.lock().unwrap() = Some((key, b.clone()));
    Ok(b)
}

// ---- pictures -------------------------------------------------------------------------

pub fn pictures(e: &Engine, id: &str, ids: &[String]) -> Res<Value> {
    let b = book(e, id)?;
    let mut open: HashMap<PathBuf, Option<Zip>> = HashMap::new();
    let mut out = Map::new();
    for i in ids.iter().take(160) {
        let (ns, n) = i.split_once(':').unwrap_or(("minecraft", i));
        if n.is_empty() || n.contains("..") || !ns.bytes().chain(n.bytes()).all(|c| c.is_ascii_alphanumeric() || b"_-./".contains(&c)) { continue }
        let Some(f) = (if ns == "minecraft" { b.game.as_ref() } else { b.from.get(ns) }) else { continue };
        let mut from = From { own: f.clone(), game: b.game.clone(), open: &mut open };
        if let Some(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(&mut from, ns, n))).ok().flatten().and_then(|(w, px)| pack(w, &px)) { out.insert(i.clone(), json!(data_url("png", &p))); }
    }
    Ok(Value::Object(out))
}
pub fn pack(w: usize, px: &[u8]) -> Option<Vec<u8>> {
    let mut o = vec![];
    { let mut p = png::Encoder::new(&mut o, w as u32, (px.len() / 4 / w) as u32); p.set_color(png::ColorType::Rgba); p.set_depth(png::BitDepth::Eight); p.write_header().ok()?.write_image_data(px).ok()?; }
    Some(o)
}

struct From<'a> { own: PathBuf, game: Option<PathBuf>, open: &'a mut HashMap<PathBuf, Option<Zip>> }
impl From<'_> {
    fn bytes(&mut self, ns: &str, rest: &str) -> Option<Vec<u8>> {
        let f = if ns == "minecraft" { self.game.clone()? } else { self.own.clone() };
        read(self.open.entry(f.clone()).or_insert_with(|| zip(&f)).as_mut()?, &format!("assets/{ns}/{rest}"))
    }
    fn json(&mut self, id: &str, folder: &str) -> Option<Value> { let (ns, n) = id.split_once(':').unwrap_or(("minecraft", id)); if n.contains("..") { return None } serde_json::from_slice(&self.bytes(ns, &format!("{folder}/{n}.json"))?).ok() }
    fn picture(&mut self, id: &str) -> Option<Sheet> { let (ns, n) = id.split_once(':').unwrap_or(("minecraft", id)); if n.contains("..") { return None } paint::open(&self.bytes(ns, &format!("textures/{n}.png"))?) }
}
const SIDE: usize = 64;
type V = [f32; 3];

/// Which model an item shows when nothing special is going on, and the colours it gives its layers.
fn pick(v: &Value) -> Option<(String, Vec<Value>)> {
    let t = v["type"].as_str().unwrap_or("").trim_start_matches("minecraft:");
    match t {
        "model" => Some((v["model"].as_str()?.into(), v["tints"].as_array().cloned().unwrap_or_default())),
        "special" => Some((v["base"].as_str()?.into(), vec![])),
        "select" => pick(&v["fallback"]).or_else(|| pick(&v["cases"][0]["model"])),
        "condition" => pick(&v["on_false"]).or_else(|| pick(&v["on_true"])),
        "range_dispatch" => pick(&v["fallback"]).or_else(|| pick(&v["entries"][0]["model"])),
        "composite" => pick(&v["models"][0]),
        _ => None,
    }
}
fn colour(t: &Value) -> Option<[u8; 3]> {
    if t["type"].as_str().is_some_and(|t| t.ends_with("grass")) { return Some([124, 189, 107]) }
    let v = if t["default"].is_null() { &t["value"] } else { &t["default"] };
    let n = v.as_i64()? as u32; Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

fn draw(f: &mut From, ns: &str, n: &str) -> Option<(usize, Vec<u8>)> {
    let (mut at, tints) = f.json(&format!("{ns}:{n}"), "items").and_then(|v| pick(&v["model"])).unwrap_or((format!("{ns}:item/{n}"), vec![]));
    let green = ["leaves", "vine", "grass", "fern", "lily_pad"].iter().any(|w| n.contains(w)) && ns == "minecraft" && !["cherry", "azalea", "pale", "seagrass"].iter().any(|w| n.contains(w));
    let tints: Vec<Option<[u8; 3]>> = if tints.is_empty() && green { vec![Some([124, 189, 107])] } else { tints.iter().map(colour).collect() };
    let (mut skins, mut parts, mut turn): (HashMap<String, String>, Option<Value>, Option<Value>) = Default::default();
    for _ in 0..12 {
        let Some(m) = f.json(&at, "models") else { break };
        for (k, v) in m["textures"].as_object().into_iter().flatten() { if let Some(v) = v.as_str().or(v["sprite"].as_str()) { skins.entry(k.clone()).or_insert_with(|| v.into()); } }
        if parts.is_none() && m["elements"].is_array() { parts = Some(m["elements"].clone()) }
        if turn.is_none() && m["display"]["gui"].is_object() { turn = Some(m["display"]["gui"].clone()) }
        let Some(p) = m["parent"].as_str() else { break };
        at = p.into();
    }
    let skin = |mut k: String| { for _ in 0..8 { match k.strip_prefix('#') { Some(n) => k = skins.get(n)?.clone(), None => return Some(k) } } None };
    if parts.is_none() {
        if n.ends_with("chest") { if let Some(p) = chest(f, n) { return Some(p) } }
        if ns == "minecraft" { if let Some(p) = by_hand(f, n) { return Some(p) } }
        // Flat ones: layers on top of each other.
        let mut out: Option<(usize, Vec<u8>)> = None;
        for i in 0..5 {
            let Some(s) = skin(format!("#layer{i}")).and_then(|t| f.picture(&t)) else { break };
            let (w, tone) = (s.w, tints.get(i).copied().flatten().unwrap_or([255; 3]));
            if s.h < w { break }
            let o = out.get_or_insert_with(|| (w, vec![0; w * w * 4]));
            if o.0 != w { break }
            for (a, b) in o.1.chunks_mut(4).zip(s.px.chunks(4)) { over(a, [mix(b[0], tone[0]), mix(b[1], tone[1]), mix(b[2], tone[2]), b[3]]) }
        }
        if out.is_some() { return out }
        // Shulker boxes and the like are drawn by the game's code. Their break particles show the right picture.
        if !n.ends_with("shulker_box") { return None }
        let t = skin("#particle".into())?;
        for k in ["up", "down", "north", "south", "east", "west"] { skins.insert(k.into(), t.clone()); }
        let faces: Map<String, Value> = ["up", "down", "north", "south", "east", "west"].iter().map(|k| (k.to_string(), json!({ "texture": t }))).collect();
        parts = Some(json!([{ "from": [0, 0, 0], "to": [16, 16, 16], "faces": faces }]));
        turn = Some(json!({ "rotation": [30, 225, 0], "scale": [0.625, 0.625, 0.625] }));
    }
    let skin = |mut k: String| { for _ in 0..8 { match k.strip_prefix('#') { Some(n) => k = skins.get(n)?.clone(), None => return Some(k) } } None };
    let mut c = Canvas::new(turn.as_ref());
    let mut sheets: HashMap<String, Option<Sheet>> = HashMap::new();
    for p in parts?.as_array()?.iter().take(400) {
        let three = |v: &Value| -> Option<V> { Some([v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32]) };
        let (Some(a), Some(b)) = (three(&p["from"]), three(&p["to"])) else { continue };
        for (side, face) in p["faces"].as_object().into_iter().flatten() {
            let Some(t) = face["texture"].as_str().and_then(|t| skin(if t.starts_with('#') || t.contains('/') { t.into() } else { format!("#{t}") })) else { continue };
            let Some(s) = sheets.entry(t.clone()).or_insert_with(|| f.picture(&t)).as_ref() else { continue };
            let uv = face["uv"].as_array().filter(|u| u.len() == 4).map(|u| [0, 1, 2, 3].map(|i| u[i].as_f64().unwrap_or(0.) as f32)).unwrap_or_else(|| plain_uv(side, a, b));
            let tone = face["tintindex"].as_i64().filter(|i| *i >= 0).and_then(|i| tints.get(i as usize).copied().flatten()).unwrap_or([255; 3]);
            let r = &p["rotation"];
            let spin = three(&r["origin"]).zip(r["angle"].as_f64()).map(|(o, g)| (o, g as f32, match r["axis"].as_str() { Some("x") => 0, Some("y") => 1, _ => 2 }));
            c.face(side, a, b, uv, (face["rotation"].as_i64().unwrap_or(0) / 90) as usize & 3, s, s.w.min(s.h), [1., 1.], spin, tone);
        }
    }
    c.done()
}
fn mix(a: u8, b: u8) -> u8 { (a as u32 * b as u32 / 255) as u8 }
fn over(a: &mut [u8], b: [u8; 4]) {
    if b[3] == 0 { return }
    if b[3] == 255 || a[3] == 0 { a.copy_from_slice(&b); return }
    let k = b[3] as u32; for i in 0..3 { a[i] = ((b[i] as u32 * k + a[i] as u32 * (255 - k)) / 255) as u8 } a[3] = a[3].max(b[3]);
}
fn plain_uv(side: &str, a: V, b: V) -> [f32; 4] {
    match side { "up" => [a[0], a[2], b[0], b[2]], "down" => [a[0], 16. - b[2], b[0], 16. - a[2]], "north" => [16. - b[0], 16. - b[1], 16. - a[0], 16. - a[1]], "south" => [a[0], 16. - b[1], b[0], 16. - a[1]], "west" => [a[2], 16. - b[1], b[2], 16. - a[1]], _ => [16. - b[2], 16. - b[1], 16. - a[2], 16. - a[1]] }
}
/// Chests are built by the game's code from one sheet: a lid, a body and a lock.
fn chest(f: &mut From, n: &str) -> Option<(usize, Vec<u8>)> {
    let short = match n { "chest" => "normal".into(), "ender_chest" => "ender".into(), "trapped_chest" => "trapped".into(), _ => { let n = n.trim_start_matches("waxed_"); let n = n.trim_end_matches("_chest"); match n.split_once('_') { Some((age, metal)) => format!("{metal}_{age}"), None => n.to_string() } } };
    let s = f.picture(&format!("entity/chest/{short}"))?;
    let mut c = Canvas::new(Some(&json!({ "rotation": [30, 45, 0], "scale": [0.625, 0.625, 0.625] })));
    let k = s.w as f32 / 64.;
    // Where each side lies on the sheet. The game stores them upside down.
    for (a, b, [x, y], [w, h, d]) in [([1., 0., 1.], [15., 10., 15.], [0., 19.], [14., 10., 14.]), ([1., 10., 1.], [15., 15., 15.], [0., 0.], [14., 5., 14.]), ([7., 7., 15.], [9., 11., 16.], [0., 0.], [2., 4., 1.])] {
        for (side, r) in [("up", [x + d + w, y + d, x + d + w + w, y]), ("south", [x + d + w + d + w, y + d + h, x + d + w + d, y + d]), ("east", [x + d + w + d, y + d + h, x + d + w, y + d]), ("west", [x + d, y + d + h, x, y + d])] {
            c.face(side, a, b, r, 0, &s, 0, [k, k], None, [255; 3]);
        }
    }
    c.done()
}

/// Beds, banners, shields and heads are also built by the game's code.
fn by_hand(f: &mut From, n: &str) -> Option<(usize, Vec<u8>)> {
    let mut c = Canvas::new(Some(&json!({ "rotation": [30, 225, 0], "scale": [0.625, 0.625, 0.625] })));
    let all = ["up", "north", "south", "east", "west"];
    if let Some(dye) = n.strip_suffix("_bed").or(n.strip_suffix("_banner")) {
        let (wool, wood) = (f.picture(&format!("block/{dye}_wool"))?, f.picture("block/oak_planks")?);
        let mut part = |a: V, b: V, s: &Sheet| for k in all { c.face(k, a, b, plain_uv(k, a, b), 0, s, s.w, [1., 1.], None, [255; 3]) };
        if n.ends_with("_bed") { for (x, z) in [(0., 0.), (13., 0.), (0., 13.), (13., 13.)] { part([x, 0., z], [x + 3., 3., z + 3.], &wood) } part([0., 3., 0.], [16., 5., 16.], &wood); part([0., 5., 0.], [16., 9., 16.], &wool); if let Some(s) = f.picture("block/white_wool") { part([1., 9., 10.5], [15., 10.5, 15.5], &s) } }
        else { part([7.2, 0., 8.], [8.8, 16., 9.], &wood); part([2., 15., 7.6], [14., 16., 9.4], &wood); part([2.5, 2., 7.], [13.5, 15., 8.], &wool) }
        return c.done();
    }
    if n == "shield" {
        let s = f.picture("entity/shield_base_nopattern").or_else(|| f.picture("entity/shield/shield_base_nopattern"))?;
        let mut c = Canvas::new(Some(&json!({ "rotation": [12, 24, 0], "scale": [0.72, 0.72, 0.72] })));
        let k = s.w as f32 / 64.;
        for (side, r) in [("south", [1., 1., 13., 23.]), ("west", [0., 1., 1., 23.]), ("up", [1., 0., 13., 1.])] { c.face(side, [2., -3., 7.5], [14., 19., 8.5], r, 0, &s, 0, [k, k], None, [255; 3]) }
        return c.done();
    }
    let s = f.picture(match n { "player_head" => "entity/player/wide/steve", "zombie_head" => "entity/zombie/zombie", "skeleton_skull" => "entity/skeleton/skeleton", "wither_skeleton_skull" => "entity/skeleton/wither_skeleton", "creeper_head" => "entity/creeper/creeper", "piglin_head" => "entity/piglin/piglin", _ => return None })?;
    let k = s.w as f32 / 64.;
    for (side, [x, y]) in [("up", [8., 0.]), ("north", [8., 8.]), ("east", [0., 8.]), ("west", [16., 8.])] { c.face(side, [2.5, 2., 2.5], [13.5, 13., 13.5], [x, y, x + 8., y + 8.], 0, &s, 0, [k, k], None, [255; 3]) }
    c.done()
}

/// A tiny drawing board with depth, seen the way the game shows blocks in an inventory.
struct Canvas { px: Vec<u8>, deep: Vec<f32>, m: [V; 3], move_: V, any: bool }
impl Canvas {
    fn new(gui: Option<&Value>) -> Canvas {
        let g = |k: &str, i: usize, d: f32| gui.and_then(|g| g[k][i].as_f64()).map_or(d, |v| v as f32);
        let r = [0, 1, 2].map(|i| g("rotation", i, 0.).to_radians().sin_cos());
        let s = [0, 1, 2].map(|i| g("scale", i, 1.));
        let ((sx, cx), (sy, cy), (sz, cz)) = (r[0], r[1], r[2]);
        let turn = |v: V| { let v = [v[0] * cz - v[1] * sz, v[0] * sz + v[1] * cz, v[2]]; let v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy]; [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx] };
        let m = [turn([s[0], 0., 0.]), turn([0., s[1], 0.]), turn([0., 0., s[2]])];
        Canvas { px: vec![0; SIDE * SIDE * 4], deep: vec![f32::MIN; SIDE * SIDE], m, move_: [g("translation", 0, 0.), g("translation", 1, 0.), 0.], any: false }
    }
    fn at(&self, p: V) -> V {
        let (p, k) = (p.map(|v| v - 8.), SIDE as f32 / 16.);
        let v = [0, 1, 2].map(|i| p[0] * self.m[0][i] + p[1] * self.m[1][i] + p[2] * self.m[2][i] + self.move_[i]);
        [(v[0] + 8.) * k, (8. - v[1]) * k, v[2]]
    }
    /// `frame` is the height of one step of a moving picture. `unit` is how many dots one step of `uv` is; [1, 1] with a frame means sixteenths.
    #[allow(clippy::too_many_arguments)]
    fn face(&mut self, side: &str, a: V, b: V, uv: [f32; 4], turn: usize, s: &Sheet, frame: usize, unit: [f32; 2], spin: Option<(V, f32, usize)>, tone: [u8; 3]) {
        let c: [V; 4] = match side {
            "north" => [[b[0], b[1], a[2]], [a[0], b[1], a[2]], [a[0], a[1], a[2]], [b[0], a[1], a[2]]], "south" => [[a[0], b[1], b[2]], [b[0], b[1], b[2]], [b[0], a[1], b[2]], [a[0], a[1], b[2]]],
            "west" => [[a[0], b[1], a[2]], [a[0], b[1], b[2]], [a[0], a[1], b[2]], [a[0], a[1], a[2]]], "east" => [[b[0], b[1], b[2]], [b[0], b[1], a[2]], [b[0], a[1], a[2]], [b[0], a[1], b[2]]],
            "up" => [[a[0], b[1], a[2]], [b[0], b[1], a[2]], [b[0], b[1], b[2]], [a[0], b[1], b[2]]], "down" => [[a[0], a[1], b[2]], [b[0], a[1], b[2]], [b[0], a[1], a[2]], [a[0], a[1], a[2]]], _ => return,
        };
        let c = c.map(|p| match spin { None => p, Some((o, g, x)) => { let (s, k) = g.to_radians().sin_cos(); let q = [0, 1, 2].map(|i| p[i] - o[i]); let (i, j) = ((x + 1) % 3, (x + 2) % 3); let mut r = q; r[i] = q[i] * k - q[j] * s; r[j] = q[i] * s + q[j] * k; [0, 1, 2].map(|i| r[i] + o[i]) } });
        let (p, q, r) = (self.at(c[0]), self.at(c[1]), self.at(c[3]));
        let (e, f) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
        let area = e[0] * f[1] - e[1] * f[0];
        if area < 0.01 { return }
        let k = if frame > 0 { [s.w as f32 / 16., frame as f32 / 16.] } else { unit };
        let corner = [[uv[0], uv[1]], [uv[2], uv[1]], [uv[2], uv[3]], [uv[0], uv[3]]];
        let t = [0, 1, 3].map(|i: usize| corner[(i + 4 - turn) % 4]);
        let light = match side { "up" => 1., "down" => 0.5, "north" | "south" => 0.8, _ => 0.62 };
        let all = [p, q, r, [q[0] + f[0], q[1] + f[1], 0.]];
        let lim = |i: usize| { let v = all.map(|a| a[i]); (v.iter().cloned().fold(f32::MAX, f32::min).floor().max(0.) as usize, v.iter().cloned().fold(f32::MIN, f32::max).ceil().clamp(0., SIDE as f32) as usize) };
        let ((x0, x1), (y0, y1)) = (lim(0), lim(1));
        for y in y0..y1 { for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - p[0], y as f32 + 0.5 - p[1]);
            let (g, h) = ((dx * f[1] - dy * f[0]) / area, (dy * e[0] - dx * e[1]) / area);
            if !(0. ..1.).contains(&g) || !(0. ..1.).contains(&h) { continue }
            let z = p[2] + g * e[2] + h * f[2];
            let i = y * SIDE + x;
            if z < self.deep[i] - 0.001 { continue }
            let [u, v] = [0, 1].map(|j| (t[0][j] + g * (t[1][j] - t[0][j]) + h * (t[2][j] - t[0][j])) * k[j]);
            let (u, v) = ((u.max(0.) as usize).min(s.w - 1), (v.max(0.) as usize).min(if frame > 0 { frame } else { s.h } - 1));
            let c = &s.px[(v * s.w + u) * 4..][..4];
            if c[3] < 12 { continue }
            over(&mut self.px[i * 4..i * 4 + 4], [0, 1, 2].map(|j| (mix(c[j], tone[j]) as f32 * light) as u8).into_iter().chain([c[3]]).collect::<Vec<_>>().try_into().unwrap());
            if c[3] > 200 { self.deep[i] = z }
            self.any = true;
        } }
    }
    fn done(self) -> Option<(usize, Vec<u8>)> { self.any.then_some((SIDE, self.px)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cube_shows_three_sides_and_the_top_is_brightest() {
        let s = Sheet { w: 16, h: 16, px: [200, 200, 200, 255].repeat(256) };
        let mut c = Canvas::new(Some(&json!({ "rotation": [30, 225, 0], "scale": [0.625, 0.625, 0.625] })));
        for k in ["up", "down", "north", "south", "east", "west"] { c.face(k, [0.; 3], [16.; 3], [0., 0., 16., 16.], 0, &s, 16, [1., 1.], None, [255; 3]) }
        let (w, p) = c.done().unwrap();
        let at = |x: usize, y: usize| p[(y * w + x) * 4];
        assert_eq!(at(32, 16), 200, "the top"); assert!(at(20, 40) < 200 && at(44, 40) < 200 && at(20, 40) != at(44, 40), "two darker sides: {} {}", at(20, 40), at(44, 40));
        assert_eq!(p[3], 0, "nothing in the corner");
        assert!(png::Decoder::new(std::io::Cursor::new(pack(w, &p).unwrap())).read_info().is_ok());
    }
    #[test]
    fn the_right_model_is_picked() {
        assert_eq!(pick(&json!({ "type": "minecraft:select", "cases": [{ "model": { "type": "model", "model": "x" } }], "fallback": { "type": "minecraft:special", "base": "item/chest" } })).unwrap().0, "item/chest");
        assert_eq!(colour(&json!({ "type": "minecraft:dye", "default": -6265536 })), Some([160, 101, 64]));
        assert!(no_item("oak_wall_sign") && no_item("potted_fern") && !no_item("oak_sign") && !no_item("cobblestone_wall"));
    }
}
