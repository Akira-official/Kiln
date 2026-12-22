use crate::{
    backup,
    catalog::{Family, From, Kind},
    install::{copy_tree, install, install_pack},
    launch::{command, hear, java_choices, prepare, Heard},
    discord, leftover, phone,
    sources,
    store::{self, now, Server, Startup, Store, Task},
    tasks,
    tunnel::{self, Tunnel},
    Res, Say,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, UdpSocket},
    os::windows::{ffi::OsStrExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Stdio},
    sync::{atomic::{AtomicBool, AtomicU64, Ordering::SeqCst}, mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase { Stopped, Starting, Running, Stopping, Crashed,
    /// Still running from before Kiln closed unexpectedly, so its console is out of reach.
    Left }

impl Phase {
    pub fn is_up(self) -> bool { matches!(self, Phase::Starting | Phase::Running | Phase::Stopping | Phase::Left) }
}

const LOG_LINES: usize = 4000;

pub struct Live {
    /// Every console line so far, also those no longer kept.
    lines: AtomicU64,
    child: Mutex<Child>,
    stdin: Mutex<Option<ChildStdin>>,
    phase: Mutex<Phase>,
    log: Mutex<VecDeque<String>>,
    players: Mutex<BTreeSet<String>>,
    pub saves: AtomicU64,
    asked_to_stop: AtomicBool,
    pub since: u64,
    cpu: Mutex<Option<(Instant, u64)>>,
    /// Time, memory, processor and players, every two seconds for the last hour.
    graph: Mutex<VecDeque<(u64, u32, Option<u8>, u16)>>,
}

pub struct Engine {
    pub store: Store,
    live: Mutex<HashMap<String, Arc<Live>>>,
    busy: Mutex<HashSet<String>>,
    tunnels: Mutex<HashMap<String, Arc<Tunnel>>>,
    crashes: Mutex<HashMap<String, Vec<u64>>>,
    seen: Mutex<HashMap<String, discord::Seen>>,
    pub joined: Mutex<Vec<tunnel::Joined>>,
    /// Kiln is quitting: nothing may start again.
    closing: AtomicBool,
    sink: Box<dyn Fn(&str, Value) + Send + Sync>,
    pub people: crate::people::People,
    pub feed: crate::feed::Feed,
    pub drive: crate::drive::Drive,
    pub maps: crate::map::Maps,
    /// Deleted things that can still come back.
    pub binned: Mutex<HashMap<String, (PathBuf, u64)>>,
    /// Tests run a stand-in program instead of Java.
    pub java_override: Option<PathBuf>,
}

/// Marks a server as in use by one long job until dropped.
pub struct Busy<'a>(&'a Engine, String);
impl Drop for Busy<'_> {
    fn drop(&mut self) { self.0.busy.lock().unwrap().remove(&self.1); }
}

/// Everything but the name and memory has a sensible default.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NewServer {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub memory_mb: u32,
    pub seed: String,
    pub gamemode: String,
    pub difficulty: String,
    pub agree_eula: bool,
    pub cover: String,
    /// More server.properties, as typed on the create page.
    pub props: Vec<(String, String)>,
    /// A Modrinth modpack version, which decides the kind and version itself.
    pub pack: String,
    pub pack_name: String,
    /// A server program, an existing server folder or a world folder the user picked.
    pub jar: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub world: Option<PathBuf>,
}

/// Only what is present changes.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    pub memory_mb: Option<u32>,
    pub port: Option<u16>,
    pub backup_hours: Option<u32>,
    pub backup_keep: Option<u32>,
    pub start: Option<Startup>,
    pub tasks: Option<Vec<Task>>,
    pub cover: Option<String>,
}

pub(crate) fn check_name(name: &str) -> Res<String> {
    let n = name.trim();
    if n.is_empty() { return Err("Give your server a name.".into()) }
    if n.chars().count() > 40 || n.chars().any(char::is_control) { return Err("Keep the name under 40 characters.".into()) }
    Ok(n.into())
}

fn check_memory(mb: u32) -> Res<()> {
    if (512..=total_mb().max(1024)).contains(&mb) { Ok(()) } else { Err("That is more memory than this PC has.".into()) }
}

impl Engine {
    pub fn new(home: PathBuf, sink: Box<dyn Fn(&str, Value) + Send + Sync>) -> Arc<Self> {
        Arc::new(Engine { people: crate::people::People::open(&home), feed: crate::feed::Feed::open(&home), drive: crate::drive::Drive::open(&home), maps: Default::default(), binned: Default::default(), store: Store { home }, live: Default::default(), busy: Default::default(), tunnels: Default::default(), crashes: Default::default(), seen: Default::default(), joined: Default::default(), closing: AtomicBool::new(false), sink, java_override: None })
    }

    pub fn emit(&self, name: &str, v: Value) { (self.sink)(name, v) }

    pub fn begin(&self, id: &str) -> Res<Busy<'_>> {
        store::check_id(id)?;
        if !self.busy.lock().unwrap().insert(id.into()) {
            return Err("Kiln is still finishing something on this server. Try again in a moment.".into());
        }
        Ok(Busy(self, id.into()))
    }

    pub fn live(&self, id: &str) -> Option<Arc<Live>> { self.live.lock().unwrap().get(id).cloned() }
    pub fn phase(&self, id: &str) -> Phase {
        let p = self.live(id).map(|l| *l.phase.lock().unwrap()).unwrap_or(Phase::Stopped);
        if !p.is_up() && leftover::alive(&self.note(id)) { Phase::Left } else { p }
    }
    /// Which process a server is, for the next Kiln to find if this one is killed.
    fn note(&self, id: &str) -> PathBuf { self.store.home.join("running").join(id) }
    pub fn must_be_stopped(&self, id: &str) -> Res<()> {
        if self.phase(id).is_up() { Err("Stop the server first.".into()) } else { Ok(()) }
    }
    pub fn up_ids(&self) -> Vec<String> { self.live.lock().unwrap().iter().filter(|(_, l)| matches!(*l.phase.lock().unwrap(), Phase::Starting | Phase::Running)).map(|(i, _)| i.clone()).collect() }
    pub fn any_up(&self) -> bool { self.live.lock().unwrap().values().any(|l| l.phase.lock().unwrap().is_up()) }

    /// A reason to stay in the tray when the window closes.
    pub fn has_work(&self) -> bool {
        self.any_up() || self.drive.busy() || phone::settings(self).on || !self.joined.lock().unwrap().is_empty() || self.store.list().iter().any(|s| s.tasks.iter().any(|t| t.on && matches!(t.action.as_str(), "start" | "backup")))
    }

    pub fn view(&self, s: &Server) -> Value {
        let mut v = serde_json::to_value(s).unwrap_or_default();
        let live = self.live(&s.id);
        v["phase"] = json!(self.phase(&s.id));
        v["players"] = json!(live.as_ref().map(|l| l.players.lock().unwrap().clone()).unwrap_or_default());
        v["since"] = json!(live.map(|l| l.since).unwrap_or(0));
        v["maxPlayers"] = json!(store::prop(&self.store.dir(&s.id), "max-players").and_then(|p| p.parse::<u32>().ok()).unwrap_or(20));
        v["lastStart"] = json!(self.feed.last_start(&s.id));
        v["lastBackup"] = json!(backup::newest(&self.store.backups(&s.id)));
        v["agreed"] = json!(!s.kind.needs_eula() || agreed(&self.store.dir(&s.id)));
        v["javaChoices"] = json!(java_choices(s));
        // The Cloudflare token stays in the core. The page only learns whether there is one.
        v["tunnel"] = json!({ "on": s.tunnel.on, "hostname": s.tunnel.hostname, "bridgePort": s.tunnel.bridge_port, "hasToken": !s.tunnel.cloudflare_token.is_empty() });
        let d = &s.discord;
        v["discord"] = json!({ "hasUrl": !d.webhook.is_empty(), "joins": d.joins, "status": d.status, "crashes": d.crashes, "link": d.link, "error": discord::error(&s.id) });
        v["doctor"] = crate::doctor::view(self, &s.id);
        if let Some(t) = self.tunnels.lock().unwrap().get(&s.id) { v["tunnel"]["live"] = t.view() }
        v
    }

    pub fn changed(&self, id: &str) {
        if id == phone::ID { return self.emit("phone", phone::view(self)) }
        let Ok(s) = self.store.get(id) else { return };
        let v = self.view(&s);
        discord::look(&s, self.seen.lock().unwrap().entry(id.into()).or_default(), &v);
        self.emit("server", v)
    }

    // ---- create, change, delete ----------------------------------------

    pub fn create(&self, n: NewServer) -> Res<Value> {
        let name = check_name(&n.name)?;
        check_memory(n.memory_mb)?;
        if !["", "survival", "creative", "adventure", "spectator"].contains(&n.gamemode.as_str()) { return Err("Pick a game mode.".into()) }
        if !["", "peaceful", "easy", "normal", "hard"].contains(&n.difficulty.as_str()) { return Err("Pick a difficulty.".into()) }
        // One at a time: ids and ports are chosen by looking at what exists.
        let _one = self.begin("new-server")?;
        let id = self.store.new_id(&name);
        let dir = self.store.dir(&id);
        fs::create_dir_all(&dir).say("Could not make the server's folder")?;
        let made = self.fill(&id, &dir, name, n);
        if made.is_err() { let _ = fs::remove_dir_all(&dir); } // the folder made just above
        made
    }

    /// Passes an install's steps to the screen, without flooding it.
    pub fn stepper<'a>(&'a self, id: &'a str) -> impl Fn(&str, u64, u64, &str) + 'a {
        let last = Mutex::new((String::new(), 0u64, Instant::now()));
        move |stage, done, total, line| {
            let pct = if total > 0 { done * 100 / total } else { 0 };
            let mut l = last.lock().unwrap();
            if l.0 == stage && l.1 == pct && (line.is_empty() || l.2.elapsed() < Duration::from_millis(120)) { return }
            *l = (stage.into(), pct, Instant::now());
            self.emit("progress", json!({ "id": id, "stage": stage, "percent": pct, "line": line.chars().take(200).collect::<String>() }));
        }
    }

    fn fill(&self, id: &str, dir: &Path, name: String, n: NewServer) -> Res<Value> {
        let step = self.stepper(id);
        let home = &self.store.home;
        if let Some(f) = &n.folder {
            if !f.is_dir() || home.starts_with(f) { return Err("Pick the folder of the server you want to bring in.".into()) }
            step("copy", 0, 0, "");
            copy_tree(f, dir)?;
            let _ = fs::remove_file(dir.join("kiln.json"));
        }
        let (kind, version, made) = if n.pack.is_empty() {
            let kind = Kind::find(&n.kind).ok_or("Pick a server type.")?;
            if kind.egg().from == From::Own {
                let from = n.jar.as_ref().filter(|j| j.is_file()).ok_or("Pick the server's .jar file.")?;
                fs::copy(from, dir.join("server.jar")).say("Could not copy the server file")?;
            }
            step("server", 0, 1, "");
            (kind, n.version.clone(), install(home, kind, &n.version, None, dir, &step)?)
        } else { install_pack(home, &n.pack, dir, &step)? };
        if made.java > 0 { step("java", 0, 1, ""); sources::ensure_java(home, made.java, &|d, t| step("java", d, t, ""))?; }
        if let Some(w) = &n.world {
            if !w.join("level.dat").is_file() { return Err("That is not a Minecraft world. Pick the folder that has level.dat in it.".into()) }
            if kind.egg().family != Family::Java { return Err("Worlds can only be brought into Java Edition servers.".into()) }
            step("copy", 0, 0, "");
            let to = dir.join("world");
            if to.exists() { return Err("That server already has a world.".into()) }
            copy_tree(w, &to)?;
        }
        let port = self.store.free_port(kind);
        if kind.has_props() {
            let mut p: Vec<(String, String)> = vec![];
            if n.folder.is_none() { p.push((if kind.udp() { "server-name" } else { "motd" }.into(), name.clone())) }
            if n.folder.is_none() && kind.egg().from == From::PocketMine { p.push(("motd".into(), name.clone())) }
            for (k, v) in [("gamemode", n.gamemode.as_str()), ("difficulty", n.difficulty.as_str()), ("level-seed", n.seed.trim())] { if !v.is_empty() { p.push((k.into(), v.into())) } }
            if n.world.is_some() { p.push(("level-name".into(), "world".into())) }
            p.extend(n.props);
            store::write_props(dir, &p)?;
        }
        if n.agree_eula && kind.needs_eula() { agree(dir)? }
        let game = made.exact.unwrap_or(if kind.egg().family == Family::Java && kind.egg().from != From::Own { version.clone() } else { String::new() });
        let s = Server {
            id: id.into(), name, kind, version, memory_mb: n.memory_mb, port, java: made.java, seed: n.seed.trim().into(), backup_hours: 6, backup_keep: 5,
            early_build: made.early_build, created: now(), launch: made.launch, build: made.build, game, pack: n.pack_name.chars().take(80).collect(), pack_id: n.pack,
            start: Startup { server_args: if kind.egg().from == From::Own { "nogui".into() } else { String::new() }, ..Default::default() },
            tasks: vec![], crossplay: Default::default(), discord: Default::default(), tunnel: Default::default(), cover: n.cover, copy_of: String::new(),
        };
        prepare(dir, &s)?;
        self.store.save(&s)?;
        Ok(self.view(&s))
    }

    /// Change the software or its version, or put fresh copies of its files in place.
    /// The world is backed up first, and nothing is touched until the new files are all here.
    pub fn reinstall(&self, id: &str, kind: &str, version: &str) -> Res<Value> {
        let mut s = self.store.get(id)?;
        self.must_be_stopped(id)?;
        let kind = Kind::find(kind).ok_or("Pick a server type.")?;
        if kind.egg().from == From::Own { return Err("To use your own file, replace server.jar in Files.".into()) }
        if kind.egg().family != s.kind.egg().family { return Err("Java, Bedrock and network servers keep their worlds in different ways, so this one cannot become the other. Make a new server instead.".into()) }
        backup::create_if_any(self, id, "before-change")?;
        let _b = self.begin(id)?;
        self.must_be_stopped(id)?;
        let dir = self.store.dir(id);
        let new = dir.join(".kiln-install");
        let _ = fs::remove_dir_all(&new); // left by a change that was cut short
        fs::create_dir_all(&new).say("Could not make a folder for the new files")?;
        let step = self.stepper(id);
        let r = (|| {
            step("server", 0, 1, "");
            let made = install(&self.store.home, kind, version, None, &new, &step)?;
            if made.java > 0 { sources::ensure_java(&self.store.home, made.java, &|d, t| step("java", d, t, ""))?; }
            for f in ["server.properties", "allowlist.json", "permissions.json"] { if dir.join(f).exists() { let _ = fs::remove_file(new.join(f)); } }
            let _ = fs::remove_file(dir.join(crate::install::LOG_FIX));
            copy_tree(&new, &dir)?;
            Ok::<_, String>(made)
        })();
        let _ = fs::remove_dir_all(&new);
        let made = r?;
        let was = crate::crossplay::way(s.kind);
        s.game = made.exact.unwrap_or(if kind.egg().family == Family::Java { version.into() } else { String::new() });
        (s.kind, s.version, s.java, s.launch, s.build, s.early_build) = (kind, version.into(), made.java, made.launch, made.build, made.early_build);
        s.start.java = 0;
        // Geyser is made for one kind of server software. The switch in Network puts the right one in.
        if was.is_some() && s.crossplay.on {
            let same = crate::crossplay::way(kind).map(|w| w.config) == was.as_ref().map(|w| w.config);
            if !same { crate::crossplay::remove(&dir, was.as_ref().unwrap()); s.crossplay = Default::default(); }
        }
        s.pack_id.clear(); // friends now need this version's mods, not the pack's
        self.store.save(&s)?;
        self.changed(id);
        Ok(self.view(&s))
    }

    pub fn change(&self, id: &str, c: Change) -> Res<Value> {
        let _b = self.begin(id)?;
        let mut s = self.store.get(id)?;
        if let Some(n) = c.name { s.name = check_name(&n)? }
        if let Some(m) = c.memory_mb { check_memory(m)?; s.memory_mb = m }
        if let Some(p) = c.port {
            if p < 1024 { return Err("Pick a port between 1024 and 65535.".into()) }
            if let Some(o) = self.store.list().iter().find(|o| o.id != id && o.port == p) { return Err(format!("{} already uses port {p}.", o.name)) }
            s.port = p;
        }
        if let Some(h) = c.backup_hours { s.backup_hours = h.min(168) }
        if let Some(k) = c.backup_keep { s.backup_keep = k.clamp(1, 50) }
        if let Some(t) = c.start {
            if t.java != 0 && !java_choices(&s).contains(&t.java) { return Err(format!("This server needs Java {} or newer.", s.java)) }
            if [&t.java_flags, &t.server_args].iter().any(|x| x.len() > 4000 || x.contains(['\n', '\r'])) { return Err("Keep the options on one line.".into()) }
            s.start = t;
        }
        if let Some(t) = c.tasks {
            if t.len() > 30 { return Err("That is more schedules than Kiln can keep track of.".into()) }
            t.iter().try_for_each(tasks::check)?;
            s.tasks = t;
        }
        if let Some(c) = c.cover { if c.len() < 20 && c.chars().all(|x| x.is_ascii_lowercase()) { s.cover = c } }
        if !self.phase(id).is_up() { prepare(&self.store.dir(id), &s)? }
        self.store.save(&s)?;
        self.changed(id);
        Ok(self.view(&s))
    }

    pub fn is_busy(&self, id: &str) -> bool { self.busy.lock().unwrap().contains(id) }

    /// To the Recycle Bin, never gone for good. Backups are left alone.
    pub fn delete(&self, id: &str) -> Res<String> {
        let _b = self.begin(id)?;
        self.store.get(id)?;
        self.must_be_stopped(id)?;
        let token = crate::bin::put(self, self.store.dir(id), "Could not move the server to the Recycle Bin")?;
        self.live.lock().unwrap().remove(id);
        crate::doctor::forget(self, id);
        crate::mods::forget(self, id);
        // Only drawings, made again when needed. A new server with this name must not show the old land.
        crate::map::forget(self, id);
        self.people.forget_server(id);
        Ok(token)
    }

    pub fn agree_eula(&self, id: &str) -> Res<()> {
        self.store.get(id)?;
        agree(&self.store.dir(id))?;
        self.changed(id);
        Ok(())
    }

    // ---- running --------------------------------------------------------

    pub fn start(self: &Arc<Self>, id: &str) -> Res<()> {
        let _b = self.begin(id)?;
        let s = self.store.get(id)?;
        match self.phase(id) {
            Phase::Left => return Err("It is still running from before Kiln closed. Stop it first.".into()),
            p if p.is_up() => return Err("It is already on.".into()),
            _ => {}
        }
        let dir = self.store.dir(id);
        if s.kind.needs_eula() && !agreed(&dir) { return Err("Agree to the Minecraft EULA first.".into()) }
        // Servers bind every address, so check the same way they will.
        let taken = if s.kind.udp() { UdpSocket::bind(("0.0.0.0", s.port)).is_err() } else { TcpListener::bind(("0.0.0.0", s.port)).is_err() };
        if taken {
            return Err(format!("Port {} is taken by another program. Close it, or pick another port in Settings.", s.port));
        }
        prepare(&dir, &s)?;
        leftover::allow_ctrl_c();
        let mut child = command(&self.store.home, &dir, &s, self.java_override.as_deref())?
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .creation_flags(0x0800_0000) // no console window
            .spawn().say("Could not start the server")?;
        leftover::note(&self.note(id), child.id(), child.as_raw_handle() as _);
        let (out, err, stdin) = (child.stdout.take().unwrap(), child.stderr.take().unwrap(), child.stdin.take());
        let live = Arc::new(Live {
            child: Mutex::new(child), stdin: Mutex::new(stdin), phase: Mutex::new(Phase::Starting), log: Default::default(),
            players: Default::default(), saves: AtomicU64::new(0), lines: AtomicU64::new(0), asked_to_stop: AtomicBool::new(false), since: now(), cpu: Mutex::new(None), graph: Default::default(),
        });
        self.live.lock().unwrap().insert(id.into(), live.clone());
        self.changed(id);
        if s.tunnel.on { self.tunnel_open(&s) }

        let (tx, rx) = mpsc::channel::<String>();
        for pipe in [Box::new(out) as Box<dyn std::io::Read + Send>, Box::new(err)] {
            let tx = tx.clone();
            thread::spawn(move || {
                let mut r = BufReader::new(pipe);
                let mut buf = vec![];
                while matches!(r.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
                    let line = clean(&String::from_utf8_lossy(&buf));
                    buf.clear();
                    if tx.send(line).is_err() { break }
                }
            });
        }
        drop(tx);
        let (me, id, kind) = (self.clone(), id.to_string(), s.kind);
        thread::spawn(move || {
            // Group lines that arrive together: a busy console costs one update, not hundreds.
            let mut ready = false;
            while let Ok(first) = rx.recv() {
                let mut lines = vec![first];
                thread::sleep(Duration::from_millis(40));
                lines.extend(rx.try_iter().take(400));
                // The map asks where people are. That is between it and the server.
                lines.retain(|l| !crate::map::heard(&me, &id, l) && !crate::players::heard(&id, l));
                if lines.is_empty() { continue }
                let mut changed = false;
                let was = live.players.lock().unwrap().clone();
                for l in &lines { changed |= live.read(kind, l) }
                if changed {
                    let is = live.players.lock().unwrap().clone();
                    let name = me.store.get(&id).map(|s| s.name).unwrap_or_default();
                    for p in is.difference(&was) { me.feed.came(&id, &name, p); me.emit("tell", json!({ "kind": "joins", "id": id, "title": format!("{p} joined {name}"), "text": if is.len() == 1 { "They are the only one on.".into() } else { format!("{} players are on now.", is.len()) } })) }
                    for p in was.difference(&is) { me.feed.went(&id, &name, p); if let Some(u) = crate::players::uuid(&me.store.dir(&id), p) { me.feed.is(&id, p, &u) } }
                    if is != was { me.emit("feed", json!({})) }
                }
                me.emit("console", json!({ "id": id, "lines": lines }));
                let mut log = live.log.lock().unwrap();
                live.lines.fetch_add(lines.len() as u64, SeqCst);
                log.extend(lines);
                let extra = log.len().saturating_sub(LOG_LINES);
                log.drain(..extra);
                drop(log);
                if !ready && *live.phase.lock().unwrap() == Phase::Running { ready = true; crate::doctor::is_up(&me, &id); crate::map::woke(&me, &id); if let Ok(s) = me.store.get(&id) { me.feed.add(&id, &s.name, "started", ""); me.emit("feed", json!({})) } }
                if changed { me.changed(&id) }
            }
            let code = loop {
                match live.child.lock().unwrap().try_wait() {
                    Ok(Some(c)) => break c.code(),
                    Err(_) => break None,
                    Ok(None) => {}
                }
                thread::sleep(Duration::from_millis(100));
            };
            *live.stdin.lock().unwrap() = None;
            let _ = std::fs::remove_file(me.note(&id));
            live.players.lock().unwrap().clear();
            let asked = live.asked_to_stop.load(SeqCst);
            let mut calm = code == Some(0) || asked;
            me.tunnel_close(&id);
            if !asked && (!calm || !ready) {
                let log = live.log.lock().unwrap().iter().cloned().collect();
                // A crash nobody has seen before must not take Kiln's own bookkeeping down with it.
                let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::doctor::look(&me, &id, log, live.since, ready, code))).unwrap_or(false);
                calm &= !found;
            } else if ready { crate::doctor::went_well(&me, &id) }
            *live.phase.lock().unwrap() = if calm { Phase::Stopped } else { Phase::Crashed };
            me.changed(&id);
            me.feed.all_went(&id);
            let Ok(s) = me.store.get(&id) else { return };
            me.feed.add(&id, &s.name, if calm { "stopped" } else { "crashed" }, "");
            me.emit("feed", json!({}));
            if !calm { me.emit("tell", json!({ "kind": "crashes", "id": id, "title": format!("{} crashed", s.name), "text": match crate::doctor::sure_why(&me, &id) { Some(w) => format!("{w}. Open Kiln to fix it."), None => "Open Kiln to see why.".into() } })) }
            // These kinds cannot hold their world still while running, so copy it now.
            if calm && !s.kind.can_hold_saves() && s.kind.egg().family != Family::Proxy && s.backup_hours > 0 && !me.closing.load(SeqCst)
                && now().saturating_sub(backup::newest(&me.store.backups(&id))) >= s.backup_hours as u64 * 3600 { tasks::automatic(&me, &s) }
            if !calm { me.after_crash(&s, ready) }
        });
        Ok(())
    }

    pub fn send(&self, id: &str, cmd: &str) -> Res<()> {
        let cmd = cmd.trim().trim_start_matches('/');
        if cmd.is_empty() { return Ok(()) }
        if cmd.contains(['\n', '\r']) { return Err("Send one command at a time.".into()) }
        let live = self.live(id).filter(|l| l.phase.lock().unwrap().is_up()).ok_or("The server is off.")?;
        if cmd == self.store.get(id)?.kind.stop_command() { live.asked_to_stop.store(true, SeqCst) }
        let mut pipe = live.stdin.lock().unwrap();
        writeln!(pipe.as_mut().ok_or("The server is off.")?, "{cmd}").say("The server did not take the command")
    }

    pub fn stop(&self, id: &str) -> Res<()> {
        // Stopping halfway through a backup would spoil the copy.
        let _b = self.begin(id)?;
        if self.phase(id) == Phase::Left { let r = leftover::stop(&self.note(id)); self.changed(id); return r }
        let live = self.live(id).ok_or("The server is off.")?;
        if !live.phase.lock().unwrap().is_up() { return Err("The server is off.".into()) }
        crate::map::let_go(self, id);
        self.send(id, self.store.get(id)?.kind.stop_command())?;
        *live.phase.lock().unwrap() = Phase::Stopping;
        self.changed(id);
        Ok(())
    }

    /// Off, then on again. Gives the world two minutes to save.
    pub fn restart(self: &Arc<Self>, id: &str) -> Res<()> {
        if self.phase(id).is_up() { self.stop(id)? }
        let end = Instant::now() + Duration::from_secs(120);
        while self.phase(id).is_up() {
            if Instant::now() > end { return Err("The server is taking too long to stop, so it was not started again.".into()) }
            thread::sleep(Duration::from_millis(150));
        }
        self.start(id)
    }

    fn after_crash(self: &Arc<Self>, s: &Server, ready: bool) {
        let why = crate::doctor::sure_why(self, &s.id);
        // Starting again cannot help when it is clear why it never got going.
        if !s.start.after_crash || self.closing.load(SeqCst) || (!ready && why.is_some()) { return self.emit("notice", json!({ "text": match why { Some(w) => format!("{}: {w}.", s.name), None => format!("{} stopped unexpectedly.", s.name) } })) }
        let mut all = self.crashes.lock().unwrap();
        let c = all.entry(s.id.clone()).or_default();
        c.retain(|t| now().saturating_sub(*t) < 900);
        c.push(now());
        // A server that cannot stay up would otherwise start for ever.
        if c.len() > 3 { return self.emit("notice", json!({ "text": format!("{} crashed 4 times in 15 minutes, so Kiln stopped trying.", s.name) })) }
        drop(all);
        self.emit("notice", json!({ "text": format!("{} crashed. Starting it again.", s.name) }));
        thread::sleep(Duration::from_secs(3));
        if self.phase(&s.id) == Phase::Crashed { if let Err(x) = self.start(&s.id) { self.emit("notice", json!({ "text": format!("{} did not start again. {x}", s.name) })) } }
    }

    // ---- tunnel ----------------------------------------------------------

    fn tunnel_open(self: &Arc<Self>, s: &Server) {
        if s.kind.udp() { return }
        let t = tunnel::open(self, &s.id, s.port, s.tunnel.clone());
        if let Some(old) = self.tunnels.lock().unwrap().insert(s.id.clone(), t) { old.close() }
        self.changed(&s.id);
    }
    fn tunnel_close(&self, id: &str) { if let Some(t) = self.tunnels.lock().unwrap().remove(id) { t.close() } }

    /// Turn the link on or off, or change how it is made. Works while people play.
    pub fn tunnel_set(self: &Arc<Self>, id: &str, on: bool, hostname: &str, token: Option<String>, port: u16) -> Res<()> {
        let _b = self.begin(id)?;
        let mut s = self.store.get(id)?;
        if s.kind.udp() && on { return Err("Cloudflare links carry Java Edition only. Bedrock players need another way in.".into()) }
        own_address(&mut s.tunnel, on, hostname, token, port)?;
        self.store.save(&s)?;
        self.tunnel_close(id);
        if on && self.phase(id).is_up() && self.phase(id) != Phase::Left { self.tunnel_open(&s) }
        self.changed(id);
        Ok(())
    }
    /// The old link stops working at once.
    pub fn tunnel_renew(&self, id: &str) -> Res<()> {
        let _b = self.begin(id)?;
        let mut s = self.store.get(id)?;
        s.tunnel.secret = tunnel::new_token();
        self.store.save(&s)?;
        if let Some(t) = self.tunnels.lock().unwrap().get(id) { t.set_secret(&s.tunnel.secret) }
        self.changed(id);
        Ok(())
    }

    /// Once a day, bring Java up to date. A server that is on keeps its Java until it next starts.
    pub fn java_watch(self: &Arc<Self>) {
        std::thread::sleep(Duration::from_secs(25));
        let mut told = vec![];
        loop {
            let r = sources::update_java(&self.store.home);
            if let Ok(j) = &r {
                let on: Vec<String> = self.store.list().iter().filter(|s| self.phase(&s.id).is_up() && j.waiting.contains(&crate::launch::java_of(s))).map(|s| s.name.clone()).collect();
                if !on.is_empty() && told != on { self.emit("notice", json!({ "text": format!("A safer Java is ready. Restart {} to use it.", on.join(", ")) })); told = on; }
            }
            // Offline or busy: look again sooner.
            std::thread::sleep(Duration::from_secs(if r.is_ok() { 86400 } else { 3600 }));
        }
    }

    // ---- phone -------------------------------------------------------------

    pub fn tunnel_view(&self, id: &str) -> Value { self.tunnels.lock().unwrap().get(id).map(|t| t.view()).unwrap_or(Value::Null) }
    /// Open or close the phone's link to match its settings.
    pub fn phone_apply(self: &Arc<Self>) {
        self.tunnel_close(phone::ID);
        let s = phone::settings(self);
        if s.on { let t = tunnel::open(self, phone::ID, 0, s); self.tunnels.lock().unwrap().insert(phone::ID.into(), t); }
        self.changed(phone::ID);
    }
    pub fn phone_set(self: &Arc<Self>, on: bool, hostname: &str, token: Option<String>, port: u16) -> Res<()> {
        let mut s = phone::settings(self);
        own_address(&mut s, on, hostname, token, port)?;
        phone::save(self, &s)?;
        self.phone_apply();
        Ok(())
    }
    /// Phones with the old link are locked out at once.
    pub fn phone_renew(&self) -> Res<()> {
        let mut s = phone::settings(self);
        s.secret = tunnel::new_token();
        phone::save(self, &s)?;
        if let Some(t) = self.tunnels.lock().unwrap().get(phone::ID) { t.set_secret(&s.secret) }
        self.changed(phone::ID);
        Ok(())
    }
    /// Console lines after the `after`th of this run, and where to go on from.
    pub fn log_after(&self, id: &str, after: u64) -> Value {
        let Some(l) = self.live(id) else { return json!({ "run": 0, "next": 0, "lines": [] }) };
        let log = l.log.lock().unwrap();
        let total = l.lines.load(SeqCst);
        let new = total.saturating_sub(after).min(log.len() as u64).min(400) as usize;
        json!({ "run": l.since, "next": total, "lines": log.iter().skip(log.len() - new).collect::<Vec<_>>() })
    }

    // ---- Discord -------------------------------------------------------------

    pub fn discord_set(&self, id: &str, url: Option<String>, joins: bool, status: bool, crashes: bool, link: bool) -> Res<()> {
        let _b = self.begin(id)?;
        let mut s = self.store.get(id)?;
        if let Some(u) = url { s.discord.webhook = if u.trim().is_empty() { String::new() } else { store::seal(&discord::check(&u)?)? } }
        (s.discord.joins, s.discord.status, s.discord.crashes, s.discord.link) = (joins, status, crashes, link);
        self.store.save(&s)?;
        self.changed(id);
        Ok(())
    }

    /// For a server that no longer answers. Loses whatever was not saved.
    pub fn kill(&self, id: &str) -> Res<()> {
        if self.phase(id) == Phase::Left { let r = leftover::kill(&self.note(id)); self.changed(id); return r }
        let live = self.live(id).ok_or("The server is off.")?;
        live.asked_to_stop.store(true, SeqCst);
        let r = live.child.lock().unwrap().kill();
        r.say("Could not force it to stop")
    }

    /// Ask everything to stop and wait. True when all of them did.
    pub fn stop_all(&self, wait: Duration) -> bool {
        self.closing.store(true, SeqCst);
        let end = Instant::now() + wait;
        while Instant::now() < end {
            let ids: Vec<String> = self.live.lock().unwrap().keys().cloned().collect();
            for id in &ids {
                if matches!(self.phase(id), Phase::Starting | Phase::Running) { let _ = self.stop(id); }
            }
            if !self.any_up() { return true }
            thread::sleep(Duration::from_millis(150));
        }
        self.closing.store(false, SeqCst);
        !self.any_up()
    }

    pub fn log(&self, id: &str) -> Vec<String> {
        self.live(id).map(|l| l.log.lock().unwrap().iter().cloned().collect()).unwrap_or_default()
    }

    /// Read every running server once. Kept small, so a day in the tray costs nothing.
    pub fn sample(&self) {
        let up: Vec<Arc<Live>> = self.live.lock().unwrap().values().filter(|l| l.phase.lock().unwrap().is_up()).cloned().collect();
        for l in up { l.sample() }
    }
    pub fn watch_stats(self: Arc<Self>) { loop { thread::sleep(Duration::from_secs(2)); self.sample() } }
    /// The last stretch of a server's graph, thinned out to what fits on screen.
    pub fn graph(&self, id: &str, secs: u64) -> Vec<Value> {
        let Some(l) = self.live(id).filter(|l| l.phase.lock().unwrap().is_up()) else { return vec![] };
        let (g, from) = (l.graph.lock().unwrap(), now().saturating_sub(secs));
        let part: Vec<_> = g.iter().filter(|p| p.0 >= from).copied().collect();
        let n = part.len().div_ceil(150).max(1);
        part.rchunks(n).rev().map(|c| {
            let (cpu, k) = c.iter().filter_map(|p| p.2).fold((0u32, 0u32), |a, x| (a.0 + x as u32, a.1 + 1));
            json!({ "t": c[c.len() - 1].0, "memoryMb": c.iter().map(|p| p.1 as u64).sum::<u64>() / c.len() as u64, "cpu": (k > 0).then(|| cpu / k.max(1)), "players": c.iter().map(|p| p.3).max() })
        }).collect()
    }
    pub fn stats(&self, id: &str) -> Value {
        let Some(l) = self.live(id).filter(|l| l.phase.lock().unwrap().is_up()) else { return Value::Null };
        if l.graph.lock().unwrap().back().is_none_or(|p| now().saturating_sub(p.0) > 5) { l.sample() }
        let p = *l.graph.lock().unwrap().back().unwrap();
        json!({ "memoryMb": p.1, "cpu": p.2 })
    }

}

impl Live {
    fn sample(&self) {
        let l = self;
        let (mem, cpu) = usage(l.child.lock().unwrap().as_raw_handle() as _);
        let mut last = l.cpu.lock().unwrap();
        let t = Instant::now();
        let pct = last.map(|(t0, c0)| {
            let cores = thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
            cpu.saturating_sub(c0) as f64 / 1e7 / (t - t0).as_secs_f64().max(0.05) / cores * 100.0
        });
        *last = Some((t, cpu));
        drop(last);
        let mut g = l.graph.lock().unwrap();
        g.push_back((now(), (mem >> 20) as u32, pct.map(|p| p.min(100.0).round() as u8), l.players.lock().unwrap().len() as u16));
        if g.len() > 1800 { g.pop_front(); }
    }
    /// Learn from one console line. True when something on screen should change.
    fn read(&self, kind: Kind, line: &str) -> bool {
        match hear(kind, line) {
            Heard::Ready => { let mut p = self.phase.lock().unwrap(); if *p == Phase::Starting { *p = Phase::Running } true }
            Heard::Saved => { self.saves.fetch_add(1, SeqCst); false }
            Heard::Joined(n) => self.players.lock().unwrap().insert(n),
            Heard::Left(n) => self.players.lock().unwrap().remove(&n),
            Heard::Nothing => false,
        }
    }
}

/// Drop colour codes and the line ending.
fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.trim_end().chars();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.next() == Some('[') { for c in it.by_ref() { if c.is_ascii_alphabetic() { break } } }
        } else if !c.is_control() || c == '\t' { out.push(c) }
    }
    out
}

/// Check and store how a link is made: a free one, or the user's own Cloudflare tunnel.
fn own_address(s: &mut tunnel::Settings, on: bool, hostname: &str, token: Option<String>, port: u16) -> Res<()> {
    let host = hostname.trim().trim_start_matches("https://").trim_end_matches('/').to_lowercase();
    if !host.is_empty() && !(host.contains('.') && tunnel::is_host(&host)) { return Err("That is not a web address, such as play.example.com.".into()) }
    if let Some(t) = token { s.cloudflare_token = if t.trim().is_empty() { String::new() } else { store::seal(t.trim())? } }
    if !host.is_empty() && on && s.cloudflare_token.is_empty() { return Err("Paste the token of your Cloudflare tunnel too.".into()) }
    if !host.is_empty() && port < 1024 { return Err("Pick a bridge port between 1024 and 65535. Your Cloudflare tunnel must send its traffic there.".into()) }
    s.bridge_port = if host.is_empty() { 0 } else { port };
    s.hostname = host;
    s.on = on;
    // A quick link is new each time anyway. Your own address keeps its secret until you change it.
    if s.secret.is_empty() { s.secret = tunnel::new_token() }
    Ok(())
}

fn agree(dir: &Path) -> Res<()> { store::write_safely(&dir.join("eula.txt"), b"eula=true\n") }
fn agreed(dir: &Path) -> bool {
    fs::read_to_string(dir.join("eula.txt")).map(|t| t.lines().any(|l| l.trim() == "eula=true")).unwrap_or(false)
}

// ---- about this PC -------------------------------------------------------

fn usage(h: windows_sys::Win32::Foundation::HANDLE) -> (u64, u64) {
    use windows_sys::Win32::{Foundation::FILETIME, System::{ProcessStatus::*, Threading::GetProcessTimes}};
    unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        GetProcessMemoryInfo(h, &mut m, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [a, b, k, u] = &mut t;
        GetProcessTimes(h, a, b, k, u);
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        (m.WorkingSetSize as u64, n(t[2]) + n(t[3]))
    }
}

fn memory() -> (u32, u32) {
    use windows_sys::Win32::System::SystemInformation::*;
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        ((m.ullTotalPhys >> 20) as u32, (m.ullAvailPhys >> 20) as u32)
    }
}
pub fn total_mb() -> u32 { memory().0 }

pub fn free_disk(path: &Path) -> u64 {
    // The folder may not exist yet; the nearest one above it is on the same drive.
    let path = path.ancestors().find(|p| p.exists()).unwrap_or(path);
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut());
    }
    free
}

pub fn about(home: &Path) -> Value {
    let (total, free) = memory();
    // Connecting a UDP socket sends nothing; it only shows which address Windows would use.
    let lan = UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("192.0.2.1:9")?; s.local_addr() }).map(|a| a.ip().to_string()).ok();
    json!({
        "version": env!("CARGO_PKG_VERSION"), "home": home, "totalMb": total, "freeMb": free,
        "freeDisk": free_disk(home), "lanIp": lan,
        "suggestedMb": (total / 4 / 512 * 512).clamp(1024, 4096),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_are_removed() { assert_eq!(clean("\u{1b}[32;1mHi\u{1b}[m there\r\n"), "Hi there") }
}
