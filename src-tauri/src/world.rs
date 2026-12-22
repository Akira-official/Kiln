//! Reads Minecraft worlds of every Java version, straight from their files and without changing them.
//! Files can be damaged or half written while a server runs, so nothing in them is trusted.
use crate::blocks::{self, Look};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path, sync::{Arc, RwLock}};

// ---- the format everything is saved in ------------------------------------------

#[derive(Debug)]
pub enum Tag<'a> { Int(i64), Float(f64), Str(&'a [u8]), Bytes(&'a [u8]), Ints(&'a [u8]), Longs(&'a [u8]), List(Vec<Tag<'a>>), Map(Vec<(&'a [u8], Tag<'a>)>) }
struct Cut<'a> { b: &'a [u8], left: u32 }
impl<'a> Cut<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let (a, b) = self.b.split_at_checked(n)?; self.b = b; Some(a) }
    fn n16(&mut self) -> Option<usize> { Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?) as usize) }
    fn n32(&mut self) -> Option<usize> { usize::try_from(i32::from_be_bytes(self.take(4)?.try_into().ok()?)).ok() }
    fn tag(&mut self, kind: u8, deep: u8) -> Option<Tag<'a>> {
        self.left = self.left.checked_sub(1)?;
        if deep > 60 { return None }
        Some(match kind {
            1 => Tag::Int(self.take(1)?[0] as i8 as i64), 2 => Tag::Int(i16::from_be_bytes(self.take(2)?.try_into().ok()?) as i64), 3 => Tag::Int(i32::from_be_bytes(self.take(4)?.try_into().ok()?) as i64), 4 => Tag::Int(i64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            5 => Tag::Float(f32::from_be_bytes(self.take(4)?.try_into().ok()?) as f64), 6 => Tag::Float(f64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            7 => { let n = self.n32()?; Tag::Bytes(self.take(n)?) } 8 => { let n = self.n16()?; Tag::Str(self.take(n)?) }
            9 => { let k = self.take(1)?[0]; let n = self.n32()?; let mut v = vec![]; if k != 0 { for _ in 0..n { v.push(self.tag(k, deep + 1)?) } } Tag::List(v) }
            10 => { let mut v = vec![]; loop { let k = self.take(1)?[0]; if k == 0 { break } let n = self.n16()?; let name = self.take(n)?; v.push((name, self.tag(k, deep + 1)?)) } Tag::Map(v) }
            11 => { let n = self.n32()?.checked_mul(4)?; Tag::Ints(self.take(n)?) } 12 => { let n = self.n32()?.checked_mul(8)?; Tag::Longs(self.take(n)?) }
            _ => return None,
        })
    }
}
impl<'a> Tag<'a> {
    pub fn read(b: &'a [u8]) -> Option<Tag<'a>> { let mut c = Cut { b, left: 3_000_000 }; let k = c.take(1)?[0]; let n = c.n16()?; c.take(n)?; c.tag(k, 0) }
    pub fn get(&self, k: &str) -> Option<&Tag<'a>> { match self { Tag::Map(m) => m.iter().find(|x| x.0 == k.as_bytes()).map(|x| &x.1), _ => None } }
    pub fn int(&self) -> Option<i64> { match self { Tag::Int(i) => Some(*i), Tag::Float(f) => Some(*f as i64), _ => None } }
    pub fn float(&self) -> Option<f64> { match self { Tag::Int(i) => Some(*i as f64), Tag::Float(f) => Some(*f), _ => None } }
    pub fn text(&self) -> Option<&'a str> { match self { Tag::Str(s) => std::str::from_utf8(s).ok(), _ => None } }
    pub fn list(&self) -> &[Tag<'a>] { match self { Tag::List(l) => l, _ => &[] } }
    pub fn ints(&self) -> Vec<i64> { match self { Tag::Ints(b) => b.chunks_exact(4).map(|c| i32::from_be_bytes(c.try_into().unwrap()) as i64).collect(), Tag::Bytes(b) => b.iter().map(|b| *b as i64).collect(), Tag::List(l) => l.iter().filter_map(Tag::int).collect(), _ => vec![] } }
}
/// Unpack, but never more than any real file of this kind holds.
pub fn unpack(b: &[u8], most: u64) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(b.len() * 6);
    if b.starts_with(b"LZ4Block") { return unlz4(b, most as usize) }
    if b.starts_with(&[0x1f, 0x8b]) { flate2::read::GzDecoder::new(b).take(most).read_to_end(&mut o).ok()?; } else if b.first() == Some(&10) { return Some(b.to_vec()) } else { flate2::read::ZlibDecoder::new(b).take(most).read_to_end(&mut o).ok()?; }
    Some(o)
}

/// The faster format a server can be told to save in: blocks with a small head each.
fn unlz4(mut b: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut o = vec![];
    while b.len() >= 21 && b.starts_with(b"LZ4Block") {
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let (raw, small, large) = (b[8] & 0xf0 == 0x10, n(9), n(13));
        if large == 0 { break }
        let d = b.get(21..21usize.checked_add(small)?)?;
        let end = o.len().checked_add(large)?;
        if end > most { return None }
        if raw { o.extend(d) } else {
            let from = o.len(); let mut i = 0;
            let more = |i: &mut usize, mut n: usize| -> Option<usize> { if n == 15 { loop { let x = *d.get(*i)? as usize; *i += 1; n += x; if x < 255 { break } } } Some(n) };
            while i < d.len() {
                let t = d[i] as usize; i += 1;
                let n = more(&mut i, t >> 4)?; o.extend(d.get(i..i.checked_add(n)?)?); i += n;
                if i >= d.len() { break }
                let back = u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize; i += 2;
                let n = more(&mut i, t & 15)? + 4;
                if back == 0 || back > o.len() - from || o.len() + n > end { return None }
                for _ in 0..n { o.push(o[o.len() - back]) }
            }
        }
        if o.len() != end { return None }
        b = &b[21 + small..];
    }
    Some(o)
}

// ---- every kind of block met so far ---------------------------------------------

#[derive(Default)]
pub struct Known { by_name: HashMap<String, u16>, pub looks: Vec<Look> }
/// Every number in a chunk points in here, so this is only for when no chunk is left.
pub(crate) fn forget_blocks() { let mut k = KNOWN.write().unwrap(); k.by_name = HashMap::with_hasher(Plain); k.looks = vec![] }
pub static KNOWN: RwLock<Known> = RwLock::new(Known { by_name: HashMap::with_hasher(Plain), looks: vec![] });
type HashMap<K, V> = std::collections::HashMap<K, V, Plain>;
/// A fixed hasher, so the table can be made before the program starts. Names come from the user's own worlds.
#[derive(Clone, Copy, Default)]
pub struct Plain;
impl std::hash::BuildHasher for Plain { type Hasher = std::hash::DefaultHasher; fn build_hasher(&self) -> Self::Hasher { std::hash::DefaultHasher::new() } }

/// Things a block remembers that never show.
const UNSEEN: [&str; 10] = ["distance", "persistent", "instrument", "note", "occupied", "unstable", "triggered", "enabled", "has_record", "disarmed"];
fn number(name: &str, props: Option<&Tag>) -> u16 {
    let pairs: Vec<(&str, &str)> = match props { Some(Tag::Map(m)) => m.iter().filter_map(|(k, v)| Some((std::str::from_utf8(k).ok()?, v.text()?))).filter(|(k, _)| !UNSEEN.contains(k)).collect(), _ => vec![] };
    numbered(name, &pairs)
}
/// One entry of a palette. Since 26.4 a plain block is only its name, sometimes wrapped, and the others have new keys.
fn block(p: &Tag) -> u16 {
    let bare = p.text().or_else(|| p.get("").and_then(Tag::text));
    let name = bare.or_else(|| p.get("Name").or(p.get("id")).or(p.get("name")).and_then(Tag::text));
    number(name.unwrap_or("minecraft:air"), p.get("Properties").or(p.get("properties")))
}
fn numbered(name: &str, pairs: &[(&str, &str)]) -> u16 {
    let mut key = name.to_string();
    for (k, v) in pairs { key.push('|'); key.push_str(k); key.push('='); key.push_str(v) }
    if let Some(n) = KNOWN.read().unwrap().by_name.get(&key) { return *n }
    let l = blocks::look(name, pairs);
    let mut k = KNOWN.write().unwrap();
    if let Some(n) = k.by_name.get(&key) { return *n }
    // No world has this many. A damaged one could pretend to.
    if k.looks.len() >= 60_000 { return 0 }
    k.looks.push(l);
    let n = (k.looks.len() - 1) as u16;
    k.by_name.insert(key, n);
    n
}

// ---- chunks ----------------------------------------------------------------------

pub enum Cells { One(u16), Many(Box<[u16; 4096]>) }
pub struct Section { pub y: i32, pub cells: Cells }
pub struct Chunk { /// Lowest first.
    pub sections: Vec<Section>, /// One name for each 4 by 4 columns, as seen from above.
    pub biomes: [Arc<str>; 16] }
impl Chunk {
    pub fn at(&self, x: usize, y: i32, z: usize) -> Option<u16> {
        let s = self.sections.iter().find(|s| s.y == y >> 4)?;
        Some(match &s.cells { Cells::One(n) => *n, Cells::Many(c) => c[((y & 15) as usize) << 8 | z << 4 | x] })
    }
    pub fn parse(raw: &[u8]) -> Option<Chunk> {
        let root = Tag::read(raw)?;
        let l = root.get("Level").unwrap_or(&root);
        // Half made chunks have no ground yet.
        if let Some(s) = l.get("status").or(l.get("Status")).and_then(Tag::text) { if !["full", "initialize_light", "fullchunk", "postprocessed", "heightmaps", "spawn", "light", "mobs_spawned", "finalized"].contains(&s.rsplit(':').next().unwrap_or(s)) { return None } }
        let mut sections = vec![];
        let mut high: Option<(i32, Vec<Arc<str>>)> = None;
        for s in l.get("sections").or(l.get("Sections"))?.list() {
            let Some(y) = s.get("Y").and_then(Tag::int) else { continue };
            if !(-128..=128).contains(&y) { continue }
            let y = y as i32;
            let (pal, data) = match s.get("block_states") { Some(b) => (b.get("palette"), b.get("data")), None => (s.get("Palette"), s.get("BlockStates")) };
            if let Some(pal) = pal {
                let ids: Vec<u16> = pal.list().iter().map(block).collect();
                if ids.is_empty() { continue }
                let cells = match data { Some(Tag::Longs(d)) if ids.len() > 1 => Cells::Many(spread(d, &ids)?), _ => Cells::One(ids[0]) };
                sections.push(Section { y, cells });
            } else if let (Some(Tag::Bytes(b)), Some(Tag::Bytes(d))) = (s.get("Blocks"), s.get("Data")) {
                if b.len() != 4096 || d.len() != 2048 { continue }
                let add = match s.get("Add") { Some(Tag::Bytes(a)) if a.len() == 2048 => Some(*a), _ => None };
                let half = |a: &[u8], i: usize| if i & 1 == 0 { a[i / 2] & 15 } else { a[i / 2] >> 4 };
                let mut seen: HashMap<u16, u16> = HashMap::with_hasher(Plain);
                let mut c = Box::new([0u16; 4096]);
                for i in 0..4096 { let id = b[i] as u16 | add.map_or(0, |a| (half(a, i) as u16) << 8); let v = half(d, i); c[i] = *seen.entry(id << 4 | v as u16).or_insert_with(|| numbered(&blocks::old_name(id, v), &blocks::old_state(id, v))) }
                sections.push(Section { y, cells: Cells::Many(c) });
            }
            if let Some(b) = s.get("biomes") {
                let names: Vec<Arc<str>> = b.get("palette").map(|p| p.list().iter().map(|t| Arc::from(t.text().or_else(|| t.get("").and_then(Tag::text)).unwrap_or("plains"))).collect()).unwrap_or_default();
                // The one at sea level stands for the column: caves below have their own.
                if !names.is_empty() && (high.is_none() || y <= 4) && high.as_ref().is_none_or(|h| y > h.0) {
                    let bits = (usize::BITS - (names.len() - 1).leading_zeros()) as usize;
                    let v = match b.get("data") {
                        Some(Tag::Longs(d)) if bits > 0 => { let per = 64 / bits; (0..16).map(|i| { let at = 32 + i; let w = d.get(at / per * 8..at / per * 8 + 8).map_or(0, |b| u64::from_be_bytes(b.try_into().unwrap())); names[(w >> (at % per * bits) & ((1 << bits) - 1)) as usize % names.len()].clone() }).collect() }
                        _ => vec![names[0].clone(); 16],
                    };
                    high = Some((y, v));
                }
            }
        }
        sections.sort_by_key(|s| s.y);
        let biomes = match high {
            Some((_, v)) => std::array::from_fn(|i| v[i].clone()),
            None => { let old = l.get("Biomes").map(Tag::ints).unwrap_or_default(); std::array::from_fn(|i| Arc::from(blocks::old_biome(match old.len() { 256 => old[(i / 4 * 4 + 1) * 16 + i % 4 * 4 + 1], n if n >= 1024 => old[16 * 16 + i], _ => 1 }))) }
        };
        Some(Chunk { sections, biomes })
    }
}
/// Block numbers are squeezed into 64-bit words. Since 1.16 a number never crosses from one word into the next.
fn spread(d: &[u8], ids: &[u16]) -> Option<Box<[u16; 4096]>> {
    let bits = ((usize::BITS - (ids.len() - 1).leading_zeros()) as usize).max(4);
    let words: Vec<u64> = d.chunks_exact(8).map(|c| u64::from_be_bytes(c.try_into().unwrap())).collect();
    let (per, mask) = (64 / bits, (1u64 << bits) - 1);
    let mut o = Box::new([0u16; 4096]);
    let pick = |v: u64| ids.get(v as usize).copied().unwrap_or(ids[0]);
    if words.len() == 4096usize.div_ceil(per) { for (i, o) in o.iter_mut().enumerate() { *o = pick(words[i / per] >> (i % per * bits) & mask) } }
    else if words.len() == 64 * bits { for (i, o) in o.iter_mut().enumerate() { let (w, s) = (i * bits / 64, i * bits % 64); let mut v = words[w] >> s; if s + bits > 64 { v |= words[w + 1] << (64 - s) } *o = pick(v & mask) } }
    else { return None }
    Some(o)
}

// ---- region files: 32 by 32 chunks each ------------------------------------------

pub struct Region { file: File, head: Vec<u8>, dir: std::path::PathBuf, x: i32, z: i32 }
impl Region {
    pub fn open(dir: &Path, x: i32, z: i32) -> Option<Region> {
        let mut file = File::open(dir.join(format!("r.{x}.{z}.mca"))).ok()?;
        let mut head = vec![0; 8192];
        file.read_exact(&mut head).ok()?;
        Some(Region { file, head, dir: dir.into(), x, z })
    }
    /// Changes whenever a chunk is saved again, or 0 when it was never made. The time alone is in seconds, so its place in the file counts too.
    pub fn stamp(&self, i: usize) -> u32 { let w = |o: usize| u32::from_be_bytes(self.head[o + i * 4..o + i * 4 + 4].try_into().unwrap()); if w(0) >> 8 < 2 || w(0) & 255 == 0 { 0 } else { (w(4096) ^ w(0).rotate_left(16)).max(1) } }
    pub fn chunk(&mut self, i: usize) -> Option<Chunk> {
        if self.stamp(i) == 0 { return None }
        let at = u32::from_be_bytes(self.head[i * 4..i * 4 + 4].try_into().unwrap());
        self.file.seek(SeekFrom::Start((at >> 8) as u64 * 4096)).ok()?;
        let mut h = [0; 5];
        self.file.read_exact(&mut h).ok()?;
        let n = u32::from_be_bytes(h[..4].try_into().unwrap()) as usize;
        let mut b;
        if h[4] & 128 != 0 { b = std::fs::read(self.dir.join(format!("c.{}.{}.mcc", self.x * 32 + (i % 32) as i32, self.z * 32 + (i / 32) as i32))).ok()? }
        else { if n < 2 || n > (at as usize & 255) * 4096 + 4096 { return None } b = vec![0; n - 1]; self.file.read_exact(&mut b).ok()?; }
        Chunk::parse(&unpack(&b, 64 << 20)?)
    }
}
