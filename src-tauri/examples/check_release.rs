//! Checks a downloaded release the way Kiln does before it installs one.
//! cargo run --example check_release -- <setup.exe> <latest.json>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut file = std::fs::read(&a[1]).unwrap();
    let news: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[2]).unwrap()).unwrap();
    let source: serde_json::Value = serde_json::from_str(include_str!("../updates.json")).unwrap();
    let (sig, key, version) = (news["signature"].as_str().unwrap(), source["publicKey"].as_str().unwrap(), news["version"].as_str().unwrap());
    println!("{version} as published: {:?}", kiln_engine::update::genuine(&file, sig, key, version));
    let middle = file.len() / 2;
    file[middle] ^= 1;
    println!("{version} with one bit changed: {:?}", kiln_engine::update::genuine(&file, sig, key, version));
}
