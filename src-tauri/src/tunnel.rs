//! Playing over the internet through Cloudflare, with TunnelCraft's link format and protocol
//! (github.com/Akira-official/TunnelCraft, Apache 2.0), so links work between Kiln and the mod.
//!
//! friend -> wss:// -> Cloudflare -> cloudflared -> bridge (here) -> Minecraft server
use crate::{run::Engine, sources::{self, Sum}, Res, Say};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}, Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::watch,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    tungstenite::{self, client::IntoClientRequest, handshake::server::{ErrorResponse, Request, Response}, http::{HeaderValue, StatusCode}, protocol::WebSocketConfig, Message},
    WebSocketStream,
};

const VERSION: &str = "1";
const VERSION_HEADER: &str = "x-tunnelcraft-protocol";
const REASON_HEADER: &str = "x-tunnelcraft-reason";
const CLOUDFLARED: (&str, &str) = ("2026.12.2", "6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264");
const MAX_CONNECTIONS: usize = 64;
const MAX_PER_ADDRESS: usize = 8;
const PER_MINUTE: u32 = 60;

fn rt() -> &'static tokio::runtime::Runtime {
    static R: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    R.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("kiln-tunnel").enable_all().build().expect("tunnel threads"))
}
fn ws_config() -> WebSocketConfig { WebSocketConfig::default().max_frame_size(Some(64 << 10)).max_message_size(Some(1 << 20)) }

// ---- links ----------------------------------------------------------------

#[derive(Clone, PartialEq, Debug)]
pub struct Link { pub host: String, pub port: u16, pub token: String }

pub fn new_token() -> String {
    let mut b = [0u8; 18];
    getrandom::fill(&mut b).expect("Windows' random numbers");
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32; [18, 12, 6, 0].map(|s| ABC[(n >> s & 63) as usize] as char) }).collect()
}
fn is_token(t: &str) -> bool { t.len() == 24 && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) }
pub fn is_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.split('.').all(|p| (1..=63).contains(&p.len()) && !p.starts_with('-') && !p.ends_with('-') && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

impl Link {
    fn local(&self) -> bool { self.host == "127.0.0.1" || self.host == "localhost" }
    fn usual_port(&self) -> u16 { if self.local() { 80 } else { 443 } }
    pub fn parse(s: &str) -> Res<Link> {
        let s = s.trim();
        // The same link as a web page, for friends who open it in a browser.
        if let Some((host, token)) = s.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).and_then(|_| s[8..].split_once("/#")) { return Link::parse(&format!("mclink://{host}/{token}")) }
        let rest = s.get(..9).filter(|p| p.eq_ignore_ascii_case("mclink://")).map(|_| &s[9..]).ok_or("A join link starts with https:// or mclink://")?;
        let (at, token) = rest.split_once('/').ok_or("That link is incomplete. Copy the whole link and try again.")?;
        let (host, port) = match at.split_once(':') { Some((h, p)) => (h, Some(p.parse::<u16>().ok().filter(|p| *p > 0).ok_or("The port in that link is not valid.")?)), None => (at, None) };
        let mut l = Link { host: host.to_lowercase(), port: 0, token: token.trim_end_matches('/').into() };
        if !is_host(&l.host) { return Err("The address in that link is not valid.".into()) }
        if !is_token(&l.token) { return Err("The secret part of that link is cut off or mistyped.".into()) }
        l.port = port.unwrap_or(l.usual_port());
        Ok(l)
    }
    /// Ask the host's Kiln something. Nothing comes back from hosts that do not run Kiln.
    pub(crate) fn fetch(&self, path: &str) -> Option<Value> {
        let r = sources::agent().get(format!("{}://{}:{}{path}", if self.local() { "http" } else { "https" }, self.host, self.port)).config().https_only(!self.local()).max_redirects(0).build().header("authorization", &format!("Bearer {}", self.token)).call();
        r.ok()?.body_mut().with_config().limit(1 << 20).read_json().ok()
    }
    fn url(&self) -> String { format!("{}://{}:{}/{}", if self.local() { "ws" } else { "wss" }, self.host, self.port, self.token) }
}
impl std::fmt::Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "mclink://{}", self.host)?;
        if self.port != self.usual_port() { write!(f, ":{}", self.port)? }
        write!(f, "/{}", self.token)
    }
}

// ---- carrying bytes ---------------------------------------------------------

/// Pipe both ways until either side ends, then let the last words through.
async fn relay<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: WebSocketStream<S>, tcp: TcpStream, bytes: &AtomicU64) {
    let _ = tcp.set_nodelay(true);
    let (mut out, mut inn) = ws.split();
    let (mut rd, mut wr) = tcp.into_split();
    // Minecraft talks at least every 15 seconds, so 90 quiet ones mean the other end is gone.
    let quiet = Duration::from_secs(90);
    let to_game = async {
        while let Ok(Some(Ok(m))) = timeout(quiet, inn.next()).await {
            match m {
                Message::Binary(b) => { bytes.fetch_add(b.len() as u64, Relaxed); if wr.write_all(&b).await.is_err() { break } }
                Message::Ping(_) | Message::Pong(_) => {}
                _ => break,
            }
        }
        let _ = wr.shutdown().await;
    };
    let to_friend = async {
        let mut buf = vec![0u8; 32 << 10];
        while let Ok(Ok(n)) = timeout(quiet, rd.read(&mut buf)).await {
            if n == 0 { break }
            bytes.fetch_add(n as u64, Relaxed);
            if out.send(Message::binary(buf[..n].to_vec())).await.is_err() { break }
        }
        let _ = out.send(Message::Close(None)).await;
    };
    tokio::pin!(to_game, to_friend);
    let linger = Duration::from_secs(2);
    tokio::select! {
        _ = &mut to_game => { let _ = timeout(linger, to_friend).await; }
        _ = &mut to_friend => { let _ = timeout(linger, to_game).await; }
    }
}

// ---- the host's end -----------------------------------------------------------

#[derive(Default)]
struct Counts { window: Option<Instant>, tries: HashMap<String, u32>, open: HashMap<String, usize> }

pub struct Bridge { game: u16, token: Mutex<String>, active: AtomicUsize, bytes: AtomicU64, counts: Mutex<Counts> }

/// One IPv6 customer usually has a whole /64, so that is the unit for limits.
fn address_key(ip: IpAddr) -> String {
    match ip { IpAddr::V4(a) => a.to_string(), IpAddr::V6(a) => { let s = a.segments(); format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3]) } }
}
pub(crate) fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0 }

impl Bridge {
    pub(crate) fn is_secret(&self, t: &str) -> bool { crate::phone::matches_secret(t, &self.token.lock().unwrap()) }
    /// Ok(who) when this request may reach the server.
    fn check(&self, req: &Request) -> Result<String, (u16, &'static str)> {
        let mut from = req.headers().get_all("cf-connecting-ip").iter();
        // Cloudflare sets this itself on everything it forwards. Without it, the request is from this PC.
        let who = match (from.next(), from.next()) {
            (None, _) => "local".into(),
            (Some(h), None) => address_key(h.to_str().ok().and_then(|t| t.trim().parse().ok()).ok_or((400, "malformed"))?),
            _ => return Err((400, "malformed")),
        };
        let mut c = self.counts.lock().unwrap();
        if c.window.is_none_or(|w| w.elapsed() > Duration::from_secs(60)) { c.window = Some(Instant::now()); c.tries.clear() }
        if c.tries.len() > 20_000 { return Err((429, "rate")) }
        // Counted before the secret is checked, so guessing is limited too.
        let n = c.tries.entry(who.clone()).or_default();
        *n += 1;
        if *n > PER_MINUTE { return Err((429, "rate")) }
        if !same(req.uri().path(), &format!("/{}", self.token.lock().unwrap())) { return Err((403, "token")) }
        if req.headers().get(VERSION_HEADER).and_then(|v| v.to_str().ok()) != Some(VERSION) { return Err((426, "version")) }
        if self.active.load(Relaxed) >= MAX_CONNECTIONS { return Err((503, "full")) }
        let o = c.open.entry(who.clone()).or_default();
        if *o >= MAX_PER_ADDRESS { return Err((429, "per_ip")) }
        *o += 1;
        self.active.fetch_add(1, Relaxed);
        Ok(who)
    }
    fn release(&self, who: &str) {
        self.active.fetch_sub(1, Relaxed);
        let mut c = self.counts.lock().unwrap();
        if let Some(n) = c.open.get_mut(who) { *n -= 1; if *n == 0 { c.open.remove(who); } }
    }
    #[allow(clippy::result_large_err)] // the shape the handshake callback has to return
    async fn serve(self: Arc<Self>, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let (mut who, mut game) = (None, None);
        let hand = tokio_tungstenite::accept_hdr_async_with_config(stream, |req: &Request, res: Response| {
            let refused = |status: u16, why: &'static str| {
                let mut r = ErrorResponse::new(None);
                *r.status_mut() = StatusCode::from_u16(status).unwrap();
                r.headers_mut().insert(REASON_HEADER, HeaderValue::from_static(why));
                r
            };
            let w = self.check(req).map_err(|(s, y)| refused(s, y))?;
            who = Some(w);
            // On this PC a closed port says so at once, so this does not hold anything up.
            let t = std::net::TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.game)), Duration::from_secs(1)).map_err(|_| refused(503, "offline"))?;
            game = Some(t);
            Ok(res)
        }, Some(ws_config()));
        let ws = timeout(Duration::from_secs(10), hand).await;
        if let (Ok(Ok(ws)), Some(t)) = (ws, game) {
            if t.set_nonblocking(true).is_ok() { if let Ok(t) = TcpStream::from_std(t) { relay(ws, t, &self.bytes).await } }
        }
        if let Some(w) = who { self.release(&w) }
    }
}

// ---- the tunnel ---------------------------------------------------------------

/// Saved with the server.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub on: bool,
    /// Your own Cloudflare tunnel, for a link that never changes. Empty means a free quick one.
    pub hostname: String,
    pub cloudflare_token: String,
    pub bridge_port: u16,
    /// The secret at the end of the link.
    pub secret: String,
}

/// How a link looks: Minecraft's join link, or a page for the phone, whose secret never leaves the phone's address bar.
fn link(phone: bool, host: String, token: String) -> String { if phone { format!("https://{host}/#{token}") } else { Link { host, port: 443, token }.to_string() } }

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct State { state: &'static str, link: String, error: String, percent: u64 }

pub struct Tunnel { bridge: Arc<Bridge>, state: Mutex<State>, stop: watch::Sender<bool>, host: Mutex<String>, phone: bool }

impl Tunnel {
    pub fn view(&self) -> Value {
        let mut v = serde_json::to_value(&*self.state.lock().unwrap()).unwrap_or_default();
        // What to send to friends: a page that explains itself and sets up their mods.
        let l = v["link"].as_str().and_then(|l| Link::parse(l).ok()).filter(|_| !self.phone);
        v["page"] = json!(l.map(|l| format!("https://{}/#{}", l.host, l.token)).unwrap_or_default());
        v["connections"] = json!(self.bridge.active.load(Relaxed));
        v["bytes"] = json!(self.bridge.bytes.load(Relaxed));
        v
    }
    pub fn close(&self) { let _ = self.stop.send(true); }
    /// The old link stops working at once. People already playing stay.
    pub fn set_secret(&self, secret: &str) {
        *self.bridge.token.lock().unwrap() = secret.into();
        let host = self.host.lock().unwrap().clone();
        let mut s = self.state.lock().unwrap();
        if !s.link.is_empty() { s.link = link(self.phone, host, secret.into()) }
    }
}

pub fn open(e: &Arc<Engine>, id: &str, game: u16, set: Settings) -> Arc<Tunnel> {
    let (stop, stopped) = watch::channel(false);
    let bridge = Arc::new(Bridge { game, token: Mutex::new(set.secret.clone()), active: Default::default(), bytes: Default::default(), counts: Default::default() });
    let t = Arc::new(Tunnel { bridge, state: Mutex::new(State { state: "starting", ..Default::default() }), stop, host: Default::default(), phone: id == crate::phone::ID });
    let (e, id, t2) = (e.clone(), id.to_string(), t.clone());
    rt().spawn(async move { supervise(e, id, t2, set, stopped).await });
    t
}

/// Looks at a request without taking it. When in doubt it is Minecraft's, whose door checks everything itself.
async fn is_page(s: &TcpStream) -> bool {
    let mut b = [0u8; 8192];
    for _ in 0..100 {
        let n = match timeout(Duration::from_secs(5), s.peek(&mut b)).await { Ok(Ok(n)) if n > 0 => n, _ => return false };
        let t = String::from_utf8_lossy(&b[..n]).to_lowercase();
        if t.contains("\r\n\r\n") { return !t.contains("\r\nupgrade: websocket") }
        if n == b.len() { return false }
        sleep(Duration::from_millis(30)).await;
    }
    false
}

async fn supervise(e: Arc<Engine>, id: String, t: Arc<Tunnel>, set: Settings, mut stopped: watch::Receiver<bool>) {
    let say = |state: &'static str, link: String, error: String| { *t.state.lock().unwrap() = State { state, link, error, percent: 0 }; e.changed(&id); };
    let work = async {
        let listener = match TcpListener::bind(("127.0.0.1", set.bridge_port)).await {
            Ok(l) => l,
            Err(_) => { say("failed", String::new(), format!("Port {} is taken by another program.", set.bridge_port)); return }
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let (b, e2, id2, phone) = (t.bridge.clone(), e.clone(), id.clone(), t.phone);
        let doors = async move { loop {
            match listener.accept().await {
                Ok((s, _)) if phone => { tokio::spawn(crate::phone::serve(e2.clone(), b.clone(), s)); }
                Ok((s, _)) => {
                    let (b, e, id) = (b.clone(), e2.clone(), id2.clone());
                    // Minecraft comes in through a WebSocket. Anything else is a browser, or a Kiln asking which mods to get.
                    tokio::spawn(async move { if is_page(&s).await { crate::phone::page(e, b, id, s).await } else { b.serve(s).await } });
                }
                Err(_) => sleep(Duration::from_millis(100)).await,
            }
        } };
        let keep = async {
            let mut wait = 2;
            loop {
                let began = Instant::now();
                let why = match once(&e, &id, &t, &set, port, &say).await { Ok(()) => "The tunnel stopped.".to_string(), Err(x) => x };
                if began.elapsed() > Duration::from_secs(90) { wait = 2 }
                say("retrying", String::new(), why);
                sleep(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(300);
            }
        };
        tokio::join!(doors, keep);
    };
    // Dropping `work` also ends cloudflared and closes every connection's listener.
    tokio::select! { _ = work => {}, _ = stopped.changed() => {} }
    say("off", String::new(), String::new());
}

/// One life of cloudflared, from start to when it ends or loses Cloudflare for good.
async fn once(e: &Arc<Engine>, id: &str, t: &Arc<Tunnel>, set: &Settings, port: u16, say: &impl Fn(&'static str, String, String)) -> Res<()> {
    let home = e.store.home.clone();
    let (e2, id2, t2) = (e.clone(), id.to_string(), t.clone());
    // Only the first tunnel on this PC has to wait for this.
    let step = move |done: u64, total: u64| {
        let pct = done * 100 / total.max(1);
        let mut s = t2.state.lock().unwrap();
        if s.state == "downloading" && s.percent == pct { return }
        *s = State { state: "downloading", percent: pct, ..Default::default() };
        drop(s);
        e2.changed(&id2);
    };
    let exe = tokio::task::spawn_blocking(move || cloudflared(&home, &step)).await.say("Could not prepare the tunnel")??;
    let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    // Our own settings file: cloudflared refuses quick tunnels when it finds the user's.
    say("starting", String::new(), String::new());
    let config = dir.join("cloudflared.yml");
    std::fs::write(&config, "no-autoupdate: true\n").say("Could not prepare the tunnel")?;
    let metrics = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).say("Could not prepare the tunnel")?.port();
    let mut c = tokio::process::Command::new(&exe);
    c.args(["tunnel", "--config"]).arg(&config).args(["--metrics", &format!("127.0.0.1:{metrics}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).creation_flags(0x0800_0000).kill_on_drop(true);
    let named = !set.hostname.is_empty();
    // The Cloudflare token goes through the environment, so it is not shown in lists of programs.
    if named { c.arg("run").env("TUNNEL_TOKEN", crate::store::unseal(&set.cloudflare_token)?); } else { c.args(["--url", &format!("http://127.0.0.1:{port}")]); }
    let mut child = c.spawn().say("Could not start cloudflared")?;
    tie_to_kiln(child.raw_handle());
    let said = Arc::new(Mutex::new(VecDeque::<String>::new()));
    if let Some(err) = child.stderr.take() {
        let said = said.clone();
        tokio::spawn(async move { let mut l = BufReader::new(err).lines(); while let Ok(Some(x)) = l.next_line().await { let mut s = said.lock().unwrap(); s.push_back(x); if s.len() > 30 { s.pop_front(); } } });
    }
    let why = |what: &str| {
        let s = said.lock().unwrap();
        let last = s.iter().rev().find(|l| l.contains(" ERR ")).map(|l| l.split(" ERR ").nth(1).unwrap_or("").chars().take(160).collect::<String>());
        match last { Some(l) if s.iter().any(|x| x.contains("429")) => format!("{what} Cloudflare is limiting new free links from your network. ({l})"), Some(l) => format!("{what} ({l})"), None => what.to_string() }
    };
    let ready = || async { get(metrics, "/ready").await.is_some_and(|r| r.starts_with("HTTP/1.1 200")) };
    let start = Instant::now();
    let host = loop {
        if start.elapsed() > Duration::from_secs(60) { return Err(why("Could not connect to Cloudflare.")) }
        if child.try_wait().ok().flatten().is_some() { return Err(why("cloudflared stopped.")) }
        if ready().await {
            if named { break set.hostname.clone() }
            if let Some(h) = get(metrics, "/quicktunnel").await.and_then(|r| serde_json::from_str::<Value>(r.split("\r\n\r\n").nth(1)?).ok()).and_then(|v| v["hostname"].as_str().map(String::from)).filter(|h| is_host(h)) { break h }
        }
        sleep(Duration::from_millis(400)).await;
    };
    if !named { published(&host).await }
    *t.host.lock().unwrap() = host.clone();
    let token = t.bridge.token.lock().unwrap().clone();
    say("online", link(t.phone, host, token), String::new());
    let mut seen = Instant::now();
    loop {
        if timeout(Duration::from_secs(10), child.wait()).await.is_ok() { return Err(why("cloudflared stopped.")) }
        if ready().await { seen = Instant::now() } else if seen.elapsed() > Duration::from_secs(180) { return Err(why("The tunnel lost its connection to Cloudflare.")) }
    }
}

async fn get(port: u16, path: &str) -> Option<String> {
    timeout(Duration::from_secs(3), async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes()).await.ok()?;
        let mut b = vec![];
        s.take(64 << 10).read_to_end(&mut b).await.ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    }).await.ok().flatten()
}

/// A friend who looks too early would have "no such address" remembered for minutes. So ask
/// Cloudflare's own name servers, which nobody's lookups pass through, until the name is there.
async fn published(host: &str) {
    let ask = async {
        let zone = host.split_once('.').map(|x| x.1.to_string()).unwrap_or_default();
        let ns = tokio::task::spawn_blocking(move || sources::json("https://cloudflare-dns.com/dns-query", &[("name", &zone), ("type", "NS"), ("ct", "application/dns-json")])).await.ok()?.ok()?;
        let ns = ns["Answer"][0]["data"].as_str()?.trim_end_matches('.').to_string();
        let at = tokio::net::lookup_host((ns, 53)).await.ok()?.find(|a| a.is_ipv4())?;
        let s = tokio::net::UdpSocket::bind("0.0.0.0:0").await.ok()?;
        s.connect(at).await.ok()?;
        let mut q = vec![0x4b, 0x69, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for p in host.split('.') { q.push(p.len() as u8); q.extend(p.as_bytes()) }
        q.extend([0, 0, 1, 0, 1]);
        for _ in 0..30 {
            s.send(&q).await.ok()?;
            let mut b = [0u8; 512];
            if let Ok(Ok(n)) = timeout(Duration::from_secs(1), s.recv(&mut b)).await { if n > 7 && b[6] as u16 * 256 + b[7] as u16 > 0 { return Some(()) } }
            sleep(Duration::from_millis(500)).await;
        }
        None
    };
    if ask.await.is_none() { sleep(Duration::from_secs(5)).await }
}

/// Cloudflare's program, downloaded once and checked every time it is used.
fn cloudflared(home: &Path, step: &dyn Fn(u64, u64)) -> Res<PathBuf> {
    let dir = home.join("tools");
    std::fs::create_dir_all(&dir).say("Could not make the tools folder")?;
    let exe = dir.join(format!("cloudflared-{}.exe", CLOUDFLARED.0));
    if sources::sha256(&exe).is_ok_and(|s| s == CLOUDFLARED.1) { return Ok(exe) }
    sources::download(&format!("https://github.com/cloudflare/cloudflared/releases/download/{}/cloudflared-windows-amd64.exe", CLOUDFLARED.0), &exe, Sum::Sha256(CLOUDFLARED.1.into()), step)?;
    Ok(exe)
}

/// If Kiln is ever killed, Windows ends cloudflared with it, so no server stays reachable by accident.
fn tie_to_kiln(child: Option<std::os::windows::io::RawHandle>) {
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as _, std::mem::size_of_val(&i) as u32);
        j as usize
    });
    if let Some(h) = child { unsafe { AssignProcessToJobObject(job as _, h as _); } }
}

// ---- the friend's end -----------------------------------------------------------

/// A link opened on this PC: Minecraft joins 127.0.0.1 at this port.
pub struct Joined { pub link: String, pub port: u16, task: tokio::task::JoinHandle<()> }
impl Drop for Joined { fn drop(&mut self) { self.task.abort() } }

async fn dial(l: &Link) -> Res<WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>> {
    let mut r = l.url().into_client_request().say("That link does not work")?;
    r.headers_mut().insert(VERSION_HEADER, HeaderValue::from_static(VERSION));
    r.headers_mut().insert("user-agent", HeaderValue::from_static("Kiln"));
    match timeout(Duration::from_secs(20), tokio_tungstenite::connect_async_with_config(r, Some(ws_config()), true)).await {
        Ok(Ok((ws, _))) => Ok(ws),
        Ok(Err(tungstenite::Error::Http(r))) => Err(match (r.headers().get(REASON_HEADER).and_then(|v| v.to_str().ok()).unwrap_or(""), r.status().as_u16()) {
            ("token", _) => "This link is no longer valid. Ask the host for the current one.".into(),
            ("banned", _) => "You are banned from this server.".into(),
            ("rate", _) | (_, 429) => "Too many tries. Wait a minute and try again.".into(),
            ("full", _) => "The server's tunnel is full. Try again later.".into(),
            ("disabled", _) => "The host has turned off joining by link.".into(),
            ("offline", _) => "The link works, but the server behind it is not running.".into(),
            ("version", _) => "This link needs a newer Kiln.".into(),
            (_, 404 | 502 | 504 | 521..=523 | 530) => "This link has expired or the server is off. Ask the host for a new link.".into(),
            (_, s) => format!("The tunnel refused the connection ({s})."),
        }),
        Ok(Err(tungstenite::Error::Io(_))) => Err("This link has expired, or you are offline. Ask the host for a new link.".into()),
        _ => Err("Could not reach the server through this link. Check your internet connection.".into()),
    }
}

pub fn join(text: &str) -> Res<Joined> {
    let link = Link::parse(text)?;
    rt().block_on(async {
        drop(dial(&link).await?); // so a dead link is explained here, not inside the game
        let mut l = None;
        for p in (25590..25600).chain([0]) { if let Ok(x) = TcpListener::bind(("127.0.0.1", p)).await { l = Some(x); break } }
        let l = l.ok_or("Could not open a port on this PC.")?;
        let port = l.local_addr().say("Could not open a port on this PC")?.port();
        let shown = link.to_string();
        let task = tokio::spawn(async move {
            while let Ok((tcp, _)) = l.accept().await {
                let link = link.clone();
                tokio::spawn(async move { if let Ok(ws) = dial(&link).await { relay(ws, tcp, &AtomicU64::new(0)).await } });
            }
        });
        Ok(Joined { link: shown, port, task })
    })
}

/// A bridge without Cloudflare, for tests.
pub fn local_bridge(game: u16, secret: &str) -> u16 {
    rt().block_on(async {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let b = Arc::new(Bridge { game, token: Mutex::new(secret.into()), active: Default::default(), bytes: Default::default(), counts: Default::default() });
        tokio::spawn(async move { while let Ok((s, _)) = l.accept().await { tokio::spawn(b.clone().serve(s)); } });
        port
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_round_trip_and_refuse_nonsense() {
        let t = new_token();
        assert!(is_token(&t) && t != new_token());
        let s = format!("mclink://quiet-river.trycloudflare.com/{t}");
        assert_eq!(Link::parse(&format!("  {}/ ", s.replace("mclink", "MCLINK"))).unwrap().to_string(), s);
        assert_eq!(Link::parse(&format!("mclink://127.0.0.1:9000/{t}")).unwrap().url(), format!("ws://127.0.0.1:9000/{t}"));
        assert_eq!(Link::parse(&format!("https://quiet-river.trycloudflare.com/#{t}")).unwrap().to_string(), s);
        for bad in ["https://x.com/abc", "http://x.com/#abc", &format!("https://x.com:0/#{t}"), &format!("https://x.com/a/#{t}"), "mclink://x.com", &format!("mclink://-x.com/{t}"), "mclink://x.com/short", &format!("mclink://x.com:0/{t}"), &format!("mclink://user@x.com/{t}"), &format!("mclink://x.com/a/{t}")] { assert!(Link::parse(bad).is_err(), "{bad}") }
    }
}
