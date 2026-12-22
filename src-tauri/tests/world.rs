//! The map against tiny worlds made here: old and new folders, damaged files, and people walking about.
use kiln_engine::{map, report, run::{Engine, Phase}};
use std::{fs, path::{Path, PathBuf}, sync::Arc, thread::sleep, time::{Duration, Instant}};

fn text(o: &mut Vec<u8>, s: &str) { o.extend((s.len() as u16).to_be_bytes()); o.extend(s.as_bytes()) }
fn tag(o: &mut Vec<u8>, t: u8, n: &str) { o.push(t); text(o, n) }
/// One chunk: grass at y 15, a pond from x 8 on, and perhaps a lantern on the grass at (5, 16, 5).
fn chunk(lamp: bool) -> Vec<u8> {
    let names = ["air", "stone", "grass_block", "lantern", "water"];
    let at = |x: usize, y: usize, z: usize| -> u64 { match y { 0..=14 => 1, 15 if x >= 8 => 4, 15 => 2, 16 if lamp && (x, z) == (5, 5) => 3, _ => 0 } };
    let mut o = vec![];
    tag(&mut o, 10, ""); tag(&mut o, 8, "Status"); text(&mut o, "minecraft:full"); tag(&mut o, 9, "sections"); o.push(10); o.extend(2i32.to_be_bytes());
    for s in 0..2usize {
        tag(&mut o, 1, "Y"); o.push(s as u8);
        tag(&mut o, 10, "block_states"); tag(&mut o, 9, "palette"); o.push(10); o.extend((names.len() as i32).to_be_bytes());
        for n in names { tag(&mut o, 8, "Name"); text(&mut o, &format!("minecraft:{n}")); o.push(0) }
        let cells: Vec<u64> = (0..4096).map(|i| at(i & 15, s * 16 + (i >> 8), i >> 4 & 15)).collect();
        tag(&mut o, 12, "data"); o.extend(256i32.to_be_bytes());
        for w in cells.chunks(16) { o.extend(w.iter().enumerate().fold(0u64, |a, (i, v)| a | v << (i * 4)).to_be_bytes()) }
        o.push(0);
        tag(&mut o, 10, "biomes"); tag(&mut o, 9, "palette"); o.push(8); o.extend(1i32.to_be_bytes()); text(&mut o, "minecraft:plains"); o.push(0);
        o.push(0);
    }
    o.push(0); o
}
/// A region with four lit chunks in its corner, four dark ones further in, one full of rubbish, and one that points past the end.
fn region(dir: &Path) {
    let (c, dark) = (chunk(true), chunk(false));
    let (mut head, mut body) = (vec![0u8; 8192], vec![]);
    let mut put = |i: usize, raw: &[u8]| {
        let (from, n) = (body.len() / 4096 + 2, (raw.len() + 5).div_ceil(4096));
        head[i * 4..i * 4 + 4].copy_from_slice(&((from as u32) << 8 | n as u32).to_be_bytes());
        head[4096 + i * 4..4100 + i * 4].copy_from_slice(&7u32.to_be_bytes());
        body.extend((raw.len() as u32 + 1).to_be_bytes()); body.push(3); body.extend(raw); body.resize(body.len().div_ceil(4096) * 4096, 0);
    };
    for i in [0, 1, 32, 33] { put(i, &c) }
    for i in [132, 133, 164, 165] { put(i, &dark) }
    put(2, &[10, 0, 0, 9, 255, 255, 255, 255, 1, 2, 3]);
    head[12..16].copy_from_slice(&(9_000_000u32 << 8 | 4).to_be_bytes());
    head.extend(body);
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("r.0.0.mca"), head).unwrap();
}
fn home(tag: &str) -> PathBuf { std::env::temp_dir().join(format!("kiln-world-{tag}-{}", std::process::id())) }
fn engine(tag: &str) -> Arc<Engine> {
    let me = std::env::current_exe().unwrap();
    let fake = me.ancestors().map(|p| p.join("examples/fake_server.exe")).find(|p| p.exists()).expect("cargo build --examples first");
    let mut e = Engine::new(home(tag), Box::new(|_, _| {}));
    Arc::get_mut(&mut e).unwrap().java_override = Some(fake);
    e
}
fn add(e: &Engine, id: &str, port: u16) -> PathBuf {
    let d = e.store.dir(id);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("server.properties"), format!("server-port={port}\nrcon.password=hunter2\n")).unwrap();
    fs::write(d.join("kiln.json"), format!(r#"{{"id":"{id}","name":"Map","kind":"vanilla","version":"26.4.1","memoryMb":1024,"port":{port},"java":25,"seed":"","backupHours":0,"backupKeep":2,"earlyBuild":false,"created":1}}"#)).unwrap();
    // The stand-in runs no Minecraft, so this agrees to nothing.
    fs::write(d.join("eula.txt"), "eula=true\n").unwrap();
    d
}
const OVER: &str = "minecraft:overworld";

#[test]
fn worlds_are_drawn_wherever_minecraft_keeps_them() {
    let e = engine("draw");
    let (old, new) = (add(&e, "old-1", 28701), add(&e, "new-1", 28702));
    region(&old.join("world/region")); region(&old.join("world_nether/DIM-1/region"));
    region(&new.join("world/dimensions/minecraft/overworld/region")); region(&new.join("world/dimensions/minecraft/the_end/region"));
    for (id, names) in [("old-1", vec!["Overworld", "Nether"]), ("new-1", vec!["Overworld", "End"])] {
        let v = map::view(&e, id).unwrap();
        assert_eq!(v["worlds"].as_array().unwrap().iter().map(|w| w["name"].as_str().unwrap()).collect::<Vec<_>>(), names);
        let t = map::tile(&e, id, OVER, 0, 0, 1).unwrap();
        let px = |x: usize, z: usize| -> [u8; 4] { t[(z * 512 + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(t.len(), 512 * 512 * 4);
        let (grass, water) = (px(20, 20), px(28, 4));
        assert!(grass[3] == 255 && grass[1] > grass[2], "grass is green: {grass:?}");
        assert!(water[2] > water[0], "water is blue: {water:?}");
        assert_eq!((px(40, 4)[3], px(300, 300)[3]), (0, 0), "damaged and missing places stay empty");
        assert_eq!(map::spot(&e, id, OVER, 5, 5).unwrap()["block"], "Lantern");
        assert_eq!(map::spot(&e, id, OVER, 3, 3).unwrap()["y"], 15);
        assert!(map::spot(&e, id, OVER, 40, 4).unwrap().is_null());
        assert_eq!(map::far(&e, id, OVER, 0, 0).unwrap().len(), 128 * 128 * 6);
    }
    // Drawing again from what was kept gives the same picture; a changed world gives a new one.
    let first = map::tile(&e, "old-1", OVER, 0, 0, 4).unwrap();
    map::rest(&e);
    assert!(home("draw").join("maps/old-1").is_dir() && first == map::tile(&e, "old-1", OVER, 0, 0, 4).unwrap());
    // Closing the map lets everything go, and opening it again shows the same, also while another is being read.
    let shape = map::patch(&e, "old-1", OVER, 0, 0).unwrap();
    std::thread::scope(|s| { for _ in 0..3 { s.spawn(|| for _ in 0..40 { assert!(map::patch(&e, "old-1", OVER, 0, 0).unwrap().len() == shape.len()) }); } s.spawn(|| for _ in 0..60 { map::rest(&e); sleep(Duration::from_millis(1)) }); });
    map::rest(&e); assert!(shape == map::patch(&e, "old-1", OVER, 0, 0).unwrap());
    // Nothing outside the world can be asked for, and nothing breaks at the edges.
    assert!(map::tile(&e, "../old-1", OVER, 0, 0, 1).is_err() && map::tile(&e, "old-1", "../../secret", 0, 0, 1).is_err());
    assert!(map::tile(&e, "old-1", OVER, 0, 0, 3).is_err());
    assert!(map::tile(&e, "old-1", OVER, i32::MAX, i32::MIN, 1).map_or(true, |t| t.iter().all(|b| *b == 0)));
    fs::write(old.join("world/region/r.1.0.mca"), b"short").unwrap();
    assert!(map::tile(&e, "old-1", OVER, 1, 0, 1).map_or(true, |t| t.iter().all(|b| *b == 0)));
    // Two worlds of the wrong kind of file, or none: no picture, no fuss.
    let none = add(&e, "none-1", 28703);
    fs::create_dir_all(none.join("world/db")).unwrap();
    assert!(map::view(&e, "none-1").unwrap()["worlds"].as_array().unwrap().is_empty());
    let _ = fs::remove_dir_all(home("draw"));
}

#[test]
fn shapes_hold_what_can_be_seen() {
    let e = engine("shape");
    region(&add(&e, "s-1", 28704).join("world/region"));
    let p = map::patch(&e, "s-1", OVER, 0, 0).unwrap();
    let n = |i: usize| i32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap());
    let (solid, clear) = (n(0) as usize, n(1) as usize);
    assert_eq!(p.len(), 16 + (solid + clear) * 16);
    assert!(clear > 0, "the pond is see-through");
    // Flat ground is a few large pieces, not a thousand small ones.
    let flat = map::patch(&e, "s-1", OVER, 2, 2).unwrap();
    let few = i32::from_le_bytes(flat[..4].try_into().unwrap());
    assert!(few > 3 && few < 256, "{few} sides");
    let word = |i: usize, k: usize| u32::from_le_bytes(p[16 + i * 16 + k * 4..][..4].try_into().unwrap());
    let area: u32 = (0..solid).filter(|i| word(*i, 1) >> 14 & 15 == 12).map(|i| (word(i, 0) >> 20 & 63) * (word(i, 0) >> 26)).sum();
    assert!(area > 300 && area <= 1024, "tops cover the grass: {area}");
    // The lantern lights the grass around it.
    assert!((0..solid).any(|i| word(i, 1) >> 22 & 15 > 10));
    assert_eq!(map::patch(&e, "s-1", OVER, 9, 9).unwrap(), [0u8; 16][..].to_vec());
    let _ = fs::remove_dir_all(home("shape"));
}

#[test]
fn people_show_up_where_they_are_and_reports_keep_secrets() {
    let e = engine("live");
    region(&add(&e, "l-1", 28705).join("world/region"));
    e.start("l-1").unwrap();
    let t = Instant::now();
    while e.phase("l-1") != Phase::Running { assert!(t.elapsed().as_secs() < 15); sleep(Duration::from_millis(20)) }
    let at = || map::view(&e, "l-1").unwrap()["players"].clone();
    map::ask(&e, "l-1").unwrap();
    e.send("l-1", "test Steve joined the game").unwrap();
    e.send("l-1", "test Steve[/203.0.113.9:50000] logged in with entity id 4").unwrap();
    e.send("l-1", "test <Steve> the safe code is 4321").unwrap();
    let t = Instant::now();
    while at()[0]["live"] != true { assert!(t.elapsed().as_secs() < 15, "{}", at()); let _ = map::ask(&e, "l-1"); sleep(Duration::from_millis(100)) }
    let p = &at()[0];
    assert!(p["name"] == "Steve" && p["world"] == OVER && p["at"][0] == 12.5 && p["at"][2] == -7.25, "{p}");
    assert!(!e.log("l-1").iter().any(|l| l.contains("entity data")), "the console stays quiet about it");
    assert!(!e.log("l-1").iter().any(|l| l.contains("Saving the game")), "and about the save it asked for");

    let r = report::make(&e, Some("l-1"), &["oops at C:\\Users\\Somebody\\x".into()]);
    let d = r["details"].as_str().unwrap();
    assert!(d.contains("Vanilla 26.4.1") && d.contains("logged in with entity id 4"), "{d}");
    for secret in ["Steve", "203.0.113.9", "4321", "hunter2", "Somebody"] { assert!(!d.contains(secret), "{secret} is in: {d}") }
    e.stop("l-1").unwrap();
    let t = Instant::now();
    while e.phase("l-1") != Phase::Stopped { assert!(t.elapsed().as_secs() < 15); sleep(Duration::from_millis(20)) }
    let _ = fs::remove_dir_all(home("live"));
}

/// Found in the real app: the last chunk before nothing used to be missing its shapes.
#[test]
fn a_world_has_a_clean_edge() {
    let e = engine("edge");
    region(&add(&e, "s-1", 28707).join("world/region"));
    let p = map::patch(&e, "s-1", OVER, 0, 0).unwrap();
    let solid = i32::from_le_bytes(p[..4].try_into().unwrap()) as usize;
    let word = |i: usize| u32::from_le_bytes(p[16 + i * 16..][..4].try_into().unwrap());
    // Looking at the cut from the west and the north, there is stone and not a hole.
    for side in [11, 15] { assert!((0..solid).any(|i| word(i) >> 14 & 15 == side && word(i) >> 18 & 15 != 4), "side {side}") }
    let _ = fs::remove_dir_all(home("edge"));
}

/// The same land the way each age of Minecraft saves it: numbers up to 1.12, tightly packed names up to 1.15, loose ones up to 1.17.
fn aged(age: u8) -> Vec<u8> {
    let names = ["air", "stone", "grass_block", "lantern", "water"];
    let at = |i: usize, s: usize| -> usize { let (x, y) = (i & 15, s * 16 + (i >> 8)); match y { 0..=14 => 1, 15 if x >= 8 => 4, 15 => 2, _ => 0 } };
    let mut o = vec![];
    tag(&mut o, 10, ""); tag(&mut o, 10, "Level"); tag(&mut o, 8, "Status"); text(&mut o, if age == 12 { "postprocessed" } else { "full" });
    tag(&mut o, 9, "Sections"); o.push(10); o.extend(2i32.to_be_bytes());
    for s in 0..2usize {
        tag(&mut o, 1, "Y"); o.push(s as u8);
        if age == 12 {
            tag(&mut o, 7, "Blocks"); o.extend(4096i32.to_be_bytes()); o.extend((0..4096).map(|i| [0u8, 1, 2, 0, 9][at(i, s)]));
            tag(&mut o, 7, "Data"); o.extend(2048i32.to_be_bytes()); o.extend([0u8; 2048]);
        } else {
            // Seventeen names or more take five bits, which is where the two ways of packing differ.
            tag(&mut o, 9, "Palette"); o.push(10); o.extend(20i32.to_be_bytes());
            for i in 0..20 { tag(&mut o, 8, "Name"); text(&mut o, &format!("minecraft:{}", names.get(i).unwrap_or(&"stone"))); o.push(0) }
            let mut w = vec![0u64; if age < 16 { 320 } else { 342 }];
            for i in 0..4096 { let v = at(i, s) as u64; if age < 16 { let b = i * 5; w[b / 64] |= v << (b % 64); if b % 64 > 59 { w[b / 64 + 1] |= v >> (64 - b % 64) } } else { w[i / 12] |= v << (i % 12 * 5) } }
            tag(&mut o, 12, "BlockStates"); o.extend((w.len() as i32).to_be_bytes()); for w in w { o.extend(w.to_be_bytes()) }
        }
        o.push(0);
    }
    o.extend([0, 0]); o
}
/// 26.4: names on their own, wrapped names beside blocks with properties, and small letters.
fn newest(status: &str) -> Vec<u8> {
    let at = |i: usize, s: usize| -> u64 { let (x, y) = (i & 15, s * 16 + (i >> 8)); match y { 0..=14 => 1, 15 if x >= 8 => 3, 15 => 2, _ => 0 } };
    let mut o = vec![];
    tag(&mut o, 10, ""); tag(&mut o, 8, "status"); text(&mut o, status); tag(&mut o, 9, "sections"); o.push(10); o.extend(3i32.to_be_bytes());
    for s in 0..3usize {
        tag(&mut o, 1, "Y"); o.push(s as u8); tag(&mut o, 10, "block_states"); tag(&mut o, 9, "palette");
        if s == 2 { o.push(8); o.extend(1i32.to_be_bytes()); text(&mut o, "minecraft:air") } else {
            if s == 0 { o.push(10); o.extend(4i32.to_be_bytes()); for n in ["air", "stone"] { tag(&mut o, 8, ""); text(&mut o, &format!("minecraft:{n}")); o.push(0) }
                for (n, k, v) in [("grass_block", "snowy", "false"), ("water", "level", "0")] { tag(&mut o, 8, "id"); text(&mut o, &format!("minecraft:{n}")); tag(&mut o, 10, "properties"); tag(&mut o, 8, k); text(&mut o, v); o.extend([0, 0]) }
            } else { o.push(8); o.extend(2i32.to_be_bytes()); for n in ["air", "stone"] { text(&mut o, &format!("minecraft:{n}")) } }
            tag(&mut o, 12, "data"); o.extend(256i32.to_be_bytes());
            let cells: Vec<u64> = (0..4096).map(|i| at(i, s)).collect();
            for w in cells.chunks(16) { o.extend(w.iter().enumerate().fold(0u64, |a, (i, v)| a | v << (i * 4)).to_be_bytes()) }
        }
        o.push(0);
        tag(&mut o, 10, "biomes"); tag(&mut o, 9, "palette"); o.push(8); o.extend(1i32.to_be_bytes()); text(&mut o, "minecraft:plains"); o.push(0); o.push(0);
    }
    o.push(0); o
}
/// One chunk in a region file, saved in one of Minecraft's four ways.
fn saved(dir: &Path, raw: &[u8], how: u8) {
    use std::io::Write;
    let b = match how {
        1 => { let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()); z.write_all(raw).unwrap(); z.finish().unwrap() }
        2 => { let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast()); z.write_all(raw).unwrap(); z.finish().unwrap() }
        // Everything at first as it is, then runs of one byte the short way.
        4 => { let mut o = vec![]; let (a, b) = raw.split_at(100);
            let mut head = |kind: u8, d: &[u8], n: usize| { o.extend(b"LZ4Block"); o.push(kind); o.extend((d.len() as u32).to_le_bytes()); o.extend((n as u32).to_le_bytes()); o.extend([0; 4]); o.extend(d) };
            head(0x15, a, a.len());
            let long = |o: &mut Vec<u8>, mut n: usize| { if n >= 15 { n -= 15; while n >= 255 { o.push(255); n -= 255 } o.push(n as u8) } };
            let (mut d, mut lit, mut i) = (vec![], 0, 0);
            while i < b.len() { let run = b[i..].iter().take_while(|x| **x == b[i]).count(); if run > 5 { let n = i + 1 - lit; d.push((n.min(15) << 4 | (run - 5).min(15)) as u8); long(&mut d, n); d.extend(&b[lit..=i]); d.extend([1, 0]); long(&mut d, run - 5); i += run; lit = i } else { i += run } }
            let n = b.len() - lit; d.push((n.min(15) << 4) as u8); long(&mut d, n); d.extend(&b[lit..]);
            head(0x25, &d, b.len()); head(0x15, &[], 0); o }
        _ => raw.to_vec(),
    };
    let mut f = vec![0u8; 8192];
    let n = (b.len() + 5).div_ceil(4096);
    f[..4].copy_from_slice(&(2u32 << 8 | n as u32).to_be_bytes()); f[4096..4100].copy_from_slice(&7u32.to_be_bytes());
    f.extend((b.len() as u32 + 1).to_be_bytes()); f.push(how); f.extend(b); f.resize(8192 + n * 4096, 0);
    fs::create_dir_all(dir).unwrap(); fs::write(dir.join("r.0.0.mca"), f).unwrap();
}

#[test]
fn every_age_and_way_of_saving_looks_the_same() {
    let e = engine("ages");
    let mut first: Option<Vec<u8>> = None;
    for (i, (raw, how)) in [(chunk(false), 3), (chunk(false), 2), (chunk(false), 1), (chunk(false), 4), (aged(12), 2), (aged(14), 2), (aged(16), 2), (aged(16), 4), (newest("minecraft:full"), 2), (newest("minecraft:initialize_light"), 2)].into_iter().enumerate() {
        let id = format!("age-{i}"); let d = add(&e, &id, 28710 + i as u16);
        saved(&d.join("world/region"), &raw, how);
        let t = map::tile(&e, &id, OVER, 0, 0, 1).unwrap();
        assert!(t[(5 * 512 + 5) * 4 + 3] == 255, "case {i} is drawn");
        let p = map::patch(&e, &id, OVER, 0, 0).unwrap();
        assert!(p.len() > 16, "case {i} has shapes");
        match &first { None => first = Some(t), Some(f) => assert!(*f == t, "case {i} looks like the first") }
    }
    // Half made land has no trees or grass yet, so it waits. Drawn again once it is done, even within the same second.
    let d = add(&e, "half-1", 28728); let one = || map::tile(&e, "half-1", OVER, 0, 0, 1).unwrap()[(5 * 512 + 5) * 4 + 3];
    saved(&d.join("world/region"), &newest("minecraft:structure_starts"), 2); assert_eq!(one(), 0);
    let f = d.join("world/region/r.0.0.mca"); let mut b = fs::read(&f).unwrap(); let n = b[3];
    saved(&d.join("world/region"), &newest("minecraft:full"), 2); let done = fs::read(&f).unwrap(); let at = b.len() / 4096;
    b.extend(&done[8192..]); b[..4].copy_from_slice(&((at as u32) << 8 | n.max(done[3]) as u32).to_be_bytes()); b.resize((at + n.max(done[3]) as usize) * 4096, 0); sleep(Duration::from_millis(20)); fs::write(&f, b).unwrap();
    assert_eq!(one(), 255, "finished land shows up");
    // A new server with an old one's name starts with an empty map.
    e.delete("half-1").unwrap(); let d = add(&e, "half-1", 28728); saved(&d.join("world/region"), &newest("minecraft:noise_biomes"), 2); assert_eq!(one(), 0, "no land from the old world");
    // A damaged one of the newest kind stays empty.
    let d = add(&e, "bad-1", 28729); saved(&d.join("world/region"), b"LZ4Block\x25\xff\xff\xff\x7f\xff\xff\xff\x7f0000junk", 3);
    assert!(map::tile(&e, "bad-1", OVER, 0, 0, 1).map_or(true, |t| t.iter().all(|b| *b == 0)));
    let _ = fs::remove_dir_all(home("ages"));
}

#[test]
fn every_kind_of_java_server_shows_its_worlds() {
    let e = engine("kinds");
    let kinds: Vec<_> = kiln_engine::catalog::EGGS.iter().filter(|k| k.family == kiln_engine::catalog::Family::Java).collect();
    assert!(kinds.len() > 12);
    for (i, k) in kinds.iter().enumerate() { for (j, [over, nether, end]) in [
        ["world/region", "world/DIM-1/region", "world/DIM1/region"], ["world/region", "world_nether/DIM-1/region", "world_the_end/DIM1/region"],
        ["world/dimensions/minecraft/overworld/region", "world/dimensions/minecraft/the_nether/region", "world/dimensions/minecraft/the_end/region"], ["worlds/world/region", "worlds/world_nether/DIM-1/region", "worlds/world_the_end/DIM1/region"]].into_iter().enumerate() {
        let id = format!("k{i}-{j}"); let d = add(&e, &id, 28730);
        let f = d.join("kiln.json"); fs::write(&f, fs::read_to_string(&f).unwrap().replace("\"kind\":\"vanilla\"", &format!("\"kind\":\"{}\"", k.id))).unwrap();
        if j == 3 { fs::write(d.join("bukkit.yml"), "settings:\n  world-container: worlds\n").unwrap() }
        for p in [over, nether, end] { saved(&d.join(p), &chunk(false), 2) }
        let v = map::view(&e, &id).unwrap();
        assert_eq!(v["worlds"].as_array().unwrap().iter().map(|w| w["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Overworld", "Nether", "End"], "{} {j}", k.id);
        for w in ["overworld", "the_nether", "the_end"] { assert!(map::patch(&e, &id, &format!("minecraft:{w}"), 0, 0).unwrap().len() > 16, "{} {w}", k.id) }
    } }
    let _ = fs::remove_dir_all(home("kinds"));
}

#[test]
fn land_is_made_around_the_start() {
    let e = engine("grow"); let d = add(&e, "g-1", 28790);
    let c = newest("minecraft:full"); let (mut head, mut body) = (vec![0u8; 8192], vec![]);
    for i in 0..1024usize { let (at, n) = (body.len() / 4096 + 2, (c.len() + 5).div_ceil(4096)); head[i * 4..i * 4 + 4].copy_from_slice(&((at as u32) << 8 | n as u32).to_be_bytes()); head[4096 + i * 4..4100 + i * 4].copy_from_slice(&9u32.to_be_bytes()); body.extend((c.len() as u32 + 1).to_be_bytes()); body.push(3); body.extend(&c); body.resize(body.len().div_ceil(4096) * 4096, 0) }
    head.extend(body); fs::write(d.join("grown.mca"), head).unwrap(); saved(&d.join("world/region"), &c, 2);
    assert!(map::grow(&e, "g-1", OVER, None, 1).is_err(), "not while it is off");
    let up = || { e.start("g-1").unwrap(); let t = Instant::now(); while e.phase("g-1") != Phase::Running { assert!(t.elapsed().as_secs() < 15); sleep(Duration::from_millis(20)) } };
    let off = || { e.stop("g-1").unwrap(); let t = Instant::now(); while e.phase("g-1").is_up() { assert!(t.elapsed().as_secs() < 15); sleep(Duration::from_millis(20)) } };
    // Somebody keeps a place loaded: hands off.
    fs::write(d.join("held.txt"), "").unwrap(); up(); assert!(map::grow(&e, "g-1", OVER, None, 1).unwrap_err().contains("already keeps")); fs::remove_file(d.join("held.txt")).unwrap();
    map::grow(&e, "g-1", OVER, None, 1).unwrap(); assert!(map::grow(&e, "g-1", OVER, None, 1).is_err(), "once at a time");
    let t = Instant::now(); while !map::view(&e, "g-1").unwrap()["growing"].is_null() { assert!(t.elapsed().as_secs() < 30); sleep(Duration::from_millis(50)) }
    let log = e.log("g-1"); let n = |w: &str| log.iter().filter(|l| l.contains(w)).count();
    assert_eq!((n("forceload add"), n("forceload remove"), n("force load")), (4, 4, 0), "all let go again, quietly");
    for (x, z) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] { assert!(map::tile(&e, "g-1", OVER, x, z, 1).unwrap()[3] == 255) }
    // Further out it goes on ring by ring, leaving out what is there, and stops when told to.
    let done = || { let t = Instant::now(); while !map::view(&e, "g-1").unwrap()["growing"].is_null() { assert!(t.elapsed().as_secs() < 30); sleep(Duration::from_millis(50)) } };
    map::grow(&e, "g-1", OVER, None, 2).unwrap(); done();
    assert!(map::tile(&e, "g-1", OVER, 0, 0, 1).unwrap()[3] == 255);
    map::grow(&e, "g-1", OVER, Some([5120, -5120]), 1).unwrap(); done(); assert!(map::tile(&e, "g-1", OVER, 9, -10, 1).unwrap()[3] == 255, "around a chosen place");
    map::grow(&e, "g-1", OVER, Some([0, 0]), 0).unwrap();
    let far = |n: i32| map::view(&e, "g-1").unwrap()["worlds"][0]["regions"].as_array().unwrap().iter().filter(|r| (-n..n).contains(&(r[0].as_i64().unwrap() as i32)) && (-n..n).contains(&(r[1].as_i64().unwrap() as i32))).count();
    let t = Instant::now(); while far(2) < 16 { assert!(t.elapsed().as_secs() < 40, "endless keeps going"); sleep(Duration::from_millis(50)) }
    map::halt(&e, "g-1"); done(); let n = far(9); sleep(Duration::from_millis(900)); assert_eq!(far(9), n, "and stops");
    let log = e.log("g-1"); let n = |w: &str| log.iter().filter(|l| l.contains(w)).count(); assert_eq!(n("forceload add"), n("forceload remove"), "nothing is left held");
    // A crash halfway is put right at the next start.
    off(); let f = home("grow").join("maps/g-1/letgo.txt"); assert!(!f.exists()); fs::write(&f, "execute in minecraft:overworld run forceload remove 0 0 255 255").unwrap();
    up(); let t = Instant::now(); while f.exists() { assert!(t.elapsed().as_secs() < 10); sleep(Duration::from_millis(20)) } off();
    let _ = fs::remove_dir_all(home("grow"));
}
