//! Minecraft's own block pictures, read from the copy of the game already on this PC, so the 3D map looks like the game.
//! Kiln ships none of them, changes none of them and sends them nowhere. Without the game, the map uses Kiln's own patterns.
use std::{collections::HashMap, fs, io::Read, path::{Path, PathBuf}, sync::{OnceLock, RwLock}};

pub const SIZE: usize = 16;
const PIC: usize = SIZE * SIZE * 4;
/// What a side carries besides the number of its picture.
pub const TINTED: u32 = 1 << 12;
pub const TURNED: u32 = 1 << 13;
/// The next picture in the list goes on top, and only that one takes the colour of the grass.
pub const TOPPED: u32 = 1 << 14;

#[derive(Default)]
pub struct Paint { names: HashMap<String, u32>, pub pixels: Vec<u8> }
static FROM: RwLock<Option<PathBuf>> = RwLock::new(None);
static PAINT: OnceLock<Paint> = OnceLock::new();

/// Where to read the pictures from. It counts only before the first world is opened.
pub fn read_from(file: Option<PathBuf>) { *FROM.write().unwrap() = file }
pub fn paint() -> &'static Paint { PAINT.get_or_init(|| FROM.read().unwrap().as_ref().and_then(|f| load(f)).unwrap_or_default()) }
/// How many pictures there are, then the pictures, 16 by 16 each.
pub fn packed() -> Vec<u8> { let p = &paint().pixels; let mut o = ((p.len() / PIC) as u32).to_le_bytes().to_vec(); o.extend(p); o }

/// The newest game file of the usual launchers. `roaming` is the folder where they keep theirs.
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
    all.into_iter().take(12).map(|(_, f)| f).find(|f| fs::File::open(f).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_some_and(|z| z.index_for_name("assets/minecraft/textures/block/stone.png").is_some()))
}

fn load(file: &Path) -> Option<Paint> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).ok()?).ok()?;
    let mut names: Vec<String> = z.file_names().filter_map(|n| n.strip_prefix("assets/minecraft/textures/block/")?.strip_suffix(".png")).filter(|n| !n.contains('/')).map(String::from).collect();
    names.sort(); names.truncate(2047);
    // The first place means "no picture".
    let mut p = Paint { names: HashMap::new(), pixels: vec![0; PIC] };
    for n in names {
        let mut raw = vec![];
        let Ok(f) = z.by_name(&format!("assets/minecraft/textures/block/{n}.png")) else { continue };
        if f.take(4 << 20).read_to_end(&mut raw).is_err() { continue }
        if let Some(pic) = picture(&raw) { p.names.insert(n, (p.pixels.len() / PIC) as u32); p.pixels.extend(pic) }
    }
    (p.names.len() > 8).then_some(p)
}
/// One square picture, 16 by 16. Moving ones are strips: their first square is used.
fn picture(raw: &[u8]) -> Option<Vec<u8>> {
    let mut d = png::Decoder::new(std::io::Cursor::new(raw));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if w == 0 || h < w || w > 1024 || h > 65536 || w % SIZE != 0 { return None }
    let mut b = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut b).ok()?;
    let step = i.color_type.samples();
    let at = |x: usize, y: usize| -> [u32; 4] { let q = &b[y * i.line_size + x * step..]; match step { 1 => [q[0], q[0], q[0], 255], 2 => [q[0], q[0], q[0], q[1]], 3 => [q[0], q[1], q[2], 255], _ => [q[0], q[1], q[2], q[3]] }.map(|v| v as u32) };
    let k = w / SIZE;
    let mut o = vec![0u8; PIC];
    let (mut all, mut n) = ([0u32; 3], 0);
    for y in 0..SIZE { for x in 0..SIZE {
        let (mut c, mut a) = ([0u32; 3], 0);
        for v in 0..k { for u in 0..k { let q = at(x * k + u, y * k + v); for j in 0..3 { c[j] += q[j] * q[3] } a += q[3] } }
        let p = (y * SIZE + x) * 4;
        if a > 0 { for j in 0..3 { let v = c[j] / a; o[p + j] = v as u8; all[j] += v } n += 1 }
        o[p + 3] = (a / (k * k) as u32) as u8;
    } }
    // Holes take the average colour, so nothing turns dark around them from afar.
    if n > 0 { for p in o.chunks_mut(4).filter(|p| p[3] == 0) { for j in 0..3 { p[j] = (all[j] / n) as u8 } } }
    Some(o)
}

/// The pictures of the six sides of a block: east, west, top, bottom, south, north. Zero where there is none.
pub fn skins(full: &str, tint: bool, has: &dyn Fn(&str, &str) -> bool, num: &dyn Fn(&str) -> Option<u8>) -> [u32; 6] { of(paint(), full, tint, has, num) }
fn of(p: &Paint, full: &str, tint: bool, has: &dyn Fn(&str, &str) -> bool, num: &dyn Fn(&str) -> Option<u8>) -> [u32; 6] {
    // Blocks of mods bring their own pictures, which Kiln does not read: a namesake would be a guess.
    if p.names.is_empty() || full.split_once(':').is_some_and(|(m, _)| m != "minecraft") { return [0; 6] }
    let n = full.rsplit(':').next().unwrap_or(full);
    let n = n.strip_prefix("waxed_").or(n.strip_prefix("infested_")).unwrap_or(n);
    let get = |s: &str| p.names.get(s).copied().unwrap_or(0);
    let first = |l: &[String]| l.iter().map(|s| get(s)).find(|i| *i > 0).unwrap_or(0);
    let t = if tint { TINTED } else { 0 };
    let all = |s: &str| [get(s); 6];
    let sides = |side: &str, top: &str, bottom: &str| { let s = get(side); [s, s, get(top), get(bottom), s, s] };
    match n {
        "grass_block" if !has("snowy", "true") => {
            let (side, over) = (get("grass_block_side"), get("grass_block_side_overlay"));
            let s = if side > 0 && over == side + 1 { side | TOPPED } else { side };
            return [s, s, get("grass_block_top") | t, get("dirt"), s, s];
        }
        "grass_block" => return sides("grass_block_snow", "snow", "dirt"),
        "podzol" | "mycelium" if has("snowy", "true") => return sides("grass_block_snow", "snow", "dirt"),
        "podzol" | "mycelium" => return sides(&format!("{n}_side"), &format!("{n}_top"), "dirt"),
        "crimson_nylium" | "warped_nylium" => return sides(&format!("{n}_side"), n, "netherrack"),
        "dirt_path" | "grass_path" => return sides("dirt_path_side", "dirt_path_top", "dirt"),
        "farmland" => return sides("dirt", if num("moisture") == Some(7) { "farmland_moist" } else { "farmland" }, "dirt"),
        "lava" | "flowing_lava" => return all("lava_still"), "magma_block" => return all("magma"), "snow_block" | "powder_snow_cauldron" => return all("snow"),
        "fire" | "soul_fire" => return all(&format!("{n}_0")), "bookshelf" => return sides(n, "oak_planks", "oak_planks"), "campfire" | "soul_campfire" => return all("campfire_log"),
        "mushroom_stem" => return all(n), "smooth_stone_slab" => return sides(if has("type", "double") { "smooth_stone" } else { "smooth_stone_slab_side" }, "smooth_stone", "smooth_stone"),
        // Their pictures are laid out in a way of their own.
        "lantern" | "soul_lantern" | "chain" | "iron_chain" | "end_rod" | "lightning_rod" | "bell" | "lectern" | "tripwire" | "hopper" | "dragon_egg" | "beacon" | "conduit" | "bamboo" | "scaffolding" | "grindstone" => return [0; 6],
        _ => {}
    }
    if n.ends_with("_lantern") && n.contains("copper") || n.ends_with("candle") || n.ends_with("button") || n.ends_with("_head") || n.ends_with("_skull") { return [0; 6] }
    // Shapes borrow the picture of what they are made of.
    let mut base = n.to_string();
    for e in ["_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign", "_fence_gate", "_fence", "_pressure_plate", "_stairs", "_slab", "_wall", "_carpet", "_wood", "_hyphae", "_pane"] {
        let Some(b) = n.strip_suffix(e) else { continue };
        if get(n) > 0 { break }
        let axisless = |s: &str| { let i = first(&[s.to_string()]); [i; 6] };
        if e == "_wood" { return axisless(&format!("{b}_log")) }
        if e == "_hyphae" { return axisless(&format!("{b}_stem")) }
        match b { "smooth_quartz" => return all("quartz_block_bottom"), "smooth_sandstone" => return all("sandstone_top"), "smooth_red_sandstone" => return all("red_sandstone_top"), "petrified_oak" => return all("oak_planks"), "heavy_weighted" => return all("iron_block"), "light_weighted" => return all("gold_block"), _ => {} }
        base = [format!("{b}_planks"), format!("{b}_wool"), b.to_string(), format!("{b}s"), format!("{b}_block"), format!("{b}_block_side")].into_iter().find(|s| get(s) > 0 || get(&format!("{s}_top")) > 0 || get(&format!("{s}_side")) > 0).unwrap_or(base);
        if e == "_pane" { base = b.into() }
        break;
    }
    let n = base.as_str();
    match n { "smooth_quartz" => return all("quartz_block_bottom"), "smooth_sandstone" => return all("sandstone_top"), "smooth_red_sandstone" => return all("red_sandstone_top"), _ => {} }
    // Two blocks tall, or growing in steps.
    if let Some(h) = ["upper", "lower"].into_iter().find(|h| has("half", h)) { let i = get(&format!("{n}_{}", if h == "upper" { "top" } else { "bottom" })); if i > 0 { return [i | t; 6] } }
    if let Some(a) = num("age") {
        // Carrots and potatoes look the same for a step or two.
        let a = match n { "carrots" | "potatoes" => [0, 0, 1, 1, 2, 2, 2, 3][a as usize & 7], "nether_wart" => [0, 1, 1, 2][a as usize & 3], _ => a };
        let i = get(&format!("{n}_stage{a}")); if i > 0 { return [i | t; 6] }
    }
    let n = match n { "grass" if get("short_grass") > 0 => "short_grass", "seagrass" => "seagrass", "wall_torch" => "torch", "soul_wall_torch" => "soul_torch", "redstone_wall_torch" => "redstone_torch", "pink_petals" => "pink_petals", _ => n };
    let on = has("lit", "true");
    let plain = first(&[if on { format!("{n}_on") } else { String::new() }, n.into()]);
    let top = first(&[format!("{n}_top"), format!("{n}_end"), if plain == 0 { format!("{n}_side") } else { String::new() }]);
    let top = if top > 0 { top } else { plain };
    let side = first(&[format!("{n}_side"), n.into(), format!("{n}_side0"), format!("{n}_side1"), format!("{n}_front")]);
    let side = if on && plain > 0 { plain } else { side };
    let low = match first(&[format!("{n}_bottom")]) { 0 => match n { "carved_pumpkin" | "jack_o_lantern" => get("pumpkin_top"), _ => top }, i => i };
    let mut f = [side, side, top, low, side, side];
    if matches!(n, "carved_pumpkin" | "jack_o_lantern") { let (s, u) = (get("pumpkin_side"), get("pumpkin_top")); f = [s, s, u, u, s, s] }
    // Logs, pillars and bales lie the way they were placed.
    let axis = if has("axis", "x") { Some([0, 1]) } else if has("axis", "z") { Some([4, 5]) } else { None };
    if let (Some(ends), true) = (axis, top != side) { f = [side; 6]; for k in ends { f[k] = top } for k in if ends[0] == 0 { [2, 3, 4, 5].as_slice() } else { [0, 1].as_slice() } { f[*k] |= TURNED } }
    // Furnaces and the like have a face.
    let front = first(&[if on { format!("{n}_front_on") } else { String::new() }, format!("{n}_front"), if n == "jack_o_lantern" || n == "carved_pumpkin" { n.into() } else { String::new() }]);
    if front > 0 { for (d, k) in [("east", 0), ("west", 1), ("up", 2), ("down", 3), ("south", 4), ("north", 5)] { if has("facing", d) { f[k] = front } } }
    f.map(|i| if i & 0xfff > 0 { i | t } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides_find_their_pictures() {
        let list = ["dirt", "furnace_front", "furnace_front_on", "furnace_side", "furnace_top", "grass_block_side", "grass_block_side_overlay", "grass_block_top", "oak_log", "oak_log_top", "oak_planks", "short_grass", "stone_bricks", "tall_grass_bottom", "tall_grass_top", "wheat_stage7", "white_wool"];
        let p = Paint { names: list.iter().enumerate().map(|(i, n)| (n.to_string(), i as u32 + 1)).collect(), pixels: vec![] };
        let id = |n: &str| p.names[n];
        let s = |n: &str, tint: bool, props: &[(&str, &str)]| of(&p, n, tint, &|k, v| props.contains(&(k, v)), &|k| props.iter().find(|q| q.0 == k)?.1.parse().ok());
        let g = s("minecraft:grass_block", true, &[]);
        assert!(g[0] == id("grass_block_side") | TOPPED && g[2] == id("grass_block_top") | TINTED && g[3] == id("dirt"));
        assert_eq!(s("minecraft:oak_log", false, &[("axis", "y")])[2], id("oak_log_top"));
        let l = s("minecraft:oak_log", false, &[("axis", "x")]);
        assert!(l[0] == id("oak_log_top") && l[2] == id("oak_log") | TURNED);
        let f = s("minecraft:furnace", false, &[("facing", "south"), ("lit", "true")]);
        assert!(f[4] == id("furnace_front_on") && f[0] == id("furnace_side") && f[2] == id("furnace_top"));
        assert_eq!(s("minecraft:oak_stairs", false, &[])[0], id("oak_planks"));
        assert_eq!(s("minecraft:stone_brick_wall", false, &[])[4], id("stone_bricks"));
        assert_eq!(s("minecraft:white_carpet", false, &[])[2], id("white_wool"));
        assert_eq!(s("minecraft:oak_wood", false, &[("axis", "x")])[0], id("oak_log"));
        assert_eq!(s("minecraft:tall_grass", true, &[("half", "upper")])[4], id("tall_grass_top") | TINTED);
        assert_eq!(s("minecraft:wheat", false, &[("age", "7")])[4], id("wheat_stage7"));
        assert_eq!(s("minecraft:chest", false, &[]), [0; 6]);
        assert_eq!(s("othermod:dirt", false, &[]), [0; 6]);
    }
}
