//! Puts a problem report together with private things taken out. It is only ever shown to the owner:
//! sending it is their own click, in their own browser.
use crate::{doctor, people, run::{self, Engine}, store::prop};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, io::Write, path::Path, sync::OnceLock};

/// Kiln's own crashes are written down, so a report can say what happened.
pub fn watch_panics(home: &Path) {
    let f = home.join("faults.txt");
    if fs::metadata(&f).is_ok_and(|m| m.len() > 200_000) { let _ = fs::remove_file(&f); }
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if let Ok(mut o) = fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = writeln!(o, "{} v{}: {}", crate::store::now(), env!("CARGO_PKG_VERSION"), p.to_string().replace('\n', " ")); }
        old(p)
    }));
}
fn windows() -> &'static str {
    static W: OnceLock<String> = OnceLock::new();
    W.get_or_init(|| {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("cmd.exe").args(["/c", "ver"]).creation_flags(0x0800_0000).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        out.split_once("Version ").map(|v| v.1.trim_end_matches(']').to_string()).unwrap_or("unknown".into())
    })
}

const SECRET: [&str; 12] = ["password", "passwd", "token", "secret", "webhook", "apikey", "api-key", "api_key", "auth-key", "private", "credential", "rcon"];
/// Take out what a stranger should not read: addresses, links, codes, passwords, chat, names and folders.
pub fn clean(line: &str, names: &[String]) -> String {
    // What people say to each other is nobody's business, and commands can hold passwords.
    let body = line.find("]: ").map_or(0, |i| i + 3);
    let said = crate::launch::said(&line[body..]).trim_start_matches("[Not Secure] ");
    if said.starts_with('<') && said.contains("> ") { return format!("{}(chat message hidden)", &line[..body]) }
    if let Some(i) = line.find("issued server command:") { return clean(&line[..i], names) + "issued server command: (hidden)" }
    let low = line.to_lowercase();
    if low.is_char_boundary(line.len()) && low.len() == line.len() { if let Some(i) = SECRET.iter().filter_map(|s| low.find(s)).min() { if let Some(j) = line[i..].find(['=', ':']).filter(|j| *j < 40 && !line[i + j + 1..].trim().is_empty()) { return clean(&line[..i], names) + &line[i..=i + j] + " (hidden)" } } }
    let mut out = String::with_capacity(line.len());
    for (k, word) in line.split(' ').enumerate() {
        if k > 0 { out.push(' ') }
        let bare = word.trim_matches(|c: char| "\"'()[]<>,;".contains(c));
        let lw = bare.to_lowercase();
        if lw.contains("://") {
            let host = lw.split("://").nth(1).unwrap_or("").split(['/', '?', ':']).next().unwrap_or("");
            let open = ["github.com", "modrinth.com", "papermc.io", "minecraft.net", "mojang.com", "fabricmc.net", "neoforged.net", "minecraftforge.net", "geysermc.org", "adoptium.net", "aka.ms"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")));
            out += &if open { word.split('?').next().unwrap_or("").to_string() } else { word.replace(bare, "(link hidden)") }; continue;
        }
        if lw.contains(".trycloudflare.com") { out += &word.replace(bare, "(link hidden)"); continue }
        if bare.contains('@') && bare.split('@').nth(1).is_some_and(|d| d.contains('.')) { out += &word.replace(bare, "(email hidden)"); continue }
        // Long runs of mixed letters and digits: keys, sessions, player numbers.
        let run = bare.len() >= 24 && bare.chars().all(|c| c.is_ascii_alphanumeric() || "-_+/=".contains(c)) && bare.chars().filter(|c| c.is_ascii_digit()).count() >= 4 && !lw.ends_with(".jar") && bare.matches('/').count() < 2;
        if run { out += &word.replace(bare, "(code hidden)"); continue }
        out += word;
    }
    // C:\Users\someone and /home/someone name a person.
    for root in ["\\Users\\", "/Users/", "\\users\\", "/home/"] { let mut from = 0; while let Some(i) = out[from..].find(root) { let s = from + i + root.len(); let e = out[s..].find(['\\', '/', '"', '\'', ':', ')']).map_or(out.len(), |j| s + j); out.replace_range(s..e, "(you)"); from = s + 5; } }
    let mut out = people::hide_addresses(&out);
    for (i, n) in names.iter().enumerate() { if n.chars().count() >= 3 { out = swap_word(&out, n, &format!("Player{}", i + 1)) } }
    out
}
fn swap_word(s: &str, what: &str, with: &str) -> String {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find(what) {
        let end = i + what.len();
        let inside = part(rest[..i].chars().next_back().or(out.chars().next_back().filter(|_| i == 0))) || part(rest[end..].chars().next());
        out += &rest[..i]; out += if inside { what } else { with };
        rest = &rest[end..];
    }
    out + rest
}

/// The report for one server, or for Kiln itself. `faults` are errors the window noticed.
pub fn make(e: &Engine, id: Option<&str>, faults: &[String]) -> Value {
    let a = run::about(&e.store.home);
    let mut names: BTreeSet<String> = BTreeSet::new();
    let view = e.people.view("");
    if let Some(n) = view["me"]["name"].as_str() { names.insert(n.into()); }
    for f in view["friends"].as_array().into_iter().flatten() { if let Some(n) = f["name"].as_str() { names.insert(n.into()); } }
    if let Ok(u) = std::env::var("USERNAME") { names.insert(u); }
    let gb = |mb: u64| format!("{:.1} GB", mb as f64 / 1024.0);
    let mut t = vec![format!("Kiln {}, Windows {}", env!("CARGO_PKG_VERSION"), windows()), format!("Memory: {} free of {}. Disk: {} free", gb(a["freeMb"].as_u64().unwrap_or(0)), gb(a["totalMb"].as_u64().unwrap_or(0)), gb(a["freeDisk"].as_u64().unwrap_or(0) >> 20))];
    let mut about = String::new();
    if let Some(s) = id.and_then(|id| e.store.get(id).ok()) {
        let dir = e.store.dir(&s.id);
        for (n, _) in e.feed.folk(&s.id) { names.insert(n); }
        for f in ["usercache.json", "whitelist.json", "ops.json", "banned-players.json"] { for u in fs::read(dir.join(f)).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default() { if let Some(n) = u["name"].as_str() { names.insert(n.into()); } } }
        let v = e.view(&s);
        for p in v["players"].as_array().into_iter().flatten() { if let Some(p) = p.as_str() { names.insert(p.into()); } }
        let names: Vec<String> = names.iter().cloned().collect();
        about = format!("{} {}", s.kind.egg().name, s.version);
        t.push(format!("Server: {about}, Java {}, {} MB, {}", s.java, s.memory_mb, v["phase"].as_str().unwrap_or("")));
        let set: Vec<String> = ["online-mode", "view-distance", "simulation-distance", "max-players"].iter().filter_map(|k| Some(format!("{k}={}", prop(&dir, k)?))).collect();
        if !set.is_empty() { t.push(format!("Settings: {}", set.join(", "))) }
        t.push(format!("Join link: {}. Bedrock and Java together: {}", if s.tunnel.on { "on" } else { "off" }, if v["crossplay"]["on"] == true || v["crossplay"] == true { "on" } else { "off" }));
        for what in ["plugins", "mods"] {
            let mut j: Vec<String> = fs::read_dir(dir.join(what)).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.ends_with(".jar")).collect();
            j.sort();
            if !j.is_empty() { let n = j.len(); j.truncate(80); t.push(format!("{}: {}{}", if what == "mods" { "Mods" } else { "Plugins" }, j.join(", "), if n > 80 { format!(" and {} more", n - 80) } else { String::new() })) }
        }
        let d = doctor::view(e, &s.id);
        if let Some(r) = d["report"].as_object() { t.push(format!("\nCrash doctor: {}. {}", clean(r["title"].as_str().unwrap_or(""), &names), clean(r["why"].as_str().unwrap_or(""), &names))) }
        let mut log = e.log(&s.id);
        if log.is_empty() { log = fs::read(dir.join("logs/latest.log")).map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(60_000)..]).lines().skip(1).map(String::from).collect()).unwrap_or_default() }
        // Errors from earlier matter as much as the last lines.
        let (from, bad) = (log.len().saturating_sub(100), |l: &&String| l.contains("ERROR") || l.contains("Exception") || l.contains("WARN"));
        let early: Vec<&String> = log[..from].iter().filter(bad).take(30).collect();
        if !early.is_empty() { t.push("\nEarlier warnings:".into()); t.extend(early.into_iter().map(|l| clean(l, &names))) }
        if from < log.len() { t.push("\nLast console lines:".into()); t.extend(log[from..].iter().map(|l| clean(l, &names))) }
    }
    let names: Vec<String> = names.into_iter().collect();
    let own: Vec<String> = fs::read_to_string(e.store.home.join("faults.txt")).unwrap_or_default().lines().rev().take(8).map(String::from).collect();
    if !own.is_empty() || !faults.is_empty() { t.push("\nKiln's own errors:".into()); t.extend(own.iter().chain(faults.iter().take(20)).map(|l| clean(&l.chars().take(400).collect::<String>(), &names))) }
    json!({ "about": about, "version": env!("CARGO_PKG_VERSION"), "details": t.join("\n") })
}

/// The page on GitHub with the form already filled in. Very long addresses are refused, so the details may be cut.
pub fn address(what: &str, about: &str, details: &str) -> (String, bool) {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let title: String = what.lines().next().unwrap_or("").chars().take(80).collect();
    let mut u = format!("https://github.com/Akira-official/Kiln/issues/new?template=bug.yml&title={}&what={}&server={}&version={}", enc(&title), enc(&what.chars().take(1200).collect::<String>()), enc(about), env!("CARGO_PKG_VERSION"));
    let (mut room, mut some, mut cut) = (6200usize.saturating_sub(u.len()), String::new(), false);
    for l in details.lines() { let e = enc(l) + "%0A"; if e.len() > room { cut = true; break } room -= e.len(); some += &e }
    u += &format!("&details={some}");
    (u, cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_things_are_taken_out() {
        let n = ["Steve_9".to_string(), "Al".into()];
        let c = |s: &str| clean(s, &n);
        assert_eq!(c("[12:00:00 INFO]: Steve_9[/203.0.113.9:51234] logged in"), "[12:00:00 INFO]: Player1[/(address hidden)] logged in");
        assert_eq!(c("[12:00:00 INFO]: <Steve_9> my door code is 1234"), "[12:00:00 INFO]: (chat message hidden)");
        assert_eq!(c("[12:00:00 INFO]: [Not Secure] <Bob> hi"), "[12:00:00 INFO]: (chat message hidden)");
        assert_eq!(c("[12:00:00 INFO]: System chat: <Bob> my code is 1234"), "[12:00:00 INFO]: (chat message hidden)");
        assert_eq!(c("[1 INFO]: Steve_9 issued server command: /login hunter2"), "[1 INFO]: Player1 issued server command: (hidden)");
        for (s, gone) in [("rcon.password=hunter2", "hunter2"), ("Webhook: https://discord.com/api/webhooks/1/abc", "abc"), ("see https://quiet-river.trycloudflare.com/join?k=1", "quiet"), ("open mclink://abc.example/x now", "example"), ("mail me@home.org please", "home.org"), ("id 069a79f4-44e9-4726-a5be-fca90e38aaf5", "069a"), (r"at C:\Users\Anna Lee\Kiln\servers\x", "Anna"), ("Bot token is: MTk4NjIyNDgzNDcx", "MTk4"), ("from [2001:db8::7]:25565", "db8")] { assert!(!c(s).contains(gone), "{} -> {}", s, c(s)) }
        // What helps stays: errors, versions and well known sites.
        for s in ["[12:00:00 ERROR]: Could not load 'plugins/Shop-1.2.jar'", "java.lang.NoClassDefFoundError: com/flowpowered/math/vector/Vector3i", "Get it at https://modrinth.com/mod/flywheel", "Steve_99 is someone else", "Altogether fine"] { assert_eq!(c(s), s) }
    }
    #[test]
    fn the_address_stays_short_enough() {
        let (u, cut) = address("It broke & then?\nmore", "Paper 1", &"x y\n".repeat(5000));
        assert!(cut && u.len() < 6400 && u.contains("title=It%20broke%20%26%20then%3F&"));
        assert!(!address("a", "", "b").1);
    }
}
