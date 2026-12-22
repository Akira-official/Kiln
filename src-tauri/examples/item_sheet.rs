//! Draws every item from the game on this PC onto one page, to look at. HOME_DIR SERVER OUT.html
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    kiln_engine::paint::look_in(std::env::var_os("APPDATA").map(Into::into));
    let e = kiln_engine::run::Engine::new(a[0].clone().into(), Box::new(|_, _| {}));
    let t = std::time::Instant::now();
    let b = kiln_engine::items::book(&e, &a[1]).unwrap();
    println!("{} items named in {} ms", b.items.len(), t.elapsed().as_millis());
    let (t, mut page, mut none) = (std::time::Instant::now(), String::from("<body style='background:#17181a;margin:0;font-size:0'>"), vec![]);
    for some in b.items.chunks(160) {
        let ids: Vec<String> = some.iter().map(|i| i.0.clone()).collect();
        let v = kiln_engine::items::pictures(&e, &a[1], &ids).unwrap();
        for i in &ids { match v[i].as_str() { Some(u) => page += &format!("<img width=40 height=40 style='image-rendering:pixelated' src='{u}'>"), None => none.push(i.clone()) } }
    }
    println!("drawn in {} ms; {} without a picture: {none:?}", t.elapsed().as_millis(), none.len());
    std::fs::write(&a[2], page).unwrap();
}
