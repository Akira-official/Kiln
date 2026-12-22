//! Kiln on a phone: a small page and a few commands, reached through a Cloudflare link.
//! It can start, stop and use consoles. It cannot touch files, settings, backups or delete anything.
use crate::{run::{Engine, Phase}, tunnel::{self, same, Bridge}, Res};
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

struct Answer { status: u16, kind: &'static str, body: Vec<u8>, keep: bool }
fn ok(kind: &'static str, body: &[u8], keep: bool) -> Answer { Answer { status: 200, kind, body: body.to_vec(), keep } }
fn data(status: u16, v: Value) -> Answer { Answer { status, kind: "application/json", body: v.to_string().into_bytes(), keep: false } }

pub(crate) async fn serve(e: Arc<Engine>, b: Arc<Bridge>, mut s: TcpStream) {
    let _ = timeout(Duration::from_secs(20), async {
        let (mut buf, mut chunk) = (vec![], [0u8; 4096]);
        let head = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i }
            if buf.len() > 16 << 10 { return }
            match s.read(&mut chunk).await { Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]), _ => return }
        };
        let text = String::from_utf8_lossy(&buf[..head]).into_owned();
        let mut lines = text.split("\r\n");
        let mut first = lines.next().unwrap_or("").split(' ');
        let (method, path) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
        let header = |name: &str| text.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string());
        let len: usize = header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if len > 4096 { return }
        let mut body = buf[head + 4..].to_vec();
        while body.len() < len { match s.read(&mut chunk).await { Ok(n) if n > 0 => body.extend_from_slice(&chunk[..n]), _ => return } }
        body.truncate(len);
        let known = header("authorization").and_then(|v| v.strip_prefix("Bearer ").map(|t| b.is_secret(t))).unwrap_or(false);
        let a = tokio::task::spawn_blocking(move || answer(&e, &method, &path, &String::from_utf8_lossy(&body), known)).await.unwrap_or_else(|_| data(500, json!({ "error": "Something went wrong." })));
        let head = format!("HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Robots-Tag: noindex\r\nContent-Security-Policy: default-src 'none'; img-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n",
            a.status, a.kind, a.body.len(), if a.keep { "public, max-age=86400" } else { "no-store" });
        let _ = s.write_all(head.as_bytes()).await;
        let _ = s.write_all(&a.body).await;
        let _ = s.shutdown().await;
    }).await;
}

macro_rules! art { ($path:expr, $($n:literal)*) => { match $path { $(concat!("/art/", $n) => Some(&include_bytes!(concat!("../../ui/art/", $n, "-s.webp"))[..]),)* _ => None } } }

fn answer(e: &Arc<Engine>, method: &str, path: &str, body: &str, known: bool) -> Answer {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    if method == "GET" {
        match path {
            "/" => return ok("text/html; charset=utf-8", include_bytes!("../phone/index.html"), false),
            "/phone.css" => return ok("text/css", include_bytes!("../phone/phone.css"), false),
            "/phone.js" => return ok("text/javascript", include_bytes!("../phone/phone.js"), false),
            "/icon.png" => return ok("image/png", include_bytes!("../icons/128x128.png"), true),
            _ => if let Some(b) = art!(path, "meadow" "peaks" "mesa" "cherry" "night" "coast" "ember" "end") { return ok("image/webp", b, true) },
        }
    }
    // Everything that says or does something needs the secret from the link.
    if !known { return data(401, json!({ "error": "This link no longer works. Scan the code in Kiln again." })) }
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let done = |r: Res<()>| match r { Ok(()) => data(200, json!({})), Err(x) => data(400, json!({ "error": x })) };
    match (method, &parts[..]) {
        ("GET", ["api", "state"]) => data(200, state(e)),
        ("GET", ["api", "log", id]) => {
            let after = query.strip_prefix("after=").and_then(|n| n.parse().ok()).unwrap_or(0);
            data(200, e.log_after(id, after))
        }
        ("POST", ["api", "send", id]) => done(e.send(id, body)),
        ("POST", ["api", "do", id, what]) => done(match *what {
            "start" => e.start(id),
            "stop" => e.stop(id),
            "kill" => e.kill(id),
            // Saving can take longer than a phone waits for an answer.
            "restart" if e.phase(id) == Phase::Running => {
                let (e, id) = (e.clone(), id.to_string());
                thread::spawn(move || if let Err(x) = e.restart(&id) { e.emit("notice", json!({ "text": x })) });
                Ok(())
            }
            _ => Err("That can't be done right now.".into()),
        }),
        _ => data(404, json!({ "error": "Not found." })),
    }
}

/// Only what the phone shows. Never settings, folders or secrets.
fn state(e: &Engine) -> Value {
    let all: Vec<Value> = e.store.list().iter().map(|s| {
        let v = e.view(s);
        let st = e.stats(&s.id);
        json!({ "id": s.id, "name": s.name, "kind": s.kind.egg().name, "version": s.version, "java": s.kind.can_hold_saves(), "cover": s.cover, "memoryMax": s.memory_mb, "memory": st["memoryMb"], "cpu": st["cpu"],
            "phase": v["phase"], "players": v["players"], "maxPlayers": v["maxPlayers"], "since": v["since"], "agreed": v["agreed"], "why": v["doctor"]["report"]["title"], "link": v["tunnel"]["live"]["link"] })
    }).collect();
    json!({ "servers": all })
}

pub(crate) fn matches_secret(a: &str, b: &str) -> bool { !b.is_empty() && same(a, b) }
