//! Kiln on a phone: a small page and a few commands, reached through a Cloudflare link.
//! It can start, stop and use consoles. It cannot touch files, settings, backups or delete anything.
use crate::{people::{Who, RIGHTS}, run::{Engine, Phase}, tunnel::{self, same, Bridge}, Res};
use serde_json::{json, Value};
use std::{sync::Arc, thread, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream, time::timeout};

/// Not a server's name: those are never this.
pub const ID: &str = "(phone)";

pub fn view(e: &Engine) -> Value {
    let s = settings(e);
    let live = e.tunnel_view(ID);
    let link = live["link"].as_str().unwrap_or("");
    json!({ "on": s.on, "hostname": s.hostname, "bridgePort": s.bridge_port, "hasToken": !s.cloudflare_token.is_empty(), "live": live, "qr": if link.is_empty() { String::new() } else { qr(link) } })
}
fn file(e: &Engine) -> std::path::PathBuf { e.store.home.join("phone.json") }
pub fn settings(e: &Engine) -> tunnel::Settings { std::fs::read(file(e)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
pub fn save(e: &Engine, s: &tunnel::Settings) -> Res<()> {
    let _ = std::fs::create_dir_all(&e.store.home);
    crate::store::write_safely(&file(e), &serde_json::to_vec_pretty(s).map_err(|x| x.to_string())?)
}

/// The dark squares as one SVG path, one unit each.
fn qr(text: &str) -> String {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return String::new() };
    let n = q.size();
    let mut d = format!("{n} ");
    for y in 0..n { for x in 0..n { if q.get_module(x, y) { d += &format!("M{x},{y}h1v1h-1z") } } }
    d
}

pub(crate) struct Answer { status: u16, kind: &'static str, body: Vec<u8>, keep: bool }
pub(crate) fn ok(kind: &'static str, body: &[u8], keep: bool) -> Answer { Answer { status: 200, kind, body: body.to_vec(), keep } }
pub(crate) fn data(status: u16, v: Value) -> Answer { Answer { status, kind: "application/json", body: v.to_string().into_bytes(), keep: false } }
/// A request, with the secret it came with.
pub(crate) struct Ask { pub method: String, pub path: String, pub body: String, pub key: String }

pub(crate) async fn serve(e: Arc<Engine>, b: Arc<Bridge>, s: TcpStream) { http(s, 20, move |r| answer(&e, &r, b.is_secret(&r.key))).await }
/// A server's own link opened in a browser, or asked about by a friend's Kiln.
pub(crate) async fn page(e: Arc<Engine>, b: Arc<Bridge>, id: String, s: TcpStream) { http(s, 600, move |r| crate::play::page(&e, &id, &r, b.is_secret(&r.key))).await }

async fn http(mut s: TcpStream, most: u64, answer: impl FnOnce(Ask) -> Answer + Send + 'static) {
    let _ = timeout(Duration::from_secs(most), async {
        let asked = timeout(Duration::from_secs(15), async {
            let (mut buf, mut chunk) = (vec![], [0u8; 4096]);
            let head = loop {
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i }
                if buf.len() > 16 << 10 { return None }
                match s.read(&mut chunk).await { Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]), _ => return None }
            };
            let text = String::from_utf8_lossy(&buf[..head]).into_owned();
            let mut first = text.split("\r\n").next().unwrap_or("").split(' ');
            let (method, path) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
            let header = |name: &str| text.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string());
            let len: usize = header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
            if len > 4096 { return None }
            let mut body = buf[head + 4..].to_vec();
            while body.len() < len { match s.read(&mut chunk).await { Ok(n) if n > 0 => body.extend_from_slice(&chunk[..n]), _ => return None } }
            body.truncate(len);
            let key = header("authorization").and_then(|v| v.strip_prefix("Bearer ").map(String::from)).unwrap_or_default();
            Some(Ask { method, path, body: String::from_utf8_lossy(&body).into_owned(), key })
        }).await;
        let Ok(Some(r)) = asked else { return };
        let a = tokio::task::spawn_blocking(move || answer(r)).await.unwrap_or_else(|_| data(500, json!({ "error": "Something went wrong." })));
        let head = format!("HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Robots-Tag: noindex\r\nContent-Security-Policy: default-src 'none'; img-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n",
            a.status, a.kind, a.body.len(), if a.keep { "public, max-age=86400" } else { "no-store" });
        let _ = s.write_all(head.as_bytes()).await;
        let _ = s.write_all(&a.body).await;
        let _ = s.shutdown().await;
    }).await;
}

macro_rules! art { ($path:expr, $($n:literal)*) => { match $path { $(concat!("/art/", $n) => Some(&include_bytes!(concat!("../../ui/art/", $n, "-s.webp"))[..]),)* _ => None } } }

fn answer(e: &Arc<Engine>, r: &Ask, owner: bool) -> Answer {
    let (method, body) = (r.method.as_str(), r.body.as_str());
    let (path, query) = r.path.split_once('?').unwrap_or((&r.path, ""));
    let result = |r: Res<Value>| match r { Ok(v) => data(200, v), Err(x) => data(400, json!({ "error": x })) };
    match (method, path) {
        ("GET", "/") => return ok("text/html; charset=utf-8", include_bytes!("../phone/index.html"), false),
        ("GET", "/phone.css") => return ok("text/css", include_bytes!("../phone/phone.css"), false),
        ("GET", "/phone.js") => return ok("text/javascript", include_bytes!("../phone/phone.js"), false),
        ("GET", "/icon.png") => return ok("image/png", include_bytes!("../icons/128x128.png"), true),
        // What the sign-in page shows. It says whose PC this is, and nothing about the servers.
        ("GET", "/api/hello") => return data(200, json!({ "google": e.people.has_google(), "host": e.people.host_name() })),
        ("POST", "/api/google/start") => return result(e.people.google_start(false)),
        ("POST", "/api/google/poll") => { let v = e.people.google_poll(body.trim(), false); if v.as_ref().is_ok_and(|v| v["key"].is_string()) { crate::people::tell(e) } return result(v) }
        ("GET", _) => if let Some(b) = art!(path, "meadow" "peaks" "mesa" "cherry" "night" "coast" "ember" "end") { return ok("image/webp", b, true) },
        _ => {}
    }
    // Everything that says or does something needs a secret: the owner's, or one that belongs to a friend.
    let who = match if owner { Some(Who::Owner) } else { e.people.who(&r.key) } {
        Some(Who::Waiting) => return data(403, json!({ "waiting": true, "error": "Waiting for the host to let you in." })),
        Some(w) => w,
        None => return data(401, json!({ "error": "This link no longer works. Ask for a new one, or scan the code in Kiln again." })),
    };
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    // A server someone may not see looks the same as one that does not exist.
    let Some(id) = (match parts[..] { ["api", "state"] => Some(""), ["api", "log" | "send" | "player", id] | ["api", "do" | "player", id, _] if who.sees(id) && e.store.get(id).is_ok() => Some(id), _ => None }) else { return data(404, json!({ "error": "Not found." })) };
    let need = |right: &str| if who.may(right, id) { Ok(()) } else { Err(data(403, json!({ "error": "The host has not allowed you to do that." }))) };
    let done = |r: Res<()>, what: &str| match r {
        Ok(()) => {
            let name = match &who { Who::Friend(f) => f.name.clone(), _ => "You, by phone".into() };
            e.people.note(&name, what, &e.store.get(id).map(|s| s.name).unwrap_or_default());
            crate::people::tell(e);
            data(200, json!({}))
        }
        Err(x) => data(400, json!({ "error": x })),
    };
    let go = || -> Result<Answer, Answer> { Ok(match (method, &parts[..]) {
        ("GET", ["api", "state"]) => data(200, state(e, &who)),
        ("GET", ["api", "log", _]) => {
            need("console")?;
            let after = query.strip_prefix("after=").and_then(|n| n.parse().ok()).unwrap_or(0);
            let mut v = e.log_after(id, after);
            if !matches!(who, Who::Owner) { for l in v["lines"].as_array_mut().into_iter().flatten() { *l = json!(crate::people::hide_addresses(l.as_str().unwrap_or(""))) } }
            data(200, v)
        }
        ("POST", ["api", "send", _]) => { need("commands")?; done(e.send(id, body), &format!("ran \"{}\"", body.trim())) }
        ("POST", ["api", "do", _, "start"]) => { need("start")?; done(e.start(id), "started") }
        ("POST", ["api", "do", _, "stop"]) => { need("stop")?; done(e.stop(id), "stopped") }
        ("POST", ["api", "do", _, "restart"]) if e.phase(id) == Phase::Running => {
            need("stop")?; need("start")?;
            // Saving can take longer than a phone waits for an answer.
            let (e2, id2) = (e.clone(), id.to_string());
            thread::spawn(move || if let Err(x) = e2.restart(&id2) { e2.emit("notice", json!({ "text": x })) });
            done(Ok(()), "restarted")
        }
        // Forcing can lose what was built since the last save, so it stays with the owner.
        ("POST", ["api", "do", _, "kill"]) if matches!(who, Who::Owner) => done(e.kill(id), "forced to stop"),
        ("POST", ["api", "do", ..]) => data(400, json!({ "error": "That can't be done right now." })),
        ("POST", ["api", "player", _, what @ ("kick" | "allow")]) => {
            need("players")?;
            let name = body.trim();
            // One name and nothing else, or this would be a way to run any command.
            if name.is_empty() || name.len() > 32 || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_.- ".contains(c)) { return Err(data(400, json!({ "error": "That is not a player's name." }))) }
            let q = if name.contains(' ') { format!("\"{name}\"") } else { name.to_string() };
            let list = if e.store.get(id).is_ok_and(|s| s.kind.udp()) { "allowlist" } else { "whitelist" };
            if *what == "kick" { done(e.send(id, &format!("kick {q}")), &format!("kicked {name}")) } else { done(e.send(id, &format!("{list} add {q}")), &format!("added {name} to the guest list")) }
        }
        _ => data(404, json!({ "error": "Not found." })),
    }) };
    go().unwrap_or_else(|x| x)
}

/// Only what the phone shows. Never settings, folders or secrets.
fn state(e: &Engine, who: &Who) -> Value {
    let all: Vec<Value> = e.store.list().iter().filter(|s| who.sees(&s.id)).map(|s| {
        let v = e.view(s);
        let st = e.stats(&s.id);
        json!({ "id": s.id, "name": s.name, "kind": s.kind.egg().name, "version": s.version, "java": s.kind.can_hold_saves(), "cover": s.cover, "memoryMax": s.memory_mb, "memory": st["memoryMb"], "cpu": st["cpu"], "guests": s.kind.has_props(),
            "phase": v["phase"], "players": v["players"], "maxPlayers": v["maxPlayers"], "since": v["since"], "agreed": v["agreed"], "why": v["doctor"]["report"]["title"], "link": v["tunnel"]["live"]["page"],
            "can": RIGHTS.iter().filter(|r| who.may(r, &s.id)).collect::<Vec<_>>() })
    }).collect();
    let me = match who { Who::Friend(f) => json!({ "name": f.name, "role": f.role }), _ => json!({ "owner": true }) };
    json!({ "servers": all, "me": me, "host": e.people.host_name() })
}

pub(crate) fn matches_secret(a: &str, b: &str) -> bool { !b.is_empty() && same(a, b) }
