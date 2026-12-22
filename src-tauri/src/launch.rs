//! Turning a server's settings into a command line, and its settings files into the right port.
use crate::{
    catalog::{Family, From, Kind},
    install::{order, LOG_FIX},
    sources,
    store::{self, write_props, write_safely, Launch, Server},
    Res, Say,
};
use std::{fs, io::Read, path::Path, process::Command};

/// The usual tuning for busy servers, from docs.papermc.io.
const AIKAR: &str = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

/// Split on spaces, keeping "quoted parts" whole.
pub fn words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => { quoted = !quoted; any = true }
            c if c.is_whitespace() && !quoted => { if any || !cur.is_empty() { out.push(std::mem::take(&mut cur)) } any = false }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() { out.push(cur) }
    out
}

pub fn java_of(s: &Server) -> u32 { if s.start.java > 0 && s.java > 0 { s.start.java } else { s.java } }

pub fn command(home: &Path, dir: &Path, s: &Server, stand_in: Option<&Path>) -> Res<Command> {
    let major = java_of(s);
    let mut c = match (&s.launch, stand_in) {
        (_, Some(p)) => Command::new(p),
        (Launch::Program(p), _) => Command::new(crate::install::safe_path(dir, p)?),
        (Launch::Php(_), _) => Command::new(dir.join("bin/php/php.exe")),
        _ => Command::new(sources::ensure_java(home, major, &|_, _| {})?),
    };
    match &s.launch {
        Launch::Program(_) => {}
        Launch::Php(p) => { c.args([p.as_str(), "--no-wizard", "--disable-ansi"]); }
        l => {
            // Start small and grow, so an idle server does not hoard memory.
            if s.kind.egg().id == "nukkit" && s.java > 8 { c.arg("--add-opens=java.base/java.lang=ALL-UNNAMED"); }
            c.arg(format!("-Xms{}M", s.memory_mb.min(512))).arg(format!("-Xmx{}M", s.memory_mb));
            c.args(["-Dfile.encoding=UTF-8", "-Dstdout.encoding=UTF-8", "-Dstderr.encoding=UTF-8", "-Dstdin.encoding=UTF-8", "-Dlog4j2.formatMsgNoLookups=true"]);
            if dir.join(LOG_FIX).exists() { c.arg(format!("-Dlog4j.configurationFile={LOG_FIX}")); }
            match s.start.preset.as_str() {
                "aikar" => { c.args(AIKAR.split(' ')); }
                "zgc" if major >= 17 => { c.arg("-XX:+UseZGC"); if (21..24).contains(&major) { c.arg("-XX:+ZGenerational"); } }
                _ => {}
            }
            c.args(words(&s.start.java_flags));
            match l { Launch::Args(a) => c.arg(format!("@{a}")), Launch::Jar(j) => c.args(["-jar", j]), _ => unreachable!() };
        }
    }
    match s.kind.egg().from {
        From::Own | From::Sponge => {}
        From::Nukkit => { c.args(["--language", "en_US"]); }
        From::GitHub { repo: "PowerNukkitX/PowerNukkitX", .. } => { c.args(["--language", "eng", "--port", &s.port.to_string()]); }
        From::Geyser => { c.args(["--nogui", &format!("--bedrock.port={}", s.port)]); }
        From::Fill("velocity") => { c.args(["--port", &s.port.to_string()]); }
        _ if s.kind.egg().family == Family::Java => { c.arg("nogui"); }
        _ => {}
    }
    c.args(words(&s.start.server_args));
    c.current_dir(dir);
    Ok(c)
}

/// Make the server's own settings agree with Kiln's port, every time it starts.
pub fn prepare(dir: &Path, s: &Server) -> Res<()> {
    crate::crossplay::prepare(dir, s)?;
    let port = s.port.to_string();
    if s.kind.has_props() {
        let mut p = vec![("server-port".to_string(), port.clone())];
        if s.kind.udp() { p.push(("server-portv6".into(), s.port.saturating_add(1).to_string())) }
        if store::prop(dir, "server-port").as_deref() != Some(&port) || (s.kind.udp() && store::prop(dir, "server-portv6") != Some(p[1].1.clone())) { write_props(dir, &p)? }
    }
    match s.kind.egg().from {
        From::Bungee | From::Fill("waterfall") => {
            let f = dir.join("config.yml");
            let old = fs::read_to_string(&f).unwrap_or_else(|_| "listeners:\n- host: 0.0.0.0:25577\n".into());
            set_line(&f, &old, |k| k.trim_start().trim_start_matches("- ").starts_with("host: "), &format!("host: 0.0.0.0:{port}"))?;
        }
        From::GitHub { repo: "Nan1t/NanoLimbo", .. } => {
            let f = dir.join("settings.yml");
            let old = match fs::read_to_string(&f) { Ok(t) => t, Err(_) => from_jar(&dir.join("server.jar"), "settings.yml")? };
            // Its first ip and port lines are the address it listens on.
            set_line(&f, &old, |k| k.trim_start().starts_with("port: "), &format!("port: {port}"))?;
            let old = fs::read_to_string(&f).unwrap_or_default();
            set_line(&f, &old, |k| k.trim_start().starts_with("ip: "), "ip: '0.0.0.0'")?;
        }
        From::GitHub { repo: "PowerNukkitX/PowerNukkitX", .. } => {
            let f = dir.join("pnx.yml");
            if let Ok(old) = fs::read_to_string(&f) { set_line(&f, &old, |k| k.trim_start().starts_with("port: "), &format!("port: {port}"))? }
        }
        From::Leaf => {
            // Without this file Leaf writes it, stops, and asks to be started again. These are its own defaults.
            let f = dir.join("config/leaf-loader.yml");
            if !f.exists() {
                let _ = fs::create_dir_all(dir.join("config"));
                write_safely(&f, b"maven-central-mirrors:\n- https://maven-central.storage-download.googleapis.com/maven2/\ndownload-retries: 2\nauto-update:\n  enabled: false\n  channel: stable\n")?;
            }
        }
        From::PocketMine => {
            // PHP finds its extensions by an absolute path, which must follow the folder.
            let (ini, ext) = (dir.join("bin/php/php.ini"), dir.join("bin/php/ext"));
            if ext.is_dir() {
                let old = fs::read_to_string(&ini).unwrap_or_default();
                let mut t: String = old.lines().filter(|l| !l.trim_start().starts_with("extension_dir")).map(|l| format!("{l}\n")).collect();
                t += &format!("extension_dir=\"{}\"\n", ext.display());
                if t != old { write_safely(&ini, t.as_bytes())? }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Replace the first matching line's value, keeping its indentation and everything else.
pub fn set_line(file: &Path, old: &str, is: impl Fn(&str) -> bool, to: &str) -> Res<()> {
    let mut done = false;
    let new: String = old.lines().map(|l| {
        if done || !is(l) { return format!("{l}\n") }
        done = true;
        let lead: String = l.chars().take_while(|c| *c == ' ' || *c == '-').collect();
        format!("{lead}{to}\n")
    }).collect();
    if new == old && file.exists() { Ok(()) } else { write_safely(file, new.as_bytes()) }
}

fn from_jar(jar: &Path, name: &str) -> Res<String> {
    let mut z = zip::ZipArchive::new(fs::File::open(jar).say("Could not open the server program")?).say("The server program is damaged")?;
    let mut t = String::new();
    z.by_name(name).say("The server program has no settings inside")?.read_to_string(&mut t).say("Could not read its settings")?;
    Ok(t)
}

/// What one console line means.
#[derive(PartialEq, Debug)]
pub enum Heard { Ready, Saved, Joined(String), Left(String), Nothing }

/// Since 26.x Minecraft puts these words in front of what everybody in the game can read.
pub fn said(msg: &str) -> &str { ["System chat: ", "Player chat: ", "Chat: "].iter().find_map(|p| msg.strip_prefix(p)).unwrap_or(msg) }

pub fn hear(kind: Kind, line: &str) -> Heard {
    // "[12:00:00] [Server thread/INFO]: text", "[12:00:00 INFO]: text", "12:00:00 [INFO] text", "[… INFO] text"
    let Some((_, msg)) = line.split_once("]: ").or_else(|| line.split_once("] ")).or_else(|| line.split_once(" -- ").filter(|_| kind.egg().id == "nanolimbo")) else { return Heard::Nothing };
    let msg = said(msg.trim());
    let msg = if kind.egg().id == "powernukkitx" { msg.strip_prefix("[INFO] ").unwrap_or(msg) } else { msg };
    if msg.starts_with("Done (") || msg == "Server started." || msg.starts_with("Listening on /") || msg.starts_with("Server started on /") { return Heard::Ready }
    if msg.starts_with("Saved the game") || msg == "Saved the world" { return Heard::Saved }
    let name = |n: &str, spaces: bool| {
        let n = n.trim();
        ((1..=32).contains(&n.chars().count()) && n.chars().all(|c| c.is_alphanumeric() || "_.".contains(c) || (spaces && " -'".contains(c)))).then(|| n.to_string())
    };
    let bedrock = kind.udp();
    // The whole message must be "<name> joined the game": chat always has more around it.
    if let Some(n) = msg.strip_suffix(" joined the game").and_then(|n| name(n, bedrock)) { return Heard::Joined(n) }
    if let Some(n) = msg.strip_suffix(" left the game").and_then(|n| name(n, bedrock)) { return Heard::Left(n) }
    if let Some(n) = msg.strip_prefix("Player connected: ").and_then(|m| m.split(", xuid").next()).and_then(|n| name(n, true)) { return Heard::Joined(n) }
    if let Some(n) = msg.strip_prefix("Player disconnected: ").and_then(|m| m.split(", xuid").next()).and_then(|n| name(n, true)) { return Heard::Left(n) }
    // Velocity
    if let Some((n, rest)) = msg.strip_prefix("[connected player] ").and_then(|m| m.split_once(" (/")) {
        if let Some(n) = name(n, false) {
            if rest.ends_with(") has connected") { return Heard::Joined(n) }
            if rest.contains(") has disconnected") { return Heard::Left(n) }
        }
    }
    // BungeeCord and Waterfall
    if let Some((n, rest)) = msg.strip_prefix('[').and_then(|m| m.split_once(']')) {
        if let Some(n) = name(n.split('|').next().unwrap_or(""), false) {
            if rest == " <-> InitialHandler has connected" && msg.contains('|') { return Heard::Joined(n) }
            if rest == " -> UpstreamBridge has disconnected" { return Heard::Left(n) }
        }
    }
    Heard::Nothing
}

/// Bukkit flags aside, Minecraft 1.16.5 and older only run on Java 8 to 16.
pub fn java_choices(s: &Server) -> Vec<u32> {
    if s.java == 0 { return vec![] }
    let new = order(&s.game) >= vec![1, 17];
    [8, 11, 17, 21, 25].into_iter().filter(|j| *j >= s.java || (!new && *j >= 8)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(id: &str) -> Kind { Kind::find(id).unwrap() }

    #[test]
    fn console_lines_are_understood() {
        let j = |n: &str| Heard::Joined(n.into());
        for (kind, line, want) in [
            ("vanilla", "[12:00:00] [Server thread/INFO]: Steve_1 joined the game", j("Steve_1")),
            ("paper", "[12:00:00 INFO]: Alex joined the game", j("Alex")),
            ("fabric", "[12:00:00] [Server thread/INFO]: System chat: Alex joined the game", j("Alex")),
            ("fabric", "[12:00:00] [Server thread/INFO]: System chat: Saved the game", Heard::Saved),
            ("fabric", "[12:00:00] [Server thread/INFO]: System chat: <Bob> Alex joined the game", Heard::Nothing),
            ("paper", "[12:00:00 INFO]: Alex left the game", Heard::Left("Alex".into())),
            ("forge", "[12:00:00] [Server thread/INFO] [minecraft/DedicatedServer]: Done (2.1s)! For help", Heard::Ready),
            ("vanilla", "2013-04-01 12:00:00 [INFO] Done (2,1s)! For help", Heard::Ready),
            ("bedrock", "[2026-12-22 10:00:00:123 INFO] Server started.", Heard::Ready),
            ("bedrock", "[2026-12-22 10:00:00:123 INFO] Player connected: Big Steve, xuid: 25", j("Big Steve")),
            ("bungeecord", "12:00:00 [INFO] Listening on /0.0.0.0:25577", Heard::Ready),
            ("velocity", "[12:00:00 INFO]: [connected player] Alex (/127.0.0.1:5000) has connected", j("Alex")),
            ("bungeecord", "12:00:00 [INFO] [Alex|/127.0.0.1:5000] <-> InitialHandler has connected", j("Alex")),
            ("nanolimbo", "12:15:49.424 INFO  Limbo -- Server started on /0.0.0.0:25576", Heard::Ready),
            ("powernukkitx", "12:21:09 [main] [INFO] Done (8.58s)! For help, type \"help\" or \"?\"", Heard::Ready),
            // Chat can say anything, and none of it may count.
            ("vanilla", "[12:00:00] [Server thread/INFO]: <Steve_1> Bob joined the game", Heard::Nothing),
            ("vanilla", "[12:00:00] [Server thread/INFO]: [Server] Bob joined the game", Heard::Nothing),
            ("vanilla", "[12:00:00] [Server thread/INFO]: <Steve_1> x]: Done (1s)!", Heard::Nothing),
            ("vanilla", "[12:00:00] [Server thread/INFO]: <Steve_1> Done (1s)!", Heard::Nothing),
        ] { assert_eq!(hear(k(kind), line), want, "{line}") }
    }

    #[test]
    fn quoted_flags_stay_whole() { assert_eq!(words(r#" -Da="b c"  -x "" "#), ["-Da=b c", "-x", ""]); }

    #[test]
    fn only_the_address_line_changes() {
        let d = std::env::temp_dir().join(format!("kiln-line-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("c.yml");
        set_line(&f, "listeners:\n- query: 1\n  host: 0.0.0.0:1\n  x: 2\nservers:\n  host: keep\n", |k| k.trim_start().trim_start_matches("- ").starts_with("host: "), "host: 0.0.0.0:9").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "listeners:\n- query: 1\n  host: 0.0.0.0:9\n  x: 2\nservers:\n  host: keep\n");
        fs::remove_dir_all(d).unwrap();
    }
}
