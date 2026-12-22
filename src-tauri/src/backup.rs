use crate::{
    catalog::{Family, Kind},
    run::{Engine, Phase},
    sources,
    store::{check_file, now, prop},
    Res, Say,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::Ordering::SeqCst,
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

pub(crate) fn modified(m: &fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn files(dir: &Path) -> Vec<(String, u64, u64)> {
    let mut v: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?)))
        .filter(|(n, _)| n.ends_with(".zip")).map(|(n, m)| (n, modified(&m), m.len())).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));
    v
}

pub fn newest(dir: &Path) -> u64 { files(dir).first().map(|f| f.1).unwrap_or(0) }

pub fn list(e: &Engine, id: &str) -> Res<Vec<Value>> {
    e.store.get(id)?;
    Ok(files(&e.store.backups(id)).into_iter()
        .map(|(n, at, size)| json!({ "auto": n.starts_with("auto-"), "beforeRestore": n.starts_with("before-"), "file": n, "at": at, "size": size })).collect())
}

/// What a backup holds. Paper keeps the Nether and the End beside the main world.
pub(crate) fn worlds(dir: &Path, kind: Kind) -> Res<Vec<String>> {
    match kind.egg().family {
        Family::Java => {
            let level = prop(dir, "level-name").filter(|l| !l.is_empty()).unwrap_or_else(|| "world".into());
            check_file(&level)?;
            Ok(["", "_nether", "_the_end"].iter().map(|s| format!("{level}{s}")).filter(|n| dir.join(n).is_dir()).collect())
        }
        Family::Bedrock => Ok(["worlds", "players"].iter().map(|s| s.to_string()).filter(|n| dir.join(n).is_dir()).collect()),
        // Network software has no world. Its settings and plugins are what matters.
        Family::Proxy => Ok(fs::read_dir(dir).say("Could not read the folder")?.flatten().filter_map(|f| f.file_name().into_string().ok())
            .filter(|n| n == "plugins" || [".yml", ".yaml", ".toml", ".secret", ".json", ".pem", ".conf"].iter().any(|x| n.ends_with(x))).filter(|n| !n.starts_with("kiln") && !n.starts_with('.')).collect()),
    }
}

/// A backup before something risky. Having nothing to back up is fine.
pub fn create_if_any(e: &Engine, id: &str, label: &str) -> Res<()> {
    let _b = e.begin(id)?;
    if worlds(&e.store.dir(id), e.store.get(id)?.kind)?.is_empty() { Ok(()) } else { make(e, id, label).map(|_| ()) }
}

pub fn create(e: &Engine, id: &str, auto: bool) -> Res<String> {
    let _b = e.begin(id)?;
    make(e, id, if auto { "auto" } else { "manual" })
}

fn make(e: &Engine, id: &str, label: &str) -> Res<String> {
    let s = e.store.get(id)?;
    let dir = e.store.dir(id);
    let phase = e.phase(id);
    if matches!(phase, Phase::Starting | Phase::Stopping) { return Err("Wait until the server has finished starting or stopping.".into()) }
    let names = worlds(&dir, s.kind)?;
    if phase == Phase::Running && s.kind.egg().family == Family::Bedrock { return Err("Bedrock worlds can only be copied while the server is off. Stop it, then back up.".into()) }
    if names.is_empty() { return Err("There is no world yet. Start the server once to make it.".into()) }
    let out = e.store.backups(id);
    fs::create_dir_all(&out).say("Could not make the backup folder")?;
    let name = (0..).map(|n| if n == 0 { format!("{label}-{}.zip", now()) } else { format!("{label}-{}-{n}.zip", now()) })
        .find(|n| !out.join(n).exists()).unwrap();
    let part = out.join(format!("{name}.part"));

    let on = phase == Phase::Running && s.kind.can_hold_saves();
    let res = (|| {
        if on { hold_saves(e, id)? }
        zip_worlds(&dir, &names, &part)
    })();
    if on { let _ = e.send(id, "save-on"); } // always, even when the copy failed
    if let Err(x) = res.and_then(|_| fs::rename(&part, out.join(&name)).say("Could not save the backup")) {
        let _ = fs::remove_file(&part);
        return Err(x);
    }
    // Only automatic ones are ever cleaned up. The ones you made stay until you delete them.
    for old in files(&out).iter().filter(|f| f.0.starts_with("auto-")).skip(s.backup_keep as usize) {
        let _ = fs::remove_file(out.join(&old.0));
    }
    let s2 = &s; e.feed.add(id, &s2.name, "backup", if label == "auto" { "auto" } else { "" });
    e.emit("feed", json!({}));
    if !label.starts_with("before") { e.emit("tell", json!({ "kind": "backups", "id": id, "title": format!("{} is backed up", s2.name), "text": "You can go back to this moment in Backups." })); e.drive.nudge(); }
    Ok(name)
}

/// Ask the server to write everything to disk and then leave the files alone.
fn hold_saves(e: &Engine, id: &str) -> Res<()> {
    let live = e.live(id).ok_or("The server is off.")?;
    crate::map::settle(e, id);
    e.send(id, "save-off")?;
    let before = live.saves.load(SeqCst);
    e.send(id, "save-all flush")?;
    let end = Instant::now() + Duration::from_secs(60);
    while live.saves.load(SeqCst) == before {
        if Instant::now() > end || !e.phase(id).is_up() { return Err("The server did not finish saving its world in time.".into()) }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn zip_worlds(dir: &Path, names: &[String], to: &Path) -> Res<()> {
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(to).say("Could not write the backup")?));
    let opt = zip::write::SimpleFileOptions::default().compression_level(Some(3)).large_file(true);
    let mut todo: Vec<PathBuf> = vec![];
    for n in names {
        let p = dir.join(n);
        if p.is_dir() { todo.push(p); continue }
        z.start_file(n.as_str(), opt).say("Could not write the backup")?;
        std::io::copy(&mut fs::File::open(p).say("Could not read the settings")?, &mut z).say("Could not copy the settings")?;
    }
    while let Some(d) = todo.pop() {
        let rel = |p: &Path| p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/");
        z.add_directory(rel(&d), opt).say("Could not write the backup")?;
        for f in fs::read_dir(&d).say("Could not read the world")? {
            let f = f.say("Could not read the world")?;
            let kind = f.file_type().say("Could not read the world")?;
            if kind.is_dir() { todo.push(f.path()) }
            else if kind.is_file() && f.file_name() != "session.lock" { // held open by the running server
                z.start_file(rel(&f.path()), opt).say("Could not write the backup")?;
                let mut from = fs::File::open(f.path()).say("Could not read the world")?;
                std::io::copy(&mut from, &mut z).say("Could not copy the world")?;
            }
        }
    }
    z.finish().say("Could not write the backup")?.flush().say("Could not write the backup")
}

/// Put a backup back. The world being replaced is itself backed up first.
pub fn restore(e: &Engine, id: &str, file: &str) -> Res<()> {
    check_file(file)?;
    let _b = e.begin(id)?;
    e.must_be_stopped(id)?;
    let zip = e.store.backups(id).join(file);
    if !file.ends_with(".zip") || !zip.is_file() { return Err("That backup is gone.".into()) }
    swap(e, id, &|new| sources::unzip(&zip, new, false))
}

/// Where the world is inside a .zip: the folder that holds level.dat, or "" for the top.
pub fn world_in(zip: &Path) -> Option<String> {
    let z = zip::ZipArchive::new(fs::File::open(zip).ok()?).ok()?;
    let mut all: Vec<String> = z.file_names().filter_map(|n| n.strip_suffix("level.dat").filter(|p| p.is_empty() || p.ends_with('/'))).map(String::from).collect();
    all.sort_by_key(|p| p.len());
    all.into_iter().next()
}

/// Play another world on this server. The one that is there now is backed up first.
pub fn bring_world(e: &Engine, id: &str, from: &Path) -> Res<()> {
    let _b = e.begin(id)?;
    e.must_be_stopped(id)?;
    let s = e.store.get(id)?;
    if s.kind.egg().family != Family::Java { return Err("Worlds can only be brought into Java Edition servers.".into()) }
    let level = prop(&e.store.dir(id), "level-name").filter(|l| !l.is_empty()).unwrap_or_else(|| "world".into());
    check_file(&level)?;
    let not = "That is not a Minecraft world. Pick the folder or .zip that has level.dat in it.";
    swap(e, id, &|new| {
        if from.is_dir() {
            if !from.join("level.dat").is_file() { return Err(not.into()) }
            return crate::install::copy_tree(from, &new.join(&level));
        }
        let inside = world_in(from).ok_or(not)?;
        let all = new.join(".all");
        sources::unzip(from, &all, false)?;
        sources::rename(&all.join(inside.trim_end_matches('/')), &new.join(&level)).say("Could not unpack the world")?;
        let _ = fs::remove_dir_all(&all);
        Ok(())
    })
}

/// Put other worlds in place of the current ones, with the current ones backed up. Nothing changes if any step fails.
fn swap(e: &Engine, id: &str, bring: &dyn Fn(&Path) -> Res<()>) -> Res<()> {
    let dir = e.store.dir(id);
    // Unpack fully before touching the current world, so a damaged backup changes nothing.
    let (new, old) = (dir.join(".kiln-restore"), dir.join(".kiln-replaced"));
    if old.exists() { return Err(format!("An earlier restore was cut short. Your previous world is in {}. Move it somewhere safe first.", old.display())) }
    let _ = fs::remove_dir_all(&new);
    let res = (|| {
        fs::create_dir_all(&new).say("Could not make room for the world")?;
        bring(&new)?;
        let current = worlds(&dir, e.store.get(id)?.kind)?;
        if !current.is_empty() { make(e, id, "before-restore")?; }
        fs::create_dir_all(&old).say("Could not swap the worlds")?;
        for n in &current { fs::rename(dir.join(n), old.join(n)).say("Could not move the current world aside")? }
        for f in fs::read_dir(&new).say("Could not swap the worlds")?.flatten() {
            fs::rename(f.path(), dir.join(f.file_name())).say("Could not put the backup in place")?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&new);
    if res.is_ok() {
        let _ = fs::remove_dir_all(&old); // already saved in the "before-restore" backup
    } else if old.exists() {
        // Put the original world back exactly where it was.
        for f in fs::read_dir(&old).into_iter().flatten().flatten() {
            let home = dir.join(f.file_name());
            if home.is_dir() { let _ = fs::remove_dir_all(&home); } // half-restored copy; the zip still has it
            let _ = fs::rename(f.path(), home);
        }
        let _ = fs::remove_dir(&old); // only goes when empty
    }
    res
}

pub fn delete(e: &Engine, id: &str, file: &str) -> Res<String> {
    check_file(file)?;
    let _b = e.begin(id)?;
    e.store.get(id)?;
    let p = e.store.backups(id).join(file);
    if !file.ends_with(".zip") || !p.is_file() { return Err("That backup is gone.".into()) }
    crate::bin::put(e, p, "Could not move the backup to the Recycle Bin")
}
