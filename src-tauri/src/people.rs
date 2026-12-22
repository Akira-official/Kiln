//! Who may use this PC's servers from elsewhere, and what each of them may do.
//! There is no account server: everything here is one file on this PC. Google only says who someone is,
//! straight to this PC, using the sign-in made for devices without a browser. So it needs no web address
//! of ours, and works even though free links change.
use crate::{phone, run::Engine, sources, store::{now, write_safely}, tunnel::{new_token, same}, Res};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest;
use std::{fs, path::{Path, PathBuf}, sync::Mutex};

pub const RIGHTS: [&str; 5] = ["start", "stop", "players", "console", "commands"];
/// What each role allows. "custom" is whatever was ticked.
fn role(name: &str) -> Option<&'static [&'static str]> {
    Some(match name { "player" => &["start"], "helper" => &["start", "stop", "players", "console"], "manager" => &RIGHTS, _ => return None })
}
const MAX_FRIENDS: usize = 100;
const MAX_ASKS: usize = 20;
const MAX_PHONES: usize = 5;
const FORGOTTEN: u64 = 90 * 86400;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Me { pub name: String, pub email: String, sub: String }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Phone { hash: String, seen: u64 }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub email: String,
    /// Google's own number for them. An address can change hands, this cannot.
    sub: String,
    pub role: String,
    can: Vec<String>,
    pub all: bool,
    pub servers: Vec<String>,
    /// Whether their personal link works. Without it, only Google lets them in.
    pub link: bool,
    key: String,
    phones: Vec<Phone>,
    added: u64,
    seen: u64,
}
impl Friend {
    pub fn may(&self, right: &str) -> bool { match role(&self.role) { Some(r) => r.contains(&right), None => self.can.iter().any(|c| c == right) } }
    pub fn sees(&self, server: &str) -> bool { self.all || self.servers.iter().any(|s| s == server) }
}
/// Someone who signed in with Google but was not invited yet.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Ask { id: String, name: String, email: String, sub: String, time: u64, hash: String }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Deed { time: u64, who: String, what: String, server: String }

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book { me: Me, friends: Vec<Friend>, asks: Vec<Ask>, deeds: Vec<Deed> }

/// A sign-in that is still going on.
struct Ticket { id: String, code: String, me: bool, made: u64, next: u64, every: u64 }

type Post = Box<dyn Fn(&str, &[(&str, &str)]) -> Res<Value> + Send + Sync>;
pub struct People { file: PathBuf, book: Mutex<Book>, tickets: Mutex<Vec<Ticket>>, starts: Mutex<(u64, u32)>, google: Mutex<Option<(String, String)>>,
    /// How to reach Google. Tests answer for it.
    pub post: Post }

/// What a name for a person may look like.
fn check_name(n: &str) -> Res<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 24 || n.chars().any(|c| c.is_control() || "<>\u{202e}\u{202d}\u{200b}".contains(c)) { return Err("Pick a username of 1 to 24 characters.".into()) }
    Ok(n.into())
}
fn check_email(m: &str) -> Res<String> {
    let m = m.trim().to_lowercase();
    if m.is_empty() { return Ok(m) }
    let good = m.len() <= 254 && m.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.contains('@')) && !m.contains(|c: char| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c));
    if good { Ok(m) } else { Err("That email address does not look right.".into()) }
}
/// Phones' keys are kept only as fingerprints, so this file alone lets no one in through Google.
fn hash(key: &str) -> String { sha2::Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }

/// Built into official copies. Anyone building their own puts theirs in google.json in Kiln's folder.
fn google(home: &Path) -> Option<(String, String)> {
    let own = fs::read(home.join("google.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let pick = |k: &str, built: Option<&str>| own.as_ref().and_then(|o| o[k].as_str().map(String::from)).or(built.map(String::from)).filter(|x| !x.is_empty());
    Some((pick("clientId", option_env!("KILN_GOOGLE_ID"))?, pick("clientSecret", option_env!("KILN_GOOGLE_SECRET"))?))
}

pub(crate) struct Person { sub: String, pub email: String, name: String }
/// The part of Google's answer that says who it is. It came from Google itself over TLS, so its signature adds nothing;
/// whom it was made for and when it ends still have to be right.
pub(crate) fn read_token(token: &str, client: &str, now: u64) -> Res<Person> {
    let bad = "Google's answer could not be read. Try again.";
    let v: Value = token.split('.').nth(1).and_then(unbase64).and_then(|b| serde_json::from_slice(&b).ok()).ok_or(bad)?;
    let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if !["https://accounts.google.com", "accounts.google.com"].contains(&t("iss").as_str()) || t("aud") != client || v["exp"].as_u64().unwrap_or(0) <= now || t("sub").is_empty() { return Err(bad.into()) }
    if v["email_verified"] != true { return Err("Google has not confirmed that account's email address yet.".into()) }
    let name: String = t("name").chars().filter(|c| !c.is_control() && !"<>".contains(*c)).take(24).collect();
    let email = check_email(&t("email"))?;
    if email.is_empty() { return Err(bad.into()) }
    Ok(Person { sub: t("sub"), name: check_name(&name).unwrap_or_else(|_| "Player".into()), email })
}
pub(crate) fn unbase64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let n = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'-' | b'+' => 62, b'_' | b'/' => 63, _ => return None };
        acc = acc << 6 | n as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1 }
    }
    Some(out)
}

/// Whoever is behind a request.
pub enum Who { Owner, Friend(Box<Friend>), Waiting }
impl Who {
    pub fn may(&self, right: &str, server: &str) -> bool { match self { Who::Owner => true, Who::Friend(f) => f.sees(server) && f.may(right), Who::Waiting => false } }
    pub fn sees(&self, server: &str) -> bool { match self { Who::Owner => true, Who::Friend(f) => f.sees(server), Who::Waiting => false } }
}

/// How the app describes a friend it wants saved.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Spec { pub id: String, pub name: String, pub email: String, pub role: String, pub can: Vec<String>, pub all: bool, pub servers: Vec<String>, pub link: bool }

impl People {
    pub fn open(home: &Path) -> People {
        let file = home.join("people.json");
        let book = fs::read(&file).ok().and_then(|b| match serde_json::from_slice(&b) {
            Ok(b) => Some(b),
            // Never write over a list that could not be read.
            Err(_) => { let _ = fs::rename(&file, home.join("people.damaged.json")); None }
        }).unwrap_or_default();
        People { file, book: Mutex::new(book), tickets: Default::default(), starts: Default::default(), google: Mutex::new(google(home)), post: Box::new(sources::post_form) }
    }
    fn save(&self, b: &Book) -> Res<()> {
        if let Some(d) = self.file.parent() { let _ = fs::create_dir_all(d); }
        write_safely(&self.file, &serde_json::to_vec_pretty(b).map_err(|x| x.to_string())?)
    }
    pub fn client(&self) -> Option<(String, String)> { self.google.lock().unwrap().clone() }
    pub fn has_google(&self) -> bool { self.google.lock().unwrap().is_some() }
    pub fn host_name(&self) -> String { self.book.lock().unwrap().me.name.clone() }

    /// Everything but a fingerprint match is compared without giving away how close it was.
    pub fn who(&self, key: &str) -> Option<Who> {
        if key.len() != 24 { return None }
        let (mut b, t, mine) = (self.book.lock().unwrap(), now(), hash(key));
        let mut found = None;
        for f in b.friends.iter_mut() {
            let phone = f.phones.iter_mut().find(|p| same(&p.hash, &mine) && t.saturating_sub(p.seen) < FORGOTTEN);
            if phone.is_none() && !(f.link && same(&f.key, key)) { continue }
            let stale = t.saturating_sub(f.seen) > 300;
            if stale { if let Some(p) = phone { p.seen = t } f.seen = t }
            found = Some((f.clone(), stale));
            break;
        }
        if let Some((f, stale)) = found { if stale { let _ = self.save(&b); } return Some(Who::Friend(Box::new(f))) }
        b.asks.iter().any(|a| same(&a.hash, &mine)).then_some(Who::Waiting)
    }

    pub fn note(&self, who: &str, what: &str, server: &str) {
        let mut b = self.book.lock().unwrap();
        b.deeds.push(Deed { time: now(), who: who.into(), what: what.chars().take(120).collect(), server: server.into() });
        let extra = b.deeds.len().saturating_sub(200);
        b.deeds.drain(..extra);
        let _ = self.save(&b);
    }

    pub fn view(&self, phone_link: &str) -> Value {
        let b = self.book.lock().unwrap();
        let base = phone_link.split_once("/#").map(|x| x.0).unwrap_or("");
        json!({ "google": self.has_google(), "me": { "name": b.me.name, "email": b.me.email, "google": !b.me.sub.is_empty() }, "page": if base.is_empty() { String::new() } else { format!("{base}/") },
            "friends": b.friends.iter().map(|f| json!({ "id": f.id, "name": f.name, "email": f.email, "role": f.role, "can": RIGHTS.iter().filter(|r| f.may(r)).collect::<Vec<_>>(), "all": f.all, "servers": f.servers, "link": f.link,
                "url": if f.link && !base.is_empty() { format!("{base}/#{}", f.key) } else { String::new() }, "seen": f.seen, "phones": f.phones.len(), "google": !f.sub.is_empty() })).collect::<Vec<_>>(),
            "asks": b.asks.iter().map(|a| json!({ "id": a.id, "name": a.name, "email": a.email, "time": a.time })).collect::<Vec<_>>(),
            "deeds": b.deeds.iter().rev().take(60).collect::<Vec<_>>() })
    }

    pub fn rename_me(&self, name: &str) -> Res<()> { let n = check_name(name)?; let mut b = self.book.lock().unwrap(); b.me.name = n; self.save(&b) }
    pub fn sign_out(&self) -> Res<()> { let mut b = self.book.lock().unwrap(); b.me.email.clear(); b.me.sub.clear(); self.save(&b) }

    /// Add a friend or change one. `ask` is the request this answers, if any.
    pub fn put(&self, s: Spec, ask: Option<&str>) -> Res<String> {
        let (name, mut email) = (check_name(&s.name)?, check_email(&s.email)?);
        if s.role != "custom" && role(&s.role).is_none() { return Err("Pick what they can do.".into()) }
        let mut b = self.book.lock().unwrap();
        let asked = match ask { Some(a) => { let i = b.asks.iter().position(|x| x.id == a).ok_or("That request is gone.")?; Some(b.asks[i].clone()) } None => None };
        if let Some(a) = &asked { email = a.email.clone() }
        if !s.link && email.is_empty() { return Err("Give them a personal link, or type the Google address they sign in with.".into()) }
        if !s.link && !self.has_google() { return Err("This copy of Kiln has no Google sign-in, so give them a personal link.".into()) }
        if b.friends.iter().any(|f| f.id != s.id && f.name.to_lowercase() == name.to_lowercase()) { return Err(format!("You already have a friend called {name}.")) }
        if !email.is_empty() && b.friends.iter().any(|f| f.id != s.id && f.email == email) { return Err("Another friend already uses that address.".into()) }
        let mut can: Vec<String> = RIGHTS.iter().filter(|r| s.can.iter().any(|c| c == *r)).map(|r| r.to_string()).collect();
        // Commands without seeing the answers would be typing blind.
        if can.iter().any(|c| c == "commands") && !can.iter().any(|c| c == "console") { can.push("console".into()) }
        if s.id.is_empty() {
            if b.friends.len() >= MAX_FRIENDS { return Err("That is as many friends as Kiln can hold.".into()) }
            b.friends.push(Friend { id: new_token(), key: new_token(), added: now(), ..Default::default() });
        }
        let f = if s.id.is_empty() { b.friends.last_mut() } else { b.friends.iter_mut().find(|f| f.id == s.id) }.ok_or("That friend is no longer on the list.")?;
        // Another address is another person: whoever signed in before is out.
        if f.email != email { f.sub.clear(); f.phones.clear() }
        if f.link && !s.link { f.key = new_token() }
        (f.name, f.email, f.role, f.can, f.all, f.servers, f.link) = (name, email, s.role, can, s.all, s.servers, s.link);
        if let Some(a) = &asked { f.sub = a.sub.clone(); f.phones = vec![Phone { hash: a.hash.clone(), seen: now() }] }
        let id = f.id.clone();
        if let Some(a) = asked { b.asks.retain(|x| x.id != a.id) }
        self.save(&b)?;
        Ok(id)
    }
    /// A new personal link. The old one and every phone signed in stop working at once.
    pub fn renew(&self, id: &str) -> Res<()> {
        let mut b = self.book.lock().unwrap();
        let f = b.friends.iter_mut().find(|f| f.id == id).ok_or("That friend is no longer on the list.")?;
        f.key = new_token(); f.phones.clear();
        self.save(&b)
    }
    pub fn remove(&self, id: &str) -> Res<()> { let mut b = self.book.lock().unwrap(); b.friends.retain(|f| f.id != id); b.asks.retain(|a| a.id != id); self.save(&b) }
    /// A server is gone. A new one could get the same name, and must not come with old friends.
    pub fn forget_server(&self, id: &str) { let mut b = self.book.lock().unwrap(); for f in &mut b.friends { f.servers.retain(|s| s != id) } let _ = self.save(&b); }

    // ---- Google ------------------------------------------------------------

    /// Begin a sign-in. The code goes on google.com/device, on any phone or PC.
    pub fn google_start(&self, me: bool) -> Res<Value> {
        let (id, _) = self.google.lock().unwrap().clone().ok_or("This copy of Kiln has no Google sign-in.")?;
        let t = now();
        if !me {
            // The page is open to anyone who finds it, so strangers cannot use up Google's patience.
            let mut s = self.starts.lock().unwrap();
            if t.saturating_sub(s.0) > 60 { *s = (t, 0) }
            s.1 += 1;
            if s.1 > 12 { return Err("Too many people are signing in. Wait a minute and try again.".into()) }
        }
        let v = (self.post)("https://oauth2.googleapis.com/device/code", &[("client_id", &id), ("scope", "openid email profile")])?;
        let (code, user) = match (v["device_code"].as_str(), v["user_code"].as_str()) { (Some(c), Some(u)) => (c.to_string(), u.to_string()), _ => return Err("Google would not start a sign-in. Try again later.".into()) };
        let every = v["interval"].as_u64().unwrap_or(5).clamp(1, 30);
        let k = Ticket { id: new_token(), code, me, made: t, next: t + every, every };
        let out = json!({ "ticket": k.id, "code": user, "every": every });
        let mut all = self.tickets.lock().unwrap();
        all.retain(|x| t.saturating_sub(x.made) < 900);
        if all.len() >= 60 { return Err("Too many people are signing in. Wait a minute and try again.".into()) }
        all.push(k);
        Ok(out)
    }
    /// Has it happened yet? `me` is for the owner in the app; a phone can never become the owner this way.
    pub fn google_poll(&self, ticket: &str, me: bool) -> Res<Value> {
        let (id, secret) = self.google.lock().unwrap().clone().ok_or("This copy of Kiln has no Google sign-in.")?;
        let t = now();
        let code = {
            let mut all = self.tickets.lock().unwrap();
            all.retain(|x| t.saturating_sub(x.made) < 900);
            let k = all.iter_mut().find(|x| x.me == me && same(&x.id, ticket)).ok_or("That took too long. Start again.")?;
            if t < k.next { return Ok(json!({ "wait": true })) }
            k.next = t + k.every;
            k.code.clone()
        };
        let v = (self.post)("https://oauth2.googleapis.com/token", &[("client_id", &id), ("client_secret", &secret), ("device_code", &code), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")])?;
        match v["error"].as_str() {
            Some("authorization_pending") => return Ok(json!({ "wait": true })),
            Some("slow_down") => { if let Some(k) = self.tickets.lock().unwrap().iter_mut().find(|x| x.id == ticket) { k.every += 5; k.next = t + k.every } return Ok(json!({ "wait": true })) }
            e => {
                // One ticket, one sign-in. Two polls at once cannot both use it.
                let mut all = self.tickets.lock().unwrap();
                let n = all.len();
                all.retain(|x| x.id != ticket);
                if all.len() == n { return Err("That took too long. Start again.".into()) }
                if e == Some("access_denied") { return Err("The sign-in was cancelled.".into()) }
                if e.is_some() { return Err("Google did not accept the sign-in. Start again.".into()) }
            }
        }
        // Kiln wants to know who this is and nothing more, so Google's keys are dropped right here.
        let p = read_token(v["id_token"].as_str().unwrap_or(""), &id, t)?;
        let mut b = self.book.lock().unwrap();
        if me {
            if b.me.name.is_empty() { b.me.name = p.name.clone() }
            b.me.email = p.email; b.me.sub = p.sub;
            self.save(&b)?;
            return Ok(json!({ "name": b.me.name }));
        }
        let key = new_token();
        let phone = Phone { hash: hash(&key), seen: t };
        // Their Google number first. The address only counts until someone has signed in with it.
        let i = b.friends.iter().position(|f| f.sub == p.sub).or(b.friends.iter().position(|f| f.sub.is_empty() && !f.email.is_empty() && f.email == p.email));
        if let Some(f) = i.map(|i| &mut b.friends[i]) {
            f.sub = p.sub; f.seen = t;
            if f.phones.len() >= MAX_PHONES { f.phones.sort_by_key(|x| x.seen); f.phones.remove(0); }
            f.phones.push(phone);
            let name = f.name.clone();
            b.deeds.push(Deed { time: t, who: name.clone(), what: "signed in with Google".into(), server: String::new() });
            self.save(&b)?;
            return Ok(json!({ "key": key, "name": name }));
        }
        b.asks.retain(|a| a.sub != p.sub);
        if b.asks.len() >= MAX_ASKS { return Err("Too many people are waiting to be let in. Ask the host to clear the list.".into()) }
        b.asks.push(Ask { id: new_token(), name: p.name.clone(), email: p.email, sub: p.sub, time: t, hash: phone.hash });
        self.save(&b)?;
        Ok(json!({ "key": key, "name": p.name, "asked": true }))
    }
}

pub fn view(e: &Engine) -> Value { e.people.view(e.tunnel_view(phone::ID)["link"].as_str().unwrap_or("")) }
pub fn tell(e: &Engine) { e.emit("people", view(e)) }

/// People reading a console from elsewhere do not need to know where others live.
pub fn hide_addresses(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        let fresh = i == 0 || !(c[i - 1].is_ascii_alphanumeric() || c[i - 1] == '.' || c[i - 1] == ':');
        if fresh && (c[i].is_ascii_hexdigit() || c[i] == ':') {
            let mut j = i;
            while j < c.len() && (c[j].is_ascii_hexdigit() || c[j] == '.' || c[j] == ':') { j += 1 }
            let word: String = c[i..j].iter().collect();
            let clean = word.trim_end_matches(['.', ':']);
            if clean.parse::<std::net::IpAddr>().is_ok() || clean.parse::<std::net::SocketAddr>().is_ok() { out += "(address hidden)"; i += clean.chars().count(); continue }
            out.extend(&c[i..j]); i = j; continue
        }
        out.push(c[i]); i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn b64(s: &str) -> String { const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"; let mut o = String::new(); for c in s.as_bytes().chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..=c.len() { o.push(A[(n >> (18 - 6 * i) & 63) as usize] as char) } } o }
    fn token(aud: &str, sub: &str, mail: &str, ok: bool, exp: u64) -> String { format!("e30.{}.x", b64(&json!({ "iss": "https://accounts.google.com", "aud": aud, "sub": sub, "email": mail, "email_verified": ok, "name": "Zoë Q", "exp": exp }).to_string())) }

    #[test]
    fn google_answers_are_checked() {
        let t = |a: &str, ok, exp| read_token(&token(a, "7", "Zoe@Example.com", ok, exp), "me", 100);
        let p = t("me", true, 200).unwrap();
        assert!(p.email == "zoe@example.com" && p.name == "Zoë Q" && p.sub == "7");
        assert!(t("someone-else", true, 200).is_err() && t("me", false, 200).is_err() && t("me", true, 100).is_err());
        for x in ["", "a.b.c", "a", "..", "e30.e30.x"] { assert!(read_token(x, "me", 1).is_err()) }
    }

    #[test]
    fn invited_people_get_in_and_strangers_have_to_ask() {
        let home = std::env::temp_dir().join(format!("kiln-people-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("google.json"), r#"{"clientId":"me","clientSecret":"s"}"#).unwrap();
        let answer = Arc::new(Mutex::new(json!({ "error": "authorization_pending" })));
        let a2 = answer.clone();
        let mut p = People::open(&home);
        p.post = Box::new(move |url, _| Ok(if url.ends_with("/code") { json!({ "device_code": "d", "user_code": "ABCD-EFGH", "interval": 1 }) } else { a2.lock().unwrap().clone() }));
        let sign = |me: bool, v: Value| { *answer.lock().unwrap() = v; let k = p.google_start(me).unwrap()["ticket"].as_str().unwrap().to_string(); for x in p.tickets.lock().unwrap().iter_mut() { x.next = 0 } (p.google_poll(&k, me), k) };
        let good = |sub: &str, mail: &str| json!({ "id_token": token("me", sub, mail, true, now() + 60) });

        assert!(sign(false, json!({ "error": "authorization_pending" })).0.unwrap()["wait"] == true);
        assert!(sign(false, json!({ "error": "access_denied" })).0.is_err());
        // Invited by address: in at once, tied to that Google account from then on.
        let spec = |name: &str, mail: &str| Spec { name: name.into(), email: mail.into(), role: "helper".into(), servers: vec!["a-1".into()], ..Default::default() };
        let id = p.put(spec("Zoe", "zoe@example.com"), None).unwrap();
        let (r, k) = sign(false, good("7", "zoe@example.com"));
        let key = r.unwrap()["key"].as_str().unwrap().to_string();
        assert!(p.google_poll(&k, false).is_err(), "a ticket works once");
        let Some(Who::Friend(f)) = p.who(&key) else { panic!() };
        assert!(f.sees("a-1") && !f.sees("b-1") && f.may("stop") && !f.may("commands"));
        let w = Who::Friend(f);
        assert!(w.may("stop", "a-1") && !w.may("stop", "b-1") && !w.may("commands", "a-1"));
        // The same address on another Google account is someone else.
        assert_eq!(sign(false, good("8", "zoe@example.com")).0.unwrap()["asked"], true);
        // A phone's sign-in cannot be finished as the owner's, or the other way round.
        let k = p.google_start(false).unwrap()["ticket"].as_str().unwrap().to_string();
        assert!(p.google_poll(&k, true).is_err());
        // Strangers wait, and get in with the key they already have once allowed.
        let r = sign(false, good("9", "new@example.com")).0.unwrap();
        let theirs = r["key"].as_str().unwrap().to_string();
        assert!(r["asked"] == true && matches!(p.who(&theirs), Some(Who::Waiting)));
        let ask = p.view("")["asks"].as_array().unwrap().iter().find(|a| a["email"] == "new@example.com").unwrap()["id"].as_str().unwrap().to_string();
        p.put(Spec { email: "forged@example.com".into(), ..spec("New", "") }, Some(&ask)).unwrap();
        assert!(matches!(p.who(&theirs), Some(Who::Friend(f)) if f.email == "new@example.com"));
        // The file on disk holds no phone's key, and a fresh start remembers everyone.
        let text = fs::read_to_string(home.join("people.json")).unwrap();
        assert!(!text.contains(&key) && !text.contains(&theirs));
        assert!(matches!(People::open(&home).who(&key), Some(Who::Friend(_))));
        // Another address, a new link or removal locks out the phone at once.
        p.put(Spec { id: id.clone(), ..spec("Zoe", "other@example.com") }, None).unwrap();
        assert!(p.who(&key).is_none());
        // Personal links.
        assert!(p.put(Spec { link: false, email: String::new(), ..spec("No way in", "") }, None).is_err());
        assert!(p.put(Spec { link: true, ..spec("zoe", "") }, None).is_err(), "names are taken whatever their case");
        let id = p.put(Spec { link: true, role: "custom".into(), can: vec!["commands".into(), "files".into()], ..spec("Link", "") }, None).unwrap();
        let link = |p: &People| p.view("https://x.example/#abc")["friends"].as_array().unwrap().iter().find(|f| f["id"] == id.as_str()).unwrap()["url"].as_str().unwrap().rsplit('#').next().unwrap().to_string();
        let one = link(&p);
        let Some(Who::Friend(f)) = p.who(&one) else { panic!() };
        assert!(f.may("commands") && f.may("console") && !f.may("files") && !f.may("start"));
        p.renew(&id).unwrap();
        assert!(p.who(&one).is_none());
        let two = link(&p);
        p.remove(&id).unwrap();
        assert!(p.who(&two).is_none() && p.who("").is_none() && p.who(&"0".repeat(24)).is_none());
        // The owner signs in for a name; that gives no key to anyone.
        assert!(sign(true, good("1", "owner@example.com")).0.unwrap()["key"].is_null());
        assert_eq!(p.host_name(), "Zoë Q");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn addresses_are_hidden_and_times_are_not() {
        assert_eq!(hide_addresses("[11:04:51 INFO]: Ann[/203.0.113.9:51234] logged in"), "[11:04:51 INFO]: Ann[/(address hidden)] logged in");
        assert_eq!(hide_addresses("from 2001:db8::7."), "from (address hidden).");
        for same in ["[11:04:51] [main/INFO]: Done (5.912s)!", "Paper version 1.21.1-R0.1", "face: cafe"] { assert_eq!(hide_addresses(same), same) }
    }
}
