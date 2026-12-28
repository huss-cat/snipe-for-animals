use crate::controller::{Context, Outcome};
use huss_input::{Key, tap};
use std::time::{Duration, Instant};
use wda_core::Rect;
use wda_core::win::{screen, window};

const SIZE: (i32, i32) = (1328, 885);
const LEAVE_TIMEOUT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(100);

fn work_area_if_fullscreen(handle: isize) -> Option<Rect> {
    let client = window::info(handle).ok()?.client;
    screen::monitors()
        .ok()?
        .into_iter()
        .find(|monitor| monitor.bounds == client)
        .map(|monitor| monitor.work_area)
}

// Resizing Roblox in fullscreen would leave it without a frame, so F11 comes first.
pub fn leave(context: &Context) -> Outcome {
    let handle = context.roblox().handle();
    let Some(free) = work_area_if_fullscreen(handle) else {
        return Ok(());
    };
    context.status("Taking Roblox out of fullscreen");
    tap(context, Key::F11)?;
    let deadline = Instant::now() + LEAVE_TIMEOUT;
    while work_area_if_fullscreen(handle).is_some() {
        if Instant::now() >= deadline {
            return Ok(());
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "The time between two looks at the window"
        )]
        context.signal.sleep(POLL)?;
    }
    window::set_bounds(
        handle,
        Some(free.x),
        Some(free.y),
        Some(SIZE.0.min(free.width)),
        Some(SIZE.1.min(free.height)),
    )?;
    Ok(())
}
