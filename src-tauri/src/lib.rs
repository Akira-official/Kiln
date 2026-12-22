//! Kiln's engine. It knows nothing about windows or buttons: it creates, runs,
//! backs up and changes servers, and reports what happens through one callback.
pub mod addons;
pub mod backup;
pub mod bin;
pub mod blocks;
pub mod catalog;
pub mod copies;
pub mod crossplay;
pub mod discord;
pub mod doctor;
pub mod drive;
pub mod feed;
pub mod files;
pub mod install;
pub mod items;
pub mod launch;
pub mod leftover;
pub mod map;
pub mod model;
pub mod mods;
pub mod paint;
pub mod people;
pub mod phone;
pub mod play;
pub mod players;
pub mod report;
pub mod run;
pub mod sources;
pub mod store;
pub mod tasks;
pub mod tunnel;
pub mod update;
pub mod world;

pub type Res<T> = Result<T, String>;

/// Turns a technical error into "what we were doing: what went wrong".
pub trait Say<T> {
    fn say(self, doing: &str) -> Res<T>;
}
impl<T, E: std::fmt::Display> Say<T> for Result<T, E> {
    fn say(self, doing: &str) -> Res<T> {
        self.map_err(|e| format!("{doing}: {e}"))
    }
}
