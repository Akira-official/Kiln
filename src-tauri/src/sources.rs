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

fn get_java(home: &Path, major: u32, images: &[&str], folder: &str, step: &dyn Fn(u64, u64)) -> Res<PathBuf> {
    let exe = home.join("java").join(folder).join("bin").join("java.exe");
    if exe.exists() { return Ok(exe) }
    let mut found = Value::Null;
    for image in images {
        // Asking for a runtime that was never built is a 404, not an empty list.
        if let Ok(v) = json(&format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot"),
            &[("architecture", "x64"), ("os", "windows"), ("vendor", "eclipse"), ("image_type", *image)]) {
            if v[0]["binary"]["package"]["link"].is_string() { found = v; break }
        }
    }
    let pack = &found[0]["binary"]["package"];
    if pack.is_null() {
        // Java 16 has no long-term build; 17 runs everything that asked for it.
        if major == 16 { return get_java(home, 17, images, &folder.replace("16", "17"), step) }
        return Err(format!("Could not get Java {major}. Check your internet connection and try again."));
    }
    let root = home.join("java");
    fs::create_dir_all(&root).say("Could not make the Java folder")?;
    let tag = format!("{folder}-{}", std::process::id());
    let (zip, tmp) = (root.join(format!("{tag}.zip")), root.join(format!("{tag}.new")));
    let res = download(&text(&pack["link"])?, &zip, Sum::Sha256(text(&pack["checksum"])?), step)
        .and_then(|_| unzip(&zip, &tmp, true))
        .and_then(|_| {
            if exe.exists() { return Ok(()) } // another server finished it first
            rename(&tmp, &root.join(folder)).say("Could not put Java in place")
        });
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_dir_all(&tmp);
    res.map(|_| exe)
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
