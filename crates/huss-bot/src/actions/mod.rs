use crate::controller::{Context, Halt, Outcome};
use crate::recorder::Trigger;
use crate::sight::Seen;
use huss_input::{Point, human_to, move_along};
use std::rc::Rc;
use std::time::Duration;
use wda_core::{Error, Image};

pub mod aim;
mod banner;
mod catch_name;
pub mod catch_screen;
mod catches;
mod chat;
pub mod cutscene;
pub mod equip;
pub mod event_popup;
mod health;
pub mod hunt;
mod lucky;
mod menu;
mod panel;
pub mod plot;
mod range;
pub mod reconnect;
mod respawn;
mod zoom;

pub use catches::Banner;
pub use health::shows_health_bar;
pub use lucky::{LUCKY_RARITIES, Lucky};
pub use plot::index_button;
pub use range::Entry;
pub use range::{is_scope_open, shows_leave};
pub use zoom::zoom_level;

const PRESS_TRIES: u32 = 4;
const PRESS_TIMEOUT: Duration = Duration::from_millis(1200);
const GROUND: (f64, f64) = (0.53, 0.75);

pub fn holds_still(
    previous: Option<(i32, i32)>,
    current: Option<(i32, i32)>,
    frame_height: u32,
) -> Option<(i32, i32)> {
    let tolerance = frame_height as i32 / 100;
    let ((last_x, last_y), (x, y)) = (previous?, current?);
    ((last_x - x).abs() <= tolerance && (last_y - y).abs() <= tolerance).then_some((x, y))
}

pub fn empty_ground(frame: &Image) -> (i32, i32) {
    let share = |side: u32, share: f64| (f64::from(side) * share) as i32;
    (share(frame.width, GROUND.0), share(frame.height, GROUND.1))
}

impl Context {
    fn new_frames(&self) -> impl FnMut() -> Outcome<Rc<Seen>> {
        let mut first = true;
        move || {
            if std::mem::take(&mut first) {
                self.grab()
            } else {
                self.next_grab()
            }
        }
    }

    pub fn wait_for<T>(
        &self,
        mut find: impl FnMut(&Image) -> wda_core::Result<Option<T>>,
        timeout: Duration,
    ) -> Outcome<Option<T>> {
        let deadline = self.signal.now() + timeout;
        let mut new_frame = self.new_frames();
        while self.signal.now() < deadline {
            if let Some(found) = find(&*new_frame()?).map_err(Halt::Unreadable)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    pub fn wait_until(
        &self,
        mut matches: impl FnMut(&Image) -> wda_core::Result<bool>,
        timeout: Duration,
    ) -> Outcome<bool> {
        let seen = self.wait_for(|frame| Ok(matches(frame)?.then_some(())), timeout)?;
        Ok(seen.is_some())
    }

    pub fn wait_for_still(
        &self,
        find: impl Fn(&Image) -> wda_core::Result<Option<(i32, i32)>>,
        timeout: Duration,
    ) -> Outcome<Option<(i32, i32)>> {
        let mut last = None;
        let still = self.wait_for(
            |frame| {
                let now = find(frame)?;
                let still = holds_still(last, now, frame.height);
                last = now;
                Ok(still)
            },
            timeout,
        )?;
        if still.is_some() || last.is_none() {
            return Ok(still);
        }
        // On a slow PC, one look can take longer than the timeout.
        let frame = self.next_grab()?;
        let now = find(&frame).map_err(Halt::Unreadable)?;
        Ok(holds_still(last, now, frame.height))
    }

    pub fn hover(&self, (x, y): (i32, i32)) -> Outcome {
        let client = self.roblox().client()?;
        let to = Point::new(f64::from(client.x + x), f64::from(client.y + y));
        move_along(self, &human_to(to)?)
    }

    pub fn click_at(&self, at: (i32, i32)) -> Outcome {
        self.hover(at)?;
        self.click_here()
    }

    // The game ignores a click now and then, and every further one until the pointer has left the
    // button. So this clicks until the screen shows that it worked.
    pub fn press(
        &self,
        find: impl Fn(&Image) -> wda_core::Result<Option<(i32, i32)>>,
        worked: impl Fn(&Image) -> wda_core::Result<bool>,
    ) -> Outcome<bool> {
        for _ in 0..PRESS_TRIES {
            if worked(&*self.grab()?).map_err(Halt::Unreadable)? {
                return Ok(true);
            }
            let Some(button) = self.wait_for_still(&find, PRESS_TIMEOUT)? else {
                return Ok(false);
            };
            self.click(button)?;
            if self.wait_until(&worked, PRESS_TIMEOUT)? {
                return Ok(true);
            }
            let frame = self.grab()?;
            self.hover(empty_ground(&frame))?;
        }
        Ok(false)
    }

    pub fn retry(&self, failure: &str) {
        self.status(format!("{failure}. Respawning"));
        self.save_report(Trigger::Retried {
            failure: failure.to_owned(),
        });
    }
}

pub fn failed<T>(reason: impl Into<String>) -> Outcome<T> {
    Err(Error::new(reason.into()).into())
}

pub fn done<T>(message: impl Into<String>) -> Outcome<T> {
    Err(Halt::Done(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::testing::offline;

    #[test]
    fn a_button_is_found_when_one_look_takes_longer_than_the_timeout() {
        let timeout = Duration::from_millis(50);
        let offline = offline(&["welcome-back.png", "welcome-back.png"]);
        let slow_look = |_: &Image| {
            #[expect(
                clippy::disallowed_methods,
                reason = "a look that outlasts the timeout"
            )]
            offline.context.signal.sleep(timeout * 2).ok();
            Ok(Some((10, 20)))
        };
        let button = offline.context.wait_for_still(slow_look, timeout);
        assert!(matches!(button, Ok(Some((10, 20)))));
    }
}
