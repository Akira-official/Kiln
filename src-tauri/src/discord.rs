//! Posts to a Discord channel through a webhook the user makes. Kiln never reads anything there.
use crate::{sources::agent, store::{self, Server}, Res};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, sync::{atomic::{AtomicUsize, Ordering::SeqCst}, mpsc, Mutex, OnceLock}, thread, time::{Duration, Instant}};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Encrypted: whoever has this address can post in the channel.
    pub webhook: String,
    pub joins: bool,
    pub status: bool,
    pub crashes: bool,
    pub link: bool,
}
impl Default for Settings { fn default() -> Self { Settings { webhook: String::new(), joins: true, status: true, crashes: true, link: false } } }

/// What was last known about a server, to tell what is new.
#[derive(Default)]
pub struct Seen { phase: String, players: HashSet<String>, link: String }

struct Post { id: String, url: String, embed: Value }
static WAITING: AtomicUsize = AtomicUsize::new(0);
fn errors() -> &'static Mutex<HashMap<String, String>> { static E: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new(); E.get_or_init(Default::default) }
pub fn error(id: &str) -> String { errors().lock().unwrap().get(id).cloned().unwrap_or_default() }

pub fn check(url: &str) -> Res<String> {
    let u = url.trim();
    let rest = ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/", "https://ptb.discord.com/api/webhooks/", "https://canary.discord.com/api/webhooks/"].iter().find_map(|p| u.strip_prefix(p));
    match rest.and_then(|r| r.split_once('/')) {
        Some((n, t)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && t.len() > 20 && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) => Ok(format!("https://discord.com/api/webhooks/{n}/{t}")),
        _ => Err("That is not a Discord webhook link. It starts with https://discord.com/api/webhooks/".into()),
    }
}

/// Names come from players, so Discord must not read them as formatting.
fn plain(s: &str) -> String { s.chars().flat_map(|c| if "\\*_~`|>[]()#@<:".contains(c) { vec!['\\', c] } else { vec![c] }).collect() }

fn deliver(url: &str, embeds: &[Value]) -> Res<()> {
    let body = json!({ "embeds": embeds, "allowed_mentions": { "parse": [] } });
    for again in [true, false] {
        match agent().post(url).send_json(&body) {
            Ok(_) => return Ok(()),
            Err(ureq::Error::StatusCode(429)) if again => thread::sleep(Duration::from_secs(5)),
            Err(ureq::Error::StatusCode(401 | 403 | 404)) => return Err("Discord no longer accepts this webhook. Make a new one and paste its link.".into()),
            Err(ureq::Error::StatusCode(c)) => return Err(format!("Discord answered with an error ({c}).")),
            Err(_) => return Err("Could not reach Discord.".into()),
        }
    }
    Ok(())
}
fn embed(s: &Server, text: String, color: u32) -> Value { json!({ "author": { "name": s.name }, "description": text, "color": color }) }

pub fn test(s: &Server) -> Res<()> {
    let r = deliver(&store::unseal(&s.discord.webhook)?, &[embed(s, "Kiln is connected. News about this server will show up here.".into(), 0xe8783a)]);
    errors().lock().unwrap().remove(&s.id);
    r
}

fn queue(p: Post) {
    static TX: OnceLock<mpsc::Sender<Post>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Post>();
        thread::spawn(move || while let Ok(first) = rx.recv() {
            // Things that happen together arrive as one message.
            thread::sleep(Duration::from_millis(1200));
            let mut all = vec![first];
            all.extend(rx.try_iter());
            let n = all.len();
            let mut by: Vec<(String, String, Vec<Value>)> = vec![];
            for p in all { match by.iter_mut().find(|b| b.1 == p.url) { Some(b) => b.2.push(p.embed), None => by.push((p.id, p.url, vec![p.embed])) } }
            for (id, url, embeds) in by {
                for part in embeds.chunks(10) {
                    let r = deliver(&url, part);
                    let mut e = errors().lock().unwrap();
                    match r { Ok(()) => { e.remove(&id); } Err(x) => { e.insert(id.clone(), x); } }
                }
            }
            WAITING.fetch_sub(n, SeqCst);
        });
        tx
    });
    WAITING.fetch_add(1, SeqCst);
    let _ = tx.send(p);
}
/// Let the last news out before Kiln quits.
pub fn flush() { let t = Instant::now(); while WAITING.load(SeqCst) > 0 && t.elapsed() < Duration::from_secs(5) { thread::sleep(Duration::from_millis(100)) } }

/// What to post, given how a server looks now. `view` is what the window is shown.
pub fn news(s: &Server, seen: &mut Seen, view: &Value) -> Vec<(String, u32)> {
    let (d, mut out) = (&s.discord, vec![]);
    let phase = view["phase"].as_str().unwrap_or("").to_string();
    let players: HashSet<String> = view["players"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
    let link = view["tunnel"]["live"]["page"].as_str().filter(|p| !p.is_empty()).or(view["tunnel"]["live"]["link"].as_str()).unwrap_or("").to_string();
    if phase != seen.phase {
        match phase.as_str() {
            "running" if d.status => out.push(("**Online.** Come and play.".into(), 0x4fb477)),
            "stopped" if d.status && !seen.phase.is_empty() => out.push(("**Offline.** The server was stopped.".into(), 0x7d8087)),
            "crashed" if d.crashes => out.push((format!("**Crashed.**{}{}", view["doctor"]["report"]["title"].as_str().map(|t| format!(" {}.", plain(t))).unwrap_or_default(), if s.start.after_crash { " Kiln is starting it again." } else { "" }), 0xe5534b)),
            _ => {}
        }
    }
    if d.joins && phase == "running" {
        let line = |who: Vec<&String>, what: &str| { let mut n: Vec<String> = who.into_iter().map(|p| format!("**{}**", plain(p))).collect(); n.sort(); (!n.is_empty()).then(|| format!("{} {what}", n.join(", "))) };
        let count = format!("  ·  {} playing", players.len());
        if let Some(t) = line(players.difference(&seen.players).collect(), "joined") { out.push((t + &count, 0x4fb477)) }
        if let Some(t) = line(seen.players.difference(&players).collect(), "left") { out.push((t + &count, 0x7d8087)) }
    }
    if d.link && !link.is_empty() && link != seen.link { out.push((format!("**Join link**\n`{link}`\nPaste it into Kiln (Join with a link) or the TunnelCraft mod."), 0xe8783a)) }
    // Keep the last link while the tunnel reconnects, so the same one is not posted twice.
    *seen = Seen { phase, players, link: if link.is_empty() { std::mem::take(&mut seen.link) } else { link } };
    out
}
pub fn look(s: &Server, seen: &mut Seen, view: &Value) {
    let all = news(s, seen, view);
    if all.is_empty() || s.discord.webhook.is_empty() { return }
    let Ok(url) = store::unseal(&s.discord.webhook) else { return };
    for (text, color) in all { queue(Post { id: s.id.clone(), url: url.clone(), embed: embed(s, text, color) }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_news_is_posted() {
        let s: Server = serde_json::from_value(json!({ "name": "T", "kind": "paper", "version": "1", "memoryMb": 1, "port": 1, "java": 21, "discord": { "link": true } })).unwrap();
        let v = |p: &str, who: &[&str], l: &str| json!({ "phase": p, "players": who, "tunnel": { "live": { "link": l } } });
        let mut seen = Seen::default();
        let mut go = |x: Value| news(&s, &mut seen, &x).into_iter().map(|n| n.0).collect::<Vec<_>>();
        assert!(go(v("stopped", &[], "")).is_empty(), "nothing on the first look");
        assert_eq!(go(v("running", &[], "")).len(), 1);
        assert!(go(v("running", &["a_b"], "mclink://x")).iter().any(|t| t.contains("a\\_b") && t.contains("1 playing")));
        assert!(go(v("running", &["a_b"], "")).is_empty() && go(v("running", &["a_b"], "mclink://x")).is_empty(), "same link, no news");
        assert_eq!(go(v("crashed", &[], "")), ["**Crashed.**"]);
        assert!(check("https://evil.example/api/webhooks/1/aaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        assert!(check("https://discord.com/api/webhooks/123/aaaaaaaaaaaaaaaaaaaaaaaaaa").is_ok());
    }
}
