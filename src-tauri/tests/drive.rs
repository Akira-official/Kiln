//! Google Drive backups against a stand-in Google on this PC. Nothing leaves it.
use kiln_engine::{backup, bin, drive::Places, files, run::{Engine, Phase}, store};
use serde_json::{json, Value};
use std::{collections::HashMap, fs, io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, path::PathBuf, sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc, Mutex}, thread, time::{Duration, Instant}};

#[derive(Clone, Default)]
struct Doc { id: String, meta: Value, bytes: Vec<u8>, trashed: bool }
#[derive(Default)]
struct Google { docs: Mutex<Vec<Doc>>, going: Mutex<HashMap<String, Doc>>, drops: AtomicU32, n: AtomicU32, refused: AtomicU32, polls: AtomicU32 }

fn b64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..=c.len()).map(move |i| A[(n >> (18 - 6 * i) & 63) as usize] as char) }).collect()
}
fn md5(b: &[u8]) -> String { use md5::Digest; md5::Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect() }
fn plain(s: &str) -> String {
    let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0);
    while i < b.len() { if b[i] == b'%' { o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap()); i += 3 } else { o.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1 } }
    String::from_utf8(o).unwrap()
}
/// Understands the few kinds of question Kiln asks.
fn fits(d: &Doc, q: &str) -> bool {
    if d.trashed { return false }
    if q.contains("mimeType=") && d.meta["mimeType"] != "application/vnd.google-apps.folder" { return false }
    if let Some(i) = q.find("' in parents") { let p = q[..i].rsplit('\'').next().unwrap(); if d.meta["parents"][0] != p { return false } }
    let mut has = q.split("key='").skip(1).map(|p| { let mut x = p.split('\''); let k = x.next().unwrap(); x.next(); d.meta["appProperties"][k] == x.next().unwrap() });
    if q.contains(" or ") { has.any(|x| x) } else { has.all(|x| x) }
}
fn show(d: &Doc) -> Value { let mut v = d.meta.clone(); v["id"] = json!(d.id); v["size"] = json!(d.bytes.len().to_string()); v["md5Checksum"] = json!(md5(&d.bytes)); v }

fn serve(g: Arc<Google>, mut s: TcpStream, base: &str) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut line = String::new();
    if r.read_line(&mut line).unwrap_or(0) == 0 { return }
    let mut heads = HashMap::new();
    loop { let mut l = String::new(); r.read_line(&mut l).unwrap(); let l = l.trim(); if l.is_empty() { break } let (k, v) = l.split_once(':').unwrap(); heads.insert(k.to_lowercase(), v.trim().to_string()); }
    let len = heads.get("content-length").and_then(|l| l.parse::<usize>().ok()).unwrap_or(0);
    let (method, url) = { let mut p = line.split(' '); (p.next().unwrap().to_string(), p.next().unwrap().to_string()) };
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let ask: HashMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), plain(v))).collect();
    // Now and then the line goes dead halfway through a piece.
    if method == "PUT" && len > 1000 && g.drops.load(SeqCst) > 0 { g.drops.fetch_sub(1, SeqCst); let _ = r.read_exact(&mut vec![0; len / 2]); return }
    let mut body = vec![0; len];
    r.read_exact(&mut body).unwrap();
    let form = String::from_utf8_lossy(&body).to_string();
    let mut say = |code: u16, extra: &str, b: &[u8]| { let _ = s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n", b.len()).as_bytes()); let _ = s.write_all(b); };
    let ok = |v: Value| v.to_string().into_bytes();
    match (method.as_str(), path) {
        ("POST", "/device/code") => { assert!(plain(&form).contains("auth/drive.file")); return say(200, "", &ok(json!({ "device_code": "D", "user_code": "ABCD-EFGH", "interval": 1 }))) }
        ("POST", "/token") if form.contains("device_code=D") => return match g.polls.fetch_add(1, SeqCst) {
            0 => say(428, "", &ok(json!({ "error": "authorization_pending" }))),
            _ => { let id = format!("x.{}.y", b64(json!({ "iss": "https://accounts.google.com", "aud": "client", "sub": "1", "email": "owner@example.com", "email_verified": true, "exp": 4102444800u64 }).to_string().as_bytes())); say(200, "", &ok(json!({ "access_token": "A1", "expires_in": 3600, "refresh_token": "SECRET-R", "scope": "openid https://www.googleapis.com/auth/drive.file", "id_token": id }))) }
        },
        ("POST", "/token") => { assert!(form.contains("SECRET-R")); return say(200, "", &ok(json!({ "access_token": "A2", "expires_in": 3600 }))) }
        ("POST", "/revoke") => return say(200, "", b"{}"),
        _ => {}
    }
    // The first key stops working once, as real ones do.
    let up = path.starts_with("/going/");
    if !up && heads.get("authorization").map(String::as_str) == Some("Bearer A1") && g.refused.fetch_add(1, SeqCst) == 1 { return say(401, "", b"{}") }
    assert!(up || heads["authorization"].starts_with("Bearer A"));
    let new = || format!("f{}", g.n.fetch_add(1, SeqCst));
    match (method.as_str(), path) {
        ("GET", "/drive/v3/files") => { let l: Vec<Value> = g.docs.lock().unwrap().iter().filter(|d| fits(d, &ask["q"])).map(show).collect(); say(200, "", &ok(json!({ "files": l }))) }
        ("GET", "/drive/v3/about") => say(200, "", &ok(json!({ "storageQuota": { "usage": "10", "limit": "100" } }))),
        ("POST", "/drive/v3/files") => { let d = Doc { id: new(), meta: serde_json::from_slice(&body).unwrap(), ..Default::default() }; let v = show(&d); g.docs.lock().unwrap().push(d); say(200, "", &ok(v)) }
        ("POST", "/upload/drive/v3/files") => { let id = new(); g.going.lock().unwrap().insert(id.clone(), Doc { id: id.clone(), meta: serde_json::from_slice(&body).unwrap(), ..Default::default() }); say(200, &format!("Location: {base}/going/{id}\r\n"), b"") }
        ("PUT", p) if up => {
            let id = &p[7..]; let mut go = g.going.lock().unwrap(); let d = go.get_mut(id).unwrap();
            let range = heads["content-range"].clone(); let total: usize = range.rsplit('/').next().unwrap().parse().unwrap();
            if !range.contains('*') { let at: usize = range[6..range.find('-').unwrap()].parse().unwrap(); assert_eq!(at, d.bytes.len(), "pieces in order"); d.bytes.extend(&body); }
            if d.bytes.len() == total { let d = go.remove(id).unwrap(); let v = show(&d); g.docs.lock().unwrap().push(d); say(200, "", &ok(v)) }
            else { let h = if d.bytes.is_empty() { String::new() } else { format!("Range: bytes=0-{}\r\n", d.bytes.len() - 1) }; say(308, &h, b"") }
        }
        (m, p) => {
            let id = p.trim_start_matches("/drive/v3/files/"); let mut all = g.docs.lock().unwrap(); let Some(i) = all.iter().position(|d| d.id == id) else { return say(404, "", b"{}") };
            match m {
                "GET" if ask.get("alt").is_some() => say(200, "", &all[i].bytes),
                "GET" => say(200, "", &ok(show(&all[i]))),
                "DELETE" => { all.remove(i); say(204, "", b"") }
                _ => { let v: Value = serde_json::from_slice(&body).unwrap(); if let Some(t) = v["trashed"].as_bool() { all[i].trashed = t } for (k, x) in v.as_object().unwrap() { if k == "appProperties" { for (a, b) in x.as_object().unwrap() { all[i].meta["appProperties"][a] = b.clone() } } else { all[i].meta[k] = x.clone() } } say(200, "", b"{}") }
            }
        }
    }
}
fn google() -> (Arc<Google>, String) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let (g, base) = (Arc::new(Google::default()), format!("http://{}", l.local_addr().unwrap()));
    let (g2, b2) = (g.clone(), base.clone());
    thread::spawn(move || for s in l.incoming() { let (g, b) = (g2.clone(), b2.clone()); thread::spawn(move || serve(g, s.unwrap(), &b)); });
    (g, base)
}
type Told = Arc<Mutex<Vec<(String, Value)>>>;
fn engine(tag: &str, base: &str) -> (Arc<Engine>, Told) {
    let home = std::env::temp_dir().join(format!("kiln-drive-{tag}-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("google.json"), r#"{"clientId":"client","clientSecret":"s"}"#).unwrap();
    let told = Told::default(); let t = told.clone();
    let mut e = Engine::new(home, Box::new(move |n, v| t.lock().unwrap().push((n.into(), v))));
    let m = Arc::get_mut(&mut e).unwrap();
    m.drive.places = Places::local(base);
    m.java_override = std::env::current_exe().unwrap().ancestors().map(|p| p.join("examples/fake_server.exe")).find(|p| p.exists());
    (e, told)
}
fn sign_in(e: &Engine) {
    assert_eq!(e.drive.start(e.people.client()).unwrap()["code"], "ABCD-EFGH");
    let t = Instant::now();
    while e.drive.poll(e.people.client()).unwrap()["wait"] == true { assert!(t.elapsed().as_secs() < 10); thread::sleep(Duration::from_millis(300)) }
}
fn add(e: &Engine, id: &str, name: &str, port: u16) -> PathBuf {
    let d = e.store.dir(id);
    fs::create_dir_all(d.join("world")).unwrap();
    fs::write(d.join("kiln.json"), format!(r#"{{"id":"{id}","name":"{name}","kind":"vanilla","version":"26.4.1","memoryMb":1024,"port":{port},"java":25,"seed":"","backupHours":6,"backupKeep":9,"earlyBuild":false,"created":77}}"#)).unwrap();
    fs::write(d.join("server.properties"), format!("server-port={port}\nmotd=Hello\n")).unwrap();
    fs::write(d.join("eula.txt"), "eula=true\n").unwrap(); // the stand-in runs no Minecraft
    fs::write(d.join("world/level.dat"), "first").unwrap();
    // Does not squeeze, so it needs several pieces.
    let mut x = 7u32; fs::write(d.join("world/region.mca"), (0..1_800_000).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).collect::<Vec<u8>>()).unwrap();
    d
}
fn copies(g: &Google, kind: &str) -> usize { g.docs.lock().unwrap().iter().filter(|d| !d.trashed && d.meta["appProperties"]["kiln"] == kind).count() }

#[test]
fn backups_reach_drive_and_come_back() {
    let (g, base) = google();
    let (e, told) = engine("round", &base);
    let d = add(&e, "home-1", "It's Home", 28665);
    fs::create_dir_all(d.join("plugins/cache")).unwrap();
    fs::write(d.join("plugins/a.jar"), "jar").unwrap();
    fs::write(d.join("plugins/cache/junk"), "junk").unwrap();
    assert!(e.drive.push(&e, "home-1", "x.zip").is_err(), "not connected yet");
    sign_in(&e);
    let saved = fs::read_to_string(e.store.home.join("drive.json")).unwrap();
    assert!(saved.contains("owner@example.com") && !saved.contains("SECRET-R"), "the key is locked");
    e.drive.choose(true, 2, 50, vec![]).unwrap();

    let first = backup::create(&e, "home-1", true).unwrap();
    g.drops.store(2, SeqCst);
    assert_eq!(e.drive.round(&e), 600);
    assert_eq!(e.drive.view(&e)["error"], "");
    assert_eq!((copies(&g, "backup"), copies(&g, "setup"), copies(&g, "server"), copies(&g, "root")), (1, 1, 1, 1));
    assert_eq!(g.docs.lock().unwrap().iter().find(|d| d.meta["appProperties"]["kiln"] == "backup").unwrap().bytes, fs::read(e.store.backups("home-1").join(&first)).unwrap(), "whole, after two dropped lines");
    assert!(told.lock().unwrap().iter().any(|(n, v)| n == "tell" && v["title"].as_str().unwrap().contains("safe in Google Drive")));
    // The settings copy holds what makes the server, and nothing private to this PC.
    let zipped = g.docs.lock().unwrap().iter().find(|d| d.meta["appProperties"]["kiln"] == "setup").unwrap().bytes.clone();
    let names: Vec<String> = zip::ZipArchive::new(std::io::Cursor::new(zipped)).unwrap().file_names().map(String::from).collect();
    assert!(names.contains(&"plugins/a.jar".into()) && names.contains(&"server.properties".into()), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("kiln.json") || n.contains("cache") || n.contains("eula")), "{names:?}");
    // Nothing new: nothing sent.
    let n = g.docs.lock().unwrap().len(); e.drive.round(&e); assert_eq!(g.docs.lock().unwrap().len(), n);

    // Only the newest two automatic copies stay.
    for _ in 0..2 { thread::sleep(Duration::from_millis(1100)); backup::create(&e, "home-1", true).unwrap(); e.drive.round(&e); }
    assert_eq!(copies(&g, "backup"), 2);
    let all = e.drive.all(&e).unwrap();
    assert_eq!((all[0]["here"].as_str(), all[0]["name"].as_str(), all[0]["copies"].as_array().unwrap().len()), (Some("home-1"), Some("It's Home"), 2));

    // Lose the backups on this PC and the world, then go back from Drive.
    let copy = all[0]["copies"][0]["id"].as_str().unwrap().to_string();
    fs::remove_dir_all(e.store.backups("home-1")).unwrap();
    fs::write(d.join("world/level.dat"), "ruined").unwrap();
    e.drive.restore(&e, "home-1", &copy).unwrap();
    assert_eq!(fs::read_to_string(d.join("world/level.dat")).unwrap(), "first");
    // A damaged copy is refused and changes nothing.
    let other = all[0]["copies"][1]["id"].as_str().unwrap().to_string();
    e.drive.drop_copy(&e, &other, false).unwrap(); assert_eq!(copies(&g, "backup"), 1);
    e.drive.drop_copy(&e, &other, true).unwrap(); assert_eq!(copies(&g, "backup"), 2);
    assert!(e.drive.restore(&e, "home-1", "../evil").is_err());

    e.drive.choose(true, 2, 0, vec!["home-1".into()]).unwrap();
    let n = copies(&g, "backup"); thread::sleep(Duration::from_millis(1100)); backup::create(&e, "home-1", true).unwrap(); e.drive.round(&e);
    assert_eq!(copies(&g, "backup"), n, "a server that is kept off stays off");
    e.drive.leave().unwrap();
    assert!(!e.drive.connected() && !fs::read_to_string(e.store.home.join("drive.json")).unwrap().contains("owner@"));
    let _ = fs::remove_dir_all(&e.store.home);
}

/// Downloads the real server program, as a new PC would: cargo test --test drive -- --ignored
#[test]
#[ignore]
fn a_new_pc_gets_the_server_back() {
    let (_g, base) = google();
    let (old, _) = engine("old", &base);
    let d = add(&old, "home-1", "Moving House", 28675);
    fs::write(d.join("server.properties"), "server-port=28675\nmotd=Carried over\n").unwrap();
    sign_in(&old);
    backup::create(&old, "home-1", true).unwrap();
    old.drive.round(&old);
    let (new, _) = engine("new", &base);
    sign_in(&new);
    let all = new.drive.all(&new).unwrap();
    assert!(all[0]["here"].is_null());
    let s = new.drive.revive(&new, all[0]["folder"].as_str().unwrap(), all[0]["copies"][0]["id"].as_str().unwrap()).unwrap();
    let dir = new.store.dir(s["id"].as_str().unwrap());
    assert_eq!(fs::read_to_string(dir.join("world/level.dat")).unwrap(), "first");
    assert!(fs::read_to_string(dir.join("server.properties")).unwrap().contains("motd=Carried over"));
    assert_eq!((s["name"].as_str(), s["agreed"].as_bool()), (Some("Moving House"), Some(false)), "each PC's owner agrees to the EULA");
    for e in [old, new] { let _ = fs::remove_dir_all(&e.store.home); }
}

#[test]
fn undo_worlds_order_and_history() {
    let (_g, base) = google();
    let (e, told) = engine("misc", &base);
    let d = add(&e, "a-1", "A", 28685); add(&e, "b-1", "B", 28686);
    e.store.set_order(&["b-1".into(), "a-1".into()]).unwrap();
    assert_eq!(e.store.list().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b-1", "a-1"]);

    // Out of the Recycle Bin again, a file and a whole server.
    fs::write(d.join("note.txt"), "keep me").unwrap();
    let t = files::delete(&e, "a-1", "note.txt").unwrap();
    assert!(!d.join("note.txt").exists());
    bin::back(&e, &t).unwrap();
    assert_eq!(fs::read_to_string(d.join("note.txt")).unwrap(), "keep me");
    assert!(bin::back(&e, &t).is_err(), "only once");
    let t = e.delete("a-1").unwrap(); assert_eq!(e.store.list().len(), 1);
    bin::back(&e, &t).unwrap(); assert_eq!(e.store.list().len(), 2);

    // Another world, from a folder and from a .zip with a folder inside.
    let w = e.store.home.join("My World"); fs::create_dir_all(&w).unwrap(); fs::write(w.join("level.dat"), "second").unwrap();
    assert_eq!(files::look(&w), "world");
    backup::bring_world(&e, "a-1", &w).unwrap();
    assert_eq!(fs::read_to_string(d.join("world/level.dat")).unwrap(), "second");
    let z = e.store.home.join("w.zip"); { let mut z = zip::ZipWriter::new(fs::File::create(&z).unwrap()); let o = zip::write::SimpleFileOptions::default(); z.start_file("Deep/World/level.dat", o).unwrap(); z.write_all(b"third").unwrap(); z.start_file("Deep/World/data/x", o).unwrap(); z.finish().unwrap(); }
    assert_eq!(files::look(&z), "world");
    backup::bring_world(&e, "a-1", &z).unwrap();
    assert_eq!(fs::read_to_string(d.join("world/level.dat")).unwrap(), "third");
    assert!(backup::bring_world(&e, "a-1", &e.store.home.join("google.json")).is_err());
    assert_eq!(fs::read_to_string(d.join("world/level.dat")).unwrap(), "third", "a bad file changes nothing");
    assert!(backup::list(&e, "a-1").unwrap().iter().filter(|b| b["beforeRestore"] == true).count() >= 1, "the first world was kept");

    // Who came, and the graph.
    let wait = |f: &dyn Fn() -> bool| { let t = Instant::now(); while !f() { assert!(t.elapsed().as_secs() < 15); thread::sleep(Duration::from_millis(20)) } };
    e.start("a-1").unwrap(); wait(&|| e.phase("a-1") == Phase::Running);
    assert!(backup::bring_world(&e, "a-1", &w).is_err(), "not while on");
    e.send("a-1", "/test Steve joined the game").unwrap(); wait(&|| !e.feed.folk("a-1").is_empty());
    e.sample(); let p = e.graph("a-1", 300); assert_eq!(p.last().unwrap()["players"], 1); assert!(p.last().unwrap()["memoryMb"].as_u64().is_some());
    thread::sleep(Duration::from_millis(1100));
    e.stop("a-1").unwrap(); wait(&|| e.phase("a-1") == Phase::Stopped); wait(&|| e.feed.recent(1)[0].what == "stopped");
    let f = &e.feed.folk("a-1")[0]; assert!(f.0 == "Steve" && f.1.visits == 1 && f.1.secs >= 1);
    assert!(told.lock().unwrap().iter().any(|(n, v)| n == "tell" && v["title"] == "Steve joined A"));
    assert!(e.graph("a-1", 300).is_empty() && e.feed.last_start("a-1") > 0);
    let _ = store::now; let _ = fs::remove_dir_all(&e.store.home);
}
