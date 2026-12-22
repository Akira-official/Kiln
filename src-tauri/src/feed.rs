//! What happened lately, and who has played. One small file on this PC.
use crate::store::{now, write_safely};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap}, fs, path::{Path, PathBuf}, sync::Mutex};

#[derive(Clone, Serialize, Deserialize)]
pub struct Event { pub time: u64, pub id: String, pub name: String, /// started, stopped, crashed, joined, left, backup or cloud
    pub what: String, #[serde(default)] pub who: String }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Folk { pub first: u64, pub last: u64, pub secs: u64, pub visits: u32, /// The number Minecraft files them under.
    pub uuid: String }

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book { events: Vec<Event>, folk: HashMap<String, BTreeMap<String, Folk>>, played: HashMap<String, u64> }

pub struct Feed { file: PathBuf, book: Mutex<Book>, here: Mutex<HashMap<(String, String), u64>> }

impl Feed {
    pub fn open(home: &Path) -> Feed {
        let file = home.join("feed.json");
        Feed { book: Mutex::new(fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()), file, here: Default::default() }
    }
    fn save(&self, b: &Book) { if let Some(d) = self.file.parent() { let _ = fs::create_dir_all(d); } if let Ok(v) = serde_json::to_vec(b) { let _ = write_safely(&self.file, &v); } }

    pub fn add(&self, id: &str, name: &str, what: &str, who: &str) {
        let mut b = self.book.lock().unwrap();
        b.events.push(Event { time: now(), id: id.into(), name: name.into(), what: what.into(), who: who.into() });
        let extra = b.events.len().saturating_sub(300);
        b.events.drain(..extra);
        if what == "started" { b.played.insert(id.into(), now()); }
        self.save(&b);
    }
    pub fn came(&self, id: &str, name: &str, who: &str) {
        self.here.lock().unwrap().insert((id.into(), who.into()), now());
        { let mut b = self.book.lock().unwrap(); let f = b.folk.entry(id.into()).or_default().entry(who.into()).or_default(); if f.first == 0 { f.first = now() } f.last = now(); f.visits += 1; }
        self.add(id, name, "joined", who);
    }
    pub fn went(&self, id: &str, name: &str, who: &str) { self.settle(id, who); self.add(id, name, "left", who); }
    /// The server went off: everyone's visit ends now.
    pub fn all_went(&self, id: &str) {
        let who: Vec<String> = self.here.lock().unwrap().keys().filter(|k| k.0 == id).map(|k| k.1.clone()).collect();
        for w in who { self.settle(id, &w) }
    }
    fn settle(&self, id: &str, who: &str) {
        let Some(from) = self.here.lock().unwrap().remove(&(id.to_string(), who.to_string())) else { return };
        let mut b = self.book.lock().unwrap();
        let f = b.folk.entry(id.into()).or_default().entry(who.into()).or_default();
        f.last = now(); f.secs += now().saturating_sub(from);
        self.save(&b);
    }
    pub fn recent(&self, n: usize) -> Vec<Event> { self.book.lock().unwrap().events.iter().rev().take(n).cloned().collect() }
    pub fn last_start(&self, id: &str) -> u64 { self.book.lock().unwrap().played.get(id).copied().unwrap_or(0) }
    /// Everyone who has played on a server, latest first, with the visit that is still going on counted in.
    pub fn folk(&self, id: &str) -> Vec<(String, Folk)> {
        let here = self.here.lock().unwrap();
        let mut v: Vec<_> = self.book.lock().unwrap().folk.get(id).into_iter().flatten().map(|(n, f)| { let mut f = f.clone(); if let Some(t) = here.get(&(id.to_string(), n.clone())) { f.secs += now().saturating_sub(*t); f.last = now() } (n.clone(), f) }).collect();
        v.sort_by(|a, b| b.1.last.cmp(&a.1.last));
        v
    }
    pub fn is(&self, id: &str, who: &str, uuid: &str) { let mut b = self.book.lock().unwrap(); if let Some(f) = b.folk.get_mut(id).and_then(|f| f.get_mut(who)).filter(|f| f.uuid != uuid) { f.uuid = uuid.into(); self.save(&b) } }
    pub fn uuid(&self, id: &str, who: &str) -> Option<String> { self.book.lock().unwrap().folk.get(id)?.get(who).map(|f| f.uuid.clone()).filter(|u| !u.is_empty()) }
    pub fn forget(&self, id: &str) { let mut b = self.book.lock().unwrap(); b.folk.remove(id); b.played.remove(id); b.events.retain(|e| e.id != id); self.save(&b); }
    pub fn clear(&self) { let mut b = self.book.lock().unwrap(); b.events.clear(); self.save(&b); }
}
