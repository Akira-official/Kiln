//! A second server made from one you have, to try things on. The first one is only ever read.
use crate::{backup, catalog::Family, launch::prepare, run::{free_disk, Engine}, store::{self, Startup}, Res, Say};
use serde_json::Value;
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};

/// Left behind: what the first server said, and what Kiln keeps for itself.
const SKIP: [&str; 8] = ["logs", "crash-reports", "debug", ".kiln-restore", ".kiln-replaced", "kiln.json", ".console_history", "held.txt"];

fn walk(top: &Path, at: &Path, skip: &[String], out: &mut Vec<(PathBuf, bool, u64)>) -> Res<()> {
    for f in fs::read_dir(at).say("Could not read the server's folder")? {
        let f = f.say("Could not read the server's folder")?;
        let (p, k) = (f.path(), f.file_type().say("Could not read the server's folder")?);
        let rel = p.strip_prefix(top).unwrap_or(&p).to_path_buf();
        if skip.iter().any(|s| rel == Path::new(s)) || f.file_name() == "session.lock" || rel.extension().is_some_and(|x| x == "hprof" || x == "kiln-tmp") { continue }
        if k.is_symlink() { return Err(format!("{} is only a link to somewhere else, so Kiln can't make a true copy of this server.", rel.display())) }
        if k.is_dir() { out.push((rel, true, 0)); walk(top, &p, skip, out)? } else { out.push((rel, false, f.metadata().map(|m| m.len()).unwrap_or(0))) }
    }
    Ok(())
}
fn list(e: &Engine, id: &str, world: bool) -> Res<Vec<(PathBuf, bool, u64)>> {
    let (s, dir) = (e.store.get(id)?, e.store.dir(id));
    let mut skip: Vec<String> = SKIP.iter().map(|s| s.to_string()).collect();
    if !world && s.kind.egg().family != Family::Proxy { skip.extend(backup::worlds(&dir, s.kind)?) }
    let mut all = vec![];
    walk(&dir, &dir, &skip, &mut all)?;
    Ok(all)
}
/// How much room a copy takes: all of it, and without its world.
pub fn size(e: &Engine, id: &str) -> Res<[u64; 3]> {
    let sum = |v: Vec<(PathBuf, bool, u64)>| v.iter().map(|f| f.2).sum::<u64>();
    Ok([sum(list(e, id, true)?), sum(list(e, id, false)?), free_disk(&e.store.home)])
}

pub fn copy(e: &Engine, id: &str, name: &str, world: bool) -> Res<Value> {
    let name = crate::run::check_name(name)?;
    let _one = e.begin("new-server")?;
    let _b = e.begin(id)?;
    let s = e.store.get(id)?;
    e.must_be_stopped(id)?;
    let (from, all) = (e.store.dir(id), list(e, id, world)?);
    let total: u64 = all.iter().map(|f| f.2).sum();
    let free = free_disk(&e.store.home);
    if free < total + (1 << 30) { return Err(format!("The copy needs {:.1} GB, and this drive has {:.1} GB free. Kiln keeps 1 GB clear.", total as f64 / 1e9, free as f64 / 1e9)) }
    let new = e.store.new_id(&name);
    let dir = e.store.dir(&new);
    let step = e.stepper(id);
    step("copying", 0, total.max(1), "");
    fs::create_dir_all(&dir).say("Could not make the copy's folder")?;
    let made = (|| {
        let (mut done, mut buf) = (0, vec![0u8; 1 << 20]);
        for (f, folder, _) in &all {
            let to = dir.join(f);
            if *folder { fs::create_dir_all(&to).say("Could not make a folder")?; continue }
            let words = || format!("Could not copy {}", f.display());
            let (mut a, mut b) = (fs::File::open(from.join(f)).say(&words())?, fs::File::create(&to).say(&words())?);
            loop { let n = a.read(&mut buf).say(&words())?; if n == 0 { break } b.write_all(&buf[..n]).say(&words())?; done += n as u64; step("copying", done, total.max(1), ""); }
            // Times say how old a player's or a chunk's data is.
            if let Ok(t) = a.metadata().and_then(|m| m.modified()) { let _ = b.set_modified(t); }
        }
        let mut c = s.clone();
        (c.id, c.name, c.created, c.port, c.copy_of) = (new.clone(), name.clone(), store::now(), e.store.free_port(s.kind), id.into());
        // Two servers must not share a link, post to the same channel or wake up on the same schedule.
        (c.tunnel, c.discord, c.backup_hours) = (Default::default(), Default::default(), 0);
        c.start = Startup { with_kiln: false, after_crash: false, ..c.start };
        for t in &mut c.tasks { t.on = false }
        if c.crossplay.on { if let Some(w) = crate::crossplay::way(c.kind) { crate::crossplay::remove(&dir, &w) } }
        c.crossplay = Default::default();
        if c.kind.has_props() {
            let has = |k: &str| store::prop(&dir, k);
            let mut p: Vec<(String, String)> = vec![];
            for k in ["motd", "server-name"] { if has(k).as_deref() == Some(&s.name) { p.push((k.into(), name.clone())) } }
            for k in ["enable-rcon", "management-server-enabled"] { if has(k).as_deref() == Some("true") { p.push((k.into(), "false".into())) } }
            if has("query.port").is_some() { p.push(("query.port".into(), c.port.to_string())) }
            if !p.is_empty() { store::write_props(&dir, &p)? }
        }
        prepare(&dir, &c)?;
        e.store.save(&c)?;
        Ok(e.view(&c))
    })();
    if made.is_err() { let _ = fs::remove_dir_all(&dir); } // the folder made just above
    made
}
