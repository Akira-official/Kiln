//! Checks every state of every block against a game file: cargo run --example every_block -- <game.jar> <blocks.json>
use kiln_engine::{blocks::look, paint};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now(); paint::read_from(Some(a[1].clone().into())); let p = paint::paint();
    println!("read in {:?}, {} pictures", t.elapsed(), p.pixels.len() / 1024);
    let all: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[2]).unwrap()).unwrap();
    let (mut n, mut bare, mut small, mut odd, mut cross, mut solid) = (0, vec![], 0, 0, 0, 0); let t = std::time::Instant::now();
    for (b, v) in all.as_object().unwrap() {
        let props: Vec<(&str, Vec<&str>)> = v[0].as_object().unwrap().iter().map(|(k, v)| (k.as_str(), v.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect())).collect();
        let count: usize = props.iter().map(|p| p.1.len()).product();
        let mut none = 0;
        for i in 0..count { let mut i = i; let s: Vec<(&str, &str)> = props.iter().map(|(k, v)| { let x = v[i % v.len()]; i /= v.len(); (*k, x) }).collect();
            let l = look(&format!("minecraft:{b}"), &s); n += 1; if l.air || l.only_water() { continue }
            if l.quads.is_empty() { none += 1 } if l.cross > 0 { cross += 1 } if l.solid { solid += 1 }
            for q in &l.quads { if q.small { small += 1 } else { odd += 1 } assert!(q.p.iter().chain(&q.u).chain(&q.v).all(|x| x.abs() < 64.), "{b} {q:?}") } }
        if none > 0 { bare.push(format!("{b} {none}/{count}")) }
    }
    println!("{n} states in {:?}: {small} plain sides, {odd} slanted, {cross} crosses, {solid} solid\nwithout sides: {bare:?}", t.elapsed());
}
