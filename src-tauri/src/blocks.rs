//! What each block looks like on the map: a colour, a surface and a shape.
//! The colours are Kiln's own, worked out from the block's name. No game files are used.

/// How a surface is painted in the 3D view. The page's shader has the same list.
pub mod mat {
    pub const PLAIN: u8 = 0; pub const ROUGH: u8 = 1; pub const LEAVES: u8 = 2; pub const WATER: u8 = 3; pub const GLOW: u8 = 4; pub const PLANKS: u8 = 5; pub const BRICKS: u8 = 6; pub const TURF: u8 = 7;
    pub const GLASS: u8 = 8; pub const BARK: u8 = 9; pub const PLANT: u8 = 10; pub const ORE: u8 = 11; pub const SAND: u8 = 12; pub const METAL: u8 = 13; pub const FLOWER: u8 = 14; pub const COBBLE: u8 = 15;
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint { No, Grass, Leaf, Water }

use crate::model::Quad;
/// Low corner and high corner, in sixteenths of a block.
pub type Cuboid = [u8; 6];
#[derive(Clone, Debug)]
pub struct Look { pub name: String, pub rgb: [u8; 3], pub mat: u8, pub tint: Tint, pub glow: u8, pub air: bool, pub wet: bool, /// Fills its whole space and hides what is behind it.
    pub solid: bool, pub boxes: Vec<Cuboid>, /// Its exact sides with the game's own pictures, when the game is on this PC.
    pub quads: Vec<Quad>, /// The picture of a plant that is a plain cross.
    pub cross: u32, /// A colour of its own that a grey picture takes on.
    pub tone: Option<[u8; 3]> }
impl Look {
    pub fn plant(&self) -> bool { self.mat == mat::PLANT || self.mat == mat::FLOWER }
    /// Only water: nothing else in the same space.
    pub fn only_water(&self) -> bool { self.wet && self.boxes.is_empty() }
}

const DYES: [(&str, u32); 16] = [("light_blue", 0x5fb4d8), ("light_gray", 0x9a9b95), ("white", 0xe6e8e8), ("orange", 0xe5812a), ("magenta", 0xb94fb0), ("yellow", 0xf0c437), ("lime", 0x7fbf2f), ("pink", 0xe690ac), ("gray", 0x4c5156), ("cyan", 0x2b8e96), ("purple", 0x7a3aa6), ("blue", 0x3a42a0), ("brown", 0x79502f), ("green", 0x577027), ("red", 0xa5302a), ("black", 0x1f2024)];
const WOODS: [(&str, u32, u32, u32); 12] = [("dark_oak", 0x4a321b, 0x3b2c1c, 0x4d7a33), ("pale_oak", 0xe0d5cf, 0x6b615c, 0x8b927c), ("oak", 0xa98852, 0x6d5532, 0x5a8f35), ("spruce", 0x79593a, 0x3f2b18, 0x436b46), ("birch", 0xc8b77e, 0xd8d7d0, 0x74964e), ("jungle", 0xa3754f, 0x59491f, 0x4b9a26), ("acacia", 0xab5d34, 0x686056, 0x7c9a32), ("mangrove", 0x793a34, 0x584529, 0x5d9133), ("cherry", 0xe3b5ad, 0x38222c, 0xe9aecb), ("crimson", 0x6d3349, 0x63222b, 0x7a0a0b), ("warped", 0x2d6d69, 0x39595b, 0x17807b), ("bamboo", 0xc4ae52, 0x7f9042, 0x5d8f2b)];
/// Names whose colour the rules below would miss. Longer names win over shorter ones they contain.
const KNOWN: &[(&str, u32, u8)] = {
    use mat::*;
    &[("grass_block", 0x7fae4c, TURF), ("podzol", 0x5e4020, TURF), ("mycelium", 0x70636a, TURF), ("dirt_path", 0x957c43, ROUGH), ("coarse_dirt", 0x77553b, ROUGH), ("rooted_dirt", 0x90684d, ROUGH), ("farmland", 0x6a4427, ROUGH), ("dirt", 0x866043, ROUGH), ("mud_bricks", 0x89684f, BRICKS), ("packed_mud", 0x8e6b50, ROUGH), ("mud", 0x3c3a3d, ROUGH), ("clay", 0xa1a6b3, SAND), ("gravel", 0x84807e, COBBLE), ("red_sandstone", 0xba6320, SAND), ("red_sand", 0xbf6721, SAND), ("sandstone", 0xd8cb9b, SAND), ("soul_sand", 0x513f33, SAND), ("soul_soil", 0x4c3a2f, ROUGH), ("suspicious_sand", 0xdacfa0, SAND), ("sand", 0xdbcfa3, SAND),
    ("mossy_cobblestone", 0x6e775f, COBBLE), ("mossy_stone_brick", 0x737a69, BRICKS), ("cobblestone", 0x807f7f, COBBLE), ("cobbled_deepslate", 0x4d4d51, COBBLE), ("deepslate_brick", 0x474748, BRICKS), ("deepslate_tile", 0x373738, BRICKS), ("deepslate", 0x515154, ROUGH), ("smooth_stone", 0xa0a0a0, PLAIN), ("stone_brick", 0x7b7a7b, BRICKS), ("stonecutter", 0x7b7671, METAL), ("grindstone", 0x8e8e8e, PLAIN), ("blackstone", 0x2b252b, ROUGH), ("end_stone", 0xdcdf9f, ROUGH), ("dripstone", 0x866c5d, ROUGH), ("glowstone", 0xe0b060, GLOW), ("redstone_lamp", 0x8a4a28, PLAIN), ("redstone_block", 0xaf1905, METAL), ("redstone_wire", 0x9a1206, PLAIN), ("lodestone", 0x939599, PLAIN), ("stone", 0x7f7f7f, ROUGH),
    ("granite", 0x966856, ROUGH), ("diorite", 0xbdbdbe, ROUGH), ("andesite", 0x88898a, ROUGH), ("calcite", 0xdfe0dc, PLAIN), ("cinnabar", 0xa8412f, ROUGH), ("sulfur", 0xd3c04c, ROUGH), ("tuff", 0x6c6d66, ROUGH), ("basalt", 0x4c4a50, BARK), ("bedrock", 0x4a4a4a, COBBLE), ("obsidian", 0x15101f, METAL), ("netherrack", 0x65292a, ROUGH), ("nether_brick", 0x2d161a, BRICKS), ("nether_wart_block", 0x740300, LEAVES), ("nether_wart", 0x8a1a18, PLANT), ("shroomlight", 0xf0944a, GLOW), ("magma_block", 0x93441f, GLOW), ("lava", 0xe2641a, GLOW), ("fire", 0xf0922c, GLOW), ("nylium", 0x7f2424, ROUGH), ("ancient_debris", 0x614841, METAL), ("sculk", 0x0d2a33, ORE), ("quartz_bricks", 0xeae5dd, BRICKS), ("quartz", 0xebe5de, PLAIN), ("purpur", 0xa97ca9, BRICKS), ("chorus", 0x7a5a7a, BARK), ("prismarine_brick", 0x63ab9e, BRICKS), ("dark_prismarine", 0x335b4b, BRICKS), ("sea_lantern", 0xacc7be, GLOW), ("prismarine", 0x639c97, COBBLE),
    ("snow", 0xf3f7f8, PLAIN), ("blue_ice", 0x74a7fd, METAL), ("frosted_ice", 0x91b7fd, METAL), ("ice", 0x9dc0f7, METAL), ("water", 0x3f76c4, WATER), ("bubble_column", 0x3f76c4, WATER), ("moss", 0x596d2d, LEAVES), ("azalea", 0x657c30, LEAVES), ("vine", 0x4f7a2c, LEAVES), ("lichen", 0x70836f, PLAIN), ("lily_pad", 0x208030, LEAVES), ("cactus", 0x557f2b, BARK), ("sugar_cane", 0x8bb868, PLANT), ("kelp", 0x567d2d, PLANT), ("seagrass", 0x347f38, PLANT), ("sea_pickle", 0x5a6128, PLAIN), ("melon", 0x6f911f, BARK), ("jack_o_lantern", 0xd88f2c, GLOW), ("pumpkin", 0xc37518, BARK), ("hay_block", 0xa68a26, BARK), ("honeycomb", 0xe5941e, ROUGH), ("honey", 0xf5a935, PLAIN), ("slime", 0x70b05c, PLAIN), ("resin", 0xe0561f, PLAIN), ("sponge", 0xc4c04b, ROUGH), ("cobweb", 0xdfe3e4, PLANT), ("web", 0xdfe3e4, PLANT),
    ("coal", 0x18181a, ORE), ("iron", 0xd6d6d4, METAL), ("gold", 0xf4cd3e, METAL), ("diamond", 0x64ddd5, METAL), ("emerald", 0x2ccb58, METAL), ("lapis", 0x1f459a, METAL), ("netherite", 0x443e40, METAL), ("amethyst", 0x8762bd, METAL), ("oxidized", 0x53a486, METAL), ("weathered", 0x6c996e, METAL), ("exposed", 0xa17e68, METAL), ("copper", 0xc06c50, METAL), ("lightning_rod", 0xc06c50, METAL), ("beacon", 0x78dcd4, GLOW), ("conduit", 0xa08c71, GLOW), ("end_rod", 0xe6e0d2, GLOW), ("froglight", 0xf4eacb, GLOW), ("lantern", 0xf0b050, GLOW), ("torch", 0xffc65a, GLOW), ("campfire", 0xd98a3a, GLOW), ("candle", 0xe4cb9b, PLAIN), ("glass", 0xc4dfe3, GLASS), ("brick", 0x97624f, BRICKS), ("terracotta", 0x985f44, PLAIN),
    ("bookshelf", 0x7c6238, PLANKS), ("crafting_table", 0x7b4f2c, PLANKS), ("cartography_table", 0x6a5340, PLANKS), ("fletching_table", 0xc5b586, PLANKS), ("smithing_table", 0x3a3c4a, METAL), ("lectern", 0xae8a50, PLANKS), ("composter", 0x72481f, PLANKS), ("barrel", 0x876437, PLANKS), ("ender_chest", 0x2b3b3b, METAL), ("chest", 0xa3752c, PLANKS), ("loom", 0x8f7759, PLANKS), ("beehive", 0xb0905c, PLANKS), ("bee_nest", 0xc99a45, ROUGH), ("scaffolding", 0xb09355, PLANKS), ("ladder", 0x7c5f36, PLANKS), ("note_block", 0x5a3b28, PLANKS), ("jukebox", 0x5e4231, PLANKS), ("blast_furnace", 0x515051, METAL), ("smoker", 0x555350, COBBLE), ("furnace", 0x6f6f6f, COBBLE), ("dispenser", 0x7a7a7a, COBBLE), ("dropper", 0x7a7a7a, COBBLE), ("crafter", 0x706a6a, METAL), ("observer", 0x646464, COBBLE), ("piston", 0x9a8260, PLANKS), ("hopper", 0x4a4b4e, METAL), ("cauldron", 0x4a494a, METAL), ("anvil", 0x444444, METAL), ("rail", 0x83765f, METAL), ("chain", 0x33394a, METAL), ("spawner", 0x25333f, METAL), ("vault", 0x3b4a52, METAL), ("tnt", 0xb8402f, PLAIN), ("target", 0xe2aa9d, PLAIN), ("enchanting_table", 0x7f2027, METAL), ("brewing_stand", 0x7a6551, METAL), ("respawn_anchor", 0x4b1a8a, GLOW), ("end_portal", 0x17303a, GLOW), ("end_gateway", 0x17303a, GLOW), ("nether_portal", 0x8135d8, GLOW), ("dragon_egg", 0x0d0910, METAL), ("command_block", 0xb1845f, METAL), ("bell", 0xf0c23c, METAL), ("flower_pot", 0x7c4535, PLAIN), ("decorated_pot", 0x94523f, PLAIN), ("cake", 0xeee0dc, PLAIN), ("skull", 0xc4c4c4, PLAIN), ("head", 0x9a8a72, PLAIN),
    ("mushroom_stem", 0xcbc4b9, PLAIN), ("red_mushroom_block", 0xc82f2d, PLAIN), ("brown_mushroom_block", 0x957050, PLAIN), ("red_mushroom", 0xd84b43, FLOWER), ("brown_mushroom", 0x9a755c, FLOWER), ("fungus", 0xa03a34, FLOWER), ("roots", 0x7f8a4a, PLANT), ("sprouts", 0x139486, PLANT), ("wheat", 0xc9b14d, PLANT), ("carrots", 0x4f9a35, PLANT), ("potatoes", 0x5b9a43, PLANT), ("beetroots", 0x5f8a42, PLANT), ("sweet_berry", 0x3f6a42, PLANT), ("bush", 0x7a6a3a, PLANT), ("dripleaf", 0x6f8d33, PLANT), ("spore_blossom", 0xcf6199, FLOWER), ("sapling", 0x5a8a35, PLANT), ("propagule", 0x5fae52, PLANT), ("stem", 0x8f9a3c, PLANT), ("fern", 0x7fae4c, PLANT), ("tall_grass", 0x7fae4c, PLANT), ("short_grass", 0x7fae4c, PLANT), ("leaf_litter", 0x8a5a34, PLAIN), ("wildflowers", 0xe8d35a, FLOWER), ("petals", 0xf0b5d5, FLOWER), ("dandelion", 0xf4d32e, FLOWER), ("poppy", 0xd8382e, FLOWER), ("blue_orchid", 0x33a9e0, FLOWER), ("allium", 0xb27adf, FLOWER), ("azure_bluet", 0xe6ecd8, FLOWER), ("red_tulip", 0xd9402c, FLOWER), ("orange_tulip", 0xe28336, FLOWER), ("white_tulip", 0xe4ebe4, FLOWER), ("pink_tulip", 0xe5a5cf, FLOWER), ("oxeye_daisy", 0xeaeadd, FLOWER), ("cornflower", 0x4a6be0, FLOWER), ("lily_of_the_valley", 0xeff4ef, FLOWER), ("wither_rose", 0x24251c, FLOWER), ("torchflower", 0xe88a30, FLOWER), ("pitcher", 0x7a8fc0, FLOWER), ("sunflower", 0xf5cf2e, FLOWER), ("lilac", 0xc79ad0, FLOWER), ("rose_bush", 0xc43a30, FLOWER), ("peony", 0xe3b4e3, FLOWER), ("eyeblossom", 0xe07a35, FLOWER), ("tube_coral", 0x3257cf, PLANT), ("brain_coral", 0xcf5b9f, PLANT), ("bubble_coral", 0xa517a2, PLANT), ("fire_coral", 0xa4232f, PLANT), ("horn_coral", 0xd8c842, PLANT)]
};
const fn split(c: u32) -> [u8; 3] { [(c >> 16) as u8, (c >> 8) as u8, c as u8] }
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] { std::array::from_fn(|i| (a[i] as f32 * (1.0 - t) + b[i] as f32 * t) as u8) }

fn colour(n: &str) -> (u32, u8) {
    if n.ends_with("_ore") { return (match n { _ if n.contains("nether") => 0x6e3a30, _ if n.contains("deepslate") => 0x58585c, _ => 0x848280 }, mat::ORE) }
    if let Some((dye, c)) = DYES.iter().find(|(d, _)| n.strip_prefix(d).is_some_and(|r| r.starts_with('_'))) {
        let t = |to: u32, by: f32| { let [r, g, b] = mix(split(*c), split(to), by); (r as u32) << 16 | (g as u32) << 8 | b as u32 };
        let rest = &n[dye.len() + 1..];
        match rest {
            "terracotta" => return (t(0x8a5a42, 0.55), mat::PLAIN),
            "glazed_terracotta" | "concrete" | "shulker_box" => return (*c, mat::PLAIN),
            "concrete_powder" => return (t(0xffffff, 0.14), mat::SAND),
            "wool" | "carpet" | "bed" | "banner" | "wall_banner" => return (t(0xffffff, 0.05), mat::ROUGH),
            "candle" | "candle_cake" => return (*c, mat::PLAIN),
            r if r.contains("glass") => return (*c, mat::GLASS),
            _ => {}
        }
    }
    if n.contains("bamboo_mosaic") { return (0xbea94e, mat::PLANKS) }
    if n == "bamboo" || n == "bamboo_sapling" { return (0x6a9a2c, mat::BARK) }
    if let Some((w, planks, log, leaves)) = WOODS.iter().find(|(w, ..)| n.starts_with(w) || n.strip_prefix("stripped_").is_some_and(|r| r.starts_with(w))) {
        let rest = n.trim_start_matches("stripped_")[w.len()..].trim_start_matches('_');
        match rest {
            "leaves" => return (*leaves, mat::LEAVES),
            "log" | "wood" | "stem" | "hyphae" | "block" => return if n.starts_with("stripped") { (*planks, mat::BARK) } else { (*log, mat::BARK) },
            "sapling" | "propagule" | "roots" | "fungus" | "nylium" | "hanging_moss" => return (*leaves, if rest == "nylium" { mat::ROUGH } else { mat::PLANT }),
            _ => return (*planks, mat::PLANKS),
        }
    }
    if let Some((_, c, m)) = KNOWN.iter().filter(|(k, ..)| n.contains(k)).max_by_key(|(k, ..)| k.len()) { return (*c, *m) }
    // Blocks from mods and future versions: the usual words still say a lot.
    for (word, c, m) in [("leaves", 0x5a8f35, mat::LEAVES), ("leaf", 0x5a8f35, mat::LEAVES), ("log", 0x6d5532, mat::BARK), ("wood", 0x8a6a42, mat::BARK), ("plank", 0xa98852, mat::PLANKS), ("grass", 0x7fae4c, mat::PLANT), ("flower", 0xd8708a, mat::FLOWER), ("ore", 0x848280, mat::ORE), ("rock", 0x7f7f7f, mat::ROUGH), ("tile", 0x8a8580, mat::BRICKS), ("lamp", 0xf0d080, mat::GLOW), ("light", 0xf0d080, mat::GLOW), ("metal", 0x9a9ea2, mat::METAL), ("steel", 0x9a9ea2, mat::METAL), ("coral", 0xc86a9a, mat::PLAIN), ("crop", 0x7a9a3c, mat::PLANT)] { if n.contains(word) { return (c, m) } }
    let k = n.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    (0x707070 + (k % 30) * 0x010000 + (k / 30 % 30) * 0x000100 + k / 900 % 30, mat::PLAIN)
}

/// Everything about one state of one block. `has("half", "top")` says whether the state has that value.
pub fn look(full: &str, state: &[(&str, &str)]) -> Look {
    let has = |k: &str, v: &str| state.contains(&(k, v));
    let num = |k: &str| state.iter().find(|p| p.0 == k).and_then(|p| p.1.parse::<u8>().ok());
    let n = full.rsplit(':').next().unwrap_or(full);
    let mut l = Look { name: n.into(), rgb: [0; 3], mat: 0, tint: Tint::No, glow: 0, air: false, wet: false, solid: false, boxes: vec![], quads: vec![], cross: 0, tone: None };
    if matches!(n, "air" | "cave_air" | "void_air" | "light" | "barrier" | "structure_void" | "moving_piston") { l.air = !has("waterlogged", "true"); l.wet = !l.air; if l.wet { l.rgb = split(0x3f76c4); l.mat = mat::WATER; l.tint = Tint::Water } return l }
    let (c, m) = colour(n);
    (l.rgb, l.mat) = (split(c), m);
    l.wet = matches!(n, "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "flowing_water") || has("waterlogged", "true");
    if matches!(n, "water" | "bubble_column" | "flowing_water") { l.tint = Tint::Water; return l }
    l.tint = match n {
        "grass_block" | "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern" | "sugar_cane" | "bush" | "potted_fern" | "pink_petals" | "wildflowers" => Tint::Grass,
        "vine" | "oak_leaves" | "dark_oak_leaves" | "jungle_leaves" | "acacia_leaves" | "mangrove_leaves" => Tint::Leaf, _ => Tint::No };
    if n == "grass" { l.mat = mat::PLANT; l.rgb = split(0x7fae4c) }
    let snowy = has("snowy", "true");
    if snowy && l.mat == mat::TURF { l.rgb = split(0xf3f7f8); l.tint = Tint::No }
    let lit = has("lit", "true") || !has("lit", "false");
    l.glow = match n {
        "lava" | "flowing_lava" | "glowstone" | "sea_lantern" | "shroomlight" | "beacon" | "jack_o_lantern" | "end_portal" | "end_gateway" | "conduit" | "lantern" | "fire" => 15, _ if n.ends_with("froglight") => 15,
        "redstone_lamp" if has("lit", "true") => 15, "furnace" | "blast_furnace" | "smoker" if has("lit", "true") => 13, "campfire" if lit => 15, "soul_campfire" if lit => 10,
        "end_rod" => 14, "nether_portal" => 11, "soul_lantern" | "soul_fire" | "crying_obsidian" => 10, "ender_chest" | "glow_lichen" => 7, "magma_block" => 3, "respawn_anchor" => if has("charges", "0") { 0 } else { 11 }, "cave_vines" | "cave_vines_plant" if has("berries", "true") => 14,
        _ if n.contains("copper_lantern") || n.contains("copper_torch") => 14, _ if n.contains("copper_bulb") && has("lit", "true") => 12,
        _ if n.ends_with("torch") => if n.starts_with("redstone") { if lit { 7 } else { 0 } } else if n.starts_with("soul") { 10 } else { 14 }, _ if n.ends_with("candle") && has("lit", "true") => 3 * num("candles").unwrap_or(1), _ => 0 }.min(15);
    if n == "redstone_lamp" && l.glow > 0 { (l.rgb, l.mat) = (split(0xf0c078), mat::GLOW) }
    if n.starts_with("soul_") && l.glow == 10 { l.rgb = split(0x6adfe0) }
    if l.mat == mat::GLOW && l.glow == 0 && !matches!(n, "magma_block") { l.mat = mat::PLAIN }

    // ---- shape
    let full_block: Cuboid = [0, 0, 0, 16, 16, 16];
    let low = |y: u8| vec![[0, 0, 0, 16, y, 16]];
    let side = |t: u8| if has("facing", "north") { vec![[0, 0, 16 - t, 16, 16, 16]] } else if has("facing", "south") { vec![[0, 0, 0, 16, 16, t]] } else if has("facing", "west") { vec![[16 - t, 0, 0, 16, 16, 16]] } else { vec![[0, 0, 0, t, 16, 16]] };
    let arms = |w: u8, y0: u8, y1: u8, post: u8, tall: u8| {
        let (a, b) = (8 - w, 8 + w);
        let on = |d: &str| has(d, "true") || has(d, "low") || has(d, "tall");
        let mut v = vec![[8 - post, 0, 8 - post, 8 + post, tall, 8 + post]];
        if on("north") { v.push([a, y0, 0, b, y1, 8 - post]) } if on("south") { v.push([a, y0, 8 + post, b, y1, 16]) } if on("west") { v.push([0, y0, a, 8 - post, y1, b]) } if on("east") { v.push([8 + post, y0, a, 16, y1, b]) }
        v
    };
    l.boxes = match n {
        _ if l.plant() => vec![[0, 0, 0, 16, if n.contains("carpet") { 1 } else { 14 }, 16]],
        _ if n.ends_with("_slab") => if has("type", "double") { vec![full_block] } else if has("type", "top") { vec![[0, 8, 0, 16, 16, 16]] } else { low(8) },
        _ if n.ends_with("_stairs") => {
            let top = has("half", "top");
            let (y0, y1) = if top { (0, 8) } else { (8, 16) };
            let back: Cuboid = if has("facing", "north") { [0, y0, 0, 16, y1, 8] } else if has("facing", "south") { [0, y0, 8, 16, y1, 16] } else if has("facing", "west") { [0, y0, 0, 8, y1, 16] } else { [8, y0, 0, 16, y1, 16] };
            vec![if top { [0, 8, 0, 16, 16, 16] } else { [0, 0, 0, 16, 8, 16] }, back]
        }
        "snow" => match num("layers").unwrap_or(1) { 8.. => vec![full_block], k => low(k.max(1) * 2) },
        _ if n.ends_with("carpet") || n == "leaf_litter" || n == "lily_pad" || n.ends_with("pressure_plate") || n == "redstone_wire" || n.ends_with("rail") => low(1),
        _ if n.ends_with("fence") => arms(1, 6, 15, 2, 16), _ if n.ends_with("_wall") => arms(3, 0, 14, 4, 16),
        _ if n.ends_with("glass_pane") || n == "iron_bars" || n.ends_with("copper_bars") => arms(1, 0, 16, 1, 16),
        _ if n.ends_with("fence_gate") => if has("facing", "north") || has("facing", "south") { vec![[0, 5, 7, 16, 16, 9]] } else { vec![[7, 5, 0, 9, 16, 16]] },
        _ if n.ends_with("trapdoor") => if has("open", "true") { side(3) } else if has("half", "top") { vec![[0, 13, 0, 16, 16, 16]] } else { low(3) },
        _ if n.ends_with("_door") => side(3), "ladder" | "vine" | "glow_lichen" => side(1), _ if n.contains("wall_sign") || n.contains("wall_banner") => side(2),
        _ if n.ends_with("_sign") => vec![[7, 0, 7, 9, 9, 9], [0, 9, 7, 16, 16, 9]], _ if n.ends_with("_banner") => vec![[7, 0, 7, 9, 16, 9]],
        _ if n.ends_with("torch") => vec![[7, 0, 7, 9, 10, 9]], _ if n.ends_with("lantern") && n != "sea_lantern" && n != "jack_o_lantern" => vec![[5, 0, 5, 11, 9, 11]], "end_rod" | "lightning_rod" | "chain" | "iron_chain" | "bamboo" => vec![[7, 0, 7, 9, 16, 9]],
        _ if n.ends_with("button") || n == "lever" || n == "tripwire_hook" => vec![[6, 0, 6, 10, 2, 10]], "tripwire" | "string" => vec![[0, 1, 7, 16, 2, 9]],
        "farmland" | "dirt_path" | "grass_path" => low(15), "soul_sand" | "mud" => low(14), _ if n.ends_with("_bed") || n == "bed" => low(9), "cake" => vec![[1, 0, 1, 15, 8, 15]], "enchanting_table" => low(12), "stonecutter" | "daylight_detector" => low(8), "repeater" | "comparator" => low(2),
        "chest" | "trapped_chest" | "ender_chest" => vec![[1, 0, 1, 15, 14, 15]], "cactus" => vec![[1, 0, 1, 15, 16, 15]], _ if n.ends_with("campfire") => low(7), _ if n.ends_with("candle") => vec![[7, 0, 7, 9, 6, 9]], "heavy_core" => vec![[4, 0, 4, 12, 8, 12]], _ if n.ends_with("golem_statue") => vec![[5, 0, 6, 11, 5, 10], [4, 5, 5, 12, 11, 11], [4, 11, 4, 12, 16, 12]], "flower_pot" | "sea_pickle" => vec![[5, 0, 5, 11, 6, 11]], _ if n.starts_with("potted_") => vec![[5, 0, 5, 11, 12, 11]], _ if n.ends_with("skull") || n.ends_with("_head") => vec![[4, 0, 4, 12, 8, 12]],
        _ if n.ends_with("anvil") => vec![[2, 0, 2, 14, 4, 14], [0, 10, 3, 16, 16, 13], [5, 4, 5, 11, 10, 11]], "hopper" => vec![[0, 10, 0, 16, 16, 16], [4, 4, 4, 12, 10, 12]], "lectern" => vec![[0, 0, 0, 16, 2, 16], [4, 2, 4, 12, 13, 12], [1, 12, 1, 15, 15, 15]], "dragon_egg" => vec![[2, 0, 2, 14, 15, 14]], "pointed_dripstone" => vec![[5, 0, 5, 11, 16, 11]], "chorus_plant" => vec![[3, 0, 3, 13, 16, 13]],
        "nether_portal" => if has("axis", "z") { vec![[6, 0, 0, 10, 16, 16]] } else { vec![[0, 0, 6, 16, 16, 10]] }, "lava" | "flowing_lava" => low(if num("level").unwrap_or(0) == 0 { 14 } else { 11 }), _ => vec![full_block] };
    l.solid = l.boxes == [full_block] && l.mat != mat::GLASS && l.mat != mat::LEAVES && !matches!(n, "slime_block" | "honey_block" | "scaffolding" | "spawner" | "trial_spawner");
    dress(&mut l, full, state);
    l
}

/// Put on the game's own shape and pictures.
fn dress(l: &mut Look, full: &str, state: &[(&str, &str)]) {
    let g = crate::paint::paint();
    // Blocks of mods bring their own pictures, which Kiln does not read: a namesake would be a guess.
    if g.empty() || full.split_once(':').is_some_and(|(m, _)| m != "minecraft") { return }
    let n = l.name.as_str();
    let num = |k: &str| state.iter().find(|p| p.0 == k).and_then(|p| p.1.parse::<u32>().ok()).unwrap_or(0);
    l.quads = crate::model::quads(&g, n, state);
    if matches!(n, "lava" | "flowing_lava") { let i = g.layer("block/lava_still"); if i > 0 { l.quads = crate::model::block(i, l.boxes[0][4]) } }
    if l.quads.is_empty() { return }
    l.cross = crate::model::is_cross(&l.quads).unwrap_or(0);
    let c = match n {
        "spruce_leaves" => 0x619961, "birch_leaves" => 0x80a755, "lily_pad" => 0x208030, "leaf_litter" => 0xa07a4a, "attached_melon_stem" | "attached_pumpkin_stem" => 0xe0c71c, "water_cauldron" => 0x3f76e4,
        "melon_stem" | "pumpkin_stem" => { let a = num("age").min(7); (a * 32) << 16 | (255 - a * 8) << 8 | a * 4 }
        "redstone_wire" => { let p = num("power").min(15); if p == 0 { 0x4b0000 } else { (p * 10 + 102) << 16 | (p.saturating_sub(9) * 8) << 8 } }
        _ if n.ends_with("_banner") => DYES.iter().filter(|(d, _)| n.starts_with(d)).max_by_key(|d| d.0.len()).map_or(0xffffff, |d| d.1), _ => 0xffffff };
    if l.tint == Tint::No && l.quads.iter().any(|q| q.skin & crate::paint::TINTED > 0) { l.tone = Some(split(c)) }
    // Whether it hides what is behind it is for its pictures to say.
    l.solid = l.mat != mat::LEAVES && (0..6).all(|d| l.quads.iter().any(|q| q.dir == d && q.full && g.solid(q.skin & 0xfff)));
}

/// Grass, leaves and water take their colour from the place they grow in.
pub fn biome(full: &str) -> [[u8; 3]; 3] {
    let n = full.rsplit(':').next().unwrap_or(full);
    let has = |l: &[&str]| l.iter().any(|w| n.contains(w));
    let (g, f) = if has(&["badlands", "mesa"]) { (0x93814b, 0x9c8049) } else if has(&["desert", "savanna"]) { (0xbdb455, 0xaca43c) } else if has(&["jungle"]) { (0x58c33e, 0x38b51c) } else if n.contains("mangrove") { (0x6d7039, 0x8cae30) } else if n.contains("swamp") { (0x66703a, 0x697036) } else if has(&["dark_forest", "roofed"]) { (0x527b34, 0x56a52c) } else if n.contains("pale_garden") { (0x788277, 0x878d76) } else if n.contains("cherry") { (0xb0d668, 0xb3d766) }
        else if n.contains("lush") { (0x6fbd45, 0x60a82c) } else if n.contains("mushroom") { (0x58c741, 0x33b518) } else if n.contains("meadow") { (0x80b973, 0x63a452) } else if n.contains("birch") { (0x88b965, 0x6ba83f) } else if has(&["snowy", "frozen", "ice", "peaks", "slopes", "grove"]) { (0x80b395, 0x60a079) } else if has(&["taiga", "windswept", "hills", "extreme"]) { (0x86b482, 0x68a35c) } else if n.contains("forest") { (0x77bd57, 0x58ab2f) } else if n.contains("ocean") || n.contains("river") { (0x8cb86f, 0x70a64a) } else { (0x8fb958, 0x75a92e) };
    let w = if n.contains("warm") { 0x3fcfe0 } else if n.contains("lukewarm") { 0x43c0e0 } else if n.contains("frozen") { 0x3a50b8 } else if n.contains("cold") { 0x3a5dc6 } else if n.contains("mangrove") { 0x3a7a6a } else if n.contains("swamp") { 0x5f7a5e } else if n.contains("pale_garden") { 0x74828c } else if n.contains("meadow") { 0x1c56bf } else if n.contains("cherry") { 0x5cb5e5 } else { 0x3f76d0 };
    [split(g), split(f), split(w)]
}

/// Worlds from before Minecraft 1.13 number their blocks.
pub fn old_name(id: u16, data: u8) -> String {
    let dye = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"][data as usize & 15];
    let wood = |d: u8| ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"][(d as usize).min(5)];
    let s = match id {
        1 => ["stone", "granite", "polished_granite", "diorite", "polished_diorite", "andesite", "polished_andesite"][(data as usize).min(6)].into(), 3 => ["dirt", "coarse_dirt", "podzol"][(data as usize).min(2)].into(), 5 => format!("{}_planks", wood(data)), 6 => format!("{}_sapling", wood(data & 7)), 12 => if data == 1 { "red_sand" } else { "sand" }.into(),
        17 => format!("{}_log", wood(data & 3)), 162 => format!("{}_log", wood(4 + (data & 1))), 18 => format!("{}_leaves", wood(data & 3)), 161 => format!("{}_leaves", wood(4 + (data & 1))), 31 => if data == 2 { "fern" } else { "short_grass" }.into(), 35 => format!("{dye}_wool"), 95 => format!("{dye}_stained_glass"), 159 => format!("{dye}_terracotta"), 160 => format!("{dye}_stained_glass_pane"), 171 => format!("{dye}_carpet"), 251 => format!("{dye}_concrete"), 252 => format!("{dye}_concrete_powder"),
        126 => format!("{}_slab", wood(data & 7)), 44 => ["smooth_stone_slab", "sandstone_slab", "oak_slab", "cobblestone_slab", "brick_slab", "stone_brick_slab", "nether_brick_slab", "quartz_slab"][data as usize & 7].into(), 235..=250 => "white_glazed_terracotta".into(), 219..=234 => "purple_shulker_box".into(),
        _ => {
            const N: &[(u16, &str)] = &[(0, "air"), (2, "grass_block"), (4, "cobblestone"), (7, "bedrock"), (8, "water"), (9, "water"), (10, "lava"), (11, "lava"), (13, "gravel"), (14, "gold_ore"), (15, "iron_ore"), (16, "coal_ore"), (19, "sponge"), (20, "glass"), (21, "lapis_ore"), (22, "lapis_block"), (23, "dispenser"), (24, "sandstone"), (25, "note_block"), (26, "red_bed"), (27, "powered_rail"), (28, "detector_rail"), (29, "sticky_piston"), (30, "cobweb"), (32, "dead_bush"), (33, "piston"), (37, "dandelion"), (38, "poppy"), (39, "brown_mushroom"), (40, "red_mushroom"), (41, "gold_block"), (42, "iron_block"), (43, "smooth_stone"), (45, "bricks"), (46, "tnt"), (47, "bookshelf"), (48, "mossy_cobblestone"), (49, "obsidian"), (50, "torch"), (51, "fire"), (52, "spawner"), (53, "oak_stairs"), (54, "chest"), (55, "redstone_wire"), (56, "diamond_ore"), (57, "diamond_block"), (58, "crafting_table"), (59, "wheat"), (60, "farmland"), (61, "furnace"), (62, "furnace"), (63, "oak_sign"), (64, "oak_door"), (65, "ladder"), (66, "rail"), (67, "cobblestone_stairs"), (68, "oak_wall_sign"), (69, "lever"), (70, "stone_pressure_plate"), (71, "iron_door"), (72, "oak_pressure_plate"), (73, "redstone_ore"), (74, "redstone_ore"), (76, "redstone_torch"), (77, "stone_button"), (78, "snow"), (79, "ice"), (80, "snow_block"), (81, "cactus"), (82, "clay"), (83, "sugar_cane"), (84, "jukebox"), (85, "oak_fence"), (86, "pumpkin"), (87, "netherrack"), (88, "soul_sand"), (89, "glowstone"), (90, "nether_portal"), (91, "jack_o_lantern"), (92, "cake"), (96, "oak_trapdoor"), (97, "stone"), (98, "stone_bricks"), (99, "brown_mushroom_block"), (100, "red_mushroom_block"), (101, "iron_bars"), (102, "glass_pane"), (103, "melon"), (106, "vine"), (107, "oak_fence_gate"), (108, "brick_stairs"), (109, "stone_brick_stairs"), (110, "mycelium"), (111, "lily_pad"), (112, "nether_bricks"), (113, "nether_brick_fence"), (114, "nether_brick_stairs"), (115, "nether_wart"), (116, "enchanting_table"), (118, "cauldron"), (120, "end_portal_frame"), (121, "end_stone"), (123, "redstone_lamp"), (124, "redstone_lamp"), (125, "oak_planks"), (128, "sandstone_stairs"), (129, "emerald_ore"), (130, "ender_chest"), (133, "emerald_block"), (134, "spruce_stairs"), (135, "birch_stairs"), (136, "jungle_stairs"), (138, "beacon"), (139, "cobblestone_wall"), (141, "carrots"), (142, "potatoes"), (145, "anvil"), (146, "chest"), (152, "redstone_block"), (153, "nether_quartz_ore"), (154, "hopper"), (155, "quartz_block"), (156, "quartz_stairs"), (157, "rail"), (158, "dropper"), (163, "acacia_stairs"), (164, "dark_oak_stairs"), (165, "slime_block"), (166, "barrier"), (167, "iron_trapdoor"), (168, "prismarine"), (169, "sea_lantern"), (170, "hay_block"), (172, "terracotta"), (173, "coal_block"), (174, "packed_ice"), (175, "tall_grass"), (179, "red_sandstone"), (180, "red_sandstone_stairs"), (182, "red_sandstone_slab"), (198, "end_rod"), (199, "chorus_plant"), (201, "purpur_block"), (202, "purpur_pillar"), (203, "purpur_stairs"), (205, "purpur_slab"), (206, "end_stone_bricks"), (208, "grass_path"), (212, "frosted_ice"), (213, "magma_block"), (214, "nether_wart_block"), (215, "red_nether_bricks"), (216, "bone_block")];
            N.iter().find(|x| x.0 == id).map_or("stone", |x| x.1).into()
        }
    };
    format!("minecraft:{s}")
}
/// How a numbered block stood: which way it faced, lay or had grown.
pub fn old_state(id: u16, d: u8) -> Vec<(&'static str, &'static str)> {
    const N: [&str; 16] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15"];
    let round = |k: u8| ["south", "west", "north", "east"][k as usize & 3];
    let wall = |k: u8| ["north", "north", "north", "south", "west", "east", "north", "north"][k as usize & 7];
    match id {
        17 | 162 => vec![("axis", ["y", "x", "z", "y"][(d >> 2) as usize & 3])], 170 | 216 => vec![("axis", if d & 12 == 4 { "x" } else if d & 12 == 8 { "z" } else { "y" })],
        44 | 126 | 182 | 205 => vec![("type", if d & 8 > 0 { "top" } else { "bottom" })], 43 | 125 | 181 | 204 => vec![("type", "double")],
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 | 203 => vec![("facing", ["east", "west", "south", "north"][d as usize & 3]), ("half", if d & 4 > 0 { "top" } else { "bottom" }), ("shape", "straight")],
        50 | 75 | 76 => vec![("facing", ["north", "east", "west", "south", "north", "north", "north", "north"][d as usize & 7])],
        23 | 158 | 29 | 33 | 218..=234 => vec![("facing", ["down", "up", "north", "south", "west", "east", "up", "up"][d as usize & 7])],
        54 | 61 | 62 | 65 | 68 | 130 | 146 | 177 => vec![("facing", wall(d))], 86 | 91 | 107 | 183..=187 => vec![("facing", round(d)), ("open", if d & 4 > 0 { "true" } else { "false" })],
        26 => vec![("facing", round(d)), ("part", if d & 8 > 0 { "head" } else { "foot" })], 63 | 176 => vec![("rotation", N[d as usize & 15])],
        59 | 141 | 142 | 104 | 105 => vec![("age", N[d as usize & 7])], 115 | 207 => vec![("age", N[d as usize & 3])], 60 => vec![("moisture", N[d as usize & 7])], 78 => vec![("layers", N[(d as usize & 7) + 1])], 8..=11 => vec![("level", N[d as usize & 15])], 55 => vec![("power", N[d as usize & 15])],
        96 | 167 => vec![("facing", ["north", "south", "west", "east"][d as usize & 3]), ("open", if d & 4 > 0 { "true" } else { "false" }), ("half", if d & 8 > 0 { "top" } else { "bottom" })],
        27 | 28 | 66 | 157 => vec![("shape", ["north_south", "east_west", "ascending_east", "ascending_west", "ascending_north", "ascending_south", "south_east", "south_west", "north_west", "north_east"][(if id == 66 { d } else { d & 7 }) as usize % 10])],
        64 | 71 | 193..=197 => if d & 8 > 0 { vec![("half", "upper")] } else { vec![("half", "lower"), ("facing", ["east", "south", "west", "north"][d as usize & 3]), ("open", if d & 4 > 0 { "true" } else { "false" })] },
        106 => vec![("south", if d & 1 > 0 { "true" } else { "false" }), ("west", if d & 2 > 0 { "true" } else { "false" }), ("north", if d & 4 > 0 { "true" } else { "false" }), ("east", if d & 8 > 0 { "true" } else { "false" })],
        175 => vec![("half", if d & 8 > 0 { "upper" } else { "lower" })], 90 => vec![("axis", if d & 3 == 2 { "z" } else { "x" })],
        _ => vec![],
    }
}
/// The same, for biomes.
pub fn old_biome(id: i64) -> &'static str {
    match id { 0 | 24 => "ocean", 2 | 17 | 130 => "desert", 3 | 20 | 34 | 131 | 162 => "windswept_hills", 4 | 18 | 132 => "forest", 5 | 19 | 32 | 33 | 133 | 160 | 161 => "taiga", 6 | 134 => "swamp", 7 => "river", 10 | 11 => "frozen_ocean", 12 | 13 | 26 | 30 | 31 | 140 | 158 => "snowy_plains", 14 | 15 => "mushroom_fields", 21..=23 | 149 | 151 | 168 | 169 => "jungle", 27 | 28 | 155 | 156 => "birch_forest", 29 | 157 => "dark_forest", 35 | 36 | 163 | 164 => "savanna", 37..=39 | 165..=167 => "badlands", 44 | 47 => "warm_ocean", 45 | 48 => "lukewarm_ocean", 46 | 49 => "cold_ocean", _ => "plains" }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(n: &str, p: &[(&str, &str)]) -> Look { look(n, p) }
    #[test]
    fn blocks_look_like_themselves() {
        assert!(l("minecraft:stone", &[]).solid && l("minecraft:air", &[]).air && l("minecraft:water", &[("level", "0")]).only_water());
        assert_eq!(l("minecraft:oak_slab", &[("type", "top")]).boxes, [[0, 8, 0, 16, 16, 16]]);
        assert!(l("minecraft:oak_slab", &[("type", "double")]).solid);
        let s = l("minecraft:oak_stairs", &[("facing", "east"), ("half", "bottom"), ("waterlogged", "true")]);
        assert!(s.boxes.len() == 2 && s.wet && !s.solid && !s.only_water());
        // The longest name wins: a stone brick is a brick, not stone, and red sandstone is not red sand.
        assert_eq!((l("minecraft:stone_bricks", &[]).mat, l("minecraft:grass_block", &[]).tint), (mat::BRICKS, Tint::Grass));
        assert_ne!(l("minecraft:light_blue_wool", &[]).rgb, l("minecraft:blue_wool", &[]).rgb);
        assert_eq!(l("minecraft:blue_ice", &[]).mat, mat::METAL);
        assert_eq!(l("minecraft:blue_orchid", &[]).mat, mat::FLOWER);
        assert!(l("minecraft:torch", &[]).glow == 14 && l("minecraft:redstone_lamp", &[("lit", "false")]).glow == 0 && l("minecraft:redstone_lamp", &[("lit", "true")]).glow == 15);
        assert_eq!(l("somemod:azure_planks", &[]).mat, mat::PLANKS);
        for id in 0..=255 { for d in 0..16 { let n = old_name(id, d); l(&n, &[]); } }
    }
}
