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
    assert_eq!(p.len(), 12 + (solid + clear) * 16);
    assert!(clear > 0, "the pond is see-through");
    // Flat ground is a few large pieces, not a thousand small ones.
    let flat = map::patch(&e, "s-1", OVER, 2, 2).unwrap();
    let few = i32::from_le_bytes(flat[..4].try_into().unwrap());
    assert!(few > 3 && few < 256, "{few} sides");
    let word = |i: usize, k: usize| u32::from_le_bytes(p[12 + i * 16 + k * 4..][..4].try_into().unwrap());
    let area: u32 = (0..solid).filter(|i| word(*i, 1) >> 14 & 15 == 12).map(|i| (word(i, 0) >> 20 & 63) * (word(i, 0) >> 26)).sum();
    assert!(area > 300 && area <= 1024, "tops cover the grass: {area}");
    // The lantern lights the grass around it.
    assert!((0..solid).any(|i| word(i, 1) >> 22 & 15 > 10));
    assert_eq!(map::patch(&e, "s-1", OVER, 9, 9).unwrap(), [0u8; 12][..].to_vec());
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
