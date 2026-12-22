//! Uses the real download sites. Never agrees to the Minecraft EULA, so no world of Mojang's is ever made.
//! KINDS=paper,forge cargo test --test internet -- --ignored --nocapture
use kiln_engine::{addons, install, launch, run::{Engine, Phase}, store::Kind, tunnel};
use std::{io::Read, process::Stdio, thread::sleep, time::{Duration, Instant}};

fn wait(secs: u64, f: impl Fn() -> bool) -> bool { let t = Instant::now(); while !f() { if t.elapsed().as_secs() > secs { return false } sleep(Duration::from_millis(100)) } true }

#[test]
#[ignore]
fn every_kind() {
    let e = Engine::new(std::env::temp_dir().join("kiln-real"), Box::new(|_, _| {}));
    let mut bad = vec![];
    let kinds = std::env::var("KINDS").expect("KINDS");
    for id in kinds.split(',') {
        let (id, want) = id.split_once('@').map(|(a, b)| (a, Some(b))).unwrap_or((id, None));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(&e, id, want)));
        match r { Ok(Ok(l)) => println!("OK   {l}"), Ok(Err(x)) => { println!("FAIL {id}: {x}"); bad.push(id) } Err(_) => bad.push(id) }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

fn one(e: &std::sync::Arc<Engine>, kind: &str, want: Option<&str>) -> Result<String, String> {
    let k = Kind::find(kind).unwrap();
    let v = install::versions(k)?;
    let ver = want.unwrap_or(&v[0]);
    let t = Instant::now();
    let made = e.create(serde_json::from_value(serde_json::json!({ "name": format!("Real {kind}"), "kind": kind, "version": ver, "memoryMb": 1024 })).unwrap())?;
    let id = made["id"].as_str().unwrap();
    let mut said = format!("{kind} {ver} ({} versions) java {} {} in {:.0}s", v.len(), made["java"], made["build"], t.elapsed().as_secs_f32());
    if want.is_none() { for a in k.egg().addons.iter().filter(|a| !a.loaders.is_empty()) { said += &format!(", {} {}s", addons::search(e, id, a.what, &Default::default())?["hits"].as_array().unwrap().len(), a.what); } }
    let s = e.store.get(id)?;
    if !k.needs_eula() {
        e.start(id)?;
        let up = wait(200, || e.phase(id) != Phase::Starting) && e.phase(id) == Phase::Running;
        if !up { let l = e.log(id); let _ = e.kill(id); return Err(format!("{said}: not ready: {:#?}", &l[l.len().saturating_sub(14)..])) }
        let open = if kind == "geyser" { std::net::TcpStream::connect(("127.0.0.1", s.port)).is_ok() } else if k.udp() { std::net::UdpSocket::bind(("0.0.0.0", s.port)).is_err() } else { std::net::TcpStream::connect(("127.0.0.1", s.port)).is_ok() };
        if !open { let _ = e.kill(id); return Err(format!("{said}: ready, but not on port {}", s.port)) }
        e.stop(id)?;
        if !wait(40, || !e.phase(id).is_up()) { let _ = e.kill(id); return Err(format!("{said}: does not stop")) }
        said += &format!(", ran on port {}, ended {:?}", s.port, e.phase(id));
    } else if matches!(s.launch, kiln_engine::store::Launch::Program(_)) {
        if e.start(id).is_ok() { let _ = e.kill(id); return Err("started without the EULA".into()) }
        said += ", program in place, not run";
    } else {
        // The server itself stops and asks for the EULA, which shows that everything before that works.
        assert!(e.start(id).is_err(), "Kiln asks first");
        let mut c = launch::command(&e.store.home, &e.store.dir(id), &s, None)?.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|x| x.to_string())?;
        let (mut o, mut r) = (c.stdout.take().unwrap(), c.stderr.take().unwrap());
        let side = std::thread::spawn(move || { let mut b = vec![]; let _ = r.read_to_end(&mut b); b });
        let main = std::thread::spawn(move || { let mut b = vec![]; let _ = o.read_to_end(&mut b); b });
        let t = Instant::now();
        while c.try_wait().unwrap().is_none() { if t.elapsed().as_secs() > 420 { let _ = c.kill(); } sleep(Duration::from_millis(200)) }
        let all = String::from_utf8_lossy(&[main.join().unwrap(), side.join().unwrap()].concat()).into_owned();
        if !all.to_lowercase().contains("eula") { return Err(format!("{said}: never asked about the EULA: {}", all.lines().rev().take(12).collect::<Vec<_>>().join("\n"))) }
        said += &format!(", got to the EULA in {:.0}s", t.elapsed().as_secs_f32());
    }
    Ok(said)
}

#[test]
#[ignore]
fn a_real_modpack() {
    let e = Engine::new(std::env::temp_dir().join("kiln-real-pack"), Box::new(|_, _| {}));
    let hits = install::pack_search("adrenaline").unwrap();
    let p = &hits[0];
    let v = install::pack_versions(p["project"].as_str().unwrap()).unwrap();
    let made = e.create(serde_json::from_value(serde_json::json!({ "name": "Pack", "memoryMb": 1024, "pack": v[0]["id"], "packName": p["title"] })).unwrap()).unwrap();
    let id = made["id"].as_str().unwrap();
    println!("{} {} -> {} {} {}, {} mods", p["title"], v[0]["name"], made["kind"], made["version"], made["build"], addons::list(&e, id, "mod").unwrap().len());
    assert!(!addons::list(&e, id, "mod").unwrap().is_empty());
    // Friends get the pack too, with the mods only players have, minus what the host took out.
    let here = addons::list(&e, id, "mod").unwrap().len();
    let files = || { let mut z = zip::ZipArchive::new(std::io::Cursor::new(kiln_engine::play::mrpack(&e, id).unwrap())).unwrap(); let v: serde_json::Value = serde_json::from_reader(z.by_name("modrinth.index.json").unwrap()).unwrap(); (v["files"].as_array().unwrap().iter().filter(|f| f["path"].as_str().unwrap().starts_with("mods/")).count(), z.file_names().filter(|n| n.contains("overrides/")).count()) };
    let n = kiln_engine::play::need(&e, id).unwrap();
    println!("friends: {:?} files and settings, host has {here}; loader {} {}, extra {:?}, by hand {:?}", files(), n.loader, n.loader_version, n.mods, n.by_hand);
    assert!(!n.pack.is_empty() && n.without.is_empty() && files().0 > 0);
    let before = files().0;
    let one = std::fs::read_dir(e.store.dir(id).join("mods")).unwrap().flatten().next().unwrap().path();
    std::fs::remove_file(one).unwrap();
    println!("after taking one out: {:?}, {:?}", files(), kiln_engine::play::need(&e, id).unwrap().without);
    assert!(files().0 <= before);
}

/// A real Cloudflare quick tunnel, carrying bytes to a small echo program.
#[test]
#[ignore]
fn a_real_tunnel() {
    let game = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = game.local_addr().unwrap().port();
    std::thread::spawn(move || for s in game.incoming().flatten() { std::thread::spawn(move || { let mut r = s.try_clone().unwrap(); let _ = std::io::copy(&mut r, &mut &s); }); });
    let e = Engine::new(std::env::temp_dir().join("kiln-real"), Box::new(|_, _| {}));
    let t = tunnel::open(&e, "none", port, tunnel::Settings { on: true, secret: tunnel::new_token(), ..Default::default() });
    let began = Instant::now();
    assert!(wait(200, || t.view()["state"] == "online"), "{}", t.view());
    println!("online after {:.0}s", began.elapsed().as_secs_f32());
    let j = tunnel::join(t.view()["link"].as_str().unwrap()).unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", j.port)).unwrap();
    let data: Vec<u8> = (0..400_000u32).map(|n| (n * 13 >> 2) as u8).collect();
    let (mut w, d) = (s.try_clone().unwrap(), data.clone());
    std::thread::spawn(move || std::io::Write::write_all(&mut w, &d).unwrap());
    let mut got = vec![0; data.len()];
    s.read_exact(&mut got).unwrap();
    assert!(got == data);
    println!("carried {} KB through Cloudflare, {}", data.len() * 2 / 1000, t.view()["bytes"]);
    // The same address in a browser is a page, and a friend's Kiln can ask it what to install.
    let page = t.view()["page"].as_str().unwrap().to_string();
    println!("{:?}", kiln_engine::play::ask(&page).unwrap());
    let html = kiln_engine::sources::page(page.split('#').next().unwrap()).unwrap();
    assert!(html.contains("friend.js"));
    let old = t.view()["link"].as_str().unwrap().to_string();
    t.set_secret(&tunnel::new_token());
    println!("old link now: {}", tunnel::join(&old).err().unwrap());
    tunnel::join(t.view()["link"].as_str().unwrap()).unwrap();
    t.close();
}

/// A real network server with real Geyser, plus a phone link through the real Cloudflare.
#[test]
#[ignore]
fn bedrock_and_phone_for_real() {
    let e = Engine::new(std::env::temp_dir().join("kiln-real"), Box::new(|_, _| {}));
    let made = e.create(serde_json::from_value(serde_json::json!({ "name": "Real crossplay", "kind": "velocity", "version": Kind::find("velocity").map(|k| kiln_engine::install::versions(k).unwrap()[0].clone()).unwrap(), "memoryMb": 1024 })).unwrap()).unwrap();
    let id = made["id"].as_str().unwrap();
    kiln_engine::crossplay::set(&e, id, true, &|_, _, _, _| {}).unwrap();
    let port = e.store.get(id).unwrap().crossplay.port;
    e.phone_set(true, "", None, 0).unwrap();
    e.start(id).unwrap();
    assert!(wait(120, || e.phase(id) == Phase::Running));
    assert!(wait(60, || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()), "Geyser on {port}: {:#?}", e.log(id));
    println!("geyser on {port}; {:?}", e.log(id).iter().filter(|l| l.to_lowercase().contains("geyser") || l.to_lowercase().contains("floodgate")).take(8).collect::<Vec<_>>());
    assert!(wait(90, || kiln_engine::phone::view(&e)["live"]["state"] == "online"));
    let v = kiln_engine::phone::view(&e);
    let link = v["live"]["link"].as_str().unwrap().split_once("/#").unwrap().0.to_string();
    assert!(wait(20, || kiln_engine::sources::page(&format!("{link}/")).is_ok_and(|t| t.contains("Connecting to your PC"))), "page through Cloudflare");
    assert!(kiln_engine::sources::page(&format!("{link}/api/state")).is_err(), "no secret, no answer");
    println!("phone page works through Cloudflare");
    e.stop(id).unwrap();
    assert!(wait(40, || !e.phase(id).is_up()));
    e.phone_set(false, "", None, 0).unwrap();
}

/// Asks the real Modrinth for a missing mod by its id, then takes it back.
#[test]
#[ignore]
fn a_missing_mod_is_found() {
    use kiln_engine::doctor;
    let e = Engine::new(std::env::temp_dir().join("kiln-doc"), Box::new(|_, _| {}));
    let d = e.store.dir("d-1");
    std::fs::create_dir_all(d.join("mods")).unwrap();
    std::fs::create_dir_all(d.join("crash-reports")).unwrap();
    std::fs::write(d.join("kiln.json"), r#"{"id":"d-1","name":"D","kind":"fabric","version":"1.21.1","game":"1.21.1","memoryMb":1024,"port":28700,"java":21}"#).unwrap();
    let lines = |l: &str| vec![l.to_string()];
    let see = || e.view(&e.store.get("d-1").unwrap())["doctor"]["report"].clone();
    for (id, title) in [("cloth-config2", "Install cloth-config2"), ("fabric-api", "Install fabric-api")] {
        assert!(doctor::look(&e, "d-1", lines(&format!("- Mod 'Big' (big) 1 requires any version of {id}, which is missing!")), 0, false, Some(1)));
        let r = see();
        assert!(r["fixes"][0]["label"].as_str().unwrap().starts_with(title), "{r:#}");
        // No EULA was agreed to, so the start after the fix is refused. The mod is in place by then.
        let end = doctor::apply(&e, "d-1", r["time"].as_u64().unwrap(), 0);
        assert!(end.as_ref().is_err_and(|x| x.contains("EULA")), "{end:?}");
        let have: Vec<_> = std::fs::read_dir(d.join("mods")).unwrap().flatten().map(|f| f.file_name()).collect();
        println!("{id}: {have:?}");
        assert!(have.iter().any(|f| f.to_string_lossy().ends_with(".jar")));
        doctor::undo(&e, "d-1").unwrap();
        assert!(!std::fs::read_dir(d.join("mods")).unwrap().flatten().any(|f| f.file_name().to_string_lossy().ends_with(".jar")), "undone");
    }
    assert!(doctor::look(&e, "d-1", lines("- Mod 'Big' (big) 1 requires any version of no-such-mod-zzqx, which is missing!"), 0, false, Some(1)));
    println!("{:?}", doctor::apply(&e, "d-1", see()["time"].as_u64().unwrap(), 0));
}

/// A modded host and a friend, with real mods from Modrinth and real loaders, in a pretend Minecraft folder. The game itself is never run.
fn friend_sets_up(loader: &'static str, build: &str, project: &str, server_only: Option<&str>) {
    use kiln_engine::play;
    let root = std::env::temp_dir().join(format!("kiln-play-{loader}"));
    let _ = std::fs::remove_dir_all(&root);
    let host = Engine::new(root.join("host"), Box::new(|_, _| {}));
    let id = format!("{loader}-1");
    let d = host.store.dir(&id);
    std::fs::create_dir_all(d.join("mods")).unwrap();
    let port = if loader == "fabric" { 28641 } else { 28642 };
    std::fs::write(d.join("kiln.json"), format!(r#"{{"id":"{id}","name":"Mod Club","kind":"{loader}","version":"1.21.1","game":"1.21.1","build":"{build}","memoryMb":1024,"port":{},"java":21,"created":5}}"#, port + 10)).unwrap();
    for p in std::iter::once(project).chain(server_only) { println!("{:?}", kiln_engine::addons::install(&host, &id, "mod", p).unwrap()); }
    std::fs::write(d.join("mods/homemade.jar"), "not a real jar").unwrap();
    let n = play::need(&host, &id).unwrap();
    println!("{n:?}");
    assert!(n.loader == loader && !n.mods.is_empty() && n.by_hand == ["homemade"]);
    let pack = play::mrpack(&host, &id).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(pack)).unwrap();
    let v: serde_json::Value = serde_json::from_reader(z.by_name("modrinth.index.json").unwrap()).unwrap();
    assert!(v["files"].as_array().unwrap().iter().all(|f| f["hashes"]["sha512"].as_str().unwrap().len() == 128 && f["fileSize"].as_u64().unwrap() > 0) && v["dependencies"]["minecraft"] == "1.21.1", "{v}");

    // The host's end of the link, as a tunnel would reach it.
    let mut s = host.store.get(&id).unwrap();
    s.tunnel.secret = tunnel::new_token(); s.tunnel.on = true; s.tunnel.hostname = "x.example.com".into(); s.tunnel.cloudflare_token = "00".into(); s.tunnel.bridge_port = port;
    let t = tunnel::open(&host, &id, port + 10, s.tunnel.clone());
    std::thread::sleep(std::time::Duration::from_millis(500));
    let link = format!("mclink://127.0.0.1:{port}/{}", s.tunnel.secret);
    let (home, mc) = (root.join("friend"), root.join("minecraft"));
    std::fs::create_dir_all(&mc).unwrap();
    assert!(play::set_up(&home, &mc, &link, 25590, &|_, _, _, _| {}).unwrap_err().contains("Launcher"));
    std::fs::write(mc.join("launcher_profiles.json"), r#"{"profiles":{},"settings":{},"version":3}"#).unwrap();
    let look = |w: &str| { let v = play::look(&home, &mc, &link).unwrap(); assert_eq!(v["state"], w, "{v}"); v };
    println!("{}", look("new"));
    let r = play::set_up(&home, &mc, &link, 25590, &|_, _, _, _| {}).unwrap();
    println!("{r}");
    let dir = std::path::PathBuf::from(r["folder"].as_str().unwrap());
    let profiles: serde_json::Value = serde_json::from_slice(&std::fs::read(mc.join("launcher_profiles.json")).unwrap()).unwrap();
    let ver = profiles["profiles"].as_object().unwrap().values().next().unwrap()["lastVersionId"].as_str().unwrap().to_string();
    println!("{ver}");
    assert!(mc.join("versions").join(&ver).join(format!("{ver}.json")).is_file() && ver.contains(loader));
    let count = || std::fs::read_dir(dir.join("mods")).unwrap().count();
    assert_eq!(count(), n.mods.len());
    look("ready");
    // The host takes a mod out; the friend's own extra mod stays.
    std::fs::write(dir.join("mods/mine.jar"), "x").unwrap();
    let gone = std::fs::read_dir(d.join("mods")).unwrap().flatten().find(|f| f.file_name() != "homemade.jar" && dir.join("mods").join(f.file_name()).exists()).unwrap();
    std::fs::remove_file(gone.path()).unwrap();
    look("changed");
    play::set_up(&home, &mc, &link, 25590, &|_, _, _, _| {}).unwrap();
    assert!(!dir.join("mods").join(gone.file_name()).exists() && dir.join("mods/mine.jar").exists());
    t.close();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
#[ignore]
fn friend_fabric() { friend_sets_up("fabric", "loader 0.16.9", "jade", Some("ledger")) }
#[test]
#[ignore]
fn friend_neoforge() { friend_sets_up("neoforge", "21.1.200", "jade", None) }

#[test]
#[ignore]
fn java_is_brought_up_to_date() {
    use kiln_engine::sources;
    let home = std::env::temp_dir().join("kiln-java-real");
    let _ = std::fs::remove_dir_all(&home);
    let exe = sources::ensure_java(&home, 21, &|_, _| {}).unwrap();
    let r = sources::update_java(&home).unwrap();
    assert!(r.updated.is_empty() && r.waiting.is_empty(), "{r:?}");
    // As left by an older Kiln, first with a server still running on it.
    std::fs::write(home.join("java/21/kiln-release.txt"), "jdk-21.0.1+1").unwrap();
    let mut busy = std::process::Command::new(&exe).args(["-XX:+UseSerialGC", "-cp", "."]).arg("--source=21").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let held = std::fs::File::open(&exe).unwrap();
    let r = sources::update_java(&home).unwrap();
    println!("{r:?}");
    assert_eq!(r.waiting, [21]);
    drop(held); let _ = busy.kill(); let _ = busy.wait();
    let exe = sources::ensure_java(&home, 21, &|_, _| {}).unwrap();
    println!("{:?}", sources::javas(&home));
    assert!(sources::javas(&home)[0]["waiting"] == false && !sources::javas(&home)[0]["release"].as_str().unwrap().contains("21.0.1+1"));
    assert!(std::process::Command::new(exe).arg("-version").output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&home);
}

/// Old versions of real mods and plugins, found and updated through Modrinth, then taken back.
#[test]
#[ignore]
fn real_updates() {
    use kiln_engine::mods;
    let root = std::env::temp_dir().join("kiln-updates");
    let _ = std::fs::remove_dir_all(&root);
    std::thread::scope(|all| for (kind, what, dir, picks) in [("fabric", "mod", "mods", vec!["lithium", "ferrite-core", "fabric-api", "iris"]), ("neoforge", "mod", "mods", vec!["create", "jei"]), ("paper", "plugin", "plugins", vec!["luckperms", "chunky", "viaversion"])] { let root = &root; all.spawn(move || {
        let id = format!("{kind}-1");
        let e = Engine::new(root.clone(), Box::new(|_, _| {}));
        let d = e.store.dir(&id);
        std::fs::create_dir_all(d.join(dir)).unwrap();
        std::fs::write(d.join("kiln.json"), format!(r#"{{"id":"{id}","name":"Up","kind":"{kind}","version":"1.21.1","game":"1.21.1","build":"1","memoryMb":1024,"port":28700,"java":21,"created":5}}"#)).unwrap();
        for p in &picks {
            let t = Instant::now();
            let v = mods::detail(&e, &id, what, p).unwrap();
            let all = v["versions"].as_array().unwrap();
            println!("{} {} versions, {} pictures, {} ms", v["title"], v["total"], v["pictures"].as_array().unwrap().len(), t.elapsed().as_millis());
            let old = all.iter().rfind(|x| x["kind"] == "release").unwrap_or(all.last().unwrap());
            println!("   {:?} -> {:?}", old["number"], addons::install_version(&e, &id, what, p, old["id"].as_str().unwrap()));
        }
        let names = || { let mut n: Vec<String> = std::fs::read_dir(d.join(dir)).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect(); n.sort(); n };
        // As if the user had put them there: no memory of where they came from, and one is off.
        std::fs::remove_file(d.join("kiln-addons.json")).unwrap();
        let first = names()[0].clone();
        addons::toggle(&e, &id, what, &first).unwrap();
        let before = names();
        let t = Instant::now();
        let up = mods::updates(&e, &id, what, false).unwrap();
        println!("{kind}: checked {} in {} ms", before.len(), t.elapsed().as_millis());
        for (f, u) in up.as_object().unwrap() { println!("   {f}: {} -> {} ({})", u["from"], u["to"], u["kind"]) }
        assert!(!up.as_object().unwrap().is_empty());
        let t = Instant::now(); mods::updates(&e, &id, what, false).unwrap(); assert!(t.elapsed().as_millis() < 500, "remembered");
        for x in mods::view(&e, &id, what).unwrap()["list"].as_array().unwrap() { println!("   {} {} project={} needed by {} misses {}", x["title"], x["version"], x["project"], x["neededBy"], x["misses"]); assert!(x["project"].is_string()) }
        let files: Vec<String> = up.as_object().unwrap().keys().cloned().collect();
        println!("   updated {:?}", mods::update(&e, &id, what, &files).unwrap());
        assert_eq!(names().iter().filter(|n| n.ends_with(".disabled")).count(), 1, "off stays off");
        assert!(!names().iter().any(|n| n.ends_with(".part")));
        println!("   now {:?}\n   still newer: {}", names(), mods::updates(&e, &id, what, true).unwrap());
        for x in mods::view(&e, &id, what).unwrap()["list"].as_array().unwrap() { println!("   {} {} misses {}", x["title"], x["version"], x["misses"]) }
        if kind == "neoforge" { assert!(mods::view(&e, &id, what).unwrap()["list"].as_array().unwrap().iter().all(|x| x["misses"].as_array().unwrap().is_empty()), "a library in a box counts") }
        mods::undo(&e, &id).unwrap();
        assert_eq!(names(), before);
    }); });
    let e = Engine::new(root.clone(), Box::new(|_, _| {}));
    for sort in ["", "downloads", "newest", "updated", "follows"] { let v = addons::search(&e, "fabric-1", "mod", &addons::Ask { kind: "optimization".into(), sort: sort.into(), from: 24, ..Default::default() }).unwrap(); println!("{sort}: {} of {}", v["hits"][0]["title"], v["total"]); assert_eq!(v["hits"].as_array().unwrap().len(), 24) }
}

/// A real Minecraft server with a stand-in player from the Carpet mod. LAB is a Kiln home whose server "akira-1" had Minecraft's EULA
/// accepted by its owner; this only works on a copy of it.
#[test]
#[ignore]
fn a_real_player() {
    use kiln_engine::{copies, items, players};
    use serde_json::json;
    let e = Engine::new(std::env::var("LAB").expect("LAB").into(), Box::new(|_, _| {}));
    let id = match e.store.list().into_iter().find(|s| s.name == "Lab") { Some(s) => s.id, None => {
        let t = Instant::now();
        let v = copies::copy(&e, "akira-1", "Lab", false).unwrap();
        println!("copied in {:.1}s: {v}", t.elapsed().as_secs_f32());
        let id = v["id"].as_str().unwrap().to_string();
        assert!(!e.store.dir(&id).join("world").exists(), "without its world");
        e.reinstall(&id, "fabric", "26.4.1").unwrap();
        addons::install(&e, &id, "mod", "carpet").unwrap();
        id
    } };
    e.start(&id).unwrap();
    assert!(wait(110, || e.phase(&id) != Phase::Starting) && e.phase(&id) == Phase::Running, "{:#?}", e.log(&id));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.send(&id, "player Steve spawn").unwrap();
        let on = |n: &str| e.view(&e.store.get(&id).unwrap())["players"].as_array().unwrap().iter().any(|p| p == n);
        assert!(wait(20, || on("Steve")), "{:#?}", e.log(&id).iter().rev().take(8).collect::<Vec<_>>());
        let mut bad = vec![];
        for (what, with) in [("mode", json!({ "mode": "survival" })), ("give", json!({ "item": "minecraft:diamond", "count": 5 })), ("kit", json!({ "kit": "starter" })), ("kit", json!({ "kit": "miner" })), ("kit", json!({ "kit": "fighter" })), ("kit", json!({ "kit": "builder" })), ("heal", json!({})), ("feed", json!({})),
            ("effect", json!({ "effect": "night_vision" })), ("effect", json!({ "effect": "slow_falling" })), ("clear", json!({})), ("xp", json!({ "levels": 12 })), ("tell", json!({ "text": "hello there" })), ("spawn", json!({})), ("place", json!({ "world": "minecraft:the_nether", "at": [8, 90, 8] })), ("spawn", json!({})),
            ("time", json!({ "time": "noon" })), ("time", json!({ "time": "night" })), ("weather", json!({ "weather": "rain" })), ("weather", json!({ "weather": "clear" })), ("say", json!({ "text": "Restart soon" })), ("rule", json!({ "rule": "keep_inventory", "on": true })), ("rule", json!({ "rule": "mob_griefing", "on": false }))] {
            let t = Instant::now();
            match players::act(&e, &id, "Steve", what, &with) { Ok(()) => println!("ok   {what} {with} {} ms", t.elapsed().as_millis()), Err(x) => bad.push(format!("{what} {with}: {x}")) }
        }
        println!("rules {}", players::rules(&e, &id).unwrap());
        println!("nothing such: {:?}", players::act(&e, &id, "Steve", "give", &json!({ "item": "minecraft:nope", "count": 1 })));
        e.send(&id, "item replace entity Steve armor.head with minecraft:diamond_helmet[custom_name=\"Lucky\",enchantments={protection:4,unbreaking:3},damage=120]").unwrap();
        e.send(&id, "item replace entity Steve weapon.offhand with minecraft:shield").unwrap();
        e.send(&id, "item replace entity Steve enderchest.4 with minecraft:emerald 9").unwrap();
        e.send(&id, "execute as Steve run damage @s 7").unwrap();
        sleep(Duration::from_millis(500));
        players::refresh(&e, &id).unwrap();
        let p = players::profile(&e, &id, "Steve").unwrap();
        println!("{}", serde_json::to_string(&p).unwrap());
        e.send(&id, "gamerule keep_inventory false").unwrap(); e.send(&id, "kill Steve").unwrap(); sleep(Duration::from_millis(900));
        let log = e.log(&id); println!("{:#?}", log.iter().rev().take(40).rev().collect::<Vec<_>>());
        assert!(bad.is_empty(), "{bad:#?}");
        let b = items::book(&e, &id).unwrap();
        println!("{} items", b.items.len());
    }));
    e.stop(&id).unwrap();
    assert!(wait(40, || !e.phase(&id).is_up()));
    let p = players::profile(&e, &id, "Steve").unwrap(); println!("after: on {} died {} did {}", p["on"], p["now"]["died"], p["did"]);
    r.unwrap();
    println!("skin: {}", { e.feed.came(&id, "Lab", "Notch"); e.feed.is(&id, "Notch", "069a79f4-44e9-4726-a5be-fca90e38aaf5"); players::skin(&e, &id, "Notch").unwrap().map_or(0, |s| s.len()) });
}
