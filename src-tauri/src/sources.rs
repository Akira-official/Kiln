//! Where server software and Java come from. Always the project's own service,
//! and always checked against the checksum it publishes when there is one.
use crate::{Res, Say};
use serde_json::Value;
use sha1::Digest;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

pub fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        ureq::Agent::config_builder()
            .user_agent(concat!("Kiln/", env!("CARGO_PKG_VERSION"), " (Minecraft server manager)"))
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
            .build()
            .new_agent()
    })
}

fn net(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => "Nothing was found for that version.".into(),
        ureq::Error::StatusCode(c) => format!("The download service answered with an error ({c}). Try again in a minute."),
        e => format!("Could not reach the download service. Check your internet connection. ({e})"),
    }
}

pub fn json(url: &str, query: &[(&str, &str)]) -> Res<Value> {
    let mut r = agent().get(url);
    for (k, v) in query {
        r = r.query(*k, *v);
    }
    r.call().map_err(net)?.body_mut().with_config().limit(64 << 20).read_json().map_err(net)
}

/// Send a form and read the answer, also when it is a refusal.
pub fn post_form(url: &str, form: &[(&str, &str)]) -> Res<Value> {
    agent().post(url).config().http_status_as_error(false).build().send_form(form.iter().copied()).say("Could not reach Google")?.body_mut().with_config().limit(1 << 20).read_json().say("Google's answer could not be read")
}
pub fn post_json(url: &str, body: &Value) -> Res<Value> {
    agent().post(url).send_json(body).map_err(net)?.body_mut().with_config().limit(64 << 20).read_json().map_err(net)
}

/// A small text page.
pub fn page(url: &str) -> Res<String> {
    agent().get(url).call().map_err(net)?.body_mut().with_config().limit(16 << 20).read_to_string().map_err(net)
}

pub fn sha256(file: &Path) -> Res<String> {
    let mut s = sha2::Sha256::new();
    std::io::copy(&mut fs::File::open(file).say("Could not read the file")?, &mut s).say("Could not read the file")?;
    Ok(s.finalize().iter().map(|x| format!("{x:02x}")).collect())
}

pub enum Sum {
    Sha1(String),
    Sha256(String),
    Md5(String),
    None,
}

/// Antivirus programs hold on to new files for a moment, so be patient.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && tries < 20 => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(250)) }
            r => return r,
        }
    }
}

pub fn download(url: &str, to: &Path, sum: Sum, step: &dyn Fn(u64, u64)) -> Res<()> {
    let part = to.with_extension("part");
    let res = fetch(url, &part, sum, step).and_then(|_| rename(&part, to).say("Could not save the download"));
    if res.is_err() {
        let _ = fs::remove_file(&part);
    }
    res
}

fn fetch(url: &str, part: &Path, sum: Sum, step: &dyn Fn(u64, u64)) -> Res<()> {
    let resp = agent().get(url).call().map_err(net)?;
    let total = resp.body().content_length().unwrap_or(0);
    let mut from = resp.into_body().into_reader();
    let mut to = fs::File::create(part).say("Could not save the download")?;
    let (mut s1, mut s2, mut m5) = (sha1::Sha1::new(), sha2::Sha256::new(), md5::Md5::new());
    let mut buf = vec![0u8; 128 << 10];
    let mut done = 0u64;
    loop {
        let n = from.read(&mut buf).say("The download was interrupted")?;
        if n == 0 { break }
        match sum {
            Sum::Sha1(_) => s1.update(&buf[..n]),
            Sum::Sha256(_) => s2.update(&buf[..n]),
            Sum::Md5(_) => m5.update(&buf[..n]),
            Sum::None => {}
        }
        to.write_all(&buf[..n]).say("Could not save the download")?;
        done += n as u64;
        step(done, total);
    }
    if total > 0 && done != total {
        return Err("The download stopped early. Try again.".into());
    }
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let (want, got) = match &sum {
        Sum::Sha1(w) => (w, hex(&s1.finalize())),
        Sum::Sha256(w) => (w, hex(&s2.finalize())),
        Sum::Md5(w) => (w, hex(&m5.finalize())),
        Sum::None => return Ok(()),
    };
    if !want.eq_ignore_ascii_case(&got) {
        return Err("The download did not match its published checksum, so it was thrown away. Try again.".into());
    }
    Ok(())
}

pub fn text(v: &Value) -> Res<String> {
    v.as_str().map(String::from).ok_or_else(|| "The download service sent something unexpected.".into())
}

/// Versions become part of web addresses and flags.
pub fn check_version(v: &str) -> Res<()> {
    let ok = !v.is_empty() && v.len() < 80 && !v.contains("..") && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+".contains(c));
    if ok { Ok(()) } else { Err("That is not a Minecraft version.".into()) }
}

pub fn java_exe(home: &Path, major: u32) -> PathBuf {
    home.join("java").join(major.to_string()).join("bin").join("java.exe")
}

/// Fetch the Java this version needs, once, and share it between servers.
pub fn ensure_java(home: &Path, major: u32, step: &dyn Fn(u64, u64)) -> Res<PathBuf> { get_java(home, major, &["jre", "jdk"], &major.to_string(), step) }
/// The full kit, which can also compile. Only building Spigot needs it.
pub fn ensure_jdk(home: &Path, major: u32, step: &dyn Fn(u64, u64)) -> Res<PathBuf> { get_java(home, major, &["jdk"], &format!("jdk-{major}"), step) }

/// Which release a Java folder holds. Kiln before 0.4 did not write it down.
const JAVA_NOTE: &str = "kiln-release.txt";

fn java_release(major: u32, images: &[&str]) -> Res<Option<Value>> {
    let mut trouble = None;
    for image in images {
        match json(&format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot"), &[("architecture", "x64"), ("os", "windows"), ("vendor", "eclipse"), ("image_type", *image)]) {
            Ok(v) if v[0]["binary"]["package"]["link"].is_string() => return Ok(Some(v[0].clone())),
            // Asking for a runtime that was never built is a 404, not an empty list.
            Ok(_) => {}
            Err(x) => trouble = Some(x),
        }
    }
    match trouble { Some(x) => Err(x), None => Ok(None) }
}
/// Download a release into `folder`, which must not exist yet.
fn fetch_java(root: &Path, folder: &str, found: &Value, step: &dyn Fn(u64, u64)) -> Res<()> {
    let pack = &found["binary"]["package"];
    fs::create_dir_all(root).say("Could not make the Java folder")?;
    let tag = format!("{folder}-{}", std::process::id());
    let (zip, tmp) = (root.join(format!("{tag}.zip")), root.join(format!("{tag}.new")));
    let _ = fs::remove_dir_all(&tmp);
    let res = download(&text(&pack["link"])?, &zip, Sum::Sha256(text(&pack["checksum"])?), step)
        .and_then(|_| unzip(&zip, &tmp, true))
        .and_then(|_| fs::write(tmp.join(JAVA_NOTE), found["release_name"].as_str().unwrap_or("")).say("Could not put Java in place"))
        .and_then(|_| {
            if root.join(folder).exists() { return Ok(()) } // another server finished it first
            rename(&tmp, &root.join(folder)).say("Could not put Java in place")
        });
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_dir_all(&tmp);
    res
}

fn get_java(home: &Path, major: u32, images: &[&str], folder: &str, step: &dyn Fn(u64, u64)) -> Res<PathBuf> {
    let root = home.join("java");
    java_swap(&root, folder);
    let exe = root.join(folder).join("bin").join("java.exe");
    if exe.exists() { return Ok(exe) }
    match java_release(major, images) {
        Ok(Some(found)) => fetch_java(&root, folder, &found, step).map(|_| exe),
        // Java 16 has no long-term build; 17 runs everything that asked for it.
        _ if major == 16 => get_java(home, 17, images, &folder.replace("16", "17"), step),
        _ => Err(format!("Could not get Java {major}. Check your internet connection and try again.")),
    }
}

/// Put a waiting update in place. Windows refuses while a server still runs on the old one, and then it simply waits.
fn java_swap(root: &Path, folder: &str) -> bool {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|x| x.into_inner());
    let (now, next, old) = (root.join(folder), root.join(format!("{folder}.next")), root.join(format!("{folder}.old")));
    if !next.join("bin").join("java.exe").exists() { return false }
    let _ = fs::remove_dir_all(&old);
    if now.exists() && fs::rename(&now, &old).is_err() { return false }
    if fs::rename(&next, &now).is_err() { let _ = fs::rename(&old, &now); return false }
    let _ = fs::remove_dir_all(&old);
    true
}

#[derive(Default, Debug)]
pub struct Javas { pub updated: Vec<String>, pub waiting: Vec<u32> }
/// Bring every Java in Kiln's folder up to its newest release.
pub fn update_java(home: &Path) -> Res<Javas> {
    let root = home.join("java");
    let (mut out, mut trouble) = (Javas::default(), None);
    for f in fs::read_dir(&root).into_iter().flatten().flatten() {
        let Ok(folder) = f.file_name().into_string() else { continue };
        let (Ok(major), true) = (folder.trim_start_matches("jdk-").parse::<u32>(), f.path().join("bin").join("java.exe").exists()) else { continue };
        let note = |d: String| fs::read_to_string(root.join(d).join(JAVA_NOTE)).unwrap_or_default();
        let found = match java_release(major, if folder.starts_with("jdk-") { &["jdk"] } else { &["jre", "jdk"] }) { Ok(Some(f)) => f, Ok(None) => continue, Err(x) => { trouble = Some(x); continue } };
        let newest = found["release_name"].as_str().unwrap_or("");
        if newest.is_empty() || note(folder.clone()) == newest { continue }
        let next = format!("{folder}.next");
        if note(next.clone()) != newest {
            let _ = fs::remove_dir_all(root.join(&next));
            if let Err(x) = fetch_java(&root, &next, &found, &|_, _| {}) { trouble = Some(x); continue }
        }
        if java_swap(&root, &folder) { out.updated.push(newest.into()) } else { out.waiting.push(major) }
    }
    match trouble { Some(x) if out.updated.is_empty() && out.waiting.is_empty() => Err(x), _ => Ok(out) }
}
/// The releases in use, newest first.
pub fn javas(home: &Path) -> Vec<Value> {
    let root = home.join("java");
    let mut v: Vec<(u32, Value)> = fs::read_dir(&root).into_iter().flatten().flatten().filter_map(|f| {
        let major = f.file_name().to_str()?.parse::<u32>().ok()?;
        let n = fs::read_to_string(f.path().join(JAVA_NOTE)).unwrap_or_default();
        Some((major, serde_json::json!({ "major": major, "release": n.trim_start_matches("jdk").trim_start_matches('-'), "waiting": root.join(format!("{major}.next")).exists() })))
    }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Unpack, refusing any entry that points outside `to`.
pub fn unzip(zip: &Path, to: &Path, drop_top: bool) -> Res<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(zip).say("Could not open the archive")?).say("The archive is damaged")?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).say("The archive is damaged")?;
        let mut name = f.enclosed_name().ok_or("The archive contains an unsafe path.")?;
        if drop_top { name = name.components().skip(1).collect() }
        if name.as_os_str().is_empty() { continue }
        let out = to.join(name);
        if f.is_dir() {
            fs::create_dir_all(&out).say("Could not unpack")?;
        } else {
            if let Some(p) = out.parent() { fs::create_dir_all(p).say("Could not unpack")? }
            std::io::copy(&mut f, &mut fs::File::create(&out).say("Could not unpack")?).say("Could not unpack")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_waiting_java_goes_in_whole() {
        let r = std::env::temp_dir().join(format!("kiln-java-{}", std::process::id()));
        let make = |d: &str, t: &str| { fs::create_dir_all(r.join(d).join("bin")).unwrap(); fs::write(r.join(d).join("bin/java.exe"), t).unwrap(); };
        let is = || fs::read_to_string(r.join("21/bin/java.exe")).unwrap();
        make("21", "old");
        assert!(!java_swap(&r, "21") && is() == "old");
        make("21.next", "new");
        assert!(java_swap(&r, "21") && is() == "new" && !r.join("21.next").exists() && !r.join("21.old").exists());
        // Cut off halfway last time: the old one is already gone.
        fs::rename(r.join("21"), r.join("21.next")).unwrap();
        assert!(java_swap(&r, "21") && is() == "new");
        let _ = fs::remove_dir_all(&r);
    }
}
