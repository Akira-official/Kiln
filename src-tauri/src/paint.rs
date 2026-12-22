//! Minecraft's own block pictures and recipes, read from the copy of the game already on this PC, so the 3D map looks like the game.
//! Kiln ships none of them, changes none of them and sends them nowhere. Without the game, the map uses Kiln's own patterns.
use serde_json::Value;
use std::{collections::HashMap, fs, io::Read, path::{Path, PathBuf}, sync::{Arc, Mutex, RwLock}};

pub const SIZE: usize = 16;
const PIC: usize = SIZE * SIZE * 4;
/// What a side carries besides the number of its picture. Bits 15 to 17 say how the picture lies, 18 to 27 where it starts.
pub const TINTED: u32 = 1 << 12;
/// The view turns the picture a different way on every block, as the game does with grass and sand.
pub const RANDOM: u32 = 1 << 13;
/// The next picture in the list goes on top, and only that one takes the colour of the grass.
pub const TOPPED: u32 = 1 << 14;
/// A whole picture, the right way up.
pub const UPRIGHT: u32 = 1 << 17 | 16 << 23;
/// Graphics cards of every age hold this many.
const MOST: usize = 2047;

type Piece = (String, [i32; 4]);
pub(crate) struct Sheet { pub w: usize, pub h: usize, pub px: Vec<u8> }
#[derive(Default)]
pub struct Paint { names: HashMap<String, u32>, pub pixels: Vec<u8>, clear: Vec<bool>, solid: Vec<bool>, recipes: HashMap<String, Box<str>>, sheets: HashMap<String, Sheet>, cut: HashMap<Piece, u32>, asked: Mutex<Vec<Piece>>, same: HashMap<[u8; 32], u32> }
static FROM: RwLock<(Option<PathBuf>, Option<PathBuf>)> = RwLock::new((None, None));
static PAINT: RwLock<Option<Arc<Paint>>> = RwLock::new(None);

/// Where to read the pictures from. It counts only before the first world is opened.
pub fn read_from(file: Option<PathBuf>) { FROM.write().unwrap().0 = file }
/// Look for the game here once a map needs it, and not before.
pub fn look_in(roaming: Option<PathBuf>) { FROM.write().unwrap().1 = roaming }
/// Somebody chose the file, so no other is looked at.
pub fn told() -> bool { FROM.read().unwrap().0.is_some() }
/// The game's own file on this PC.
pub fn game() -> Option<PathBuf> { let f = FROM.read().unwrap().clone(); f.0.or_else(|| find(&f.1?)) }
pub fn paint() -> Arc<Paint> {
    if let Some(p) = &*PAINT.read().unwrap() { return p.clone() }
    let mut slot = PAINT.write().unwrap();
    if let Some(p) = &*slot { return p.clone() }
    let from = FROM.read().unwrap().clone();
    let p = Arc::new(from.0.or_else(|| find(&from.1?)).and_then(|f| load(&f)).unwrap_or_default());
    *slot = Some(p.clone());
    p
}
/// Only while no world is being read: what is known about blocks refers to these.
pub(crate) fn drop_all() { *PAINT.write().unwrap() = None }
/// How many pictures there are, then the pictures, 16 by 16 each.
pub fn packed() -> Vec<u8> { let g = paint(); let p = &g.pixels; let mut o = ((p.len() / PIC) as u32).to_le_bytes().to_vec(); o.extend(p); o }

/// The most complete game file of the usual launchers. `roaming` is the folder where they keep theirs.
pub fn find(roaming: &Path) -> Option<PathBuf> {
    let mut all = vec![];
    for (dir, name) in [(".minecraft/versions", "{}.jar"), ("ModrinthApp/meta/versions", "{}.jar"), ("PrismLauncher/libraries/com/mojang/minecraft", "minecraft-{}-client.jar")] {
        for d in fs::read_dir(roaming.join(dir)).into_iter().flatten().flatten() {
            let f = d.path().join(name.replace("{}", &d.file_name().to_string_lossy()));
            // Loaders keep tiny files beside the real game, which is many times larger.
            if let Ok(m) = fs::metadata(&f) { if m.len() > 4 << 20 { all.push((m.modified().ok(), f)) } }
        }
    }
    all.sort_by(|a, b| b.cmp(a));
    // The version with the most blocks knows the blocks of the others too. The last one played is not always that one.
    let count = |f: &Path| fs::File::open(f).ok().and_then(|f| zip::ZipArchive::new(f).ok()).map_or(0, |z| z.file_names().filter(|n| n.starts_with("assets/minecraft/blockstates/")).count() * z.index_for_name("assets/minecraft/textures/block/stone.png").is_some() as usize);
    let mut best = (0, None);
    for (_, f) in all.into_iter().take(12) { let n = count(&f); if n > best.0 { best = (n, Some(f)) } }
    best.1
}

fn load(file: &Path) -> Option<Paint> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).ok()?).ok()?;
    let mut names: Vec<String> = z.file_names().filter_map(|n| n.strip_prefix("assets/minecraft/")).filter(|n| !n.contains("..")).map(String::from).collect();
    names.sort();
    // The first place means "no picture".
    let mut p = Paint { pixels: vec![0; PIC], clear: vec![false], solid: vec![false], ..Default::default() };
    let mut used = std::collections::HashSet::from(["block/lava_still".to_string()]);
    for n in names {
        let recipe = n.strip_suffix(".json").filter(|n| n.starts_with("blockstates/") || n.starts_with("models/block/"));
        let pic = n.strip_prefix("textures/").and_then(|n| n.strip_suffix(".png"));
        let sheet = pic.is_some_and(|n| ["entity/chest/", "entity/shulker/shulker", "entity/bed/", "entity/signs/", "entity/banner_base", "entity/banner/banner_base", "entity/decorated_pot/decorated_pot_", "entity/bell/bell_body", "entity/conduit/base", "entity/skeleton/skeleton", "entity/skeleton/wither_skeleton", "entity/zombie/zombie", "entity/creeper/creeper", "entity/player/wide/steve", "entity/steve", "entity/piglin/piglin"].iter().any(|s| n.starts_with(s)));
        // Recipes come before pictures in the alphabet, so what they use is known by now.
        if recipe.is_none() && !sheet && !pic.is_some_and(|n| used.contains(n)) { continue }
        let mut raw = vec![];
        let Ok(f) = z.by_name(&format!("assets/minecraft/{n}")) else { continue };
        if f.take(4 << 20).read_to_end(&mut raw).is_err() { continue }
        if let Some(r) = recipe { if let Ok(s) = String::from_utf8(raw) { let s = slim(&s); if r.starts_with("models/") { used.extend(s.split('"').map(crate::model::plain).filter(|w| w.starts_with("block/")).map(String::from)) } p.recipes.insert(r.into(), s.into()); } continue }
        let (Some(pic), Some(s)) = (pic, open(&raw)) else { continue };
        if sheet { p.sheets.insert(pic.into(), s); } else if let Some(s) = square(&s, [0, 0, s.w, s.w]) { let i = p.push(s); if i > 0 { p.names.insert(pic.into(), i); } }
    }
    if p.names.len() < 9 { return None }
    crate::model::pieces(&mut p);
    Some(p)
}
/// The same text without the spaces between its parts, which are most of it.
fn slim(s: &str) -> String {
    let (mut quoted, mut held) = (false, false);
    s.chars().filter(|c| { if held { held = false; return true } match c { '\\' if quoted => held = true, '"' => quoted = !quoted, _ => {} } quoted || !c.is_whitespace() }).collect()
}
pub(crate) fn open(raw: &[u8]) -> Option<Sheet> {
    let mut d = png::Decoder::new(std::io::Cursor::new(raw));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if w == 0 || h == 0 || w > 1024 || h > 65536 { return None }
    let mut b = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut b).ok()?;
    let step = i.color_type.samples();
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h { for x in 0..w { let q = &b[y * i.line_size + x * step..]; px.extend(match step { 1 => [q[0], q[0], q[0], 255], 2 => [q[0], q[0], q[0], q[1]], 3 => [q[0], q[1], q[2], 255], _ => [q[0], q[1], q[2], q[3]] }) } }
    Some(Sheet { w, h, px })
}
/// One picture of 16 by 16 out of a larger one. Moving pictures are strips: their first square is used.
fn square(s: &Sheet, [x0, y0, w, h]: [usize; 4]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || x0 + w > s.w || y0 + h > s.h { return None }
    let mut o = vec![0u8; PIC];
    let (mut all, mut n) = ([0u32; 3], 0);
    for y in 0..SIZE { for x in 0..SIZE {
        let (mut c, mut a, mut k) = ([0u32; 3], 0, 0);
        for v in y * h / SIZE..((y + 1) * h / SIZE).max(y * h / SIZE + 1) { for u in x * w / SIZE..((x + 1) * w / SIZE).max(x * w / SIZE + 1) { let q = &s.px[((y0 + v) * s.w + x0 + u) * 4..]; for j in 0..3 { c[j] += q[j] as u32 * q[3] as u32 } a += q[3] as u32; k += 1 } }
        let p = (y * SIZE + x) * 4;
        if a > 0 { for j in 0..3 { let v = c[j] / a; o[p + j] = v as u8; all[j] += v } n += 1 }
        o[p + 3] = (a / k) as u8;
    } }
    // Holes take the average colour, so nothing turns dark around them from afar.
    if n > 0 { for p in o.chunks_mut(4).filter(|p| p[3] == 0) { for j in 0..3 { p[j] = (all[j] / n) as u8 } } }
    Some(o)
}
impl Paint {
    fn push(&mut self, pic: Vec<u8>) -> u32 {
        // Many sheets repeat the same part, and room on the graphics card is limited.
        let mark: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(&pic).into() };
        if let Some(i) = self.same.get(&mark) { return *i }
        let i = self.pixels.len() / PIC; if i > MOST { return 0 }
        self.same.insert(mark, i as u32);
        let count = |f: &dyn Fn(u8) -> bool| pic.chunks(4).filter(|p| f(p[3])).count();
        self.clear.push(count(&|a| a > 12 && a < 243) > 20); self.solid.push(count(&|a| a < 250) == 0);
        self.pixels.extend(pic); i as u32
    }
    pub fn empty(&self) -> bool { self.names.is_empty() }
    pub fn layer(&self, n: &str) -> u32 { self.names.get(n).copied().unwrap_or(0) }
    /// Seen through, like stained glass and ice.
    pub fn clear(&self, i: u32) -> bool { self.clear.get(i as usize) == Some(&true) }
    /// Without a single hole.
    pub fn solid(&self, i: u32) -> bool { self.solid.get(i as usize) == Some(&true) }
    pub fn has(&self, sheet: &str) -> bool { self.sheets.contains_key(sheet) }
    pub fn recipe(&self, kind: &str, n: &str) -> Option<Value> { serde_json::from_str(self.recipes.get(&format!("{kind}/{n}"))?).ok() }
    /// A part of a sheet, as a picture of its own: at its own size in the top left, or squeezed when it is larger.
    pub fn piece(&self, sheet: &str, at: [i32; 4]) -> u32 {
        let k = (sheet.to_string(), at);
        if let Some(i) = self.cut.get(&k) { return *i }
        let mut a = self.asked.lock().unwrap(); if a.len() < 4000 && !a.contains(&k) { a.push(k) } 0
    }
    /// Cut out what was asked for, then let go of the sheets.
    pub fn cut(&mut self) {
        for k in std::mem::take(self.asked.get_mut().unwrap()) {
            let Some(s) = self.sheets.get(&k.0) else { continue };
            // Sheets are measured in the game's own size, and finer ones are a multiple of it.
            let wide = if k.0.contains("decorated_pot_side") { 16 } else if k.0.contains("decorated_pot") || k.0.contains("bell") || k.0.contains("conduit") { 32 } else { 64 };
            let f = (s.w / wide).max(1); let [x, y, w, h] = k.1.map(|v| v.max(0) as usize);
            let mut small = Sheet { w: w.max(16), h: h.max(16), px: vec![0; w.max(16) * h.max(16) * 4] };
            for v in 0..h { for u in 0..w { let (sx, sy) = ((x + u) * f, (y + v) * f); if sx < s.w && sy < s.h { let (a, b) = ((v * small.w + u) * 4, (sy * s.w + sx) * 4); small.px[a..a + 4].copy_from_slice(&s.px[b..b + 4]) } } }
            // What lies past its edge repeats the edge, so no line shows there from afar.
            if w > 0 && h > 0 { for v in 0..small.h { for u in 0..small.w { if u >= w || v >= h { let (a, b) = ((v * small.w + u) * 4, (v.min(h - 1) * small.w + u.min(w - 1)) * 4); small.px.copy_within(b..b + 4, a) } } } }
            if let Some(q) = square(&small, [0, 0, small.w, small.h]) { let i = self.push(q); if i > 0 { self.cut.insert(k, i); } }
        }
        for s in self.sheets.values_mut() { *s = Sheet { w: 0, h: 0, px: vec![] } }
    }
    #[cfg(test)]
    pub fn sample(names: &[&str], recipes: &[(&str, &str)]) -> Paint {
        let mut p = Paint { pixels: vec![0; PIC], clear: vec![false], solid: vec![false], ..Default::default() };
        for (k, n) in names.iter().enumerate() { let mut pic = vec![255; PIC]; pic[0] = k as u8; let i = p.push(pic); p.names.insert(n.to_string(), i); }
        p.recipes = recipes.iter().map(|(n, r)| (n.to_string(), (*r).into())).collect(); p
    }
}
