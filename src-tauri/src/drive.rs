//! Copies of backups in the owner's own Google Drive. Kiln asks Google only for files Kiln itself makes there,
//! so it can never see anything else in that Drive.
use crate::{backup, catalog::{From, Kind}, people, run::{Engine, NewServer}, sources, store::{self, check_file, now, write_safely, Server}, Res, Say};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{HashMap, VecDeque}, fs, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Condvar, Mutex}, thread, time::{Duration, Instant}};

pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    email: String,
    /// Google's key for this app, locked with the Windows account.
    key: String,
    auto: bool,
    /// Automatic copies kept for each server.
    keep: u32,
    /// Megabytes a second, or 0 for as fast as it goes.
    limit: u32,
    /// Servers that stay off Drive.
    off: Vec<String>,
    /// Backups already up there, by server.
    sent: HashMap<String, Vec<String>>,
    since: u64,
    error: String,
}
impl Default for Settings { fn default() -> Self { Settings { email: String::new(), key: String::new(), auto: true, keep: 5, limit: 0, off: vec![], sent: HashMap::new(), since: 0, error: String::new() } } }

#[derive(Clone, Serialize)]
struct Work { id: String, name: String, file: String, done: u64, total: u64, down: bool }
struct Ticket { code: String, next: u64, every: u64, made: u64 }
/// Where Google is. Tests stand in for it.
#[derive(Clone)]
pub struct Places { pub auth: String, pub api: String, pub agent: ureq::Agent }

pub struct Drive {
    file: PathBuf, s: Mutex<Settings>, access: Mutex<(String, u64)>, ticket: Mutex<Option<Ticket>>, work: Mutex<Option<Work>>, line: Mutex<VecDeque<(String, String)>>,
    bell: Condvar, halt: AtomicBool, one: Mutex<()>, pub places: Places,
}

fn agent(https: bool) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder().user_agent(concat!("Kiln/", env!("CARGO_PKG_VERSION"), " (Minecraft server manager)")).https_only(https).max_redirects(0).http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(120)))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()).build().new_agent()
}
impl Places { pub fn local(base: &str) -> Places { Places { auth: base.into(), api: base.into(), agent: agent(false) } } }

/// Year, month and day, and the clock, for Google. Always UTC.
fn stamp(t: u64) -> String {
    let (d, s) = ((t / 86400) as i64 + 719468, t % 86400);
    let era = d / 146097; let doe = d - era * 146097; let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", yoe + era * 400 + (month <= 2) as i64, s / 3600, s / 60 % 60, s % 60)
}
fn quote(s: &str) -> String { s.replace('\\', "\\\\").replace('\'', "\\'") }
fn md5(path: &Path) -> Res<String> {
    use sha1::Digest;
    let mut m = md5::Md5::new();
    std::io::copy(&mut fs::File::open(path).say("Could not read the backup")?, &mut m).say("Could not read the backup")?;
    Ok(m.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn why(code: u16, v: &Value) -> String {
    let r = v["error"]["errors"][0]["reason"].as_str().or(v["error"]["status"].as_str()).unwrap_or("");
    match (code, r) {
        (_, "storageQuotaExceeded") => "Your Google Drive is full. Make some room there, or keep fewer copies.".into(),
        (_, "accessNotConfigured" | "SERVICE_DISABLED") => "Google Drive is not switched on for this copy of Kiln.".into(),
        (404, _) => "That copy is no longer in your Google Drive.".into(),
        (401, _) => "Google signed Kiln out. Connect Google Drive again.".into(),
        (429, _) | (403, "userRateLimitExceeded" | "rateLimitExceeded") => "Google asked Kiln to slow down. It tries again in a few minutes.".into(),
        _ => format!("Google Drive answered with an error ({code}). Kiln tries again later."),
    }
}

impl Drive {
    pub fn open(home: &Path) -> Drive {
        let file = home.join("drive.json");
        let s = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Drive { file, s: Mutex::new(s), access: Default::default(), ticket: Default::default(), work: Default::default(), line: Default::default(), bell: Condvar::new(), halt: AtomicBool::new(false), one: Mutex::new(()),
            places: Places { auth: "https://oauth2.googleapis.com".into(), api: "https://www.googleapis.com".into(), agent: agent(true) } }
    }
    fn change(&self, f: impl FnOnce(&mut Settings)) -> Res<()> {
        let mut s = self.s.lock().unwrap();
        f(&mut s);
        if let Some(d) = self.file.parent() { let _ = fs::create_dir_all(d); }
        write_safely(&self.file, &serde_json::to_vec_pretty(&*s).say("Could not save")?)
    }
    pub fn connected(&self) -> bool { !self.s.lock().unwrap().key.is_empty() }
    pub fn busy(&self) -> bool { self.work.lock().unwrap().is_some() || !self.line.lock().unwrap().is_empty() }

    // ---- signing in -----------------------------------------------------------

    fn form(&self, path: &str, form: &[(&str, &str)]) -> Res<Value> {
        self.places.agent.post(format!("{}{path}", self.places.auth)).send_form(form.iter().copied()).say("Could not reach Google")?.body_mut().with_config().limit(1 << 20).read_json().say("Google's answer could not be read")
    }
    pub fn start(&self, client: Option<(String, String)>) -> Res<Value> {
        let (id, _) = client.ok_or("This copy of Kiln has no Google sign-in.")?;
        let v = self.form("/device/code", &[("client_id", &id), ("scope", &format!("openid email {SCOPE}"))])?;
        let (Some(code), Some(user)) = (v["device_code"].as_str(), v["user_code"].as_str()) else { return Err("Google would not start a sign-in. Try again later.".into()) };
        let every = v["interval"].as_u64().unwrap_or(5).clamp(1, 30);
        *self.ticket.lock().unwrap() = Some(Ticket { code: code.into(), next: now() + every, every, made: now() });
        Ok(json!({ "code": user, "every": every }))
    }
    pub fn poll(&self, client: Option<(String, String)>) -> Res<Value> {
        let (id, secret) = client.ok_or("This copy of Kiln has no Google sign-in.")?;
        let code = {
            let mut t = self.ticket.lock().unwrap();
            let k = t.as_mut().filter(|k| now().saturating_sub(k.made) < 900).ok_or("That took too long. Start again.")?;
            if now() < k.next { return Ok(json!({ "wait": true })) }
            k.next = now() + k.every;
            k.code.clone()
        };
        let v = self.form("/token", &[("client_id", &id), ("client_secret", &secret), ("device_code", &code), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")])?;
        match v["error"].as_str() {
            Some("authorization_pending") => return Ok(json!({ "wait": true })),
            Some("slow_down") => { if let Some(k) = self.ticket.lock().unwrap().as_mut() { k.every += 5; k.next = now() + k.every } return Ok(json!({ "wait": true })) }
            e => { if self.ticket.lock().unwrap().take().is_none() { return Err("That took too long. Start again.".into()) }
                match e { Some("access_denied") => return Err("Google Drive was not connected.".into()), Some(_) => return Err("Google did not accept the sign-in. Start again.".into()), None => {} } }
        }
        // Google lets people untick single permissions.
        if !v["scope"].as_str().unwrap_or("").split(' ').any(|s| s == SCOPE) { return Err("Google Drive was left unticked, so Kiln cannot save there. Connect again and leave it ticked.".into()) }
        let who = people::read_token(v["id_token"].as_str().unwrap_or(""), &id, now())?;
        let key = store::seal(v["refresh_token"].as_str().ok_or("Google's answer could not be read. Try again.")?)?;
        *self.access.lock().unwrap() = (v["access_token"].as_str().unwrap_or("").into(), now() + v["expires_in"].as_u64().unwrap_or(0).saturating_sub(120));
        self.change(|s| { if s.email != who.email { s.sent.clear() } s.email = who.email; s.key = key; s.since = now(); s.error.clear() })?;
        self.halt.store(false, SeqCst);
        self.bell.notify_all();
        Ok(json!({ "wait": false }))
    }
    /// Forget the key, and tell Google it is no longer good. What is in Drive stays there.
    pub fn leave(&self) -> Res<()> {
        self.halt.store(true, SeqCst);
        let key = self.s.lock().unwrap().key.clone();
        self.change(|s| { s.key.clear(); s.email.clear(); s.error.clear() })?;
        *self.access.lock().unwrap() = Default::default();
        self.line.lock().unwrap().clear();
        if let Ok(k) = store::unseal(&key) { let _ = self.form("/revoke", &[("token", &k)]); }
        Ok(())
    }
    fn token(&self, client: Option<(String, String)>) -> Res<String> {
        { let a = self.access.lock().unwrap(); if now() < a.1 { return Ok(a.0.clone()) } }
        let (id, secret) = client.ok_or("This copy of Kiln has no Google sign-in.")?;
        let key = self.s.lock().unwrap().key.clone();
        if key.is_empty() { return Err("Connect Google Drive first.".into()) }
        let v = self.form("/token", &[("client_id", &id), ("client_secret", &secret), ("refresh_token", &store::unseal(&key)?), ("grant_type", "refresh_token")])?;
        let Some(t) = v["access_token"].as_str() else {
            if v["error"] == "invalid_grant" { let _ = self.change(|s| { s.key.clear() }); }
            return Err(if v["error"] == "invalid_grant" { "Google signed Kiln out. Connect Google Drive again.".into() } else { "Google did not answer as expected. Kiln tries again later.".into() })
        };
        *self.access.lock().unwrap() = (t.into(), now() + v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(120));
        Ok(t.into())
    }

    // ---- talking to Drive ---------------------------------------------------------

    fn ask(&self, e: &Engine, method: &str, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Res<Value> {
        for again in [false, true] {
            let auth = format!("Bearer {}", self.token(e.people.client())?);
            let url = format!("{}{path}", self.places.api);
            let r = match body.clone() {
                Some(b) => { let r = if method == "PATCH" { self.places.agent.patch(&url) } else { self.places.agent.post(&url) }; query.iter().fold(r, |r, (k, v)| r.query(*k, *v)).header("authorization", &auth).send_json(b) }
                None => { let r = if method == "DELETE" { self.places.agent.delete(&url) } else { self.places.agent.get(&url) }; query.iter().fold(r, |r, (k, v)| r.query(*k, *v)).header("authorization", &auth).call() }
            };
            let mut r = r.say("Could not reach Google Drive")?;
            let code = r.status().as_u16();
            if code == 401 && !again { *self.access.lock().unwrap() = Default::default(); continue }
            let text = r.body_mut().with_config().limit(32 << 20).read_to_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            return if (200..300).contains(&code) { Ok(v) } else { Err(why(code, &v)) }
        }
        unreachable!()
    }
    fn find(&self, e: &Engine, q: &str) -> Res<Vec<Value>> {
        let (mut all, mut page) = (vec![], String::new());
        loop {
            let mut query = vec![("q", q), ("pageSize", "1000"), ("spaces", "drive"), ("fields", "nextPageToken,files(id,name,size,parents,appProperties)")];
            if !page.is_empty() { query.push(("pageToken", &page)) }
            let v = self.ask(e, "GET", "/drive/v3/files", &query, None)?;
            all.extend(v["files"].as_array().cloned().unwrap_or_default());
            match v["nextPageToken"].as_str() { Some(p) if !p.is_empty() && all.len() < 20000 => page = p.into(), _ => return Ok(all) }
        }
    }
    fn folder(&self, e: &Engine, name: &str, parent: Option<&str>, props: Value, q: &str) -> Res<Value> {
        if let Some(f) = self.find(e, &format!("trashed=false and mimeType='application/vnd.google-apps.folder' and {q}"))?.into_iter().next() { return Ok(f) }
        let mut b = json!({ "name": name, "mimeType": "application/vnd.google-apps.folder", "appProperties": props });
        if let Some(p) = parent { b["parents"] = json!([p]) }
        self.ask(e, "POST", "/drive/v3/files", &[("fields", "id,name,appProperties")], Some(b))
    }
    fn home(&self, e: &Engine, s: &Server) -> Res<String> {
        let root = self.folder(e, "Kiln backups", None, json!({ "kiln": "root" }), "appProperties has { key='kiln' and value='root' }")?;
        let props = json!({ "kiln": "server", "server": s.id, "born": s.created.to_string(), "kind": s.kind, "version": s.version, "memory": s.memory_mb.to_string() });
        let f = self.folder(e, &s.name, root["id"].as_str(), props.clone(), &format!("appProperties has {{ key='server' and value='{}' }} and appProperties has {{ key='born' and value='{}' }}", quote(&s.id), s.created))?;
        let id = f["id"].as_str().ok_or("Google's answer could not be read")?.to_string();
        // Keep up with a new name or version, so it can be made again on another PC.
        if f["name"] != s.name.as_str() || f["appProperties"]["version"] != s.version.as_str() || f["appProperties"]["kind"] != props["kind"] { self.ask(e, "PATCH", &format!("/drive/v3/files/{id}"), &[], Some(json!({ "name": s.name, "appProperties": props })))?; }
        Ok(id)
    }

    /// Send one file in pieces. A dropped connection carries on where Google says it got to.
    fn send(&self, e: &Engine, path: &Path, meta: Value, step: &dyn Fn(u64)) -> Res<Value> {
        let total = fs::metadata(path).say("Could not read the backup")?.len();
        let auth = format!("Bearer {}", self.token(e.people.client())?);
        let mut r = self.places.agent.post(format!("{}/upload/drive/v3/files", self.places.api)).query("uploadType", "resumable").query("fields", "id,size,md5Checksum").header("authorization", &auth).header("x-upload-content-length", total.to_string()).send_json(meta).say("Could not reach Google Drive")?;
        let code = r.status().as_u16();
        let Some(to) = r.headers().get("location").and_then(|l| l.to_str().ok()).map(String::from).filter(|_| code == 200) else { return Err(why(code, &r.body_mut().read_json().unwrap_or(Value::Null))) };
        let mut f = fs::File::open(path).say("Could not read the backup")?;
        let (mut at, mut fails, began, mut sent) = (0u64, 0u32, Instant::now(), 0u64);
        loop {
            if self.halt.load(SeqCst) { return Err("Stopped.".into()) }
            let limit = self.s.lock().unwrap().limit as u64;
            let piece = if limit > 0 { 512 << 10 } else { 8 << 20 };
            let n = (total - at).min(piece) as usize;
            let mut buf = vec![0; n];
            f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut buf)).say("Could not read the backup")?;
            let range = if total == 0 { "bytes */0".into() } else { format!("bytes {at}-{}/{total}", at + n as u64 - 1) };
            let r = self.places.agent.put(&to).header("content-range", &range).send(&buf[..]);
            match r {
                Ok(mut r) if [200, 201].contains(&r.status().as_u16()) => { step(total); return r.body_mut().read_json().say("Google's answer could not be read") }
                Ok(r) if r.status().as_u16() == 308 => { at = got(&r); fails = 0; }
                Ok(mut r) if r.status().as_u16() < 500 && r.status().as_u16() != 429 => return Err(why(r.status().as_u16(), &r.body_mut().read_json().unwrap_or(Value::Null))),
                _ => {
                    fails += 1;
                    if fails > 6 { return Err("The connection to Google Drive keeps dropping. Kiln tries again later.".into()) }
                    thread::sleep(Duration::from_millis(500 << fails.min(6)));
                    if let Ok(mut r) = self.places.agent.put(&to).header("content-range", format!("bytes */{total}")).send_empty() {
                        match r.status().as_u16() { 308 => at = got(&r), 200 | 201 => return r.body_mut().read_json().say("Google's answer could not be read"), _ => {} }
                    }
                }
            }
            step(at); sent += n as u64;
            if limit > 0 { let due = sent as f64 / (limit << 20) as f64; let real = began.elapsed().as_secs_f64(); if due > real { thread::sleep(Duration::from_secs_f64((due - real).min(5.0))) } }
        }
    }
    fn fetch(&self, e: &Engine, id: &str, to: &Path, step: &dyn Fn(u64)) -> Res<()> {
        clean_id(id)?;
        let info = self.ask(e, "GET", &format!("/drive/v3/files/{id}"), &[("fields", "md5Checksum,size")], None)?;
        let auth = format!("Bearer {}", self.token(e.people.client())?);
        let part = to.with_extension("part");
        let res = (|| {
            let r = self.places.agent.get(format!("{}/drive/v3/files/{id}", self.places.api)).query("alt", "media").header("authorization", &auth).call().say("Could not reach Google Drive")?;
            if r.status().as_u16() != 200 { return Err(why(r.status().as_u16(), &Value::Null)) }
            let (mut from, mut f, mut buf, mut done) = (r.into_body().into_reader(), fs::File::create(&part).say("Could not save the copy")?, vec![0; 256 << 10], 0u64);
            loop { let n = from.read(&mut buf).say("The download was interrupted")?; if n == 0 { break } f.write_all(&buf[..n]).say("Could not save the copy")?; done += n as u64; step(done); }
            drop(f);
            if info["md5Checksum"].as_str() != Some(md5(&part)?.as_str()) { return Err("The copy did not arrive whole. Try again.".into()) }
            sources::rename(&part, to).say("Could not save the copy")
        })();
        if res.is_err() { let _ = fs::remove_file(&part); }
        res
    }

    // ---- what the screen asks for ----------------------------------------------------

    pub fn view(&self, e: &Engine) -> Value {
        let s = self.s.lock().unwrap();
        json!({ "available": e.people.has_google(), "email": s.email, "on": !s.key.is_empty(), "auto": s.auto, "keep": s.keep, "limit": s.limit, "off": s.off, "error": s.error, "work": *self.work.lock().unwrap(), "waiting": self.line.lock().unwrap().iter().map(|j| json!({ "id": j.0, "file": j.1 })).collect::<Vec<_>>(), "sent": s.sent })
    }
    pub fn choose(&self, auto: bool, keep: u32, limit: u32, off: Vec<String>) -> Res<()> {
        self.change(|s| { s.auto = auto; s.keep = keep.clamp(1, 50); s.limit = limit.min(100); s.off = off })?;
        self.bell.notify_all();
        Ok(())
    }
    pub fn space(&self, e: &Engine) -> Res<Value> {
        let v = self.ask(e, "GET", "/drive/v3/about", &[("fields", "storageQuota(limit,usage)")], None)?;
        let n = |k: &str| v["storageQuota"][k].as_str().and_then(|x| x.parse::<u64>().ok());
        Ok(json!({ "used": n("usage"), "total": n("limit") }))
    }
    /// Every server with copies in Drive, also ones that are not on this PC.
    pub fn all(&self, e: &Engine) -> Res<Value> {
        let files = self.find(e, "trashed=false and (appProperties has { key='kiln' and value='server' } or appProperties has { key='kiln' and value='backup' })")?;
        let here = e.store.list();
        let p = |f: &Value, k: &str| f["appProperties"][k].as_str().unwrap_or("").to_string();
        let mut out: Vec<Value> = files.iter().filter(|f| p(f, "kiln") == "server").map(|d| {
            let mine = here.iter().find(|s| s.id == p(d, "server") && s.created.to_string() == p(d, "born"));
            let mut copies: Vec<Value> = files.iter().filter(|f| p(f, "kiln") == "backup" && f["parents"][0] == d["id"]).map(|f| json!({ "id": f["id"], "at": p(f, "at").parse::<u64>().unwrap_or(0), "size": f["size"].as_str().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0), "auto": p(f, "auto") == "1", "file": p(f, "file") })).collect();
            copies.sort_by_key(|c| std::cmp::Reverse(c["at"].as_u64()));
            json!({ "folder": d["id"], "name": d["name"], "kind": p(d, "kind"), "version": p(d, "version"), "here": mine.map(|s| s.id.clone()), "copies": copies })
        }).collect();
        out.retain(|s| s["here"].is_string() || !s["copies"].as_array().unwrap().is_empty());
        Ok(json!(out))
    }
    pub fn drop_copy(&self, e: &Engine, id: &str, back: bool) -> Res<()> { clean_id(id)?; self.ask(e, "PATCH", &format!("/drive/v3/files/{id}"), &[], Some(json!({ "trashed": !back }))).map(|_| ()) }
    /// Send this backup now, whatever the switches say.
    pub fn push(&self, e: &Engine, id: &str, file: &str) -> Res<()> {
        check_file(file)?; e.store.get(id)?;
        if !self.connected() { return Err("Connect Google Drive first.".into()) }
        if !e.store.backups(id).join(file).is_file() { return Err("That backup is gone.".into()) }
        let mut l = self.line.lock().unwrap();
        if !l.iter().any(|j| j.0 == id && j.1 == file) { l.push_back((id.into(), file.into())) }
        drop(l); self.halt.store(false, SeqCst); self.bell.notify_all(); tell(e);
        Ok(())
    }
    /// Stop what is going up. Automatic copies are tried again later.
    pub fn stop(&self, e: &Engine) { self.halt.store(true, SeqCst); self.line.lock().unwrap().clear(); tell(e); }
    /// A backup was just made.
    pub fn nudge(&self) { self.bell.notify_all() }

    fn working<'a>(&'a self, e: &'a Engine, id: &str, name: &str, file: &str, total: u64, down: bool) -> impl Fn(u64) + 'a {
        *self.work.lock().unwrap() = Some(Work { id: id.into(), name: name.into(), file: file.into(), done: 0, total, down });
        tell(e);
        let last = Mutex::new(Instant::now());
        move |n| {
            if let Some(w) = self.work.lock().unwrap().as_mut() { w.done = n }
            let mut l = last.lock().unwrap();
            if l.elapsed() > Duration::from_millis(250) || n == total { *l = Instant::now(); tell(e) }
        }
    }

    /// Put one backup in Drive, check it arrived whole, and tidy up old automatic copies.
    pub fn upload(&self, e: &Engine, id: &str, file: &str) -> Res<()> {
        let _one = self.one.lock().unwrap();
        let s = e.store.get(id)?;
        let path = e.store.backups(id).join(file);
        let m = fs::metadata(&path).map_err(|_| "That backup is gone.".to_string())?;
        let at = backup::modified(&m);
        let r = (|| {
            let step = self.working(e, id, &s.name, file, m.len(), false);
            let home = self.home(e, &s)?;
            // It may be there already, from before Kiln was put back on this PC.
            if self.find(e, &format!("trashed=false and '{home}' in parents and appProperties has {{ key='file' and value='{}' }}", quote(file)))?.is_empty() {
                let sum = md5(&path)?;
                let v = self.send(e, &path, json!({ "name": format!("{} {}.zip", s.name, &stamp(at)[..16].replace('T', " ").replace(':', ".")), "parents": [home], "modifiedTime": stamp(at), "appProperties": { "kiln": "backup", "file": file, "at": at.to_string(), "auto": if file.starts_with("auto-") { "1" } else { "0" } } }), &step)?;
                if v["md5Checksum"].as_str() != Some(&sum) { if let Some(x) = v["id"].as_str() { let _ = self.ask(e, "DELETE", &format!("/drive/v3/files/{x}"), &[], None); } return Err("The copy in Google Drive did not match, so Kiln removed it and tries again later.".into()) }
                self.setup(e, &s, &home)?;
            }
            let keep = self.s.lock().unwrap().keep as usize;
            let mut old: Vec<_> = self.find(e, &format!("trashed=false and '{home}' in parents and appProperties has {{ key='auto' and value='1' }}"))?;
            old.sort_by_key(|f| std::cmp::Reverse(f["appProperties"]["at"].as_str().and_then(|x| x.parse::<u64>().ok())));
            for f in old.iter().skip(keep) { if let Some(x) = f["id"].as_str() { self.ask(e, "DELETE", &format!("/drive/v3/files/{x}"), &[], None)?; } }
            self.change(|s| { let v = s.sent.entry(id.into()).or_default(); if !v.iter().any(|f| f == file) { v.push(file.into()) } let extra = v.len().saturating_sub(200); v.drain(..extra); s.error.clear() })
        })();
        *self.work.lock().unwrap() = None;
        tell(e);
        r
    }
    /// Mods, plugins and their settings, so the whole server can be made again elsewhere. Only the newest is kept.
    fn setup(&self, e: &Engine, s: &Server, home: &str) -> Res<()> {
        let dir = e.store.dir(&s.id);
        let list = belongings(&dir);
        let mut h = <sha1::Sha1 as sha1::Digest>::new();
        for (rel, size, at) in &list { sha1::Digest::update(&mut h, format!("{rel}\n{size}\n{at}\n")) }
        let hash: String = sha1::Digest::finalize(h).iter().map(|b| format!("{b:02x}")).collect();
        let old = self.find(e, &format!("trashed=false and '{home}' in parents and appProperties has {{ key='kiln' and value='setup' }}"))?;
        if list.is_empty() || old.iter().any(|f| f["appProperties"]["hash"] == hash.as_str()) { return Ok(()) }
        let tmp = e.store.backups(&s.id).join("setup.tmp");
        let r = (|| {
            let mut z = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(&tmp).say("Could not pack the settings")?));
            let opt = zip::write::SimpleFileOptions::default().compression_level(Some(3)).large_file(true);
            for (rel, _, _) in &list { let Ok(mut f) = fs::File::open(dir.join(rel)) else { continue }; z.start_file(rel.as_str(), opt).say("Could not pack the settings")?; std::io::copy(&mut f, &mut z).say("Could not pack the settings")?; }
            z.finish().say("Could not pack the settings")?.flush().say("Could not pack the settings")?;
            let sum = md5(&tmp)?;
            let v = self.send(e, &tmp, json!({ "name": "Mods, plugins and settings.zip", "parents": [home], "appProperties": { "kiln": "setup", "hash": hash } }), &|_| {})?;
            if v["md5Checksum"].as_str() != Some(&sum) { return Err("The copy in Google Drive did not match. Kiln tries again later.".to_string()) }
            for f in &old { if let Some(x) = f["id"].as_str() { let _ = self.ask(e, "DELETE", &format!("/drive/v3/files/{x}"), &[], None); } }
            Ok(())
        })();
        let _ = fs::remove_file(&tmp);
        r
    }

    /// Fetch a copy into this server's backups, unless it is still there.
    fn bring(&self, e: &Engine, id: &str, copy: &str) -> Res<String> {
        clean_id(copy)?;
        let s = e.store.get(id)?;
        let info = self.ask(e, "GET", &format!("/drive/v3/files/{copy}"), &[("fields", "size,appProperties")], None)?;
        let (size, dir) = (info["size"].as_str().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0), e.store.backups(id));
        let was = info["appProperties"]["file"].as_str().unwrap_or("");
        if check_file(was).is_ok() && fs::metadata(dir.join(was)).is_ok_and(|m| m.len() == size) { return Ok(was.into()) }
        if crate::run::free_disk(&e.store.home) < size + (1 << 30) { return Err("There is not enough free space on this PC for that copy.".into()) }
        fs::create_dir_all(&dir).say("Could not make the backup folder")?;
        let name = format!("cloud-{}.zip", info["appProperties"]["at"].as_str().and_then(|x| x.parse::<u64>().ok()).unwrap_or(now()));
        let _one = self.one.lock().unwrap();
        let r = { let step = self.working(e, id, &s.name, &name, size, true); self.fetch(e, copy, &dir.join(&name), &step) };
        *self.work.lock().unwrap() = None; tell(e);
        r.map(|_| name)
    }
    /// Go back to a copy in Drive. The world that is there now is backed up first.
    pub fn restore(&self, e: &Engine, id: &str, copy: &str) -> Res<()> {
        e.must_be_stopped(id)?;
        let f = self.bring(e, id, copy)?;
        backup::restore(e, id, &f)
    }
    /// Make a server again from Drive, on a PC that does not have it.
    pub fn revive(&self, e: &Engine, folder: &str, copy: &str) -> Res<Value> {
        clean_id(folder)?;
        let d = self.ask(e, "GET", &format!("/drive/v3/files/{folder}"), &[("fields", "id,name,appProperties")], None)?;
        let p = |k: &str| d["appProperties"][k].as_str().unwrap_or("").to_string();
        let kind = Kind::find(&p("kind")).ok_or("This Kiln doesn't know that kind of server. Update Kiln first.")?;
        if kind.egg().from == From::Own { return Err("That server ran on a file of your own. Make a server from that file first, then go back to this copy in its Backups tab.".into()) }
        let most = crate::run::total_mb() / 2;
        let made = e.create(NewServer { name: d["name"].as_str().unwrap_or("My server").chars().take(40).collect(), kind: p("kind"), version: p("version"), memory_mb: p("memory").parse::<u32>().unwrap_or(2048).min(most).max(1024), ..Default::default() })?;
        let id = made["id"].as_str().unwrap_or("").to_string();
        let r = (|| {
            if let Some(x) = self.find(e, &format!("trashed=false and '{folder}' in parents and appProperties has {{ key='kiln' and value='setup' }}"))?.first().and_then(|f| f["id"].as_str().map(String::from)) {
                let (tmp, dir) = (e.store.backups(&id).join("setup.zip"), e.store.dir(&id));
                fs::create_dir_all(e.store.backups(&id)).say("Could not make the backup folder")?;
                let r = self.fetch(e, &x, &tmp, &|_| {}).and_then(|_| safe_setup(&tmp)).and_then(|_| sources::unzip(&tmp, &dir, false));
                let _ = fs::remove_file(&tmp);
                r?;
                store::write_props(&dir, &[("server-port".into(), e.store.get(&id)?.port.to_string())])?;
            }
            let f = self.bring(e, &id, copy)?;
            backup::restore(e, &id, &f)
        })();
        // Keep what was made: the copy is safe in Drive, and going back can be tried again from Backups.
        r.map_err(|x| format!("{} was made, but its world is not in yet. Open its Backups tab and try the copy again. ({x})", d["name"].as_str().unwrap_or("The server")))?;
        let s = e.store.get(&id)?;
        let _ = self.ask(e, "PATCH", &format!("/drive/v3/files/{folder}"), &[], Some(json!({ "appProperties": { "server": s.id, "born": s.created.to_string() } })));
        Ok(e.view(&s))
    }

    /// The newest backup of each server that belongs in Drive and is not there yet.
    fn due(&self, e: &Engine) -> Vec<(String, String)> {
        let s = self.s.lock().unwrap().clone();
        if s.key.is_empty() || !s.auto { return vec![] }
        e.store.list().iter().filter(|v| !s.off.contains(&v.id)).filter_map(|v| {
            let f = backup::list(e, &v.id).ok()?.into_iter().find(|b| b["beforeRestore"] == false && !b["file"].as_str().unwrap_or("").starts_with("cloud-"))?["file"].as_str()?.to_string();
            (!s.sent.get(&v.id).is_some_and(|x| x.contains(&f))).then_some((v.id.clone(), f))
        }).collect()
    }
    /// One round of sending. Gives the seconds to wait before the next.
    pub fn round(&self, e: &Engine) -> u64 {
        if !self.connected() { return 600 }
        self.halt.store(false, SeqCst);
        for (id, f) in self.due(e) { let mut l = self.line.lock().unwrap(); if !l.iter().any(|j| j.0 == id && j.1 == f) { l.push_back((id, f)) } }
        loop {
            let Some((id, f)) = self.line.lock().unwrap().pop_front() else { return 600 };
            match self.upload(e, &id, &f) {
                Ok(()) => { let name = e.store.get(&id).map(|s| s.name).unwrap_or_default(); e.feed.add(&id, &name, "cloud", ""); e.emit("feed", json!({})); e.emit("tell", json!({ "kind": "backups", "id": id, "title": format!("{name} is safe in Google Drive"), "text": "The newest backup was copied and checked." })) }
                Err(x) if x == "Stopped." => return 900,
                Err(x) => {
                    let _ = self.change(|s| s.error = x.clone()); tell(e);
                    e.emit("tell", json!({ "kind": "backups", "id": id, "title": "A copy did not reach Google Drive", "text": x }));
                    self.line.lock().unwrap().clear();
                    return 600;
                }
            }
        }
    }
    /// Runs for the life of the app.
    pub fn watch(e: Arc<Engine>) {
        thread::sleep(Duration::from_secs(12));
        let d = &e.drive;
        loop {
            let t = d.round(&e);
            let l = d.line.lock().unwrap();
            if l.is_empty() { drop(d.bell.wait_timeout(l, Duration::from_secs(t))); }
        }
    }
}
fn got(r: &ureq::http::Response<ureq::Body>) -> u64 { r.headers().get("range").and_then(|x| x.to_str().ok()).and_then(|x| x.rsplit('-').next()).and_then(|x| x.parse::<u64>().ok()).map(|x| x + 1).unwrap_or(0) }
fn clean_id(id: &str) -> Res<()> { if !id.is_empty() && id.len() < 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) { Ok(()) } else { Err("That copy is no longer in your Google Drive.".into()) } }
pub fn tell(e: &Engine) { e.emit("drive", e.drive.view(e)) }

const SKIP: [&str; 9] = ["cache", ".cache", "logs", "tiles", "libraries", "versions", "web", "crash-reports", "bstats"];
/// Everything that makes a server itself, apart from its world and what can be downloaded again.
fn belongings(dir: &Path) -> Vec<(String, u64, u64)> {
    let mut out = vec![];
    let mut todo: Vec<PathBuf> = ["plugins", "mods", "config", "defaultconfigs", "kubejs"].iter().map(|d| dir.join(d)).filter(|d| d.is_dir()).collect();
    let mut add = |p: &Path, m: &fs::Metadata| if m.len() < 200 << 20 { out.push((p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/"), m.len(), backup::modified(m))) };
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_lowercase();
        // kiln.json holds keys that only work on this PC, and eula.txt is for each person to agree to.
        if n.starts_with('.') || n.starts_with("kiln") || ["eula.txt", "usercache.json"].contains(&n.as_str()) { continue }
        if let Ok(m) = f.metadata() { if m.is_file() && [".properties", ".json", ".yml", ".yaml", ".toml"].iter().any(|x| n.ends_with(x)) { add(&f.path(), &m) } }
    }
    while let Some(d) = todo.pop() {
        for f in fs::read_dir(&d).into_iter().flatten().flatten() {
            let (Ok(t), n) = (f.file_type(), f.file_name().to_string_lossy().to_lowercase()) else { continue };
            if t.is_dir() { if !SKIP.contains(&n.as_str()) { todo.push(f.path()) } } else if t.is_file() { if let Ok(m) = f.metadata() { add(&f.path(), &m) } }
        }
    }
    out.sort();
    out
}
/// What comes back may only hold what `belongings` would have put in.
fn safe_setup(zip: &Path) -> Res<()> {
    let z = zip::ZipArchive::new(fs::File::open(zip).say("Could not open the copy")?).say("The copy is damaged")?;
    let ok = z.file_names().all(|n| { let l = n.to_lowercase(); ["plugins/", "mods/", "config/", "defaultconfigs/", "kubejs/"].iter().any(|d| l.starts_with(d)) || (!l.contains('/') && !l.starts_with("kiln") && l != "eula.txt" && [".properties", ".json", ".yml", ".yaml", ".toml"].iter().any(|x| l.ends_with(x))) });
    if ok { Ok(()) } else { Err("The copy of the settings holds files that do not belong there.".into()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_for_google() { assert_eq!(super::stamp(0), "1970-01-01T00:00:00Z"); assert_eq!(super::stamp(1797918000), "2026-12-22T05:40:00Z"); assert_eq!(super::stamp(1709210096), "2024-02-29T12:34:56Z"); }
}
