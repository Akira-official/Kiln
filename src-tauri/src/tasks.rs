//! What Kiln does by itself: schedules, automatic backups, and starting again after a crash.
use crate::{backup, run::{Engine, Phase}, store::{now, Server, Task}, Res};
use serde_json::json;
use std::{collections::HashMap, sync::Arc, thread, time::Duration};

pub fn check(t: &Task) -> Res<()> {
    if !["command", "start", "stop", "restart", "backup"].contains(&t.action.as_str()) { return Err("Pick what the schedule should do.".into()) }
    if t.action == "command" && (t.command.trim().is_empty() || t.command.contains(['\n', '\r'])) { return Err("Write the command to run.".into()) }
    if t.every == 0 && (t.at >= 1440 || t.days & 127 == 0) { return Err("Pick a time and at least one day.".into()) }
    if t.every != 0 && !(5..=10080).contains(&t.every) { return Err("A schedule can repeat every 5 minutes to every 7 days.".into()) }
    Ok(())
}

/// The minute of the day, the weekday (Sunday is 0), and a number for the day itself.
fn local() -> (u32, u32, u64) {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    (t.wHour as u32 * 60 + t.wMinute as u32, t.wDayOfWeek as u32, t.wYear as u64 * 400 + t.wMonth as u64 * 32 + t.wDay as u64)
}

/// `last` is when it last ran, or when Kiln first saw it. `ran_on` is the day of the last timed run.
pub fn due(t: &Task, now: u64, (minute, weekday, day): (u32, u32, u64), last: u64, ran_on: u64) -> bool {
    if !t.on { return false }
    if t.every > 0 { return now.saturating_sub(last) >= t.every as u64 * 60 }
    // Two minutes of grace, so a busy moment does not skip a day.
    t.days >> weekday & 1 == 1 && ran_on != day && (t.at..t.at + 2).contains(&minute)
}

pub fn run(e: &Arc<Engine>, s: &Server, t: &Task) -> Res<()> {
    let up = e.phase(&s.id).is_up();
    match t.action.as_str() {
        "command" if up => e.send(&s.id, &t.command),
        "start" if !up => e.start(&s.id),
        "stop" if up => e.stop(&s.id),
        "restart" if up => {
            if s.kind.can_hold_saves() { let _ = e.send(&s.id, "say Restarting in 30 seconds"); thread::sleep(Duration::from_secs(30)); }
            e.restart(&s.id)
        }
        "backup" => backup::create(e, &s.id, true).map(|_| e.emit("backups", json!({ "id": s.id }))),
        _ => Ok(()),
    }
}

/// Runs for the life of the app.
pub fn watch(e: Arc<Engine>) {
    for s in e.store.list().iter().filter(|s| s.start.with_kiln) {
        if let Err(x) = e.start(&s.id) { e.emit("notice", json!({ "text": format!("{} did not start. {x}", s.name) })) }
    }
    let mut seen: HashMap<String, (u64, u64)> = HashMap::new();
    loop {
        thread::sleep(Duration::from_secs(20));
        let (t, clock) = (now(), local());
        for s in e.store.list() {
            for task in &s.tasks {
                // Keyed by what it does, so editing one schedule does not disturb another.
                let key = format!("{}/{}", s.id, serde_json::to_string(task).unwrap_or_default());
                let at = seen.entry(key).or_insert((t, 0));
                if !due(task, t, clock, at.0, at.1) { continue }
                *at = (t, clock.2);
                let (e, s, task) = (e.clone(), s.clone(), task.clone());
                thread::spawn(move || if let Err(x) = run(&e, &s, &task) { e.emit("notice", json!({ "text": format!("A schedule on {} could not run. {x}", s.name) })) });
            }
            let Some(since) = e.live(&s.id).filter(|_| e.phase(&s.id) == Phase::Running && s.kind.can_hold_saves()).map(|l| l.since) else { continue };
            let last = backup::newest(&e.store.backups(&s.id)).max(since);
            if s.backup_hours > 0 && t.saturating_sub(last) >= s.backup_hours as u64 * 3600 { automatic(&e, &s) }
        }
    }
}

pub fn automatic(e: &Engine, s: &Server) {
    if let Err(x) = backup::create(e, &s.id, true) { e.emit("notice", json!({ "text": format!("The automatic backup of {} did not finish. {x}", s.name) })) }
    e.emit("backups", json!({ "id": s.id }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedules_run_once_and_on_the_right_day() {
        let daily = Task { on: true, action: "backup".into(), at: 240, days: 0b10, ..Default::default() };
        assert!(due(&daily, 0, (240, 1, 9), 0, 0) && due(&daily, 0, (241, 1, 9), 0, 8));
        assert!(!due(&daily, 0, (241, 1, 9), 0, 9), "already ran today");
        assert!(!due(&daily, 0, (240, 2, 9), 0, 0), "wrong day");
        assert!(!due(&daily, 0, (242, 1, 9), 0, 0));
        let often = Task { on: true, action: "command".into(), command: "x".into(), every: 30, ..Default::default() };
        assert!(due(&often, 1800, (0, 0, 0), 0, 0) && !due(&often, 1799, (0, 0, 0), 0, 0));
        assert!(!due(&Task { on: false, ..often.clone() }, 9999, (0, 0, 0), 0, 0));
        assert!(check(&daily).is_ok() && check(&Task { every: 1, ..often.clone() }).is_err() && check(&Task { command: "a\nb".into(), ..often }).is_err());
    }
}
