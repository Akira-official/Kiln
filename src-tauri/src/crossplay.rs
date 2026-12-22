//! Bedrock players on a Java server: Geyser translates, Floodgate lets them in without a Java account.
use crate::{addons, catalog::{Family, Kind}, launch::set_line, run::Engine, sources::{download, json, Sum}, store::Server, Res, Say};
use serde::{Deserialize, Serialize};
use std::{fs, net::{TcpListener, UdpSocket}, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings { pub on: bool, pub port: u16 }

const API: &str = "https://download.geysermc.org/v2/projects";

pub struct Way { platform: &'static str, dir: &'static str, pub config: &'static str }
/// How this kind takes Geyser, if it can.
pub fn way(k: Kind) -> Option<Way> {
    let e = k.egg();
    let w = |platform, dir, config| Some(Way { platform, dir, config });
    match e.id {
        "velocity" => w("velocity", "plugins", "plugins/Geyser-Velocity"),
        "bungeecord" | "waterfall" => w("bungeecord", "plugins", "plugins/Geyser-BungeeCord"),
        "fabric" => w("fabric", "mods", "config/Geyser-Fabric"),
        "neoforge" => w("neoforge", "mods", "config/Geyser-NeoForge"),
        _ if e.family == Family::Java && e.addons.iter().any(|a| a.what == "plugin" && a.loaders.contains(&"spigot")) => w("spigot", "plugins", "plugins/Geyser-Spigot"),
        _ => None,
    }
}

fn free_port(e: &Engine, id: &str) -> Res<u16> {
    let used: Vec<u16> = e.store.list().iter().filter(|s| s.id != id).flat_map(|s| [s.port, s.crossplay.port]).collect();
    (19132..19232).find(|p| !used.contains(p) && UdpSocket::bind(("0.0.0.0", *p)).is_ok() && TcpListener::bind(("0.0.0.0", *p)).is_ok()).ok_or("No free port for Bedrock players was found.".into())
}

pub fn set(e: &Engine, id: &str, on: bool, step: &(dyn Fn(&str, u64, u64, &str) + Sync)) -> Res<()> {
    e.must_be_stopped(id)?;
    let s = e.store.get(id)?;
    let w = way(s.kind).ok_or("This server software cannot run Geyser. Change it to Paper in Settings, then try again.")?;
    let dir = e.store.dir(id);
    if on {
        let java = if s.start.java > 0 { s.start.java } else { s.java };
        if java < 17 { return Err(format!("Geyser needs Java 17 and this server uses Java {java}. Use a newer Minecraft version.")) }
        if matches!(w.platform, "fabric" | "neoforge") {
            step("mods", 0, 2, "Geyser");
            addons::install(e, id, "mod", "geyser").map_err(|x| if x.contains("no version") { format!("{x} Geyser's mod only fits the newest Minecraft versions. Paper works with many more.") } else { x })?;
            step("mods", 1, 2, "Floodgate");
            addons::install(e, id, "mod", "floodgate")?;
        } else {
            // Geyser speaks the newest version. ViaVersion lets an older server understand it.
            if s.kind.egg().family == Family::Java { step("mods", 0, 1, "ViaVersion"); addons::install(e, id, "plugin", "viaversion")?; }
            let to = dir.join(w.dir);
            fs::create_dir_all(&to).say("Could not make the plugin folder")?;
            let platform = if w.platform == "bungeecord" { "bungee" } else { w.platform };
            for (p, name, file) in [("geyser", "Geyser", format!("Geyser-{}.jar", w.platform)), ("floodgate", "Floodgate", format!("floodgate-{}.jar", w.platform))] {
                let b = json(&format!("{API}/{p}/versions/latest/builds/latest"), &[])?;
                let key = if b["downloads"][w.platform].is_object() { w.platform } else { platform };
                let sum = b["downloads"][key]["sha256"].as_str().ok_or(format!("{name} has no download for this server software right now."))?;
                let (v, n) = (b["version"].as_str().unwrap_or("latest"), b["build"].as_u64().ok_or("Geyser's site gave an answer Kiln does not understand.")?);
                crate::sources::check_version(v)?;
                download(&format!("{API}/{p}/versions/{v}/builds/{n}/downloads/{key}"), &to.join(&file), Sum::Sha256(sum.into()), &|d, t| step("mods", d, t, name))?;
            }
        }
    } else { remove(&dir, &w) }
    let _b = e.begin(id)?;
    let mut s = e.store.get(id)?;
    s.crossplay = Settings { on, port: if !on { 0 } else if s.crossplay.port > 0 { s.crossplay.port } else { free_port(e, id)? } };
    e.store.save(&s)?;
    e.changed(id);
    Ok(())
}

/// Its settings stay, so Bedrock players keep their place if it is turned on again.
pub fn remove(dir: &Path, w: &Way) {
    for f in fs::read_dir(dir.join(w.dir)).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_lowercase();
        if (n.starts_with("geyser-") || n.starts_with("floodgate-")) && n.contains(".jar") { let _ = fs::remove_file(f.path()); }
    }
}

/// Keep Geyser on the port Kiln shows.
pub fn prepare(dir: &Path, s: &Server) -> Res<()> {
    let Some(w) = way(s.kind).filter(|_| s.crossplay.on) else { return Ok(()) };
    let f = dir.join(w.config).join("config.yml");
    let _ = fs::create_dir_all(dir.join(w.config));
    let old = fs::read_to_string(&f).unwrap_or_else(|_| "bedrock:\n  port: 19132\njava:\n  auth-type: floodgate\n".into());
    set_line(&f, &old, |l| l.trim_start().starts_with("port: "), &format!("port: {}", s.crossplay.port))
}
