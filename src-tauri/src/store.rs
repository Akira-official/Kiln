use crate::{Res, Say};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub use crate::catalog::Kind;

/// What to run, as a path inside the server's folder.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launch {
    Jar(String),
    /// Forge and NeoForge list everything Java needs in one file.
    Args(String),
    Program(String),
    Php(String),
}
impl Default for Launch { fn default() -> Self { Launch::Jar("server.jar".into()) } }

/// Something Kiln does by itself while it is open.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Task {
    pub on: bool,
    /// command, start, stop, restart or backup
    pub action: String,
    pub command: String,
    /// Minutes between runs, or 0 to run at a time of day instead.
    pub every: u32,
    /// Minutes after midnight.
    pub at: u32,
    /// One bit per weekday, Sunday first.
    pub days: u8,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub version: String,
    pub memory_mb: u32,
    pub port: u16,
    pub java: u32,
    #[serde(default)]
    pub seed: String,
    /// Hours between automatic backups; 0 turns them off.
    #[serde(default)]
    pub backup_hours: u32,
    #[serde(default = "five")]
    pub backup_keep: u32,
    /// The server software's own label for an unfinished build, e.g. "alpha".
    #[serde(default)]
    pub early_build: bool,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub launch: Launch,
    /// Loader or build number, for show.
    #[serde(default)]
    pub build: String,
    /// The Minecraft version add-ons must match. Empty for network software.
    #[serde(default)]
    pub game: String,
    /// The modpack this was made from.
    #[serde(default)]
    pub pack: String,
    /// Its version on Modrinth, so friends can get the same pack.
    #[serde(default)]
    pub pack_id: String,
    #[serde(default)]
    pub start: Startup,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub tunnel: crate::tunnel::Settings,
    #[serde(default)]
    pub crossplay: crate::crossplay::Settings,
    #[serde(default)]
    pub discord: crate::discord::Settings,
    /// Name of one of Kiln's pictures, or "own" for a picture the user picked.
    #[serde(default)]
    pub cover: String,
    /// The server this one was copied from.
    #[serde(default)]
    pub copy_of: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Startup {
    /// 0 means the version this server asks for.
    pub java: u32,
    /// Ready-made Java options: "", "aikar" or "zgc".
    pub preset: String,
    pub java_flags: String,
    pub server_args: String,
    pub after_crash: bool,
    pub with_kiln: bool,
}
fn five() -> u32 {
    5
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Ids become folder names, so only accept what `new_id` can produce.
pub fn check_id(id: &str) -> Res<()> {
    let ok = !id.is_empty() && id.len() <= 48 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok { Ok(()) } else { Err("That server does not exist.".into()) }
}

/// A single file name with no way out of its folder.
pub fn check_file(name: &str) -> Res<()> {
    let bad = name.is_empty() || name.len() > 200 || name.starts_with('.') || name.ends_with(['.', ' '])
        || name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    if bad { Err(format!("\"{name}\" is not a usable file name.")) } else { Ok(()) }
}

#[derive(Clone)]
pub struct Store {
    pub home: PathBuf,
}

impl Store {
    pub fn dir(&self, id: &str) -> PathBuf {
        self.home.join("servers").join(id)
    }
    pub fn backups(&self, id: &str) -> PathBuf {
        self.home.join("backups").join(id)
    }

    pub fn list(&self) -> Vec<Server> {
        let mut all: Vec<Server> = fs::read_dir(self.home.join("servers"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| self.get(&e.file_name().to_string_lossy()).ok())
            .collect();
        // The order they were dragged into; new ones come last.
        let order: Vec<String> = fs::read(self.home.join("order.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        all.sort_by_key(|s| (order.iter().position(|o| *o == s.id).unwrap_or(usize::MAX), s.created));
        all
    }

    pub fn set_order(&self, ids: &[String]) -> Res<()> { if ids.len() > 1000 { return Err("That is too many servers.".into()) } write_safely(&self.home.join("order.json"), &serde_json::to_vec(ids).say("Could not save")?) }

    pub fn get(&self, id: &str) -> Res<Server> {
        check_id(id)?;
        let text = fs::read_to_string(self.dir(id).join("kiln.json")).map_err(|_| "That server does not exist.".to_string())?;
        let mut s: Server = serde_json::from_str(&text).say("Could not read this server's kiln.json")?;
        s.id = id.into();
        // Kiln 0.1 did not write this down.
        if s.game.is_empty() && s.kind.egg().family == crate::catalog::Family::Java && s.kind.egg().from != crate::catalog::From::Own { s.game = s.version.clone() }
        Ok(s)
    }

    pub fn save(&self, s: &Server) -> Res<()> {
        check_id(&s.id)?;
        write_safely(&self.dir(&s.id).join("kiln.json"), &serde_json::to_vec_pretty(s).say("Could not save")?)
    }

    pub fn new_id(&self, name: &str) -> String {
        let mut base = String::new();
        for c in name.to_lowercase().chars() {
            if c.is_ascii_alphanumeric() { base.push(c) } else if !base.ends_with('-') { base.push('-') }
        }
        let base: String = base.trim_matches('-').chars().take(36).collect();
        let base = base.trim_matches('-');
        // Windows reserves names such as "con" and "nul", so never use a bare word.
        let base = if base.is_empty() { "world" } else { base };
        (1..).map(|n| format!("{base}-{n}")).find(|id| !self.dir(id).exists() && !self.backups(id).exists()).unwrap()
    }

    pub fn free_port(&self, kind: Kind) -> u16 {
        let used: Vec<u16> = self.list().iter().map(|s| s.port).collect();
        // Bedrock takes the next port too, for IPv6.
        let step = if kind.udp() { 2 } else { 1 };
        (kind.default_port()..u16::MAX).step_by(step).find(|p| !used.contains(p)).unwrap_or(kind.default_port())
    }
}

/// Write beside the target, then swap, so a crash never leaves half a file.
pub fn write_safely(path: &Path, bytes: &[u8]) -> Res<()> {
    let tmp = path.with_extension("kiln-tmp");
    fs::write(&tmp, bytes).say("Could not save")?;
    fs::rename(&tmp, path).say("Could not save")
}

/// Encrypt with Windows, so only this user on this PC can read it back.
pub fn seal(text: &str) -> Res<String> { crypt(text.as_bytes(), true).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()) }
pub fn unseal(hex: &str) -> Res<String> {
    let b: Option<Vec<u8>> = (0..hex.len() / 2).map(|i| hex.get(i * 2..i * 2 + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect();
    String::from_utf8(crypt(&b.ok_or("The saved token is damaged. Paste it again.")?, false)?).say("The saved token is damaged. Paste it again")
}
fn crypt(data: &[u8], lock: bool) -> Res<Vec<u8>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut o = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let (n, m) = (std::ptr::null(), std::ptr::null_mut());
    unsafe {
        let ok = if lock { CryptProtectData(&i, n, n as _, n as _, n as _, 1, &mut o) } else { CryptUnprotectData(&i, m, n as _, n as _, n as _, 1, &mut o) };
        if ok == 0 { return Err("Windows could not protect or open the saved token. Paste it again.".into()) }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        LocalFree(o.pbData as _);
        Ok(v)
    }
}

// ---- server.properties -------------------------------------------------

pub fn read_props(dir: &Path) -> Vec<(String, String)> {
    let bytes = fs::read(dir.join("server.properties")).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|l| !l.trim_start().starts_with(['#', '!']))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), unescape(v.trim_start())))
        .collect()
}

pub fn prop(dir: &Path, key: &str) -> Option<String> {
    read_props(dir).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Change only the given keys; every other line, comments included, stays.
pub fn write_props(dir: &Path, changes: &[(String, String)]) -> Res<()> {
    let path = dir.join("server.properties");
    let old = String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()).into_owned();
    let mut left: Vec<&(String, String)> = changes.iter().collect();
    for (k, _) in changes {
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
            return Err(format!("\"{k}\" is not a valid setting name."));
        }
    }
    let mut out = String::new();
    for line in old.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        match left.iter().position(|(k, _)| Some(k.as_str()) == key) {
            Some(i) => {
                let (k, v) = left.remove(i);
                out += &format!("{k}={}\n", escape(v));
            }
            None => { out += line; out.push('\n') }
        }
    }
    for (k, v) in left {
        out += &format!("{k}={}\n", escape(v));
    }
    write_safely(&path, out.as_bytes())
}

fn escape(v: &str) -> String {
    let mut out = String::new();
    for (i, u) in v.encode_utf16().enumerate() {
        match u {
            0x5c => out.push_str("\\\\"),
            0x0a => out.push_str("\\n"),
            0x0d => {}
            0x20 if i == 0 => out.push_str("\\ "),
            0x20..=0x7e => out.push(u as u8 as char),
            _ => out += &format!("\\u{u:04X}"),
        }
    }
    out
}

fn unescape(v: &str) -> String {
    let mut out: Vec<u16> = vec![];
    let mut it = v.chars();
    while let Some(c) = it.next() {
        let c = if c != '\\' { c } else {
            match it.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('u') => {
                    let hex: String = it.by_ref().take(4).collect();
                    if let Ok(u) = u16::from_str_radix(&hex, 16) { out.push(u) }
                    continue;
                }
                Some(c) => c,
                None => break,
            }
        };
        out.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    String::from_utf16_lossy(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_keep_other_lines_and_round_trip() {
        let d = std::env::temp_dir().join(format!("kiln-props-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("server.properties"), "#Minecraft\nmotd=Old\\: one\nmystery=keep\n").unwrap();
        assert_eq!(prop(&d, "motd").unwrap(), "Old: one");
        let motd = " Zoë's \u{1f525} back\\slash";
        write_props(&d, &[("motd".into(), motd.into()), ("pvp".into(), "false".into())]).unwrap();
        assert_eq!(prop(&d, "motd").unwrap(), motd);
        assert_eq!(prop(&d, "pvp").unwrap(), "false");
        let text = fs::read_to_string(d.join("server.properties")).unwrap();
        assert!(text.starts_with("#Minecraft\n") && text.contains("mystery=keep"));
        assert!(write_props(&d, &[("a=b\nc".into(), "x".into())]).is_err());
        // A value can never start a second setting.
        write_props(&d, &[("motd".into(), "a\nop=1".into())]).unwrap();
        assert!(prop(&d, "op").is_none());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn secrets_are_not_kept_in_the_open() {
        let s = seal("my-token").unwrap();
        assert!(!s.contains("my-token"));
        assert_eq!(unseal(&s).unwrap(), "my-token");
        assert!(unseal("00ff").is_err());
    }

    #[test]
    fn names_cannot_leave_their_folder() {
        for bad in ["..", "../x", "a/b", "a\\b", "C:x", "", ".hidden"] {
            assert!(check_file(bad).is_err(), "{bad}");
            assert!(check_id(bad).is_err(), "{bad}");
        }
        let s = Store { home: std::env::temp_dir().join("kiln-none") };
        assert_eq!(s.new_id("Zoë's World!"), "zo-s-world-1");
        assert_eq!(s.new_id("日本"), "world-1");
    }
}
