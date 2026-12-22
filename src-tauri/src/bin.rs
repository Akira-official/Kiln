//! Deleting that can be undone: everything goes to the Recycle Bin, and can come straight back out.
use crate::{run::Engine, store::now, Res, Say};
use std::path::{Path, PathBuf};

const KEPT: u64 = 1800;
fn plain(p: &Path) -> String { p.to_string_lossy().trim_start_matches(r"\\?\").replace('/', "\\").to_lowercase() }
/// The same place always reads the same, also where Windows shortens a folder's name to something like `RUNNER~1`.
fn full(p: &Path) -> String { plain(&match (p.parent().and_then(|d| d.canonicalize().ok()), p.file_name()) { (Some(d), Some(n)) => d.join(n), _ => p.into() }) }

/// Move something to the Recycle Bin. The answer is what `back` needs to undo it.
pub fn put(e: &Engine, path: PathBuf, held: &str) -> Res<String> {
    let path = std::path::absolute(&path).unwrap_or(path);
    trash::delete(&path).say(held)?;
    let token = crate::tunnel::new_token();
    let mut b = e.binned.lock().unwrap();
    b.retain(|_, (_, t)| now().saturating_sub(*t) < KEPT);
    b.insert(token.clone(), (path, now()));
    Ok(token)
}
pub fn back(e: &Engine, token: &str) -> Res<()> {
    let (path, _) = e.binned.lock().unwrap().get(token).cloned().ok_or("That can no longer be undone here. Look in the Recycle Bin.")?;
    if path.exists() { return Err("Something with that name is there again, so it was left in the Recycle Bin.".into()) }
    let (want, name) = (full(&path), path.file_name().map(|n| n.to_ascii_lowercase()));
    let item = trash::os_limited::list().say("Could not open the Recycle Bin")?.into_iter().filter(|i| Some(i.name.to_ascii_lowercase()) == name && full(&i.original_path()) == want).max_by_key(|i| i.time_deleted).ok_or("It is no longer in the Recycle Bin.")?;
    trash::os_limited::restore_all([item]).say("Windows could not bring it back")?;
    e.binned.lock().unwrap().remove(token);
    Ok(())
}
