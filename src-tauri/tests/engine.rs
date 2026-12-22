//! The engine against a stand-in server program: no Java, no internet, no game.
use kiln_engine::{backup, files, run::{Change, Engine, Phase}, store::{Kind, Server}, tunnel};
use std::{fs, io::{Read, Write}, net::TcpStream, path::PathBuf, sync::{Arc, Mutex}, thread::sleep, time::{Duration, Instant}};

fn fake() -> PathBuf {
    // Cargo has moved test programs around between versions, so look upwards for it.
    let me = std::env::current_exe().unwrap();
    me.ancestors().map(|p| p.join("examples/fake_server.exe")).find(|p| p.exists()).expect("cargo build --examples first")
}
fn engine(tag: &str) -> (Arc<Engine>, Arc<Mutex<Vec<String>>>) {
    let home = std::env::temp_dir().join(format!("kiln-test-{tag}-{}", std::process::id()));
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    let mut e = Engine::new(home, Box::new(move |n, _| s.lock().unwrap().push(n.into())));
    Arc::get_mut(&mut e).unwrap().java_override = Some(fake());
    (e, seen)
}
fn add(e: &Engine, id: &str, motd: &str, port: u16) {
    let d = e.store.dir(id);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("server.properties"), format!("server-port={port}\nmotd={motd}\n")).unwrap();
    // Exactly what Kiln 0.1 wrote, so older servers are known to open.
    fs::write(d.join("kiln.json"), format!(r#"{{"id":"{id}","name":"{motd}","kind":"vanilla","version":"26.4.1","memoryMb":1024,"port":{port},"java":25,"seed":"","backupHours":6,"backupKeep":2,"earlyBuild":false,"created":1}}"#)).unwrap();
    // The stand-in runs no Minecraft, so this agrees to nothing.
    fs::write(d.join("eula.txt"), "eula=true\n").unwrap();
    let s: Server = e.store.get(id).unwrap();
    assert!(s.kind == Kind::find("vanilla").unwrap() && s.start.java == 0);
}
fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() { assert!(t.elapsed() < Duration::from_secs(15), "timed out: {what}"); sleep(Duration::from_millis(20)); }
}

#[test]
fn a_whole_life() {
    let (e, seen) = engine("life");
    add(&e, "home-1", "Home", 28565);
    assert!(backup::create(&e, "home-1", false).is_err(), "no world yet");
    e.start("home-1").unwrap();
    assert!(e.start("home-1").is_err(), "cannot start twice");
    until("running", || e.phase("home-1") == Phase::Running);
    assert!(e.delete("home-1").is_err(), "cannot delete while on");
    assert!(e.stats("home-1")["memoryMb"].as_u64().is_some());

    e.send("home-1", "/test Steve joined the game").unwrap();
    until("join", || e.view(&e.store.get("home-1").unwrap())["players"][0] == "Steve");
    assert!(e.send("home-1", "a\nstop").is_err());

    // Back up while running, then change the world and bring the old one back.
    let level = e.store.dir("home-1").join("world/level.dat");
    let file = backup::create(&e, "home-1", false).unwrap();
    until("saving on again", || e.log("home-1").iter().any(|l| l.contains("now enabled")));
    fs::write(&level, "changed").unwrap();
    assert!(backup::restore(&e, "home-1", &file).is_err(), "not while on");
    e.stop("home-1").unwrap();
    until("stopped", || e.phase("home-1") == Phase::Stopped);
    backup::restore(&e, "home-1", &file).unwrap();
    assert_eq!(fs::read_to_string(&level).unwrap(), "first");
    let all = backup::list(&e, "home-1").unwrap();
    assert!(all.iter().any(|b| b["beforeRestore"] == true), "the replaced world was kept");

    // A damaged backup must leave the current world alone.
    fs::write(e.store.backups("home-1").join("manual-bad.zip"), "not a zip").unwrap();
    assert!(backup::restore(&e, "home-1", "manual-bad.zip").is_err());
    assert_eq!(fs::read_to_string(&level).unwrap(), "first");
    assert!(backup::restore(&e, "home-1", "../../servers/x.zip").is_err());

    // Only automatic backups are cleaned up, down to the number asked for.
    for _ in 0..4 { backup::create(&e, "home-1", true).unwrap(); }
    let all = backup::list(&e, "home-1").unwrap();
    assert_eq!(all.iter().filter(|b| b["auto"] == true).count(), 2);
    assert!(all.iter().any(|b| b["file"] == file.as_str()));
    for n in ["server", "console"] { assert!(seen.lock().unwrap().iter().any(|s| s == n), "{n} event"); }
    fs::remove_dir_all(&e.store.home).unwrap();
}

#[test]
fn trouble_is_reported() {
    let (e, _) = engine("trouble");
    add(&e, "bad-1", "crash", 28566);
    e.start("bad-1").unwrap();
    until("crashed", || e.phase("bad-1") == Phase::Crashed);
    assert!(e.log("bad-1").iter().any(|l| l == "boom"), "error output is shown");

    add(&e, "busy-1", "Busy", 28567);
    let hold = std::net::TcpListener::bind("0.0.0.0:28567").unwrap();
    assert!(e.start("busy-1").unwrap_err().contains("28567"));
    drop(hold);
    e.start("busy-1").unwrap();
    until("running", || e.phase("busy-1") == Phase::Running);
    e.kill("busy-1").unwrap();
    until("killed", || e.phase("busy-1") == Phase::Stopped);
    e.start("busy-1").unwrap();
    assert!(e.stop_all(Duration::from_secs(10)), "quit waits for a server that is still starting");
    fs::remove_dir_all(&e.store.home).unwrap();
}

#[test]
fn hosting_controls() {
    let (e, _) = engine("host");
    add(&e, "ctl-1", "Controls", 28570);
    let id = "ctl-1";
    // Files stay inside the server, and Kiln's own notes are out of reach.
    files::make(&e, id, "config", true).unwrap();
    files::write(&e, id, "config/a.yml", "x: 1\n").unwrap();
    assert_eq!(files::read(&e, id, "config/a.yml").unwrap(), "x: 1\n");
    files::rename(&e, id, "config/a.yml", "config/A.yml").unwrap();
    for bad in ["../x", "kiln.json", "KILN.json", "config/../../x", "C:/Windows/win.ini"] { assert!(files::write(&e, id, bad, "x").is_err(), "{bad}") }
    assert!(files::delete(&e, id, "").is_err(), "never the whole server");
    assert!(files::list(&e, id, "").unwrap().iter().all(|f| f["name"] != "kiln.json"));

    // Startup options reach the program, and a crash is followed by another try.
    let change = |v: serde_json::Value| e.change(id, serde_json::from_value::<Change>(v).unwrap());
    assert!(change(serde_json::json!({ "start": { "java": 8 } })).is_err(), "too old for this version");
    change(serde_json::json!({ "start": { "javaFlags": "-Dhello=\"two words\"", "serverArgs": "--extra", "preset": "aikar", "afterCrash": true }, "port": 28571 })).unwrap();
    assert!(fs::read_to_string(e.store.dir(id).join("server.properties")).unwrap().contains("server-port=28571"));
    e.start(id).unwrap();
    until("running", || e.phase(id) == Phase::Running);
    let args = fs::read_to_string(e.store.dir(id).join("args.txt")).unwrap();
    for a in ["-Dhello=two words", "-XX:+UseG1GC", "nogui\n--extra"] { assert!(args.contains(a), "{a}") }
    e.send(id, "crash").unwrap();
    until("crashed", || e.phase(id) == Phase::Crashed);
    until("back again", || e.phase(id) == Phase::Running);
    e.restart(id).unwrap();
    until("restarted", || e.phase(id) == Phase::Running);
    assert!(e.reinstall(id, "paper", "26.4.1").is_err(), "not while on");
    assert!(e.stop_all(Duration::from_secs(10)));
    assert!(e.reinstall(id, "bedrock", "1").is_err(), "worlds do not convert");
    fs::remove_dir_all(&e.store.home).unwrap();
}

#[test]
fn a_link_carries_the_game_and_refuses_strangers() {
    // Stands in for Minecraft: sends back whatever arrives.
    let game = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = game.local_addr().unwrap().port();
    std::thread::spawn(move || for s in game.incoming().flatten() { std::thread::spawn(move || { let mut r = s.try_clone().unwrap(); let _ = std::io::copy(&mut r, &mut &s); }); });
    let secret = tunnel::new_token();
    let bridge = tunnel::local_bridge(port, &secret);
    let j = tunnel::join(&format!("mclink://127.0.0.1:{bridge}/{secret}")).unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", j.port)).unwrap();
    let sent: Vec<u8> = (0..3_000_000u32).map(|n| (n * 7 >> 3) as u8).collect();
    let (mut w, data) = (s.try_clone().unwrap(), sent.clone());
    let up = std::thread::spawn(move || { w.write_all(&data).unwrap(); });
    let mut got = vec![0; sent.len()];
    s.read_exact(&mut got).unwrap();
    up.join().unwrap();
    assert!(got == sent, "every byte, in order");

    let e = tunnel::join(&format!("mclink://127.0.0.1:{bridge}/{}", tunnel::new_token())).err().unwrap();
    assert!(e.contains("no longer valid"), "{e}");
    let dead = tunnel::local_bridge(1, &secret);
    let e = tunnel::join(&format!("mclink://127.0.0.1:{dead}/{secret}")).err().unwrap();
    assert!(e.contains("not running"), "{e}");
}

#[test]
fn a_server_that_outlived_kiln_is_found() {
    let (e, _) = engine("left");
    add(&e, "left-1", "Left", 28590);
    let id = "left-1";
    e.start(id).unwrap();
    until("running", || e.phase(id) == Phase::Running);
    // A second engine on the same folder sees what a restarted Kiln would.
    let next = Engine::new(e.store.home.clone(), Box::new(|_, _| {}));
    assert_eq!(next.phase(id), Phase::Left);
    assert!(next.start(id).unwrap_err().contains("still running"));
    assert!(next.must_be_stopped(id).is_err(), "its world is in use");
    next.stop(id).unwrap();
    assert_eq!(next.phase(id), Phase::Stopped);
    until("noticed", || !e.phase(id).is_up());
    e.start(id).unwrap();
    until("running again", || e.phase(id) == Phase::Running);
    next.kill(id).unwrap();
    assert_eq!(next.phase(id), Phase::Stopped);
}

/// Talks to the phone's page the way Cloudflare would, on a fixed port instead of a public link.
#[test]
fn a_phone_needs_the_secret_and_can_only_do_so_much() {
    let (e, _) = engine("phone");
    add(&e, "ph-1", "Phone", 28595);
    let port = 28596;
    e.phone_set(true, "phone.example.com", Some("not-a-real-token".into()), port).unwrap();
    let secret = kiln_engine::phone::settings(&e).secret;
    let ask = |method: &str, path: &str, key: &str, body: &str| -> (u16, String) {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
        let mut t = vec![];
        s.read_to_end(&mut t).unwrap();
        let t = String::from_utf8_lossy(&t).into_owned();
        (t[9..12].parse().unwrap(), t.split_once("\r\n\r\n").unwrap().1.into())
    };
    until("listening", || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());
    assert_eq!(ask("GET", "/", "", "").0, 200, "the page itself holds no secrets");
    for bad in ["", "wrong", &secret[1..]] { assert_eq!(ask("GET", "/api/state", bad, "").0, 401); assert_eq!(ask("POST", "/api/do/ph-1/start", bad, "").0, 401); }
    assert_eq!(e.phase("ph-1"), Phase::Stopped);
    let (code, state) = ask("GET", "/api/state", &secret, "");
    assert!(code == 200 && state.contains("\"Phone\"") && !state.contains(&secret) && !state.contains("tunnel"), "{state}");
    assert_eq!(ask("POST", "/api/do/ph-1/start", &secret, "").0, 200);
    until("running", || e.phase("ph-1") == Phase::Running);
    assert_eq!(ask("POST", "/api/send/ph-1", &secret, "say hi").0, 200);
    until("log arrives", || ask("GET", "/api/log/ph-1?after=0", &secret, "").1.contains("Done ("));
    for (m, p) in [("POST", "/api/do/ph-1/delete"), ("POST", "/api/do/../../x/start"), ("POST", "/api/files/ph-1"), ("GET", "/kiln.json"), ("GET", "/art/../kiln.json")] { assert!(ask(m, p, &secret, "").0 >= 400, "{p}"); }
    e.phone_renew().unwrap();
    assert_eq!(ask("GET", "/api/state", &secret, "").0, 401, "old phones are locked out");
    ask("POST", "/api/do/ph-1/stop", &kiln_engine::phone::settings(&e).secret, "");
    until("stopped", || e.phase("ph-1") == Phase::Stopped);
    e.phone_set(false, "", Some(String::new()), 0).unwrap();
}

#[test]
fn a_broken_mod_is_named_turned_off_and_brought_back() {
    let (e, _) = engine("doctor");
    add(&e, "doc-1", "Doc", 28605);
    let d = e.store.dir("doc-1");
    let kiln = fs::read_to_string(d.join("kiln.json")).unwrap().replace("\"vanilla\"", "\"fabric\"").replace("\"seed\"", "\"game\":\"26.4.1\",\"seed\"");
    fs::write(d.join("kiln.json"), kiln).unwrap();
    fs::create_dir_all(d.join("mods")).unwrap();
    let mut z = zip::ZipWriter::new(fs::File::create(d.join("mods/shiny.jar")).unwrap());
    z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(br#"{"schemaVersion":1,"id":"shiny","version":"1","name":"Shiny Screens"}"#).unwrap();
    z.finish().unwrap();
    let see = || e.view(&e.store.get("doc-1").unwrap())["doctor"].clone();

    // It gives up while starting, and even claims all is well (exit code 0).
    fs::write(d.join("break.txt"), "mods/shiny.jar\njava.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'shiny'!\nCaused by: java.lang.RuntimeException: Cannot load class net.minecraft.client.X in environment type SERVER").unwrap();
    e.start("doc-1").unwrap();
    until("crash is noticed", || e.phase("doc-1") == Phase::Crashed);
    let r = see()["report"].clone();
    assert_eq!(r["title"], "Shiny Screens is only for players", "{r:#}");
    let time = r["time"].as_u64().unwrap();
    assert!(kiln_engine::doctor::apply(&e, "doc-1", time + 1, 0).is_err(), "a fix for another crash");
    assert!(kiln_engine::doctor::apply(&e, "doc-1", time, 9).is_err());
    kiln_engine::doctor::apply(&e, "doc-1", time, 0).unwrap();
    until("runs after the fix", || e.phase("doc-1") == Phase::Running);
    until("report is gone", || see()["report"].is_null());
    assert!(d.join("mods/shiny.jar.disabled").exists());
    // Taking it back restarts the server with the mod, which breaks again.
    kiln_engine::doctor::undo(&e, "doc-1").unwrap();
    assert!(d.join("mods/shiny.jar").exists());
    until("breaks again", || e.phase("doc-1") == Phase::Crashed);
    assert_eq!(see()["report"]["times"], 2);

    // A crash while running, with nothing to go on, is admitted.
    fs::remove_file(d.join("break.txt")).unwrap();
    e.start("doc-1").unwrap();
    until("running", || e.phase("doc-1") == Phase::Running);
    e.send("doc-1", "crash").unwrap();
    until("crashed", || e.phase("doc-1") == Phase::Crashed);
    assert!(see()["report"]["sure"] == false);
    // A normal stop is not a crash.
    e.start("doc-1").unwrap();
    until("running", || e.phase("doc-1") == Phase::Running);
    e.stop("doc-1").unwrap();
    until("stopped", || e.phase("doc-1") == Phase::Stopped);
}

fn http(port: u16, method: &str, path: &str, key: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
    let mut t = vec![];
    s.read_to_end(&mut t).unwrap();
    let t = String::from_utf8_lossy(&t).into_owned();
    (t[9..12].parse().unwrap(), t.split_once("\r\n\r\n").unwrap().1.into())
}

/// Friends get what their role allows, on the servers they were given, and nothing else.
#[test]
fn friends_can_do_what_their_role_allows() {
    use kiln_engine::people::Spec;
    let (e, _) = engine("friends");
    add(&e, "fr-1", "Shared", 28615);
    add(&e, "fr-2", "Private", 28616);
    let port = 28617;
    e.phone_set(true, "phone.example.com", Some("not-a-real-token".into()), port).unwrap();
    until("listening", || TcpStream::connect(("127.0.0.1", port)).is_ok());
    let make = |name: &str, role: &str, can: &[&str]| {
        let id = e.people.put(Spec { name: name.into(), role: role.into(), can: can.iter().map(|c| c.to_string()).collect(), servers: vec!["fr-1".into()], link: true, ..Default::default() }, None).unwrap();
        let v = e.people.view("https://x.example/#s");
        let url = v["friends"].as_array().unwrap().iter().find(|f| f["id"] == id.as_str()).unwrap()["url"].as_str().unwrap().to_string();
        (id, url.rsplit('#').next().unwrap().to_string())
    };
    let ((pid, player), (_, helper), (_, manager), (_, stopper)) = (make("Pia", "player", &["commands"]), make("Hal", "helper", &[]), make("Max", "manager", &[]), make("Sol", "custom", &["stop"]));
    let ask = |m: &str, p: &str, k: &str, b: &str| http(port, m, p, k, b);

    // Each sees only the shared server; the other one might as well not exist.
    for k in [&player, &helper, &manager, &stopper] {
        let (c, s) = ask("GET", "/api/state", k, "");
        assert!(c == 200 && s.contains("Shared") && !s.contains("Private") && !s.contains("fr-2"), "{s}");
        for (m, p) in [("POST", "/api/do/fr-2/start"), ("GET", "/api/log/fr-2"), ("POST", "/api/send/fr-2"), ("POST", "/api/player/fr-2/kick"), ("POST", "/api/do/nothing/start"), ("POST", "/api/player/fr-1/op"), ("POST", "/api/player/fr-1")] { assert_eq!(ask(m, p, k, "x").0, 404, "{p}") }
    }
    // Off: only those who may start it can.
    assert_eq!(ask("POST", "/api/do/fr-1/start", &stopper, "").0, 403);
    assert_eq!(ask("POST", "/api/do/fr-1/start", &player, "").0, 200);
    until("running", || e.phase("fr-1") == Phase::Running);
    for (m, p) in [("POST", "/api/do/fr-1/stop"), ("POST", "/api/do/fr-1/restart"), ("GET", "/api/log/fr-1"), ("POST", "/api/send/fr-1"), ("POST", "/api/player/fr-1/kick")] { assert_eq!(ask(m, p, &player, "Ann").0, 403, "{p}") }
    assert_eq!(ask("POST", "/api/do/fr-1/restart", &stopper, "").0, 403, "a restart is also a start");
    assert_eq!(ask("GET", "/api/log/fr-1", &helper, "").0, 200);
    assert_eq!(ask("POST", "/api/send/fr-1", &helper, "op Hal").0, 403);
    assert_eq!(ask("POST", "/api/player/fr-1/allow", &helper, "Ann").0, 200);
    for bad in ["Ann\nop Hal", "Ann\" op", "", "a;b", "@a", "x/y"] { assert_eq!(ask("POST", "/api/player/fr-1/kick", &helper, bad).0, 400, "{bad:?}") }
    assert_eq!(ask("POST", "/api/send/fr-1", &manager, "say hi").0, 200);
    assert_eq!(ask("POST", "/api/do/fr-1/kill", &manager, "").0, 400, "forcing stays with the owner");
    // What happened is on record, with names.
    let deeds = e.people.view("")["deeds"].to_string();
    assert!(deeds.contains("Pia") && deeds.contains("started") && deeds.contains("added Ann to the guest list") && deeds.contains("say hi") && !deeds.contains(&player), "{deeds}");
    // Changing a role counts at once, and so does removal.
    e.people.put(Spec { id: pid.clone(), name: "Pia".into(), role: "helper".into(), all: true, link: true, ..Default::default() }, None).unwrap();
    assert!(ask("GET", "/api/state", &player, "").1.contains("Private"));
    e.people.remove(&pid).unwrap();
    assert_eq!(ask("GET", "/api/state", &player, "").0, 401);
    // Without Google set up, nobody can start a sign-in.
    assert!(ask("GET", "/api/hello", "", "").1.contains("\"google\":false"));
    assert_eq!(ask("POST", "/api/google/start", "", "").0, 400);
    assert_eq!(ask("POST", "/api/do/fr-1/stop", &stopper, "").0, 200);
    until("stopped", || e.phase("fr-1") == Phase::Stopped);
    e.phone_set(false, "", Some(String::new()), 0).unwrap();
}

/// One link is a web page, a list of what to install, and the way into the game.
#[test]
fn a_join_link_is_also_a_page() {
    use kiln_engine::play;
    let (e, _) = engine("page");
    add(&e, "pg-1", "Open House", 28625);
    let port = 28626;
    e.people.rename_me("Ann").unwrap();
    e.tunnel_set("pg-1", true, "play.example.com", Some("not-a-real-token".into()), port).unwrap();
    e.start("pg-1").unwrap();
    until("running", || e.phase("pg-1") == Phase::Running);
    let secret = e.store.get("pg-1").unwrap().tunnel.secret;
    until("listening", || TcpStream::connect(("127.0.0.1", port)).is_ok());
    let (c, page) = http(port, "GET", "/", "", "");
    assert!(c == 200 && page.contains("friend.js") && !page.contains("Open House"), "the page alone says nothing");
    for p in ["/api/need", "/api/pack", "/api/state", "/kiln.json"] { assert_eq!(http(port, "GET", p, "wrong", "").0, 401, "{p}") }
    let need = play::ask(&format!("mclink://127.0.0.1:{port}/{secret}")).unwrap().unwrap();
    assert!(need.name == "Open House" && need.host == "Ann" && need.loader.is_empty(), "{need:?}");
    assert_eq!(http(port, "GET", "/api/pack", &secret, "").0, 503);
    // Minecraft still gets through the same door.
    let j = tunnel::join(&format!("mclink://127.0.0.1:{port}/{secret}")).unwrap();
    assert!(TcpStream::connect(("127.0.0.1", j.port)).is_ok());
    // A host without Kiln answers nothing, and that is fine.
    let plain = tunnel::local_bridge(28625, &secret);
    assert!(play::ask(&format!("mclink://127.0.0.1:{plain}/{secret}")).unwrap().is_none());
    e.stop("pg-1").unwrap();
    until("stopped", || e.phase("pg-1") == Phase::Stopped);
}

/// Replacing mods is all or nothing, and can be taken back later, even after a restart.
#[test]
fn mods_swap_and_come_back() {
    use kiln_engine::mods::{self, Ready};
    let (e, _) = engine("swap");
    add(&e, "m-1", "Mods", 28601);
    let d = e.store.dir("m-1");
    let j = fs::read_to_string(d.join("kiln.json")).unwrap().replace("\"vanilla\"", "\"fabric\"");
    fs::write(d.join("kiln.json"), j).unwrap();
    let e = Engine::new(e.store.home.clone(), Box::new(|_, _| {}));
    let m = d.join("mods");
    fs::create_dir_all(&m).unwrap();
    let jar = |name: &str, id: &str, needs: &str, v: &str| {
        let mut z = zip::ZipWriter::new(fs::File::create(m.join(name)).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(format!(r#"{{"id":"{id}","name":"{id} mod","version":"{v}","depends":{{{needs}}}}}"#).as_bytes()).unwrap();
        z.finish().unwrap();
    };
    let names = || { let mut n: Vec<String> = fs::read_dir(&m).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect(); n.sort(); n };
    jar("lib-1.jar", "lib", "", "1"); jar("big-1.jar", "big", r#""lib":"*","minecraft":"*""#, "1"); jar("off-1.jar.disabled", "off", r#""nowhere":"*""#, "1");
    let v = mods::view(&e, "m-1", "mod").unwrap();
    let at = |v: &serde_json::Value, f: &str| v["list"].as_array().unwrap().iter().find(|x| x["file"] == f).unwrap().clone();
    assert_eq!((at(&v, "lib-1.jar")["neededBy"][0].as_str(), at(&v, "lib-1.jar")["chain"][0]["file"].as_str(), at(&v, "big-1.jar")["title"].as_str()), (Some("big mod"), Some("big-1.jar"), Some("big mod")));
    assert!(at(&v, "off-1.jar.disabled")["misses"].as_array().unwrap().is_empty() && v["undo"].is_null());

    let before = names();
    let r = |old: &str, new: &str| Ready { title: new.into(), old: old.into(), new: new.into(), part: m.join(format!("{}.part", new.trim_end_matches(".disabled"))), note: serde_json::json!({ "project": "p", "title": "New" }) };
    let part = |n: &str| fs::write(m.join(format!("{n}.part")), "new").unwrap();
    // The second file never arrived: everything is as it was.
    part("lib-2.jar");
    assert!(mods::swap(&e, "m-1", "mod", vec![r("lib-1.jar", "lib-2.jar"), r("big-1.jar", "big-2.jar")]).is_err());
    assert_eq!(names(), before);
    assert!(mods::undo(&e, "m-1").is_err(), "nothing to take back");
    // A file somebody else holds open, which is what Windows does to a running server's mods.
    #[cfg(windows)] {
        use std::os::windows::fs::OpenOptionsExt;
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(m.join("big-1.jar")).unwrap();
        part("lib-2.jar"); part("big-2.jar");
        assert!(mods::swap(&e, "m-1", "mod", vec![r("lib-1.jar", "lib-2.jar"), r("big-1.jar", "big-2.jar")]).is_err());
        drop(held);
        for p in ["lib-2.jar.part", "big-2.jar.part"] { let _ = fs::remove_file(m.join(p)); }
        assert_eq!(names(), before);
    }
    // One replaced, one replaced under the same name, one that was off, one new.
    for p in ["lib-2.jar", "big-1.jar", "off-2.jar", "extra.jar"] { part(p) }
    mods::swap(&e, "m-1", "mod", vec![r("lib-1.jar", "lib-2.jar"), r("big-1.jar", "big-1.jar"), r("off-1.jar.disabled", "off-2.jar.disabled"), r("", "extra.jar")]).unwrap();
    assert_eq!(names(), ["big-1.jar", "extra.jar", "lib-2.jar", "off-2.jar.disabled"]);
    assert_eq!(fs::read_to_string(m.join("big-1.jar")).unwrap(), "new");
    mods::hold(&e, "m-1", "mod", "lib-2.jar", true).unwrap();
    // Kiln closes and opens again, and one is turned off by hand in between.
    let e = Engine::new(e.store.home.clone(), Box::new(|_, _| {}));
    kiln_engine::addons::toggle(&e, "m-1", "mod", "extra.jar").unwrap();
    assert_eq!(mods::view(&e, "m-1", "mod").unwrap()["undo"]["names"].as_array().unwrap().len(), 4);
    assert_eq!(mods::undo(&e, "m-1").unwrap().len(), 3);
    assert_eq!(names(), before);
    assert_ne!(fs::read_to_string(m.join("lib-1.jar")).unwrap_or_default(), "new");
    // Several off together, or none.
    assert!(mods::off(&e, "m-1", "mod", &["big-1.jar".into(), "gone.jar".into()]).is_err());
    assert_eq!(names(), before);
    mods::off(&e, "m-1", "mod", &["big-1.jar".into(), "lib-1.jar".into()]).unwrap();
    assert!(names().iter().all(|n| n.ends_with(".disabled")));
    let _ = fs::remove_dir_all(&e.store.home);
}

#[test]
fn a_player_is_looked_after() {
    use kiln_engine::players;
    use serde_json::json;
    let (e, _) = engine("care");
    add(&e, "care-1", "Care", 28591);
    assert!(players::act(&e, "care-1", "Steve", "heal", &json!({})).is_err(), "the server is off");
    e.start("care-1").unwrap();
    until("running", || e.phase("care-1") == Phase::Running);
    assert!(players::act(&e, "care-1", "Steve", "heal", &json!({})).unwrap_err().contains("not on"));
    e.send("care-1", "/test System chat: Steve joined the game").unwrap();
    let on = || e.view(&e.store.get("care-1").unwrap())["players"] == json!(["Steve"]);
    until("joined, in the newest wording", on);
    players::act(&e, "care-1", "Steve", "heal", &json!({})).unwrap();
    players::act(&e, "care-1", "Steve", "give", &json!({ "item": "minecraft:bread", "count": 3 })).unwrap();
    let log = e.log("care-1").join("\n");
    assert!(log.contains("effect give Steve minecraft:instant_health 1 10") && log.contains("give Steve minecraft:bread 3"), "{log}");
    assert!(players::act(&e, "care-1", "Steve", "give", &json!({ "item": "minecraft:nope", "count": 1 })).unwrap_err().contains("Unknown item"));
    for (who, what, x) in [("Steve\nop Bad", "heal", json!({})), ("@a", "heal", json!({})), ("Steve", "give", json!({ "item": "minecraft:bread 1\nop Bad", "count": 1 })), ("Steve", "give", json!({ "item": "minecraft:bread", "count": 99999 })), ("Steve", "place", json!({ "world": "a b", "at": [0, 0, 0] })), ("Steve", "place", json!({ "world": "minecraft:overworld", "at": [0, null, 0] })), ("Steve", "op", json!({}))] {
        assert!(players::act(&e, "care-1", who, what, &x).is_err(), "{who:?} {what} {x}");
    }
    assert_eq!(players::rules(&e, "care-1").unwrap(), json!({ "keep_inventory": true, "mob_griefing": false }));
    assert!(!e.log("care-1").iter().any(|l| l.contains("currently set to")), "answers to Kiln's own questions stay out of the console");
    let p = players::profile(&e, "care-1", "Steve").unwrap();
    assert!(p["on"] == true && p["visits"] == 1 && p["now"].is_null(), "{p}");
    assert!(players::profile(&e, "care-1", "../x").is_err());
    e.stop("care-1").unwrap();
    until("stopped", || !e.phase("care-1").is_up());
}

#[test]
fn a_copy_leaves_the_real_server_alone() {
    use kiln_engine::copies;
    let (e, _) = engine("twin");
    add(&e, "real-1", "Real", 28593);
    let d = e.store.dir("real-1");
    for (f, t) in [("world/level.dat", "land"), ("world/region/r.0.0.mca", "chunks"), ("world/session.lock", "x"), ("plugins/Shop/config.yml", "a: 1"), ("logs/latest.log", "old"), ("ops.json", "[]")] { fs::create_dir_all(d.join(f).parent().unwrap()).unwrap(); fs::write(d.join(f), t).unwrap(); }
    fs::write(d.join("server.properties"), "server-port=28593\nmotd=Real\nenable-rcon=true\nquery.port=28593\nlevel-seed=42\n").unwrap();
    let mut s = e.store.get("real-1").unwrap();
    (s.tunnel.on, s.tunnel.hostname, s.start.with_kiln, s.discord.webhook) = (true, "play.example.com".into(), true, "secret".into());
    e.store.save(&s).unwrap();
    let files = |d: &std::path::Path| { let mut v = vec![]; fn go(d: &std::path::Path, v: &mut Vec<(String, Vec<u8>)>) { for f in fs::read_dir(d).unwrap().flatten() { if f.path().is_dir() { go(&f.path(), v) } else { v.push((f.path().display().to_string(), fs::read(f.path()).unwrap())) } } } go(d, &mut v); v.sort(); v };
    let before = files(&d);
    let id = copies::copy(&e, "real-1", "Twin", true).unwrap()["id"].as_str().unwrap().to_string();
    let (c, t) = (e.store.get(&id).unwrap(), e.store.dir(&id));
    assert!(files(&d) == before, "the real one was only read");
    assert!(c.port != 28593 && c.copy_of == "real-1" && c.name == "Twin" && !c.tunnel.on && c.tunnel.hostname.is_empty() && !c.start.with_kiln && c.discord.webhook.is_empty() && c.backup_hours == 0);
    assert_eq!(fs::read_to_string(t.join("world/region/r.0.0.mca")).unwrap(), "chunks");
    assert_eq!(fs::read_to_string(t.join("plugins/Shop/config.yml")).unwrap(), "a: 1");
    assert!(!t.join("logs/latest.log").exists() && !t.join("world/session.lock").exists());
    let p = fs::read_to_string(t.join("server.properties")).unwrap();
    assert!(p.contains(&format!("server-port={}", c.port)) && p.contains(&format!("query.port={}", c.port)) && p.contains("motd=Twin") && p.contains("enable-rcon=false") && p.contains("level-seed=42"), "{p}");
    let id2 = copies::copy(&e, "real-1", "Twin", false).unwrap()["id"].as_str().unwrap().to_string();
    assert!(id2 != id && !e.store.dir(&id2).join("world").exists() && e.store.dir(&id2).join("plugins/Shop/config.yml").exists());
    assert!(e.store.get(&id2).unwrap().port != c.port);
    // Both can run together.
    e.start("real-1").unwrap(); e.start(&id).unwrap();
    until("both running", || e.phase("real-1") == Phase::Running && e.phase(&id) == Phase::Running);
    assert!(copies::copy(&e, "real-1", "Third", true).is_err(), "not while it runs");
    e.stop("real-1").unwrap(); e.stop(&id).unwrap();
    until("both stopped", || !e.phase("real-1").is_up() && !e.phase(&id).is_up());
}
