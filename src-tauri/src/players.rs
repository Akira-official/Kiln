//! One player: who they are, what they carry and what they have done, from the files Minecraft keeps. And things to do for them
//! or to the world without knowing any command. Kiln never changes those files itself; it only asks the running server.
use crate::{catalog::Family, items::{self, Book}, map, run::{Engine, Phase}, store::Server, world::{unpack, Tag}, Res};
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::Path, sync::Mutex, time::{Duration, Instant, UNIX_EPOCH}};

fn rows(f: &Path) -> Vec<Value> { fs::read(f).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default() }
/// The number Minecraft files somebody under.
pub fn uuid(dir: &Path, who: &str) -> Option<String> {
    ["usercache.json", "ops.json", "whitelist.json", "banned-players.json"].iter().find_map(|f| rows(&dir.join(f)).into_iter().find(|u| u["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(who))).and_then(|u| u["uuid"].as_str().map(|s| s.to_lowercase()))).filter(|u| is_uuid(u))
}
fn is_uuid(u: &str) -> bool { u.len() == 36 && u.bytes().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() }) }
fn known(e: &Engine, id: &str, who: &str) -> Option<String> { let u = uuid(&e.store.dir(id), who); if let Some(u) = &u { e.feed.is(id, who, u) } u.or_else(|| e.feed.uuid(id, who)) }

// ---- the profile ------------------------------------------------------------------------

pub fn profile(e: &Engine, id: &str, who: &str) -> Res<Value> {
    let s = e.store.get(id)?;
    let dir = e.store.dir(id);
    check(&s, who)?;
    let u = known(e, id, who);
    let on = e.view(&s)["players"].as_array().is_some_and(|p| p.iter().any(|p| p == who));
    let in_ = |f: &str| rows(&dir.join(f)).into_iter().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(who)));
    let f = e.feed.folk(id).into_iter().find(|f| f.0 == who).map(|f| f.1).unwrap_or_default();
    let ban = in_("banned-players.json");
    let mut v = json!({ "name": who, "on": on, "op": in_("ops.json").is_some(), "guest": in_("whitelist.json").or(in_("allowlist.json")).is_some(), "banned": ban.is_some(), "why": ban.and_then(|b| b["reason"].as_str().map(String::from)),
        "first": f.first, "last": f.last, "secs": f.secs, "visits": f.visits, "java": s.kind.egg().family == Family::Java, "face": u.as_ref().is_some_and(|u| u.as_bytes()[14] == b'4') });
    let (Some(u), Family::Java) = (u, s.kind.egg().family) else { return Ok(v) };
    let (w, b) = (dir.join(map::level(&dir)), items::book(e, id)?);
    let find = |new: &str, old: &str, x: &str| [w.join("players").join(new), w.join(old)].into_iter().map(|d| d.join(format!("{u}.{x}"))).find(|f| f.is_file());
    if let Some(f) = find("data", "playerdata", "dat") { if let Some(d) = fs::read(&f).ok().and_then(|x| unpack(&x, 32 << 20)).as_deref().and_then(Tag::read) { v["now"] = body(&d, &b, saved(&f)); } }
    if let Some(d) = find("stats", "stats", "json").and_then(|f| fs::read(f).ok()).and_then(|x| serde_json::from_slice::<Value>(&x).ok()) { v["did"] = did(&d, &b); }
    if let Some(d) = find("advancements", "advancements", "json").and_then(|f| fs::read(f).ok()).and_then(|x| serde_json::from_slice::<Value>(&x).ok()) { v["goals"] = goals(&d, &b); }
    Ok(v)
}
fn saved(f: &Path) -> u64 { fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()) }
fn where_(t: Option<&Tag>) -> String { match t { Some(Tag::Str(s)) => String::from_utf8_lossy(s).into(), Some(t) => match t.int() { Some(-1) => "minecraft:the_nether", Some(1) => "minecraft:the_end", _ => "minecraft:overworld" }.into(), None => "minecraft:overworld".into() } }

fn words(t: &Tag) -> Option<String> {
    let s = match t { Tag::Map(_) => t.get("text").and_then(Tag::text).map(String::from)?, t => t.text()?.to_string() };
    // Before 1.21.5 a name was kept as JSON.
    let s = if s.starts_with(['{', '"']) { match serde_json::from_str::<Value>(&s) { Ok(Value::String(s)) => s, Ok(v) => v["text"].as_str().unwrap_or("").to_string() + &v["extra"].as_array().into_iter().flatten().filter_map(|x| x.as_str().or(x["text"].as_str())).collect::<String>(), _ => s } } else { s };
    (!s.trim().is_empty()).then(|| s.chars().take(60).collect())
}
fn item(t: &Tag, b: &Book) -> Option<Value> {
    let id = match t.get("id")? { Tag::Str(s) => String::from_utf8_lossy(s).to_string(), n => format!("minecraft:item_{}", n.int()?) };
    if id == "minecraft:air" { return None }
    let id = if id.contains(':') { id } else { format!("minecraft:{id}") };
    let (new, old) = (t.get("components"), t.get("tag"));
    let c = |k: &str| new.and_then(|n| n.get(&format!("minecraft:{k}")).or(n.get(k)));
    let mut magic: Vec<(String, i64)> = vec![];
    for k in ["enchantments", "stored_enchantments"] { if let Some(Tag::Map(m)) = c(k).map(|m| m.get("levels").unwrap_or(m)) { magic.extend(m.iter().filter_map(|(k, v)| Some((String::from_utf8_lossy(k).to_string(), v.int()?)))) } }
    for k in ["Enchantments", "StoredEnchantments"] { magic.extend(old.and_then(|o| o.get(k)).map(Tag::list).unwrap_or_default().iter().filter_map(|x| Some((x.get("id")?.text()?.to_string(), x.get("lvl")?.int()?)))) }
    let magic: Vec<String> = magic.into_iter().map(|(k, n)| { let w = b.name(&["enchantment"], &k); if n > 1 { format!("{w} {}", ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"].get(n as usize).map_or(n.to_string(), |r| r.to_string())) } else { w } }).collect();
    let called = c("custom_name").and_then(words).or_else(|| old.and_then(|o| o.get("display")?.get("Name")).and_then(words));
    Some(json!({ "id": id, "name": b.name(&["item", "block"], &id), "called": called, "count": t.get("count").or(t.get("Count")).and_then(Tag::int).unwrap_or(1), "worn": c("damage").or(old.and_then(|o| o.get("Damage"))).and_then(Tag::int).unwrap_or(0), "magic": magic }))
}
fn body(d: &Tag, b: &Book, saved: u64) -> Value {
    let list = |k: &str| d.get(k).map(Tag::list).unwrap_or_default();
    let (mut bag, mut worn) = (serde_json::Map::new(), serde_json::Map::new());
    for t in list("Inventory") {
        let (Some(n), Some(i)) = (t.get("Slot").and_then(Tag::int), item(t, b)) else { continue };
        match n { 0..=35 => { bag.insert(n.to_string(), i); } 100..=103 => { worn.insert(["feet", "legs", "chest", "head"][n as usize - 100].into(), i); } -106 | 150 => { worn.insert("offhand".into(), i); } _ => {} }
    }
    for k in ["head", "chest", "legs", "feet", "offhand"] { if let Some(i) = d.get("equipment").and_then(|q| q.get(k)).and_then(|t| item(t, b)) { worn.insert(k.into(), i); } }
    let ender: serde_json::Map<String, Value> = list("EnderItems").iter().filter_map(|t| Some((t.get("Slot")?.int()?.to_string(), item(t, b)?))).collect();
    let at: Vec<f64> = list("Pos").iter().filter_map(Tag::float).filter(|v| v.is_finite()).collect();
    let died = d.get("LastDeathLocation").and_then(|l| { let p = l.get("pos")?.ints(); (p.len() == 3).then(|| json!({ "world": where_(l.get("dimension")), "at": p })) });
    let n = |k: &str| d.get(k).and_then(Tag::float);
    json!({ "saved": saved, "health": n("Health"), "food": n("foodLevel"), "level": n("XpLevel"), "xp": n("XpP"), "mode": n("playerGameType").and_then(|m| ["survival", "creative", "adventure", "spectator"].get(m as usize).copied()), "world": where_(d.get("Dimension")), "at": if at.len() == 3 { json!(at) } else { Value::Null }, "died": died, "hand": n("SelectedItemSlot"), "bag": bag, "worn": worn, "ender": ender })
}
fn did(d: &Value, b: &Book) -> Value {
    let s = &d["stats"];
    let old = !s.is_object();
    let c = |k: &str, before: &str| if old { d[format!("stat.{before}")].as_u64() } else { s["minecraft:custom"][format!("minecraft:{k}")].as_u64() }.unwrap_or(0);
    let far: u64 = if old { d.as_object().into_iter().flatten().filter(|(k, _)| k.ends_with("OneCm") && !k.contains("fall")).filter_map(|(_, v)| v.as_u64()).sum() } else { s["minecraft:custom"].as_object().into_iter().flatten().filter(|(k, _)| k.ends_with("_one_cm") && !k.contains("fall")).filter_map(|(_, v)| v.as_u64()).sum() };
    let top = |sort: &str, names: &[&str]| -> (u64, Vec<Value>) {
        let mut v: Vec<(&String, u64)> = s[format!("minecraft:{sort}")].as_object().into_iter().flatten().filter_map(|(k, n)| Some((k, n.as_u64()?))).collect();
        v.sort_by(|a, z| z.1.cmp(&a.1).then(a.0.cmp(z.0)));
        (v.iter().map(|x| x.1).sum(), v.iter().take(6).map(|(k, n)| json!({ "id": k, "name": b.name(names, k), "n": n })).collect())
    };
    let ((mined, mines), (_, kills), (_, killers), (used, uses), (made, makes)) = (top("mined", &["block", "item"]), top("killed", &["entity"]), top("killed_by", &["entity"]), top("used", &["item", "block"]), top("crafted", &["item", "block"]));
    json!({ "ticks": c("play_time", "playOneMinute").max(c("play_one_minute", "playOneMinute")), "deaths": c("deaths", "deaths"), "mobs": c("mob_kills", "mobKills"), "players": c("player_kills", "playerKills"), "jumps": c("jump", "jump"), "cm": far, "hurt": c("damage_taken", "damageTaken"), "hit": c("damage_dealt", "damageDealt"),
        "alive": c("time_since_death", "timeSinceDeath"), "mined": mined, "mines": mines, "kills": kills, "killers": killers, "used": used, "uses": uses, "made": made, "makes": makes })
}
fn goals(d: &Value, b: &Book) -> Value {
    let mut v: Vec<(String, String)> = d.as_object().into_iter().flatten().filter(|(k, g)| g["done"] == true && !k.contains("recipes/")).map(|(k, g)| (g["criteria"].as_object().into_iter().flatten().filter_map(|c| c.1.as_str()).max().unwrap_or("").to_string(), k.split(':').next_back().unwrap_or(k).replace('/', "."))).collect();
    v.sort_by(|a, z| z.cmp(a));
    json!({ "done": v.len(), "last": v.iter().take(8).map(|(t, k)| json!({ "name": b.word(&format!("advancements.{k}.title")).map(String::from).unwrap_or_else(|| map::nice(k.rsplit('.').next().unwrap_or(k))), "text": b.word(&format!("advancements.{k}.description")), "time": t })).collect::<Vec<_>>() })
}

// ---- how they look -----------------------------------------------------------------------

static NOT_NOW: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// Their skin, from Minecraft's own service. Only players with a real account have one there. Kept for a day.
pub fn skin(e: &Engine, id: &str, who: &str) -> Res<Option<String>> {
    e.store.get(id)?;
    let Some(u) = known(e, id, who).filter(|u| u.as_bytes()[14] == b'4') else { return Ok(None) };
    let f = e.store.home.join("faces").join(format!("{u}.png"));
    let mine = || fs::read(&f).ok().map(|b| items::data_url("png", &b));
    if fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(86400)) { return Ok(mine()) }
    if NOT_NOW.lock().unwrap().get_or_insert_default().get(&u).is_some_and(|t| t.elapsed() < Duration::from_secs(900)) { return Ok(mine()) }
    let got = (|| {
        let v = crate::sources::json(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{}", u.replace('-', "")), &[]).ok()?;
        let t = v["properties"].as_array()?.iter().find(|p| p["name"] == "textures")?["value"].as_str()?;
        let t: Value = serde_json::from_slice(&crate::people::unbase64(&t.replace('+', "-").replace('/', "_"))?).ok()?;
        let hash = t["textures"]["SKIN"]["url"].as_str()?.rsplit('/').next()?.to_string();
        if hash.is_empty() || !hash.bytes().all(|c| c.is_ascii_alphanumeric()) { return None }
        let mut b = vec![];
        std::io::Read::read_to_end(&mut std::io::Read::take(crate::sources::agent().get(format!("https://textures.minecraft.net/texture/{hash}")).call().ok()?.into_body().into_reader(), 200_000), &mut b).ok()?;
        let s = crate::paint::open(&b)?;
        (s.w == 64 && (s.h == 64 || s.h == 32)).then_some(b)
    })();
    match got { Some(b) => { let _ = fs::create_dir_all(f.parent().unwrap()); let _ = crate::store::write_safely(&f, &b); } None => { NOT_NOW.lock().unwrap().get_or_insert_default().insert(u, Instant::now()); } }
    Ok(mine())
}

// ---- things to do ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way { New, Old, Bedrock }
fn number(s: &Server) -> Option<(u32, u32, u32)> { let v = if s.game.is_empty() { &s.version } else { &s.game }; let mut p = v.split(['.', '-', ' ']).map(|x| x.parse::<u32>()); Some((p.next()?.ok()?, p.next()?.ok()?, p.next().and_then(|x| x.ok()).unwrap_or(0))) }
fn way(s: &Server) -> Way { if s.kind.egg().family == Family::Bedrock { Way::Bedrock } else if number(s).is_some_and(|v| v < (1, 13, 0)) { Way::Old } else { Way::New } }
fn check(s: &Server, who: &str) -> Res<()> {
    let bed = s.kind.egg().family == Family::Bedrock;
    let n = who.strip_prefix(['.', '*', '!']).unwrap_or(who);
    let ok = !n.is_empty() && who.chars().count() <= 32 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || (bed && " .'-".contains(c)) || (bed && c.is_alphanumeric())) && who == who.trim();
    if ok { Ok(()) } else { Err("That is not a player's name.".into()) }
}
fn thing(id: &str) -> Res<&str> { let ok = id.len() < 120 && id.split_once(':').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-./:".contains(&c)) && id.matches(':').count() == 1; if ok { Ok(id) } else { Err("That is not an item.".into()) } }
fn line(v: &Value) -> Res<String> { let t: String = v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect(); if t.trim().is_empty() { Err("Type something to say first.".into()) } else { Ok(t.trim().into()) } }

const KITS: [(&str, &[(&str, u32)]); 4] = [
    ("starter", &[("stone_sword", 1), ("stone_pickaxe", 1), ("stone_axe", 1), ("stone_shovel", 1), ("bread", 16), ("torch", 32), ("white_bed", 1)]),
    ("miner", &[("iron_pickaxe", 1), ("iron_shovel", 1), ("torch", 64), ("cooked_beef", 32), ("ladder", 32), ("water_bucket", 1), ("chest", 2)]),
    ("fighter", &[("diamond_sword", 1), ("bow", 1), ("arrow", 64), ("shield", 1), ("iron_helmet", 1), ("iron_chestplate", 1), ("iron_leggings", 1), ("iron_boots", 1), ("golden_apple", 4), ("cooked_beef", 32)]),
    ("builder", &[("oak_planks", 64), ("stone_bricks", 64), ("glass", 64), ("oak_log", 64), ("crafting_table", 1), ("furnace", 1), ("scaffolding", 32), ("oak_door", 3)]),
];

/// The commands behind a button.
fn orders(e: &Engine, s: &Server, who: &str, what: &str, x: &Value) -> Res<Vec<String>> {
    let w = way(s);
    let q = if who.contains(' ') || w == Way::Bedrock { format!("\"{who}\"") } else { who.to_string() };
    let effect = |n: &str, secs: u32, level: u32| match w { Way::New => format!("effect give {q} minecraft:{n} {secs} {level}"), Way::Old => format!("effect {q} minecraft:{n} {secs} {level}"), Way::Bedrock => format!("effect {q} {n} {secs} {level}") };
    let num = |k: &str, lo: i64, hi: i64| x[k].as_i64().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| format!("Pick a number from {lo} to {hi}."));
    let to = |world: &str, at: [f64; 3]| -> Res<Vec<String>> {
        if at.iter().any(|v| !v.is_finite() || v.abs() > 30_000_000.) || at[1].abs() > 4096. || !world.bytes().all(|b| b.is_ascii_alphanumeric() || b":_-./".contains(&b)) { return Err("That place is outside the world.".into()) }
        let p = format!("tp {q} {:.1} {:.1} {:.1}", at[0], at[1], at[2]);
        match w { Way::New => Ok(vec![format!("execute in {world} run {p}")]), _ if world == "minecraft:overworld" => Ok(vec![p]), _ => Err("This version of Minecraft can only do that in the Overworld.".into()) }
    };
    Ok(match what {
        "heal" => vec![effect("instant_health", 1, 10), effect("saturation", 1, 10)],
        "feed" => vec![effect("saturation", 1, 10)],
        "effect" => { let n = x["effect"].as_str().filter(|n| ["night_vision", "water_breathing", "fire_resistance", "speed", "jump_boost", "resistance", "invisibility", "slow_falling", "haste"].contains(n)).ok_or("Pick an effect.")?; vec![effect(n, 600, if matches!(n, "speed" | "haste" | "jump_boost") { 1 } else { 0 })] }
        "clear" => vec![match w { Way::New => format!("effect clear {q}"), _ => format!("effect {q} clear") }],
        "mode" => { let m = x["mode"].as_str().filter(|m| ["survival", "creative", "adventure", "spectator"].contains(m)).ok_or("Pick a game mode.")?; vec![format!("gamemode {m} {q}")] }
        "give" => { let n = num("count", 1, 640)?; let i = thing(x["item"].as_str().unwrap_or(""))?; vec![if w == Way::Bedrock { format!("give {q} {} {n}", i.trim_start_matches("minecraft:")) } else { format!("give {q} {i} {n}") }] }
        "kit" => { if w == Way::Old { return Err("Kits need Minecraft 1.13 or newer.".into()) } let k = KITS.iter().find(|k| x["kit"] == k.0).ok_or("Pick a kit.")?; k.1.iter().map(|(i, n)| if w == Way::Bedrock { format!("give {q} {} {n}", match *i { "white_bed" => "bed", "oak_door" => "wooden_door", i => i }) } else { format!("give {q} minecraft:{i} {n}") }).collect() }
        "xp" => { let n = num("levels", -1000, 1000)?; vec![match w { Way::New => format!("experience add {q} {n} levels"), _ => format!("xp {n}L {q}") }] }
        "tell" => vec![format!("{} {q} {}", if w == Way::Bedrock { "tell" } else { "msg" }, line(&x["text"])?)],
        "to" => { let t = x["to"].as_str().unwrap_or(""); check(s, t)?; vec![format!("tp {q} {}", if t.contains(' ') || w == Way::Bedrock { format!("\"{t}\"") } else { t.into() })] }
        "place" => { let a = &x["at"]; to(x["world"].as_str().unwrap_or("minecraft:overworld"), [0, 1, 2].map(|i| a[i].as_f64().unwrap_or(f64::NAN)))? }
        "spawn" => { let dir = e.store.dir(&s.id); let p = map::start(&dir.join(map::level(&dir))).ok_or("Kiln can't tell where this world's spawn is.")?; to("minecraft:overworld", [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5])? }
        // The world.
        "time" => { let t = match x["time"].as_str() { Some("dawn") => 23500, Some("day") => 1000, Some("noon") => 6000, Some("dusk") => 12500, Some("night") => 14000, _ => return Err("Pick a time.".into()) }; vec![format!("time set {t}")] }
        "weather" => { let t = x["weather"].as_str().filter(|t| ["clear", "rain", "thunder"].contains(t)).ok_or("Pick the weather.")?; vec![format!("weather {t}")] }
        "say" => vec![format!("say {}", line(&x["text"])?)],
        "rule" => { let r = RULES.iter().find(|r| x["rule"] == r.0).ok_or("That is not a rule.")?; vec![format!("gamerule {} {}", if snake(s) { r.0 } else { r.1 }, x["on"] == true)] }
        _ => return Err("Kiln does not know how to do that.".into()),
    })
}
/// Minecraft 1.21.11 gave its rules new names.
const RULES: [(&str, &str); 3] = [("keep_inventory", "keepInventory"), ("mob_griefing", "mobGriefing"), ("advance_time", "doDaylightCycle")];
fn snake(s: &Server) -> bool { way(s) == Way::New && number(s).is_none_or(|v| v >= (1, 21, 11)) }

fn message(l: &str) -> &str { crate::launch::said(l.find("]: ").map_or(l, |i| &l[i + 3..])) }
fn is_bad(t: &str) -> bool { t.contains("<--[HERE]") || ["No player was found", "That player", "Unknown", "Incorrect argument", "Expected", "Invalid", "No entity", "No targets", "Player not found", "Could not", "Couldn't", "Can't", "Cannot", "Syntax error", "Unable to", "Usage:", "There is no", "An unexpected error", "The player"].iter().any(|w| t.starts_with(w)) }
fn is_good(t: &str, who: &str) -> bool { !t.starts_with('<') && ((!who.is_empty() && t.contains(who) && !t.contains(" joined the game") && !t.contains(" left the game")) || ["Set ", "Changed", "Gamerule", "Weather", "Changing", "The time", "[Server]", "[Not Secure]", "Game rule", "Clearing", "Time"].iter().any(|w| t.starts_with(w))) }

/// Do it, and listen to what the server makes of it.
pub fn act(e: &Engine, id: &str, who: &str, what: &str, x: &Value) -> Res<()> {
    let s = e.store.get(id)?;
    if s.kind.egg().family == Family::Proxy { return Err("Players are managed on the servers behind it.".into()) }
    if e.phase(id) != Phase::Running { return Err("Start the server first.".into()) }
    let world = ["time", "weather", "say", "rule"].contains(&what);
    if !world { check(&s, who)?; if !e.view(&s)["players"].as_array().is_some_and(|p| p.iter().any(|p| p == who)) { return Err(format!("{who} is not on right now.")) } }
    for c in orders(e, &s, who, what, x)? {
        let from = e.log_after(id, 0)["next"].as_u64().unwrap_or(0);
        e.send(id, &c)?;
        let t = Instant::now();
        // Silence is fine: servers can be told not to answer.
        'wait: while t.elapsed() < Duration::from_millis(900) {
            std::thread::sleep(Duration::from_millis(25));
            for l in e.log_after(id, from)["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                let m = message(l);
                if is_bad(m) { return Err(format!("The server said: {}", m.chars().take(160).collect::<String>())) }
                if is_good(m, who) { break 'wait }
            }
        }
    }
    Ok(())
}

// ---- the world's rules ---------------------------------------------------------------------------

type Ear = (Instant, HashMap<String, bool>);
static EARS: Mutex<Option<HashMap<String, Ear>>> = Mutex::new(None);
/// Kiln asked for the rules itself, so the answers stay out of the console.
pub fn heard(id: &str, l: &str) -> bool {
    let mut g = EARS.lock().unwrap();
    let Some(ear) = g.as_mut().and_then(|g| g.get_mut(id)).filter(|e| e.0.elapsed() < Duration::from_secs(3)) else { return false };
    let m = message(l);
    for (new, old) in RULES {
        if !m.contains(new) && !m.contains(old) { continue }
        let v = m.trim_end_matches('.').rsplit([' ', '=', ':']).next().unwrap_or("");
        if (m.contains("currently set to") || m.contains(" = ")) && (v == "true" || v == "false") { ear.1.insert(new.into(), v == "true"); return true }
    }
    false
}
pub fn rules(e: &Engine, id: &str) -> Res<Value> {
    let s = e.store.get(id)?;
    if e.phase(id) != Phase::Running || s.kind.egg().family != Family::Java { return Ok(json!({})) }
    EARS.lock().unwrap().get_or_insert_default().insert(id.into(), (Instant::now(), HashMap::new()));
    for r in RULES { e.send(id, &format!("gamerule {}", if snake(&s) { r.0 } else { r.1 }))? }
    let (t, mut v) = (Instant::now(), HashMap::new());
    while t.elapsed() < Duration::from_millis(1500) && v.len() < RULES.len() { std::thread::sleep(Duration::from_millis(25)); v = EARS.lock().unwrap().as_ref().and_then(|g| g.get(id)).map(|e| e.1.clone()).unwrap_or_default(); }
    EARS.lock().unwrap().get_or_insert_default().remove(id);
    Ok(json!(v))
}

/// Have the server write players to the disk, so a profile is not minutes old.
pub fn refresh(e: &Engine, id: &str) -> Res<()> {
    let s = e.store.get(id)?;
    if e.phase(id) != Phase::Running || !s.kind.can_hold_saves() || e.is_busy(id) { return Ok(()) }
    let Some(l) = e.live(id) else { return Ok(()) };
    let was = l.saves.load(std::sync::atomic::Ordering::SeqCst);
    map::save(e, id)?; // its answers stay out of the console
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(8) && l.saves.load(std::sync::atomic::Ordering::SeqCst) == was { std::thread::sleep(Duration::from_millis(40)) }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_are_understood() {
        for t in ["No player was found", "Unknown item 'minecraft:nope'", "...give Steve nope<--[HERE]", "Incorrect argument for command"] { assert!(is_bad(t), "{t}") }
        for t in ["Gave 5 [Diamond] to Steve", "Applied effect Instant Health to Steve", "Set own game mode"] { assert!(is_good(t, "Steve") && !is_bad(t), "{t}") }
        assert!(!is_good("<Steve> hello", "Steve") && !is_good("Steve joined the game", "Steve"));
        assert_eq!(message("[12:00:00] [Server thread/INFO]: Gave"), "Gave");
        assert!(is_uuid("069a79f4-44e9-4726-a5be-fca90e38aaf5") && !is_uuid("../../../../../../../../../etc/passwd..x"));
        assert!(thing("create:wrench").is_ok() && thing("diamond").is_err() && thing("minecraft:diamond 5\nop x").is_err());
    }
    fn head(o: &mut Vec<u8>, t: u8, n: &str) { o.push(t); o.extend((n.len() as u16).to_be_bytes()); o.extend(n.as_bytes()) }
    fn int(o: &mut Vec<u8>, n: &str, v: i32) { head(o, 3, n); o.extend(v.to_be_bytes()) }
    fn short(o: &mut Vec<u8>, n: &str, v: i16) { head(o, 2, n); o.extend(v.to_be_bytes()) }
    fn byte(o: &mut Vec<u8>, n: &str, v: i8) { head(o, 1, n); o.push(v as u8) }
    fn text(o: &mut Vec<u8>, n: &str, v: &str) { head(o, 8, n); o.extend((v.len() as u16).to_be_bytes()); o.extend(v.as_bytes()) }
    fn many(o: &mut Vec<u8>, n: &str, kind: u8, len: i32) { head(o, 9, n); o.push(kind); o.extend(len.to_be_bytes()) }
    #[test]
    fn a_player_from_1_12_and_one_from_today_read_the_same() {
        let b = Book::default();
        // 1.12: armour among the slots, "tag", and a number for the world.
        let mut o = vec![]; head(&mut o, 10, "");
        int(&mut o, "Dimension", -1); int(&mut o, "XpLevel", 7); int(&mut o, "playerGameType", 1);
        many(&mut o, "Inventory", 10, 2);
        byte(&mut o, "Slot", 0); text(&mut o, "id", "minecraft:diamond_sword"); byte(&mut o, "Count", 1); head(&mut o, 10, "tag"); int(&mut o, "Damage", 12); many(&mut o, "Enchantments", 10, 1); text(&mut o, "id", "minecraft:sharpness"); short(&mut o, "lvl", 5); o.push(0); head(&mut o, 10, "display"); text(&mut o, "Name", "{\"text\":\"Biter\"}"); o.push(0); o.push(0); o.push(0);
        byte(&mut o, "Slot", 103); text(&mut o, "id", "minecraft:iron_helmet"); byte(&mut o, "Count", 1); o.push(0);
        o.push(0);
        let v = body(&Tag::read(&o).unwrap(), &b, 1);
        assert_eq!((v["world"].as_str(), v["level"].as_f64(), v["mode"].as_str()), (Some("minecraft:the_nether"), Some(7.), Some("creative")));
        assert_eq!(v["bag"]["0"], json!({ "id": "minecraft:diamond_sword", "name": "Diamond sword", "called": "Biter", "count": 1, "worn": 12, "magic": ["Sharpness V"] }));
        assert_eq!(v["worn"]["head"]["id"], "minecraft:iron_helmet");
        // Today: armour apart, "components", and where they died.
        let mut o = vec![]; head(&mut o, 10, "");
        text(&mut o, "Dimension", "minecraft:the_nether");
        many(&mut o, "Inventory", 10, 1);
        byte(&mut o, "Slot", 0); text(&mut o, "id", "minecraft:diamond_sword"); int(&mut o, "count", 1); head(&mut o, 10, "components"); int(&mut o, "minecraft:damage", 12); head(&mut o, 10, "minecraft:enchantments"); int(&mut o, "minecraft:sharpness", 5); o.push(0); text(&mut o, "minecraft:custom_name", "Biter"); o.push(0); o.push(0);
        head(&mut o, 10, "equipment"); head(&mut o, 10, "head"); text(&mut o, "id", "minecraft:iron_helmet"); int(&mut o, "count", 1); o.push(0); o.push(0);
        head(&mut o, 10, "LastDeathLocation"); text(&mut o, "dimension", "minecraft:the_end"); head(&mut o, 11, "pos"); o.extend(3i32.to_be_bytes()); for n in [5i32, -60, 9] { o.extend(n.to_be_bytes()) } o.push(0);
        o.push(0);
        let w = body(&Tag::read(&o).unwrap(), &b, 1);
        assert_eq!((&w["bag"], &w["worn"], &w["world"]), (&v["bag"], &v["worn"], &v["world"]));
        assert_eq!(w["died"], json!({ "world": "minecraft:the_end", "at": [5, -60, 9] }));
    }
    #[test]
    fn names_from_every_age() {
        assert_eq!(words(&Tag::Str(b"{\"text\":\"Old\",\"extra\":[\" Faithful\"]}")).as_deref(), Some("Old Faithful"));
        assert_eq!(words(&Tag::Str(b"\"Biter\"")).as_deref(), Some("Biter")); assert_eq!(words(&Tag::Str(b"Plain")).as_deref(), Some("Plain"));
    }
}
