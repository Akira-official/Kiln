//! Stands in for Java in tests: talks like a Minecraft server, runs no game.
use std::{fs, io::BufRead, net::TcpListener};
fn main() {
    let say = |m: &str| println!("[12:00:00] [Server thread/INFO]: {m}");
    fs::write("args.txt", std::env::args().skip(1).collect::<Vec<_>>().join("\n")).unwrap();
    let props = fs::read_to_string("server.properties").unwrap_or_default();
    let port = props.lines().find_map(|l| l.strip_prefix("server-port=")).and_then(|p| p.parse().ok()).unwrap_or(25565u16);
    if props.contains("motd=crash") { eprintln!("boom"); std::process::exit(1) }
    // First line: a file that has to be there. The rest: what a broken server says before it gives up.
    if let Ok(t) = fs::read_to_string("break.txt") {
        let (file, words) = t.split_once('\n').unwrap();
        if std::path::Path::new(file).exists() { println!("{words}"); std::process::exit(0) }
    }
    say("Starting minecraft server version 26.4.1");
    let _l = TcpListener::bind(("0.0.0.0", port)).unwrap();
    fs::create_dir_all("world/region").unwrap();
    if !std::path::Path::new("world/level.dat").exists() { fs::write("world/level.dat", "first").unwrap() }
    say("Preparing spawn area: 84%");
    std::thread::sleep(std::time::Duration::from_millis(600));
    say("Done (0.612s)! For help, type \"help\"");
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        match l.as_str() {
            "crash" => std::process::exit(3),
            "stop" => { say("Stopping the server"); return }
            "save-all flush" => say("Saved the game"),
            "save-all" => { say("Saving the game (this may take a moment!)"); std::thread::sleep(std::time::Duration::from_millis(150)); say("Saved the game") }
            c if c.ends_with("run forceload query") => say(if std::path::Path::new("held.txt").exists() { "A force loaded chunk was found in minecraft:overworld at: [3, 3]" } else { "No force loaded chunks were found in minecraft:overworld" }),
            c if c.contains("run forceload add ") => { let n: Vec<i32> = c.split(' ').filter_map(|n| n.parse().ok()).collect(); let _ = fs::copy("grown.mca", format!("world/region/r.{}.{}.mca", n[0] >> 9, n[1] >> 9)); println!("{c}"); say("Marked 256 chunks in minecraft:overworld to be force loaded") }
            c if c.contains("run forceload remove ") => { println!("{c}"); say("Unmarked 256 chunks in minecraft:overworld for force loading") }
            "save-off" => say("Automatic saving is now disabled"),
            "save-on" => say("Automatic saving is now enabled"),
            c if c.starts_with("give Steve ") && c.contains("nope") => { say("System chat: Unknown item 'minecraft:nope'"); say("System chat: ...ive Steve minecraft:nope 1<--[HERE]") }
            c if c.starts_with("give Steve ") => { println!("{c}"); say("System chat: Gave 1 [Thing] to Steve") }
            c if c.starts_with("effect give Steve ") => { println!("{c}"); say("System chat: Applied 1 effect(s) to Steve") }
            "gamerule keep_inventory" => say("System chat: Game rule keep_inventory is currently set to: true"),
            "gamerule mob_griefing" => say("Gamerule mob_griefing is currently set to: false"),
            c if c.starts_with("test ") => say(&c[5..]),
            "execute as @a run data get entity @s Dimension" => say("Steve has the following entity data: \"minecraft:overworld\""),
            "execute as @a run data get entity @s Pos" => say("Steve has the following entity data: [12.5d, 64.0d, -7.25d]"),
            c => println!("[12:00:00] [Server thread/INFO]: Unknown or incomplete command, see below for error: {c}"),
        }
    }
}
