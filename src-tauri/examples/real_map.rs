//! Tries the map on a real server that you already set up and agreed to Minecraft's EULA for.
//! cargo run --release --example real_map -- <Kiln folder> <server id> <java.exe>
use kiln_engine::{map, run::{Engine, Phase}};
use std::{path::PathBuf, sync::Arc, thread::sleep, time::{Duration, Instant}};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (home, id) = (PathBuf::from(&a[1]), a[2].as_str());
    let mut e = Engine::new(home, Box::new(|_, _| {}));
    Arc::get_mut(&mut e).unwrap().java_override = Some(PathBuf::from(&a[3]));
    let until = |what: &str, most: u64, f: &dyn Fn() -> bool| { let t = Instant::now(); while !f() { if t.elapsed().as_secs() > most { println!("GAVE UP waiting for {what}"); return false } sleep(Duration::from_millis(100)) } println!("{what}: {:.1}s", t.elapsed().as_secs_f32()); true };
    e.start(id).unwrap();
    if !until("started", 120, &|| e.phase(id) == Phase::Running || !e.phase(id).is_up()) || e.phase(id) != Phase::Running { for l in e.log(id).iter().rev().take(20).rev() { println!("  {l}") } return }
    map::ask(&e, id).unwrap();
    let worlds: Vec<String> = map::view(&e, id).unwrap()["worlds"].as_array().unwrap().iter().map(|w| w["key"].as_str().unwrap().into()).collect();
    println!("worlds {worlds:?}");
    for w in &worlds {
        if let Err(x) = map::grow(&e, id, w, None, 1) { println!("GROW FAILED {w}: {x}"); continue }
        let t = Instant::now(); let mut said = 9999;
        while t.elapsed().as_secs() < 700 {
            let g = map::view(&e, id).unwrap()["growing"].clone();
            if g.is_null() { break }
            let n = g["done"].as_u64().unwrap() / 128; if n != said { said = n; println!("  {w} {} at {:.0}s", g["done"], t.elapsed().as_secs_f32()) }
            sleep(Duration::from_millis(500));
        }
        println!("grown {w}: {:.0}s", t.elapsed().as_secs_f32());
    }
    for w in &worlds { e.send(id, &format!("execute in {w} run forceload query")).unwrap() }
    sleep(Duration::from_secs(3));
    let log = e.log(id);
    println!("still held: {}", log.iter().filter(|l| l.contains("found in") && !l.contains("No force loaded")).count());
    println!("console: {} lines, last ones:", log.len()); for l in log.iter().rev().take(14).rev() { println!("  {}", l.chars().take(170).collect::<String>()) }
    e.stop(id).unwrap(); until("stopped", 90, &|| !e.phase(id).is_up());
    // Everything there is, drawn the way the app asks for it.
    for w in &worlds {
        let v = map::view(&e, id).unwrap(); let regions = v["worlds"].as_array().unwrap().iter().find(|x| x["key"] == **w).unwrap()["regions"].as_array().unwrap().clone();
        let (mut land, mut flat, mut shapes, mut empty, mut bad, mut worst) = (0usize, 0u128, 0usize, 0, 0, 0u128);
        for r in &regions {
            let (x, z) = (r[0].as_i64().unwrap() as i32, r[1].as_i64().unwrap() as i32);
            let t = Instant::now(); land += map::tile(&e, id, w, x, z, 1).map_or(0, |t| t.chunks(4).filter(|p| p[3] > 0).count()); flat += t.elapsed().as_millis();
            for pz in 0..16 { for px in 0..16 { let t = Instant::now(); match map::patch(&e, id, w, x * 16 + px, z * 16 + pz) { Ok(p) if p.len() > 16 => shapes += 1, Ok(_) => empty += 1, Err(_) => bad += 1 } worst = worst.max(t.elapsed().as_millis()) } }
        }
        println!("{w}: {} regions, {} chunks of land, flat drawn in {flat} ms, 3D pieces {shapes} full, {empty} empty, {bad} failed, slowest {worst} ms", regions.len(), land / 256);
    }
}
