//! Every kind of server Kiln can run. One entry here is all the rest of the app needs to know.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family { Java, Proxy, Bedrock }

/// Where a kind is downloaded from, and how it is put together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Mojang { snapshots: bool },
    /// PaperMC's download service.
    Fill(&'static str),
    Purpur,
    Leaves,
    Leaf,
    Pufferfish,
    /// Compiled on this PC by SpigotMC's BuildTools: they do not allow ready-made downloads.
    BuildTools(&'static str),
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    Mohist(&'static str),
    Arclight(&'static str),
    Sponge,
    Bungee,
    /// The newest file of this name in a GitHub project's releases.
    GitHub { repo: &'static str, file: &'static str, java: u32 },
    Geyser,
    Nukkit,
    Bedrock { preview: bool },
    PocketMine,
    /// A program the user picks.
    Own,
}

/// How Modrinth describes what this kind can load.
pub struct Addons { pub dir: &'static str, pub what: &'static str, pub loaders: &'static [&'static str] }

pub struct Egg {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub family: Family,
    pub from: From,
    /// The first one is what people usually add.
    pub addons: &'static [Addons],
}

const PAPERISH: &[&str] = &["paper", "spigot", "bukkit"];
const fn plugins(loaders: &'static [&'static str]) -> Addons { Addons { dir: "plugins", what: "plugin", loaders } }
const fn mods(loaders: &'static [&'static str]) -> Addons { Addons { dir: "mods", what: "mod", loaders } }

macro_rules! eggs { ($($id:literal $name:literal $group:literal $family:ident $from:expr, $addons:expr, $about:literal;)*) => {
    pub static EGGS: &[Egg] = &[$(Egg { id: $id, name: $name, group: $group, about: $about, family: Family::$family, from: $from, addons: $addons }),*];
} }
eggs! {
    "vanilla" "Vanilla" "Standard" Java From::Mojang { snapshots: false }, &[], "The official server, unchanged";
    "snapshot" "Snapshot" "Standard" Java From::Mojang { snapshots: true }, &[], "Mojang's test versions of what comes next";

    "paper" "Paper" "Plugins" Java From::Fill("paper"), &[plugins(PAPERISH)], "Fast, stable and the most widely used";
    "purpur" "Purpur" "Plugins" Java From::Purpur, &[plugins(&["purpur", "paper", "spigot", "bukkit"])], "Paper with hundreds more options";
    "folia" "Folia" "Plugins" Java From::Fill("folia"), &[plugins(&["folia"])], "Spreads very large worlds over many cores";
    "leaf" "Leaf" "Plugins" Java From::Leaf, &[plugins(PAPERISH)], "Paper tuned further for speed";
    "leaves" "Leaves" "Plugins" Java From::Leaves, &[plugins(PAPERISH)], "Paper with vanilla farms and glitches kept";
    "pufferfish" "Pufferfish" "Plugins" Java From::Pufferfish, &[plugins(PAPERISH)], "Paper made for busy servers";
    "spigot" "Spigot" "Plugins" Java From::BuildTools("spigot"), &[plugins(&["spigot", "bukkit"])], "The classic plugin server. Built on this PC";
    "craftbukkit" "CraftBukkit" "Plugins" Java From::BuildTools("craftbukkit"), &[plugins(&["bukkit"])], "The original plugin server. Built on this PC";

    "fabric" "Fabric" "Mods" Java From::Fabric, &[mods(&["fabric"])], "Light and quick to update";
    "neoforge" "NeoForge" "Mods" Java From::NeoForge, &[mods(&["neoforge"])], "Where most large mods are today";
    "forge" "Forge" "Mods" Java From::Forge, &[mods(&["forge"])], "The long-standing choice, best for older packs";
    "quilt" "Quilt" "Mods" Java From::Quilt, &[mods(&["quilt", "fabric"])], "Runs its own mods and most Fabric mods";

    "mohist" "Mohist" "Mods and plugins" Java From::Mohist("mohist"), &[plugins(PAPERISH), mods(&["forge"])], "Forge mods with Bukkit plugins";
    "youer" "Youer" "Mods and plugins" Java From::Mohist("youer"), &[plugins(PAPERISH), mods(&["neoforge"])], "NeoForge mods with Paper plugins";
    "arclight-neoforge" "Arclight NeoForge" "Mods and plugins" Java From::Arclight("neoforge"), &[plugins(&["spigot", "bukkit"]), mods(&["neoforge"])], "NeoForge mods with Bukkit plugins";
    "arclight-forge" "Arclight Forge" "Mods and plugins" Java From::Arclight("forge"), &[plugins(&["spigot", "bukkit"]), mods(&["forge"])], "Forge mods with Bukkit plugins";
    "arclight-fabric" "Arclight Fabric" "Mods and plugins" Java From::Arclight("fabric"), &[plugins(&["spigot", "bukkit"]), mods(&["fabric"])], "Fabric mods with Bukkit plugins";
    "sponge" "SpongeVanilla" "Mods and plugins" Java From::Sponge, &[Addons { dir: "mods", what: "plugin", loaders: &["sponge"] }], "Its own family of plugins";

    "velocity" "Velocity" "Networks" Proxy From::Fill("velocity"), &[plugins(&["velocity"])], "Joins several servers into one. The modern choice";
    "bungeecord" "BungeeCord" "Networks" Proxy From::Bungee, &[plugins(&["bungeecord"])], "The original network proxy";
    "waterfall" "Waterfall" "Networks" Proxy From::Fill("waterfall"), &[plugins(&["waterfall", "bungeecord"])], "An improved BungeeCord, no longer updated";
    "geyser" "Geyser" "Networks" Proxy From::Geyser, &[], "Lets Bedrock players join a Java server";
    "nanolimbo" "NanoLimbo" "Networks" Proxy From::GitHub { repo: "Nan1t/NanoLimbo", file: "NanoLimbo.jar", java: 25 }, &[], "A tiny waiting room for a network";

    "bedrock" "Bedrock" "Bedrock Edition" Bedrock From::Bedrock { preview: false }, &[], "For phones, consoles and Windows. By Mojang";
    "bedrock-preview" "Bedrock Preview" "Bedrock Edition" Bedrock From::Bedrock { preview: true }, &[], "Test versions of the Bedrock server";
    "powernukkitx" "PowerNukkitX" "Bedrock Edition" Bedrock From::GitHub { repo: "PowerNukkitX/PowerNukkitX", file: "powernukkitx.jar", java: 21 }, &[plugins(&[])], "Bedrock with Java plugins";
    "nukkit" "Nukkit" "Bedrock Edition" Bedrock From::Nukkit, &[plugins(&[])], "The original Java server for Bedrock";
    "pocketmine" "PocketMine-MP" "Bedrock Edition" Bedrock From::PocketMine, &[plugins(&[])], "Bedrock with PHP plugins";

    "custom" "Your own file" "Custom" Java From::Own, &[plugins(&[])], "Run any server .jar you already have";
}

/// A kind of server, saved by its id.
#[derive(Clone, Copy)]
pub struct Kind(&'static Egg);
impl Kind {
    pub fn find(id: &str) -> Option<Kind> { EGGS.iter().find(|e| e.id == id).map(Kind) }
    pub fn egg(self) -> &'static Egg { self.0 }
    /// Settings live in server.properties. PowerNukkitX keeps its own in pnx.yml.
    pub fn has_props(self) -> bool { self.0.family != Family::Proxy && self.0.id != "powernukkitx" }
    /// Kinds that contain or fetch Mojang's own server, so Mojang's EULA applies.
    pub fn needs_eula(self) -> bool {
        match self.0.from { From::Bedrock { .. } | From::Own => true, _ => self.0.family == Family::Java }
    }
    pub fn default_port(self) -> u16 { if self.udp() { 19132 } else { 25565 } }
    /// Bedrock players connect over UDP, which a Cloudflare link cannot carry.
    pub fn udp(self) -> bool { self.0.family == Family::Bedrock || self.0.from == From::Geyser }
    pub fn stop_command(self) -> &'static str { match self.0.id { "velocity" | "bungeecord" | "waterfall" => "end", "geyser" => "geyser stop", _ => "stop" } }
    /// Understands save-off, save-all and save-on, so its world can be copied while people play.
    pub fn can_hold_saves(self) -> bool { self.0.family == Family::Java }
}
impl PartialEq for Kind { fn eq(&self, o: &Kind) -> bool { self.0.id == o.0.id } }
impl Eq for Kind {}
impl std::fmt::Debug for Kind { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(self.0.id) } }
impl Serialize for Kind { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.0.id) } }
impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Kind::find(&id).ok_or_else(|| serde::de::Error::custom(format!("this Kiln does not know the server type \"{id}\"")))
    }
}

pub fn list() -> serde_json::Value {
    EGGS.iter().map(|e| {
        let k = Kind(e);
        serde_json::json!({
            "id": e.id, "name": e.name, "group": e.group, "about": e.about, "family": e.family, "udp": k.udp(), "crossplay": crate::crossplay::way(k).is_some(), "props": k.has_props(), "eula": k.needs_eula(),
            "addons": e.addons.iter().map(|a| serde_json::json!({ "what": a.what, "dir": a.dir, "search": !a.loaders.is_empty() })).collect::<Vec<_>>(),
            "modded": e.group.contains("Mods"), "java": !matches!(e.from, From::Bedrock { .. } | From::PocketMine), "builds": matches!(e.from, From::BuildTools(_)), "own": e.from == From::Own,
        })
    }).collect()
}
