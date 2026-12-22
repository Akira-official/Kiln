#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use kiln_engine::{copies, items, players,
    addons, backup, bin, catalog::{self, Kind}, files, install, mods,
    run::{self, Change, Engine, NewServer},
    play, store, tasks, tunnel, update,
    Res, Say,
};
use serde_json::Value;
use std::{path::PathBuf, sync::{Arc, Mutex, OnceLock}, thread, time::Duration};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder,
};

type E<'a> = State<'a, Arc<Engine>>;

#[tauri::command(async)]
fn about(e: E) -> Value { let mut v = run::about(&e.store.home); v["atLogin"] = at_login().into(); v["javas"] = kiln_engine::sources::javas(&e.store.home).into(); v }
#[tauri::command(async)]
fn kinds() -> Value { catalog::list() }
#[tauri::command(async)]
fn servers(e: E) -> Vec<Value> { e.store.list().iter().map(|s| e.view(s)).collect() }
#[tauri::command(async)]
fn versions(kind: Kind) -> Res<Vec<String>> { install::versions(kind) }
#[tauri::command(async)]
fn pack_search(query: String) -> Res<Value> { install::pack_search(&query) }
#[tauri::command(async)]
fn pack_versions(project: String) -> Res<Value> { install::pack_versions(&project) }
#[tauri::command(async)]
fn create(e: E, spec: NewServer) -> Res<Value> { e.create(spec) }
#[tauri::command(async)]
fn change(e: E, id: String, to: Change) -> Res<Value> { e.change(&id, to) }
#[tauri::command(async)]
fn delete(e: E, id: String) -> Res<String> { e.delete(&id) }
#[tauri::command(async)]
fn agree(e: E, id: String) -> Res<()> { e.agree_eula(&id) }
#[tauri::command(async)]
fn start(e: E, id: String) -> Res<()> { e.inner().start(&id) }
#[tauri::command(async)]
fn stop(e: E, id: String) -> Res<()> { e.stop(&id) }
#[tauri::command(async)]
fn restart(e: E, id: String) -> Res<()> { e.inner().restart(&id) }
#[tauri::command(async)]
fn reinstall(e: E, id: String, kind: String, version: String) -> Res<Value> { e.reinstall(&id, &kind, &version) }
#[tauri::command(async)]
fn kill(e: E, id: String) -> Res<()> { e.kill(&id) }
#[tauri::command(async)]
fn send(e: E, id: String, command: String) -> Res<()> { e.send(&id, &command) }
#[tauri::command(async)]
fn log(e: E, id: String) -> Vec<String> { e.log(&id) }
#[tauri::command(async)]
fn stats(e: E, id: String) -> Value { e.stats(&id) }
#[tauri::command(async)]
fn graph(e: E, id: String, secs: u64) -> Vec<Value> { e.graph(&id, secs.clamp(60, 3600)) }
#[tauri::command(async)]
fn bring_back(e: E, token: String) -> Res<()> { bin::back(&e, &token) }
#[tauri::command(async)]
fn order_set(e: E, ids: Vec<String>) -> Res<()> { e.store.set_order(&ids) }
#[tauri::command(async)]
fn world_import(e: E, id: String, from: PathBuf) -> Res<()> { backup::bring_world(&e, &id, &from) }
#[tauri::command(async)]
fn drop_look(paths: Vec<PathBuf>) -> Vec<Value> { paths.iter().take(200).map(|p| serde_json::json!({ "path": p, "name": p.file_name().map(|n| n.to_string_lossy().into_owned()), "is": files::look(p) })).collect() }
#[tauri::command(async)]
fn feed(e: E) -> Vec<Value> { e.feed.recent(120).into_iter().map(|x| serde_json::json!(x)).collect() }
#[tauri::command(async)]
fn feed_clear(e: E) { e.feed.clear() }
#[tauri::command(async)]
fn folk(e: E, id: String) -> Vec<Value> { e.feed.folk(&id).into_iter().map(|(n, f)| serde_json::json!({ "name": n, "first": f.first, "last": f.last, "secs": f.secs, "visits": f.visits })).collect() }
#[tauri::command(async)]
fn player(e: E, id: String, who: String, fresh: bool) -> Res<Value> { if fresh { players::refresh(&e, &id)? } players::profile(&e, &id, &who) }
#[tauri::command(async)]
fn player_skin(e: E, id: String, who: String) -> Res<Option<String>> { players::skin(&e, &id, &who) }
#[tauri::command(async)]
fn player_act(e: E, id: String, who: String, what: String, with: Value) -> Res<()> { players::act(&e, &id, &who, &what, &with) }
#[tauri::command(async)]
fn world_rules(e: E, id: String) -> Res<Value> { players::rules(&e, &id) }
#[tauri::command(async)]
fn items_all(e: E, id: String) -> Res<Vec<(String, String)>> { Ok(items::book(&e, &id)?.items.clone()) }
#[tauri::command(async)]
fn items_look(e: E, id: String, ids: Vec<String>) -> Res<Value> { items::pictures(&e, &id, &ids) }
#[tauri::command(async)]
fn copy_size(e: E, id: String) -> Res<[u64; 3]> { copies::size(&e, &id) }
#[tauri::command(async)]
fn copy_make(e: E, id: String, name: String, world: bool) -> Res<Value> { copies::copy(&e, &id, &name, world) }
#[tauri::command(async)]
fn drive(e: E) -> Value { e.drive.view(&e) }
#[tauri::command(async)]
fn drive_start(e: E) -> Res<Value> { e.drive.start(e.people.client()) }
#[tauri::command(async)]
fn drive_poll(e: E) -> Res<Value> { let v = e.drive.poll(e.people.client())?; if v["wait"] != true { kiln_engine::drive::tell(&e) } Ok(v) }
#[tauri::command(async)]
fn drive_leave(e: E) -> Res<()> { e.drive.leave()?; kiln_engine::drive::tell(&e); Ok(()) }
#[tauri::command(async)]
fn drive_choose(e: E, auto: bool, keep: u32, limit: u32, off: Vec<String>) -> Res<()> { e.drive.choose(auto, keep, limit, off)?; kiln_engine::drive::tell(&e); Ok(()) }
#[tauri::command(async)]
fn drive_space(e: E) -> Res<Value> { e.drive.space(&e) }
#[tauri::command(async)]
fn drive_all(e: E) -> Res<Value> { e.drive.all(&e) }
#[tauri::command(async)]
fn drive_push(e: E, id: String, file: String) -> Res<()> { e.drive.push(&e, &id, &file) }
#[tauri::command(async)]
fn drive_stop(e: E) { e.drive.stop(&e) }
#[tauri::command(async)]
fn drive_drop(e: E, id: String, back: bool) -> Res<()> { e.drive.drop_copy(&e, &id, back) }
#[tauri::command(async)]
fn drive_restore(e: E, id: String, copy: String) -> Res<()> { e.drive.restore(&e, &id, &copy) }
#[tauri::command(async)]
fn drive_revive(e: E, folder: String, copy: String) -> Res<Value> { e.drive.revive(&e, &folder, &copy) }

// ---- how the window looks ---------------------------------------------------

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Look { theme: String, dark: bool, glass: bool, zoom: f64 }
impl Default for Look { fn default() -> Self { Look { theme: "system".into(), dark: true, glass: true, zoom: 1.0 } } }
fn look_file(e: &Engine) -> PathBuf { e.store.home.join("look.json") }
fn read_look(e: &Engine) -> Look { std::fs::read(look_file(e)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
/// The frosted window needs Windows 11.
fn frosts() -> bool {
    static YES: OnceLock<bool> = OnceLock::new();
    *YES.get_or_init(|| {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("reg.exe").args(["query", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "/v", "CurrentBuildNumber"]).creation_flags(0x0800_0000).output().ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().last().and_then(|b| b.parse::<u32>().ok())).is_some_and(|b| b >= 22000)
    })
}
fn dress(w: &tauri::WebviewWindow, l: &Look) -> bool {
    use tauri::{utils::{config::WindowEffectsConfig, WindowEffect}, Theme};
    let _ = w.set_theme(match l.theme.as_str() { "system" => None, "light" => Some(Theme::Light), _ => Some(Theme::Dark) });
    let on = l.glass && l.theme != "black" && frosts();
    let fx = WindowEffectsConfig { effects: vec![if l.dark { WindowEffect::MicaDark } else { WindowEffect::MicaLight }], state: None, radius: None, color: None, interactive: false };
    let done = w.set_effects(if on { Some(fx) } else { None }).is_ok();
    let _ = w.set_zoom(l.zoom.clamp(0.7, 1.6));
    on && done
}
#[tauri::command(async)]
fn look(app: AppHandle, e: E, to: Look) -> bool {
    let _ = serde_json::to_vec(&to).map(|b| store::write_safely(&look_file(&e), &b));
    app.get_webview_window("main").is_some_and(|w| dress(&w, &to))
}

// ---- the map -------------------------------------------------------------------

use kiln_engine::{map, report};
#[tauri::command(async)]
fn map_view(e: E, id: String) -> Res<Value> { map::view(&e, &id) }
#[tauri::command(async)]
fn map_ask(e: E, id: String) -> Res<()> { map::ask(&e, &id) }
#[tauri::command(async)]
fn map_grow(e: E, id: String, world: String, place: Option<[i32; 2]>, rings: u32) -> Res<()> { map::grow(&e, &id, &world, place, rings) }
#[tauri::command(async)]
fn map_halt(e: E, id: String) { map::halt(&e, &id) }
#[tauri::command(async)]
fn map_tile(e: E, id: String, world: String, x: i32, z: i32, step: usize) -> Res<tauri::ipc::Response> { map::tile(&e, &id, &world, x, z, step).map(tauri::ipc::Response::new) }
#[tauri::command(async)]
fn map_far(e: E, id: String, world: String, x: i32, z: i32) -> Res<tauri::ipc::Response> { map::far(&e, &id, &world, x, z).map(tauri::ipc::Response::new) }
#[tauri::command(async)]
fn map_paint() -> tauri::ipc::Response { tauri::ipc::Response::new(kiln_engine::paint::packed()) }
#[tauri::command(async)]
fn map_patch(e: E, id: String, world: String, x: i32, z: i32) -> Res<tauri::ipc::Response> { map::patch(&e, &id, &world, x, z).map(tauri::ipc::Response::new) }
#[tauri::command(async)]
fn map_spot(e: E, id: String, world: String, x: i32, z: i32) -> Res<Value> { map::spot(&e, &id, &world, x, z) }
#[tauri::command(async)]
fn map_rest(e: E) { map::rest(&e) }
/// The picture arrives as plain bytes, with the server's id in a header.
#[tauri::command(async)]
fn map_keep(app: AppHandle, e: E, request: tauri::ipc::Request) -> Res<String> {
    let id = request.headers().get("server").and_then(|h| h.to_str().ok()).unwrap_or("").to_string();
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else { return Err("That is not a picture.".into()) };
    let f = map::keep_picture(&e, &id, png, &app.path().picture_dir().say("Could not find your Pictures folder")?)?;
    Ok(f.to_string_lossy().into())
}
#[tauri::command(async)]
fn report_make(e: E, id: Option<String>, faults: Vec<String>) -> Value { report::make(&e, id.as_deref(), &faults) }
/// Opens the filled-in form in the browser. True when the details did not all fit.
#[tauri::command(async)]
fn report_open(what: String, about: String, details: String) -> Res<bool> {
    let (url, cut) = report::address(&what, &about, &details);
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn().say("Could not open your browser")?;
    Ok(cut)
}

// ---- Windows notifications ------------------------------------------------------

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Bell { crashes: bool, joins: bool, backups: bool }
impl Default for Bell { fn default() -> Self { Bell { crashes: true, joins: true, backups: false } } }
struct Bells(Mutex<Bell>);
#[tauri::command]
fn bell(b: State<Bells>) -> Bell { b.0.lock().unwrap().clone() }
#[tauri::command(async)]
fn bell_set(e: E, b: State<Bells>, to: Bell) -> Res<()> { store::write_safely(&e.store.home.join("bell.json"), &serde_json::to_vec(&to).say("Could not save")?)?; *b.0.lock().unwrap() = to; Ok(()) }
#[tauri::command(async)]
fn bell_test(app: AppHandle) -> Res<()> { toast(&app, "Notifications work", "This is how Kiln tells you about crashes, friends and backups.", "") }
fn toast(app: &AppHandle, title: &str, text: &str, id: &str) -> Res<()> {
    let (app, id) = (app.clone(), id.to_string());
    tauri_winrt_notification::Toast::new("app.kiln.servers").title(title).text1(text)
        .on_activated(move |_| { let (a, id) = (app.clone(), id.clone()); let _ = app.run_on_main_thread(move || { show(&a); if !id.is_empty() { let _ = a.emit("open", id); } }); Ok(()) })
        .show().say("Windows did not show the notification")
}
/// Only when the owner is not already looking at Kiln.
fn ring(app: &AppHandle, v: &Value) {
    let Some(b) = app.try_state::<Bells>().map(|b| b.0.lock().unwrap().clone()) else { return };
    if !match v["kind"].as_str() { Some("crashes") => b.crashes, Some("joins") => b.joins, Some("backups") => b.backups, _ => false } { return }
    if app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) { return }
    let _ = toast(app, v["title"].as_str().unwrap_or("Kiln"), v["text"].as_str().unwrap_or(""), v["id"].as_str().unwrap_or(""));
}

/// The clipboard, but only when it holds a join link. Nothing else ever reaches the page.
#[tauri::command(async)]
fn clip_link() -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT};
    let text = unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None }
        let h = GetClipboardData(CF_UNICODETEXT as u32);
        let mut out = None;
        if !h.is_null() {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() { let most = (GlobalSize(h) / 2).min(600); let s = std::slice::from_raw_parts(p, most); out = Some(String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(most)])); GlobalUnlock(h); }
        }
        CloseClipboard();
        out?
    };
    let t = text.trim();
    (!t.contains(char::is_whitespace) && (t.starts_with("mclink://") || (t.starts_with("https://") && t.contains("/#") && t.len() < 400))).then(|| t.to_string())
}
#[tauri::command(async)]
fn props(e: E, id: String) -> Res<Vec<(String, String)>> { e.store.get(&id)?; Ok(store::read_props(&e.store.dir(&id))) }
#[tauri::command(async)]
fn set_props(e: E, id: String, to: Vec<(String, String)>) -> Res<()> {
    let _b = e.begin(&id)?;
    e.store.get(&id)?;
    store::write_props(&e.store.dir(&id), &to)?;
    e.changed(&id);
    Ok(())
}
#[tauri::command(async)]
fn doctor_fix(e: E, id: String, time: u64, n: usize) -> Res<()> { kiln_engine::doctor::apply(&e, &id, time, n) }
#[tauri::command(async)]
fn doctor_undo(e: E, id: String) -> Res<()> { kiln_engine::doctor::undo(&e, &id) }
#[tauri::command]
fn doctor_dismiss(e: E, id: String) -> Res<()> { kiln_engine::doctor::dismiss(&e, &id) }
#[tauri::command(async)]
fn addon_search(e: E, id: String, what: String, ask: addons::Ask) -> Res<Value> { addons::search(&e, &id, &what, &ask) }
#[tauri::command(async)]
fn addon_updates(e: E, id: String, what: String, fresh: bool) -> Res<Value> { mods::updates(&e, &id, &what, fresh) }
#[tauri::command(async)]
fn addon_update(e: E, id: String, what: String, files: Vec<String>) -> Res<Vec<String>> { mods::update(&e, &id, &what, &files) }
#[tauri::command(async)]
fn addon_undo(e: E, id: String) -> Res<Vec<String>> { mods::undo(&e, &id) }
#[tauri::command(async)]
fn addon_hold(e: E, id: String, what: String, file: String, on: bool) -> Res<()> { mods::hold(&e, &id, &what, &file, on) }
#[tauri::command(async)]
fn addon_off(e: E, id: String, what: String, files: Vec<String>) -> Res<()> { mods::off(&e, &id, &what, &files) }
#[tauri::command(async)]
fn addon_detail(e: E, id: String, what: String, project: String) -> Res<Value> { mods::detail(&e, &id, &what, &project) }
/// The project behind the name another mod calls it by.
#[tauri::command(async)]
fn addon_find(name: String) -> Res<String> { kiln_engine::doctor::project(&name) }
#[tauri::command(async)]
fn addon_list(e: E, id: String, what: String) -> Res<Value> { mods::view(&e, &id, &what) }
#[tauri::command(async)]
fn addon_files(e: E, id: String, what: String, files: Vec<PathBuf>) -> Res<()> { addons::bring_in(&e, &id, &what, &files) }
#[tauri::command(async)]
fn addon_install(e: E, id: String, what: String, project: String, version: Option<String>) -> Res<Vec<String>> { addons::install_version(&e, &id, &what, &project, version.as_deref().unwrap_or("")) }
#[tauri::command(async)]
fn addon_toggle(e: E, id: String, what: String, file: String) -> Res<()> { addons::toggle(&e, &id, &what, &file) }
#[tauri::command(async)]
fn addon_remove(e: E, id: String, what: String, file: String) -> Res<String> { addons::remove(&e, &id, &what, &file) }
#[tauri::command(async)]
fn backups(e: E, id: String) -> Res<Vec<Value>> { backup::list(&e, &id) }
#[tauri::command(async)]
fn backup_now(e: E, id: String) -> Res<String> { backup::create(&e, &id, false) }
#[tauri::command(async)]
fn backup_restore(e: E, id: String, file: String) -> Res<()> { backup::restore(&e, &id, &file) }
#[tauri::command(async)]
fn backup_delete(e: E, id: String, file: String) -> Res<String> { backup::delete(&e, &id, &file) }
#[tauri::command(async)]
fn files_list(e: E, id: String, path: String) -> Res<Vec<Value>> { files::list(&e, &id, &path) }
#[tauri::command(async)]
fn file_read(e: E, id: String, path: String) -> Res<String> { files::read(&e, &id, &path) }
#[tauri::command(async)]
fn file_write(e: E, id: String, path: String, text: String) -> Res<()> { files::write(&e, &id, &path, &text) }
#[tauri::command(async)]
fn file_make(e: E, id: String, path: String, folder: bool) -> Res<()> { files::make(&e, &id, &path, folder) }
#[tauri::command(async)]
fn file_rename(e: E, id: String, from: String, to: String) -> Res<()> { files::rename(&e, &id, &from, &to) }
#[tauri::command(async)]
fn file_delete(e: E, id: String, path: String) -> Res<String> { files::delete(&e, &id, &path) }
#[tauri::command(async)]
fn file_import(e: E, id: String, path: String, files: Vec<PathBuf>) -> Res<()> { files::bring_in(&e, &id, &path, &files) }
#[tauri::command(async)]
fn file_extract(e: E, id: String, path: String) -> Res<()> { files::extract(&e, &id, &path) }
#[tauri::command(async)]
fn player_lists(e: E, id: String) -> Res<Value> { e.store.get(&id)?; Ok(files::player_lists(&e.store.dir(&id))) }
#[tauri::command(async)]
fn tunnel_set(e: E, id: String, on: bool, hostname: String, token: Option<String>, port: u16) -> Res<()> { e.inner().tunnel_set(&id, on, &hostname, token, port) }
#[tauri::command(async)]
fn tunnel_renew(e: E, id: String) -> Res<()> { e.tunnel_renew(&id) }
#[tauri::command(async)]
fn crossplay_set(e: E, id: String, on: bool) -> Res<()> { let step = e.stepper(&id); kiln_engine::crossplay::set(&e, &id, on, &step) }
#[tauri::command(async)]
fn discord_set(e: E, id: String, url: Option<String>, joins: bool, status: bool, crashes: bool, link: bool) -> Res<()> { e.discord_set(&id, url, joins, status, crashes, link) }
#[tauri::command(async)]
fn discord_test(e: E, id: String) -> Res<()> { kiln_engine::discord::test(&e.store.get(&id)?) }
#[tauri::command(async)]
fn update(e: E) -> Value { update::view(&e) }
#[tauri::command(async)]
fn update_check(e: E) -> Res<()> { update::check(&e) }
#[tauri::command(async)]
fn update_get(e: E) -> Res<()> { update::get(&e) }
#[tauri::command(async)]
fn update_choose(e: E, mode: Option<String>, skip: Option<String>) -> Res<()> { update::choose(&e, mode, skip) }
#[tauri::command(async)]
fn update_install(app: AppHandle, e: E) -> Res<()> { update::install_now(&e)?; kiln_engine::discord::flush(); app.exit(0); Ok(()) }
#[tauri::command(async)]
fn phone(e: E) -> Value { kiln_engine::phone::view(&e) }
#[tauri::command(async)]
fn phone_set(e: E, on: bool, hostname: String, token: Option<String>, port: u16) -> Res<()> { e.inner().phone_set(on, &hostname, token, port) }
#[tauri::command(async)]
fn phone_renew(e: E) -> Res<()> { e.phone_renew() }
#[tauri::command(async)]
fn people(e: E) -> Value { kiln_engine::people::view(&e) }
#[tauri::command(async)]
fn person_save(e: E, spec: kiln_engine::people::Spec, ask: Option<String>) -> Res<()> { e.people.put(spec, ask.as_deref())?; kiln_engine::people::tell(&e); Ok(()) }
#[tauri::command(async)]
fn person_renew(e: E, id: String) -> Res<()> { e.people.renew(&id)?; kiln_engine::people::tell(&e); Ok(()) }
#[tauri::command(async)]
fn person_remove(e: E, id: String) -> Res<()> { e.people.remove(&id)?; kiln_engine::people::tell(&e); Ok(()) }
#[tauri::command(async)]
fn me_set(e: E, name: String) -> Res<()> { e.people.rename_me(&name)?; kiln_engine::people::tell(&e); Ok(()) }
#[tauri::command(async)]
fn me_out(e: E) -> Res<()> { e.people.sign_out()?; kiln_engine::people::tell(&e); Ok(()) }
#[tauri::command(async)]
fn google_start(e: E) -> Res<Value> { e.people.google_start(true) }
#[tauri::command(async)]
fn google_poll(e: E, ticket: String) -> Res<Value> { let v = e.people.google_poll(&ticket, true)?; if v["wait"] != true { kiln_engine::people::tell(&e) } Ok(v) }
#[tauri::command(async)]
fn pack_need(e: E, id: String) -> Res<Value> { Ok(serde_json::json!(play::need(&e, &id)?)) }
/// Save the mod pack where the user says.
#[tauri::command(async)]
fn pack_save(e: E, id: String) -> Res<bool> {
    let name: String = e.store.get(&id)?.name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let b = play::mrpack(&e, &id)?;
    let Some(to) = rfd::FileDialog::new().add_filter("Mod pack", &["mrpack"]).set_file_name(format!("{name}.mrpack")).save_file() else { return Ok(false) };
    std::fs::write(to, b).say("Could not save the mod pack")?;
    Ok(true)
}
#[tauri::command(async)]
fn join_look(e: E, link: String) -> Res<Value> { play::look(&e.store.home, &minecraft(), &link) }
#[tauri::command(async)]
fn join_setup(e: E, link: String, port: u16) -> Res<Value> {
    play::set_up(&e.store.home, &minecraft(), &link, port, &|stage, d, t, line| e.emit("progress", serde_json::json!({ "stage": stage, "percent": if t > 0 { d * 100 / t } else { 0 }, "line": line })))
}
#[tauri::command(async)]
fn join_open(e: E, link: String) -> Res<Value> {
    let j = tunnel::join(&link)?;
    let mut all = e.joined.lock().unwrap();
    all.retain(|o| o.link != j.link);
    all.push(j);
    Ok(joins(&all))
}
#[tauri::command(async)]
fn join_list(e: E) -> Value { joins(&e.joined.lock().unwrap()) }
#[tauri::command(async)]
fn join_close(e: E, port: u16) -> Value { let mut all = e.joined.lock().unwrap(); all.retain(|j| j.port != port); joins(&all) }
fn joins(all: &[tunnel::Joined]) -> Value { all.iter().map(|j| serde_json::json!({ "link": j.link, "port": j.port })).collect() }

/// Windows' own file picker. The page never sees more of the disk than what is picked.
#[tauri::command(async)]
fn pick(what: String) -> Vec<PathBuf> {
    let d = rfd::FileDialog::new();
    let one = |p: Option<PathBuf>| p.into_iter().collect();
    match what.as_str() {
        "folder" => one(d.pick_folder()),
        "world" => { let saves = minecraft().join("saves"); one(if saves.is_dir() { d.set_directory(saves) } else { d }.pick_folder()) }
        "jar" => one(d.add_filter("Server program", &["jar"]).pick_file()),
        "addons" => d.add_filter("Plugins and mods", &["jar", "phar"]).pick_files().unwrap_or_default(),
        _ => d.pick_files().unwrap_or_default(),
    }
}
fn minecraft() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(".minecraft") }

const COVERS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// A picture of the user's own for a server, kept with that server.
#[tauri::command(async)]
fn cover_pick(e: E, id: String) -> Res<bool> {
    e.store.get(&id)?;
    let d = rfd::FileDialog::new().add_filter("Pictures", &COVERS);
    let shots = minecraft().join("screenshots");
    let Some(f) = if shots.is_dir() { d.set_directory(shots) } else { d }.pick_file() else { return Ok(false) };
    let ext = f.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    if !COVERS.contains(&ext.as_str()) { return Err("Pick a PNG, JPEG or WebP picture.".into()) }
    if std::fs::metadata(&f).say("Could not open the picture")?.len() > 16 << 20 { return Err("That picture is over 16 MB. Pick a smaller one.".into()) }
    let dir = e.store.dir(&id);
    for x in COVERS { let _ = std::fs::remove_file(dir.join(format!(".kiln-cover.{x}"))); }
    std::fs::copy(&f, dir.join(format!(".kiln-cover.{ext}"))).say("Could not copy the picture")?;
    e.change(&id, Change { cover: Some("own".into()), ..Default::default() })?;
    Ok(true)
}
#[tauri::command(async)]
fn cover(e: E, id: String) -> Res<String> {
    e.store.get(&id)?;
    let (x, b) = COVERS.iter().find_map(|x| std::fs::read(e.store.dir(&id).join(format!(".kiln-cover.{x}"))).ok().map(|b| (x, b))).ok_or("That picture is gone.")?;
    Ok(items::data_url(if *x == "jpg" { "jpeg" } else { x }, &b))
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
fn reg(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg.exe").args(args).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success())
}
fn at_login() -> bool { reg(&["query", RUN_KEY, "/v", "Kiln"]) }
/// Off unless the user turns it on in Kiln's settings.
#[tauri::command(async)]
fn set_at_login(on: bool) -> Res<()> {
    let exe = std::env::current_exe().say("Could not find Kiln")?;
    let ok = if on { reg(&["add", RUN_KEY, "/v", "Kiln", "/t", "REG_SZ", "/d", &format!("\"{}\" --quiet", exe.display()), "/f"]) } else { !at_login() || reg(&["delete", RUN_KEY, "/v", "Kiln", "/f"]) };
    if ok { Ok(()) } else { Err("Windows did not save that change.".into()) }
}
#[tauri::command(async)]
fn open_folder(e: E, id: String) -> Res<()> {
    e.store.get(&id)?;
    std::process::Command::new("explorer.exe").arg(e.store.dir(&id)).spawn().map(|_| ()).say("Could not open the folder")
}
/// The page may only open addresses from this list.
#[tauri::command(async)]
fn open_link(e: E, which: String) -> Res<()> {
    if which == "home" { return std::process::Command::new("explorer.exe").arg(&e.store.home).spawn().map(|_| ()).say("Could not open the folder") }
    let url = match which.as_str() {
        "eula" => "https://www.minecraft.net/eula",
        "issues" => "https://github.com/Akira-official/Kiln/issues",
        "google" => "https://www.google.com/device",
        "tunnelcraft" => "https://github.com/Akira-official/TunnelCraft",
        "webhooks" => "https://support.discord.com/hc/en-us/articles/228383668",
        "cloudflare" => "https://one.dash.cloudflare.com/",
        _ => return Err("Unknown link.".into()),
    };
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).say("Could not open your browser")
}

/// A link someone put in a description. Only plain web pages, and only in the browser.
#[tauri::command(async)]
fn open_web(url: String) -> Res<()> {
    let ok = url.len() < 2000 && url.strip_prefix("https://").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric())) && url.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>\\^`{|}".contains(&b));
    if !ok { return Err("Kiln only opens plain web addresses.".into()) }
    std::process::Command::new("explorer.exe").arg(url.replace(',', "%2C")).spawn().map(|_| ()).say("Could not open your browser")
}

/// Kiln's folder: the usual place, unless that drive is nearly full and another has room.
fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("KILN_HOME") { return h.into() }
    let usual = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| "C:\\".into())).join("Kiln");
    let roomy = |d: char| PathBuf::from(format!("{d}:\\Kiln"));
    // Wherever servers already are, stay there.
    if let Some(h) = std::iter::once(usual.clone()).chain(('D'..='Z').map(roomy)).find(|p| p.join("servers").is_dir()) { return h }
    if run::free_disk(usual.parent().unwrap_or(&usual)) >= 10 << 30 { return usual }
    ('D'..='Z').filter(|d| fixed_drive(*d)).map(|d| (run::free_disk(&PathBuf::from(format!("{d}:\\"))), roomy(d)))
        .filter(|(free, _)| *free >= 10 << 30).max_by_key(|(free, _)| *free).map(|(_, p)| p).unwrap_or(usual)
}

fn fixed_drive(d: char) -> bool {
    let w: Vec<u16> = format!("{d}:\\").encode_utf16().chain([0]).collect();
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(w.as_ptr()) == 3 }
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Kiln").inner_size(1240.0, 800.0).min_inner_size(860.0, 600.0).center().decorations(false).transparent(true).shadow(true).build().map(|w| dress(&w, &read_look(&app.state::<Arc<Engine>>())));
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let e = app.state::<Arc<Engine>>().inner().clone();
        let _ = app.emit("quitting", ());
        // Give worlds two minutes to save. If one still hangs, stay open and say so.
        if e.stop_all(Duration::from_secs(120)) { kiln_engine::discord::flush(); update::on_exit(&e); app.exit(0) } else {
            show(&app);
            let _ = app.emit("notice", serde_json::json!({ "text": "A server is not answering, so Kiln stayed open. Force it to stop, then quit again." }));
        }
    });
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .invoke_handler(tauri::generate_handler![map_paint, map_view, map_ask, map_grow, map_halt, map_tile, map_far, map_patch, map_spot, map_rest, map_keep, report_make, report_open, about, look, bell, bell_set, bell_test, clip_link, graph, bring_back, order_set, world_import, drop_look, feed, feed_clear, folk, drive, drive_start, drive_poll, drive_leave, drive_choose, drive_space, drive_all, drive_push, drive_stop, drive_drop, drive_restore, drive_revive, doctor_fix, doctor_undo, doctor_dismiss, kinds, servers, versions, pack_search, pack_versions, create, change, reinstall, delete, agree, start, stop, restart, kill, send, log, stats,
            props, set_props, addon_search, addon_updates, addon_update, addon_undo, addon_hold, addon_off, addon_detail, addon_find, open_web, addon_list, addon_files, addon_install, addon_toggle, addon_remove, backups, backup_now, backup_restore, backup_delete,
            player, player_skin, player_act, world_rules, items_all, items_look, copy_size, copy_make, files_list, file_read, file_write, file_make, file_rename, file_delete, file_import, file_extract, player_lists, tunnel_set, tunnel_renew, crossplay_set, discord_set, discord_test, update, update_check, update_get, update_choose, update_install, phone, phone_set, phone_renew, people, person_save, person_renew, person_remove, me_set, me_out, google_start, google_poll, pack_need, pack_save, join_look, join_setup, join_open, join_list, join_close,
            pick, cover_pick, cover, set_at_login, open_folder, open_link])
        .setup(|app| {
            let h = app.handle().clone();
            #[allow(unused_mut)]
            let mut e = Engine::new(home(), Box::new(move |name, v| {
                if name == "tell" { let h = h.clone(); thread::spawn(move || ring(&h, &v)); return }
                let _ = h.emit(name, v);
            }));
            #[cfg(debug_assertions)]
            if let Some(j) = std::env::var_os("KILN_TEST_JAVA") { Arc::get_mut(&mut e).unwrap().java_override = Some(j.into()) }
            app.manage(e.clone());
            report::watch_panics(&e.store.home);
            #[cfg(debug_assertions)]
            let own = std::env::var_os("KILN_TEXTURES").map(PathBuf::from);
            #[cfg(not(debug_assertions))]
            let own: Option<PathBuf> = None;
            kiln_engine::paint::read_from(own);
            kiln_engine::paint::look_in(std::env::var_os("APPDATA").map(PathBuf::from));
            let e6 = e.clone();
            thread::spawn(move || map::tidy(&e6));
            app.manage(Bells(Mutex::new(std::fs::read(e.store.home.join("bell.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())));
            e.phone_apply();
            let e4 = e.clone();
            thread::spawn(move || e4.watch_stats());
            let e5 = e.clone();
            thread::spawn(move || kiln_engine::drive::Drive::watch(e5));
            let e3 = e.clone();
            thread::spawn(move || e3.java_watch());
            let e2 = e.clone();
            thread::spawn(move || update::watch(e2));
            thread::spawn(move || tasks::watch(e));
            let open = MenuItem::with_id(app, "open", "Open Kiln", true, None::<&str>)?;
            let bye = MenuItem::with_id(app, "quit", "Stop servers and quit", true, None::<&str>)?;
            TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Kiln")
                .menu(&Menu::with_items(app, &[&open, &bye])?).show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() { "open" => show(app), "quit" => quit(app), _ => {} })
                .on_tray_icon_event(|t, ev| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev { show(t.app_handle()) })
                .build(app)?;
            // Started by Windows at sign-in: stay in the tray until asked for.
            if !std::env::args().any(|a| a == "--quiet") { show(app.handle()) }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Kiln could not start");
    app.run(|app, ev| {
        // Closing the window frees everything it used. With servers on, the small core stays in the tray.
        if let RunEvent::ExitRequested { api, code: None, .. } = ev {
            if app.state::<Arc<Engine>>().has_work() { api.prevent_exit() } else { update::on_exit(&app.state::<Arc<Engine>>()) }
        }
    });
}
