pub mod animals;
pub mod game;
mod key;
mod online;
mod picture;
mod report;
pub mod roblox;
mod signature;
pub mod spawns;
#[cfg(test)]
mod tests;
mod upload;
mod watcher;

use key::REPORT_KEY;
use report::{Reporter, SystemClock};
pub use spawns::typos;
use spawns::{Sighting, Spawn};
use std::sync::Arc;
use std::thread;
use std::time::Instant;
use wda_core::Image;

pub use picture::jpeg;
pub use report::{Ending, agent};
pub use upload::{Answer, Details, Upload, Uploader};

const SPAWNS: &str = "https://api.huss.cat/spawns";
const ONLINE: &str = "wss://api.huss.cat/online";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Watching,
    RobloxClosed,
    CantWatch,
}

pub enum Event {
    Status(Status),
    Read(Spawn),
    Reported { spawn: Spawn, ending: Ending },
    Online(Option<u32>),
}

pub fn can_report() -> bool {
    REPORT_KEY.is_some()
}

pub fn start(app: String, on_event: impl Fn(Event) + Send + Sync + 'static) {
    let Some(key) = REPORT_KEY else {
        return;
    };
    let reporter = Arc::new(Reporter::new(SPAWNS, key, SystemClock));
    let app: Arc<str> = app.into();
    let on_event = Arc::new(on_event);
    let counting = Arc::clone(&on_event);
    thread::spawn(move || {
        online::follow(ONLINE, &key, &online::TIMING, move |count| {
            counting(Event::Online(count));
        })
    });
    thread::spawn(move || {
        watcher::run(
            &|status| on_event(Event::Status(status)),
            &|sighting, read_at| {
                report_in_background(&reporter, &on_event, &app, sighting, read_at);
            },
        )
    });
}

fn report_in_background<F: Fn(Event) + Send + Sync + 'static>(
    reporter: &Arc<Reporter<SystemClock>>,
    on_event: &Arc<F>,
    app: &Arc<str>,
    sighting: Sighting,
    read_at: Instant,
) {
    let Sighting { spawn, picture } = sighting;
    on_event(Event::Read(spawn.clone()));
    let app = Arc::clone(app);
    let reporter = Arc::clone(reporter);
    let on_event = Arc::clone(on_event);
    thread::spawn(move || {
        let ending = reporter.report(&spawn, read_at);
        if ending == Ending::First {
            send_picture(&app, &spawn, picture);
        }
        on_event(Event::Reported { spawn, ending });
    });
}

fn send_picture(app: &str, spawn: &Spawn, picture: Option<Image>) {
    let Some(uploader) = Uploader::new() else {
        return;
    };
    let Some(picture) = picture.and_then(|picture| jpeg(&picture).ok()) else {
        return;
    };
    let details = Details {
        message: format!("{} {} in {}", spawn.rarity, spawn.animal, spawn.zone),
        feature: None,
        huss: app.to_owned(),
        windows: None,
        roblox: None,
    };
    uploader.upload(Upload::Spawn, &details, &picture);
}
