//! Makes a landscape of our own to test the map with, in Minecraft's file format:
//! cargo run --release --example make_world -- <world folder> [regions across] [land | nether | a list of every block (.json)] [seed]
use std::{collections::HashMap, fs, io::Write, path::Path};

static SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
fn hash(x: i32, z: i32, s: u32) -> f32 { let s = s.wrapping_add(SEED.get().copied().unwrap_or(0).wrapping_mul(7919)); let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D); n ^= n >> 15; n = n.wrapping_mul(0x2C1B_3C6D); n ^= n >> 12; n = n.wrapping_mul(0x297A_2D39); n ^= n >> 15; (n & 0xFFFF) as f32 / 65535.0 }
fn smooth(x: f32, z: f32, s: u32) -> f32 { let (i, j) = (x.floor(), z.floor()); let f = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0); let (u, v) = (f(x - i), f(z - j)); let h = |a, b| hash(i as i32 + a, j as i32 + b, s); (h(0, 0) * (1.0 - u) + h(1, 0) * u) * (1.0 - v) + (h(0, 1) * (1.0 - u) + h(1, 1) * u) * v }
fn fbm(x: f32, z: f32, s: u32, n: u32) -> f32 { let (mut a, mut f, mut t, mut w) = (0.5, 1.0, 0.0, 0.0); for i in 0..n { t += a * smooth(x * f, z * f, s + i); w += a; a *= 0.5; f *= 2.03 } t / w }

const SEA: i32 = 62;
/// Ground height and kind of land.
fn land(x: i32, z: i32) -> (i32, &'static str) {
    let (fx, fz) = (x as f32, z as f32);
    let near = (-(fx * fx + fz * fz) / 26000.0).exp();
    let base = fbm(fx / 520.0 + 9.3, fz / 520.0 + 4.1, 1, 5) - 0.5 + near * 0.07;
    let hills = fbm(fx / 130.0, fz / 130.0, 20, 5);
    let ridge = 1.0 - (fbm(fx / 330.0 + 40.0, fz / 330.0, 40, 5) * 2.0 - 1.0).abs();
    let peak = ((fbm(fx / 620.0 + 3.0, fz / 620.0 + 77.0, 60, 3) - 0.50) * 5.0).clamp(0.0, 1.0) * (1.0 - near);
    let river = (fbm(fx / 420.0 + 11.0, fz / 420.0 + 23.0, 80, 4) - 0.5).abs();
    let mut h = 67.0 + base * 85.0 + (hills - 0.5) * 22.0 * (1.0 - near * 0.92) + ridge.powi(3) * peak * 95.0;
    if river < 0.022 && h > 57.0 { let k = river / 0.022; h = h * k * k + 57.0 * (1.0 - k * k) }
    let mild = (-(fx * fx + fz * fz) / 90000.0).exp();
    let (warm, wet) = (fbm(fx / 700.0 + 60.0, fz / 700.0, 100, 3) + 0.06 + mild * 0.07, fbm(fx / 500.0, fz / 500.0 + 90.0, 120, 3) + mild * 0.17);
    let b = if h < 50.0 { "deep_ocean" } else if h < 60.0 { "ocean" } else if h > 118.0 { "snowy_slopes" } else if near > 0.55 { "plains" } else if warm > 0.66 && wet < 0.53 { "desert" } else if warm < 0.36 { "snowy_taiga" } else if wet > 0.55 && near < 0.12 { "forest" } else if wet > 0.50 && warm < 0.45 { "cherry_grove" } else if wet < 0.40 { "savanna" } else { "plains" };
    (h.round() as i32, b)
}
const LO: i32 = 0; const TALL: usize = 224;
struct Chunk { cells: Vec<u16>, names: Vec<String>, ids: HashMap<String, u16>, x: i32, z: i32 }
impl Chunk {
    fn put(&mut self, x: i32, y: i32, z: i32, n: &str) { let (x, z) = (x - self.x * 16, z - self.z * 16); if !(0..16).contains(&x) || !(0..16).contains(&z) || y < LO || y >= LO + TALL as i32 { return } let i = *self.ids.entry(n.into()).or_insert_with(|| { self.names.push(n.into()); self.names.len() as u16 - 1 }); self.cells[(y - LO) as usize * 256 + (z * 16 + x) as usize] = i }
    fn soft(&mut self, x: i32, y: i32, z: i32, n: &str) { let (a, b) = (x - self.x * 16, z - self.z * 16); if (0..16).contains(&a) && (0..16).contains(&b) && (LO..LO + TALL as i32).contains(&y) && self.cells[(y - LO) as usize * 256 + (b * 16 + a) as usize] == 0 { self.put(x, y, z, n) } }
}
fn tree(c: &mut Chunk, x: i32, z: i32, y: i32, b: &str) {
    let r = |s| hash(x, z, s);
    match b {
        "snowy_taiga" | "snowy_slopes" => { let t = 7 + (r(7) * 6.0) as i32; for i in 0..t { c.put(x, y + i, z, "spruce_log") } let mut w = 0; for i in 0..t - 1 { let k = t - i; w = if i % 2 == 0 { (i / 2 + 1).min(3) } else { (w - 1).max(1) }; for dx in -w..=w { for dz in -w..=w { if dx * dx + dz * dz <= w * w + 1 { c.soft(x + dx, y + k, z + dz, "spruce_leaves"); if i < 2 || hash(x + dx, z + dz, k as u32) > 0.5 { c.soft(x + dx, y + k + 1, z + dz, "snow") } } } } } c.put(x, y + t, z, "spruce_leaves") }
        "savanna" => { let t = 5 + (r(7) * 3.0) as i32; let (sx, sz) = ((r(8) * 3.0) as i32 - 1, (r(9) * 3.0) as i32 - 1); for i in 0..t { let k = (i - 2).max(0); c.put(x + sx * k / 2, y + i, z + sz * k / 2, "acacia_log") } let (tx, tz) = (x + sx * (t - 2) / 2, z + sz * (t - 2) / 2); for dx in -3i32..=3 { for dz in -3i32..=3 { if dx.abs() + dz.abs() < 5 { c.soft(tx + dx, y + t, tz + dz, "acacia_leaves"); if dx.abs() + dz.abs() < 3 { c.soft(tx + dx, y + t + 1, tz + dz, "acacia_leaves") } } } } }
        _ => { let birch = r(3) > 0.8; let (l, f) = if b == "cherry_grove" { ("cherry_log", "cherry_leaves") } else if birch { ("birch_log", "birch_leaves") } else { ("oak_log", "oak_leaves") }; let big = b == "cherry_grove" || r(4) > 0.86; let t = if big { 8 } else { 5 } + (r(7) * 3.0) as i32; let w = if big { 4 } else { 2 }; for i in 0..t { c.put(x, y + i, z, l) } for dy in -2..=(w - 1).min(2) { let q = if dy > 0 { w - dy } else { w } as f32 + 0.3; for dx in -w..=w { for dz in -w..=w { let d = ((dx * dx + dz * dz) as f32).sqrt(); if d <= q && (d < q - 1.0 || hash(x + dx, z + dz, (dy + 9) as u32) > 0.25) { c.soft(x + dx, y + t - 1 + dy, z + dz, f) } } } } }
    }
}
/// A house: stone foot, timber corners, pitched roof, lit windows.
fn house(c: &mut Chunk, x: i32, z: i32, y: i32, w: i32, d: i32, wood: &str, roof: &str) {
    for dx in 0..w { for dz in 0..d {
        for k in -5..0 { c.put(x + dx, y + k, z + dz, "cobblestone") }
        for k in 0..12 { c.put(x + dx, y + k, z + dz, "air") }
        c.put(x + dx, y - 1, z + dz, &format!("{wood}_planks"));
        let edge = dx == 0 || dz == 0 || dx == w - 1 || dz == d - 1; if !edge { if dx == w / 2 && dz == d / 2 { c.put(x + dx, y + 3, z + dz, "lantern") } continue }
        let corner = (dx == 0 || dx == w - 1) && (dz == 0 || dz == d - 1);
        for k in 0..4 { c.put(x + dx, y + k, z + dz, &if corner { format!("{wood}_log") } else if k == 0 { "cobblestone".into() } else if (k == 1 || k == 2) && (dx + dz) % 3 == 1 { "glass".into() } else if k == 3 { format!("stripped_{wood}_log") } else { "white_terracotta".to_string() }) }
    } }
    for k in 0..=(d / 2 + 1) { for dx in -1..=w { for (zz, _) in [(z - 1 + k, 0), (z + d - k, 1)] { if zz > z + d || (zz == z - 1 + k && k > (d + 1) / 2) { continue } c.put(x + dx, y + 4 + k - 1, zz, roof) } } if k > 0 { for dx in [0, w - 1] { for zz in z + k - 1..z + d - k + 1 { c.soft(x + dx, y + 3 + k, zz, &format!("{wood}_planks")) } } } }
    for k in 0..2 { c.put(x + w / 2, y + k, z, "air") } c.put(x + w - 2, y + 7, z + d / 2, "bricks"); c.put(x + w - 2, y + 8, z + d / 2, "bricks"); c.put(x + w - 2, y + 9, z + d / 2, "campfire");
}
const HOUSES: [(i32, i32, i32, i32, &str, &str); 9] = [(-34, -26, 9, 7, "oak", "dark_oak_planks"), (-12, -34, 11, 7, "spruce", "deepslate_tiles"), (14, -30, 9, 9, "oak", "bricks"), (30, -8, 7, 7, "birch", "dark_oak_planks"), (-40, 2, 9, 7, "spruce", "bricks"), (-30, 20, 11, 9, "oak", "deepslate_tiles"), (12, 22, 9, 7, "dark_oak", "stone_bricks"), (32, 14, 9, 9, "spruce", "dark_oak_planks"), (-8, 34, 7, 7, "oak", "bricks")];
fn build(cx: i32, cz: i32) -> (Chunk, Vec<&'static str>) {
    let mut c = Chunk { cells: vec![0; TALL * 256], names: vec!["air".into()], ids: [("air".to_string(), 0)].into(), x: cx, z: cz };
    let mut bio = vec!["plains"; 16];
    for dz in 0..16 { for dx in 0..16 {
        let (x, z) = (cx * 16 + dx, cz * 16 + dz); let (h, b) = land(x, z); if dx % 4 == 1 && dz % 4 == 1 { bio[(dz / 4 * 4 + dx / 4) as usize] = b }
        let (steep, r) = ((land(x + 1, z).0 - h).abs().max((land(x, z + 1).0 - h).abs()) > 2, hash(x, z, 5));
        c.put(x, 0, z, "bedrock"); for y in 1..h - 3 { c.put(x, y, z, if r > 0.985 && y % 9 == 0 { "coal_ore" } else if fbm(x as f32 / 30.0, (z + y * 2) as f32 / 30.0, 9, 2) > 0.62 { "andesite" } else { "stone" }) }
        let (sub, top) = if h <= SEA + 1 && b != "desert" { ("sand", if h < 54 && r > 0.4 { "gravel" } else if hash(x / 5, z / 5, 3) > 0.8 { "clay" } else { "sand" }) } else if b == "desert" { ("sandstone", "sand") } else if steep && h > 84 { ("stone", "stone") } else if h > 122 { ("stone", "snow_block") } else { ("dirt", "grass_block") };
        for y in (h - 3).max(1)..h { c.put(x, y, z, sub) } c.put(x, h, z, top);
        for y in h + 1..=SEA { c.put(x, y, z, "water") }
        let town = x * x + z * z < 62 * 62;
        if h < SEA - 2 { if r > 0.80 { c.put(x, h + 1, z, "seagrass"); } if hash(x, z, 12) > 0.985 { for y in h + 1..SEA - 1 { c.put(x, y, z, "kelp") } } continue }
        if b == "snowy_taiga" && h > SEA { c.put(x, h + 1, z, "snow") } if h <= SEA { continue }
        if top == "grass_block" && !town { if r > 0.80 && b != "snowy_taiga" { c.put(x, h + 1, z, "short_grass") } else if r < 0.012 { c.put(x, h + 1, z, ["poppy", "dandelion", "cornflower", "oxeye_daisy"][(hash(x / 9, z / 9, 2) * 3.99) as usize]) } if b == "cherry_grove" && r > 0.6 { c.put(x, h + 1, z, "pink_petals") } }
        if b == "desert" && r > 0.996 { for k in 1..=2 + (hash(x, z, 8) * 2.0) as i32 { c.put(x, h + k, z, "cactus") } } else if b == "desert" && r < 0.006 { c.put(x, h + 1, z, "dead_bush") }
    } }
    // Trees may reach in from next door.
    for z in cz * 16 - 5..cz * 16 + 21 { for x in cx * 16 - 5..cx * 16 + 21 { let (h, b) = land(x, z); let much = match b { "forest" => 0.035, "snowy_taiga" => 0.026, "cherry_grove" => 0.011, "plains" => 0.0018, "savanna" => 0.004, _ => 0.0 }; if h > SEA + 1 && h < 112 && hash(x, z, 77) < much && x * x + z * z > 56 * 56 && (land(x + 1, z).0 - h).abs() < 3 { tree(&mut c, x, z, h + 1, b) } } }
    if cx.abs() < 6 && cz.abs() < 6 {
        let mid = land(0, 0).0;
        for z in cz * 16..cz * 16 + 16 { for x in cx * 16..cx * 16 + 16 { let g = land(x, z).0; let wob = ((x as f32 / 9.0).sin() * 2.0) as i32; let ring = ((x * x + z * z) as f32).sqrt(); if g > SEA && ((z - wob).abs() < 2 && x.abs() < 60 || (x - wob / 2).abs() < 2 && z.abs() < 60 || (ring - 9.0).abs() < 1.6) { c.put(x, g, z, if hash(x, z, 6) > 0.6 { "gravel" } else { "dirt_path" }); c.put(x, g + 1, z, "air") } if ring < 3.4 { c.put(x, g, z, "stone_bricks"); if ring < 2.3 { c.put(x, g, z, "water") } }
            if g > SEA && x % 14 == 0 && z == 3 && x.abs() < 60 { for k in 1..4 { c.put(x, g + k, z, "oak_fence") } c.put(x, g + 4, z, "lantern") }
            // A wheat field with water down the middle.
            if (40..56).contains(&x) && (-36..-20).contains(&z) && g > SEA { c.put(x, g, z, if x == 48 { "water" } else { "farmland|moisture=7" }); c.put(x, g + 1, z, if x == 48 { "air" } else { ["wheat|age=7", "wheat|age=7", "wheat|age=6", "wheat|age=4"][(hash(x, z, 31) * 3.99) as usize] }) } } }
        for (x, z, w, d, wood, roof) in HOUSES { house(&mut c, x, z, land(x + w / 2, z + d / 2).0.max(mid.min(SEA + 3)) + 1, w, d, wood, roof) }
        // A watchtower, so there is something tall.
        let t = land(22, -44).0; for y in t..t + 22 { for dx in -3i32..=3 { for dz in -3i32..=3 { let e = dx.abs().max(dz.abs()); if e == 3 && y < t + 18 || (e <= 3 && y == t + 18) { c.put(22 + dx, y, -44 + dz, if hash(22 + dx, y * 7 + dz, 1) > 0.75 { "mossy_stone_bricks" } else if y % 6 == 4 && (dx == 0 || dz == 0) { "glass" } else { "stone_bricks" }) } if e == 3 && y == t + 19 && (dx + dz) % 2 == 0 { c.put(22 + dx, y, -44 + dz, "stone_bricks") } } } } c.put(22, t + 19, -44, "glowstone");
    }
    (c, bio)
}
/// Caves of netherrack over a sea of lava, with a roof.
fn build_nether(cx: i32, cz: i32) -> (Chunk, Vec<&'static str>) {
    let mut c = Chunk { cells: vec![0; TALL * 256], names: vec!["air".into()], ids: [("air".to_string(), 0)].into(), x: cx, z: cz };
    for z in cz * 16..cz * 16 + 16 { for x in cx * 16..cx * 16 + 16 { let (fx, fz) = (x as f32, z as f32);
        let floor = 18.0 + fbm(fx / 70.0, fz / 70.0, 200, 4) * 46.0; let roof = 128.0 - fbm(fx / 50.0, fz / 50.0, 220, 4) * 44.0; let pillar = fbm(fx / 26.0, fz / 26.0, 240, 3) > 0.70; let warped = fbm(fx / 160.0, fz / 160.0, 260, 3) > 0.52;
        for y in 0..128 { let f = y as f32; let n = if y == 0 || y == 127 { "bedrock" } else if f < floor || f > roof || pillar { if f + 1.0 >= floor && f < floor && y > 31 { if warped { "warped_nylium" } else if hash(x / 6, z / 6, 9) > 0.7 { "soul_sand" } else { "netherrack" } } else if hash(x, z, y as u32) > 0.985 { "nether_quartz_ore" } else { "netherrack" } } else if y <= 31 { "lava" } else if f + 3.0 > roof && hash(x / 4, z / 4, 5) > 0.93 { "glowstone" } else { continue }; c.put(x, y, z, n) }
        if warped && floor > 33.0 && hash(x, z, 77) > 0.99 { let y = floor as i32 + 1; for k in 0..7 { c.put(x, y + k, z, "warped_stem") } for a in -2i32..=2 { for b in -2i32..=2 { for k in 5..8 { if a.abs() + b.abs() + (k - 5) < 4 { c.soft(x + a, y + k, z + b, if hash(x + a, z + b, k as u32) > 0.92 { "shroomlight" } else { "warped_wart_block" }) } } } } }
    } }
    (c, vec!["nether_wastes"; 16])
}
/// Every block there is, three apart on a stone floor, in the order of the list.
fn showroom(cx: i32, cz: i32) -> (Chunk, Vec<&'static str>) {
    type Block = (String, Vec<(String, String)>);
    static ALL: std::sync::OnceLock<Vec<Block>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| { let v: serde_json::Value = serde_json::from_slice(&fs::read(std::env::args().nth(3).unwrap()).unwrap()).unwrap(); v.as_object().unwrap().iter().filter(|(n, _)| !n.ends_with("air")).map(|(n, v)| (n.clone(), v[1].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect())).collect() });
    let mut c = Chunk { cells: vec![0; TALL * 256], names: vec!["air".into()], ids: [("air".to_string(), 0)].into(), x: cx, z: cz };
    for z in cz * 16..cz * 16 + 16 { for x in cx * 16..cx * 16 + 16 { for y in 60..64 { c.put(x, y, z, "smooth_stone") } } }
    for (i, (n, s)) in all.iter().enumerate() {
        let (x, z) = (i as i32 % 40 * 3 - 60, i as i32 / 40 * 3 - 50);
        let say = |k: &str, v: &str| format!("{n}|{}", s.iter().map(|(a, b)| format!("{a}={}", if a == k { v } else { b })).collect::<Vec<_>>().join(","));
        let plain = if s.is_empty() { n.clone() } else { say("", "") };
        if s.iter().any(|p| p == &("half".into(), "lower".into())) { c.put(x, 65, z, &say("half", "upper")) }
        if n.ends_with("_bed") { c.put(x, 64, z - 1, &say("part", "head")) }
        c.put(x, 64, z, &plain);
    }
    (c, vec!["plains"; 16])
}
fn text(o: &mut Vec<u8>, s: &str) { o.extend((s.len() as u16).to_be_bytes()); o.extend(s.as_bytes()) }
fn tag(o: &mut Vec<u8>, t: u8, n: &str) { o.push(t); text(o, n) }
fn write(c: &Chunk, bio: &[&str]) -> Vec<u8> {
    let mut o = vec![]; tag(&mut o, 10, ""); tag(&mut o, 3, "DataVersion"); o.extend(4189i32.to_be_bytes()); tag(&mut o, 8, "Status"); text(&mut o, "minecraft:full"); tag(&mut o, 9, "sections"); o.push(10); o.extend(((TALL / 16) as i32).to_be_bytes());
    for s in 0..TALL / 16 {
        tag(&mut o, 1, "Y"); o.push(s as u8); let cells = &c.cells[s * 4096..s * 4096 + 4096]; let mut pal: Vec<u16> = vec![]; let idx: Vec<u64> = cells.iter().map(|v| pal.iter().position(|p| p == v).unwrap_or_else(|| { pal.push(*v); pal.len() - 1 }) as u64).collect();
        tag(&mut o, 10, "block_states"); tag(&mut o, 9, "palette"); o.push(10); o.extend((pal.len() as i32).to_be_bytes()); for p in &pal { tag(&mut o, 8, "Name"); let (n, state) = c.names[*p as usize].split_once('|').unwrap_or((&c.names[*p as usize], "")); text(&mut o, &format!("minecraft:{n}")); if !state.is_empty() { tag(&mut o, 10, "Properties"); for q in state.split(',') { let (k, v) = q.split_once('=').unwrap(); tag(&mut o, 8, k); text(&mut o, v) } o.push(0) } o.push(0) }
        if pal.len() > 1 { let bits = ((usize::BITS - (pal.len() - 1).leading_zeros()) as usize).max(4); let per = 64 / bits; tag(&mut o, 12, "data"); let longs: Vec<u64> = idx.chunks(per).map(|k| k.iter().enumerate().fold(0, |a, (i, v)| a | v << (i * bits))).collect(); o.extend((longs.len() as i32).to_be_bytes()); for l in longs { o.extend(l.to_be_bytes()) } } o.push(0);
        let mut names: Vec<&str> = vec![]; let at: Vec<u64> = bio.iter().map(|b| names.iter().position(|n| n == b).unwrap_or_else(|| { names.push(b); names.len() - 1 }) as u64).collect();
        tag(&mut o, 10, "biomes"); tag(&mut o, 9, "palette"); o.push(8); o.extend((names.len() as i32).to_be_bytes()); for n in &names { text(&mut o, &format!("minecraft:{n}")) }
        if names.len() > 1 { let bits = (usize::BITS - (names.len() - 1).leading_zeros()) as usize; let per = 64 / bits; let all: Vec<u64> = (0..64).map(|i| at[i % 16]).collect(); let longs: Vec<u64> = all.chunks(per).map(|k| k.iter().enumerate().fold(0, |a, (i, v)| a | v << (i * bits))).collect(); tag(&mut o, 12, "data"); o.extend((longs.len() as i32).to_be_bytes()); for l in longs { o.extend(l.to_be_bytes()) } } o.push(0); o.push(0);
    }
    o.push(0); o
}
fn main() {
    let a: Vec<String> = std::env::args().collect(); let out = Path::new(a.get(1).expect("a folder")).join("region"); let n: i32 = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(4); fs::create_dir_all(&out).unwrap();
    if let Some(s) = a.get(4).and_then(|s| s.parse().ok()) { let _ = SEED.set(s); }
    let a = &a;
    std::thread::scope(|s| for rz in -n / 2..n - n / 2 { let out = &out; s.spawn(move || for rx in -n / 2..n - n / 2 {
        let (mut head, mut body) = (vec![0u8; 8192], vec![]);
        for cz in 0..32 { for cx in 0..32 { let (c, b) = (match a.get(3).map(String::as_str) { None | Some("land") => build, Some("nether") => build_nether, _ => showroom })(rx * 32 + cx, rz * 32 + cz); let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast()); z.write_all(&write(&c, &b)).unwrap(); let z = z.finish().unwrap();
            let (at, len) = (body.len() / 4096 + 2, (z.len() + 5).div_ceil(4096)); let i = (cz * 32 + cx) as usize * 4; head[i..i + 4].copy_from_slice(&((at as u32) << 8 | len as u32).to_be_bytes()); head[4096 + i..4100 + i].copy_from_slice(&1_797_000_000u32.to_be_bytes()); body.extend((z.len() as u32 + 1).to_be_bytes()); body.push(2); body.extend(z); body.resize(body.len().div_ceil(4096) * 4096, 0) } }
        head.extend(body); fs::write(out.join(format!("r.{rx}.{rz}.mca")), head).unwrap();
    }); });
    // The start point, the way level.dat keeps it.
    let y = land(0, 5).0 + 1; let mut o = vec![]; tag(&mut o, 10, ""); tag(&mut o, 10, "Data"); for (k, v) in [("SpawnX", 0), ("SpawnY", y), ("SpawnZ", 5)] { tag(&mut o, 3, k); o.extend(v.to_be_bytes()) } o.push(0); o.push(0); let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()); z.write_all(&o).unwrap(); fs::write(Path::new(&a[1]).join("level.dat"), z.finish().unwrap()).unwrap();
}
