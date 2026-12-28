use crate::Status;
use crate::roblox;
use crate::spawns::{Sighting, Watch};
use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};
use std::thread;
use std::time::{Duration, Instant};
use wda_core::Result;
use wda_core::win::stream::{Frame, StreamOptions, WindowStream};

const LOOK_GAP: Duration = Duration::from_millis(100);
const QUIET_WAIT: Duration = Duration::from_secs(1);
const RETRY_AFTER: Duration = Duration::from_secs(2);

pub fn run(on_status: &impl Fn(Status), found: &impl Fn(Sighting, Instant)) -> ! {
    let last = Cell::new(None);
    let tell = |status| {
        if last.replace(Some(status)) != Some(status) {
            on_status(status);
        }
    };
    loop {
        let _ = panic::catch_unwind(AssertUnwindSafe(|| watch_roblox(&tell, found)));
        thread::sleep(RETRY_AFTER);
    }
}

fn watch_roblox(tell: &impl Fn(Status), found: &impl Fn(Sighting, Instant)) -> Result<()> {
    let Ok(handle) = roblox::find() else {
        tell(Status::RobloxClosed);
        return Ok(());
    };
    let options = StreamOptions {
        border: false,
        ..StreamOptions::default()
    };
    let stream = WindowStream::start(handle, options).inspect_err(|_| tell(Status::CantWatch))?;
    tell(Status::Watching);
    let mut watch = Watch::new();
    let mut frame = Frame::empty();
    loop {
        let looked = Instant::now();
        if !stream.next_into(frame.seq, QUIET_WAIT, &mut frame)? {
            continue;
        }
        let now = Instant::now();
        let shown = now.checked_sub(frame.age()).unwrap_or(now);
        if let Some(sighting) = watch.see(&frame.image, shown) {
            found(sighting, shown);
        }
        thread::sleep(LOOK_GAP.saturating_sub(looked.elapsed()));
    }
}
