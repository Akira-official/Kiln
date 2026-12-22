//! Serves a real world's map to the interface in a normal browser, for working on it: cargo run --release --example map_dev -- <Kiln folder>
use kiln_engine::{map, run::Engine};
use std::{io::{BufRead, BufReader, Write}, net::TcpListener};
fn main() {
    let e = Engine::new(std::env::args().nth(1).expect("a Kiln folder").into(), Box::new(|_, _| {}));
    kiln_engine::paint::read_from(std::env::args().nth(2).map(Into::into));
    let l = TcpListener::bind("127.0.0.1:4174").unwrap();
    for s in l.incoming().flatten() {
        let e = e.clone();
        std::thread::spawn(move || {
            let mut s = s; let mut line = String::new();
            let _ = BufReader::new(s.try_clone().unwrap()).read_line(&mut line);
            let p: Vec<String> = line.split(' ').nth(1).unwrap_or("").trim_start_matches('/').split('/').map(|p| p.replace("~", "/")).collect();
            let g = |i: usize| p.get(i).cloned().unwrap_or_default(); let n = |i: usize| g(i).parse::<i32>().unwrap_or(0);
            let r = match g(0).as_str() { "paint" => Ok(kiln_engine::paint::packed()), "view" => map::view(&e, &g(1)).map(|v| v.to_string().into_bytes()), "tile" => map::tile(&e, &g(1), &g(2), n(3), n(4), n(5) as usize), "far" => map::far(&e, &g(1), &g(2), n(3), n(4)), "patch" => map::patch(&e, &g(1), &g(2), n(3), n(4)), "spot" => map::spot(&e, &g(1), &g(2), n(3), n(4)).map(|v| v.to_string().into_bytes()), _ => Err("?".into()) };
            let (code, b) = match r { Ok(b) => (200, b), Err(m) => (500, m.into_bytes()) };
            let _ = write!(s, "HTTP/1.1 {code} X\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()); let _ = s.write_all(&b);
        });
    }
}
