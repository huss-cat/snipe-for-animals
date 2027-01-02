use super::aim::{FLOOR_AIM, Facing};
use super::chat::is_chat_open;
use super::range::{Entry, is_scope_open};
use crate::controller::{Context, Halt, Outcome};
use crate::scope::place::{Reach, usable, votes, zones_on_slider, zoom_target};
use huss_input::{Key, hold};
use huss_notifier::game::AREAS;
use std::time::{Duration, Instant};
use wda_core::{Error, Image};

const ZOOM_PER_SECOND: f64 = 0.600;
const LONG_ENOUGH_TO_AIM: f64 = 0.25;
const AIM_TIME: Duration = Duration::from_millis(300);
const ROLL_ON: f64 = 0.08;
const FRAMES_AT_REST: u32 = 2;
const NUDGES: u32 = 4;
const AT_LEVEL: f64 = 0.01;
const END: f64 = 0.98;
const MOVING: f64 = 0.005;
const STARTS_WITHIN: Duration = Duration::from_millis(300);
const END_TIMEOUT: Duration = Duration::from_secs(4);
const INSIDE: f64 = 0.15;
const SLIDER_TIMEOUT: Duration = Duration::from_secs(5);
const LOOKS: u32 = 5;
const FEWEST_ANIMALS: usize = 3;
const DIRECTIONS: [f64; 3] = [0.0, 330.0, -330.0];
const MEASURE_TIMEOUT: Duration = Duration::from_secs(15);

const CLOSE_THE_CHAT: &str =
    "The Roblox chat is open and can cover the zoom slider. Close it, then start again";

const TRACK_COLUMN: f64 = 0.0913;
const KNOB_AT_NONE: f64 = 0.6327;
const KNOB_AT_FULL: f64 = 0.3136;
const SEARCH_MARGIN: f64 = 0.03;

fn is_knob_red(pixel: &[u8]) -> bool {
    let (blue, green, red) = (pixel[0], pixel[1], pixel[2]);
    red > 200 && green < red / 2 && blue < 120
}

pub fn zoom_level(frame: &Image) -> Option<f64> {
    let height = f64::from(frame.height);
    let column = (height * TRACK_COLUMN) as u32;
    let track = column.saturating_sub(3)..(column + 4).min(frame.width);
    let first = (height * (KNOB_AT_FULL - SEARCH_MARGIN)) as u32;
    let last = (height * (KNOB_AT_NONE + SEARCH_MARGIN)) as u32;
    let knob_top = (first..last).find(|&row| {
        track.clone().any(|x| {
            let offset = ((row * frame.width + x) * 4) as usize;
            frame.data.get(offset..offset + 4).is_some_and(is_knob_red)
        })
    })?;
    let level =
        (height * KNOB_AT_NONE - f64::from(knob_top)) / (height * (KNOB_AT_NONE - KNOB_AT_FULL));
    Some(level.clamp(0.0, 1.0))
}

fn zoom_time(distance: f64) -> Duration {
    Duration::from_secs_f64(distance.abs() / ZOOM_PER_SECOND)
}

fn at_rest() -> impl FnMut(&Image) -> bool {
    let mut last = None;
    let mut same = 0;
    move |frame| {
        let now = zoom_level(frame);
        same = if now.is_some() && now == last {
            same + 1
        } else {
            0
        };
        last = now;
        same == FRAMES_AT_REST
    }
}

fn is_at_end(frame: &Image) -> bool {
    zoom_level(frame).is_some_and(|now| now >= END)
}

impl Context {
    pub fn zoom_by(&self, distance: f64) -> Outcome {
        let key = if distance > 0.0 { Key::W } else { Key::S };
        hold(self, key, || {
            #[expect(
                clippy::disallowed_methods,
                reason = "Every caller reads the slider afterwards and corrects it"
            )]
            self.signal.sleep(zoom_time(distance))?;
            Ok(())
        })
    }

    // The scope rolls on by up to 0.072 after the key goes up. Stopping short only needs a nudge on, and
    // too far would need one back.
    fn zoom_toward_and(&self, level: f64, meanwhile: impl FnOnce() -> Outcome) -> Outcome {
        let Some(start) = self.zoom_now()? else {
            return meanwhile();
        };
        let distance = level - start;
        if distance.abs() <= 2.0 * ROLL_ON {
            self.zoom_by(distance)?;
            return meanwhile();
        }
        let (key, deeper) = if distance > 0.0 {
            (Key::W, 1.0)
        } else {
            (Key::S, -1.0)
        };
        let is_close = |frame: &Image| {
            Ok(zoom_level(frame).is_none_or(|now| (level - now) * deeper <= ROLL_ON))
        };
        if distance.abs() < LONG_ENOUGH_TO_AIM {
            hold(self, key, || self.wait_until(is_close, END_TIMEOUT))?;
            return meanwhile();
        }
        hold(self, key, || {
            meanwhile()?;
            self.wait_until(is_close, END_TIMEOUT)
        })?;
        Ok(())
    }

    fn level_at_rest(&self) -> Outcome<Option<f64>> {
        self.wait_for_zoom_to_rest()?;
        self.zoom_now()
    }

    fn nudge_to(&self, level: f64) -> Outcome {
        for _ in 0..NUDGES {
            let Some(now) = self.level_at_rest()? else {
                break;
            };
            if (level - now).abs() <= AT_LEVEL {
                break;
            }
            self.zoom_by(level - now)?;
        }
        Ok(())
    }

    pub fn wait_for_zoom_to_rest(&self) -> Outcome<bool> {
        let mut is_at_rest = at_rest();
        self.wait_until(|frame| Ok(is_at_rest(frame)), SLIDER_TIMEOUT)
    }

    pub fn zoom_now(&self) -> Outcome<Option<f64>> {
        Ok(zoom_level(&*self.grab()?))
    }

    fn zooms_by_itself(&self) -> Outcome<bool> {
        let Some(start) = self.zoom_now()? else {
            return Ok(false);
        };
        self.wait_until(
            |frame| Ok(zoom_level(frame).is_some_and(|now| now - start > MOVING)),
            STARTS_WITHIN,
        )
    }

    fn zoom_to_end(&self, last: Duration, meanwhile: impl FnOnce() -> Outcome) -> Outcome {
        // Just short of the end, half of the picture is still the zone before.
        if is_at_end(&*self.grab()?) {
            return hold(self, Key::W, || {
                meanwhile()?;
                if self.zooms_by_itself()? {
                    self.wait_for_zoom_to_rest()?;
                }
                Ok(())
            });
        }
        if self.zooms_by_itself()? {
            meanwhile()?;
            let mut is_at_rest = at_rest();
            self.wait_until(
                |frame| Ok(is_at_end(frame) || is_at_rest(frame)),
                END_TIMEOUT,
            )?;
            if is_at_end(&*self.grab()?) {
                return Ok(());
            }
            return self.hold_to_end(Duration::ZERO, || Ok(()));
        }
        self.hold_to_end(last, meanwhile)
    }

    fn hold_to_end(&self, last: Duration, meanwhile: impl FnOnce() -> Outcome) -> Outcome {
        let nearly = END - last.as_secs_f64() * ZOOM_PER_SECOND;
        let is_nearly_there =
            |frame: &Image| Ok(zoom_level(frame).is_some_and(|now| now >= nearly));
        let is_there = hold(self, Key::W, || {
            self.wait_until(is_nearly_there, END_TIMEOUT)?;
            meanwhile()?;
            self.wait_until(|frame| Ok(is_at_end(frame)), END_TIMEOUT)
        })?;
        // A stray click can hit an animal, which closes the scope. Shooting sees that next.
        if is_there || self.open_scope()?.is_none() {
            return Ok(());
        }
        self.give_up_zooming("The scope never zoomed in all the way")
    }

    pub fn give_up_zooming<T>(&self, reason: impl Into<String>) -> Outcome<T> {
        let reason = if is_chat_open(&*self.grab()?)? {
            CLOSE_THE_CHAT.to_owned()
        } else {
            reason.into()
        };
        Err(Error::new(reason).into())
    }

    fn aim_at_floor(&self) -> Outcome {
        if self.aims_down.replace(true) {
            return Ok(());
        }
        self.aim_down(FLOOR_AIM, AIM_TIME)
    }

    fn look_at_place(&self) -> Outcome<bool> {
        let Some(level) = self.level_at_rest()? else {
            return Ok(false);
        };
        let detector = self.detector()?;
        let mut sums = [0.0; AREAS.len()];
        let mut is_clear = false;
        for _ in 0..LOOKS {
            let frame = self.next_grab()?;
            if !is_scope_open(&frame) {
                return Ok(false);
            }
            let seen = detector.look(&frame).map_err(Halt::Unreadable)?.animals();
            is_clear |= usable(&seen) >= FEWEST_ANIMALS;
            for (sum, vote) in sums.iter_mut().zip(votes(&seen, level)) {
                *sum += vote;
            }
        }
        if !is_clear {
            return Ok(false);
        }
        let visit = sums.map(|sum| sum / f64::from(LOOKS));
        Ok(self.reach().add(visit))
    }

    pub fn range_end(&self) -> Outcome<usize> {
        let known = self.reach().end();
        if let Some(end) = known {
            return Ok(end);
        }
        loop {
            if self.open_scope()?.is_some() {
                self.status("Zooming to max range");
                self.zoom_to_end(AIM_TIME, || self.aim_at_floor())?;
                if self.open_scope()?.is_some() {
                    break;
                }
            }
            self.respawn()?;
            self.enter_range()?;
        }
        let mut facing = Facing::ahead();
        for across in DIRECTIONS {
            facing.turn_to(self, (across, 0.0))?;
            self.look_at_place()?;
        }
        facing.turn_to(self, (0.0, 0.0))?;
        let deadline = Instant::now() + MEASURE_TIMEOUT;
        loop {
            let known = self.reach().end();
            if let Some(end) = known {
                return Ok(end);
            }
            if Instant::now() >= deadline {
                return self.give_up_zooming("Can't tell how far your range reaches");
            }
            self.look_at_place()?;
        }
    }

    // The range can grow while Huss runs, so a zone beyond the known end gets a fresh look.
    pub fn reaches(&self, area: usize) -> Outcome<bool> {
        self.range_end()?;
        if self.reach().reaches(area) {
            return Ok(true);
        }
        *self.reach() = Reach::default();
        self.range_end()?;
        Ok(self.reach().reaches(area))
    }

    pub fn entry_for(&self, area: usize) -> Entry {
        let end = self.reach().end();
        if end.is_none_or(|end| area > 0 && area >= end) {
            Entry::ZoomingIn
        } else {
            Entry::Still
        }
    }

    fn travel_to(&self, area: usize) -> Outcome {
        let end = self.range_end()?;
        if area >= end && area > 0 {
            return self.zoom_to_end(AIM_TIME, || self.aim_at_floor());
        }
        let level = if area == 0 {
            0.0
        } else {
            zoom_target(area, end) + INSIDE / zones_on_slider(end)
        };
        self.zoom_toward_and(level, || self.aim_at_floor())?;
        self.nudge_to(level)
    }

    pub fn zoom_to_area(&self, area: usize) -> Outcome {
        if !self.reaches(area)? {
            let (wanted, last) = (AREAS[area], AREAS[self.range_end()?]);
            let error = format!("Your range ends in {last} and doesn't reach {wanted}");
            return Err(Error::new(error).into());
        }
        self.status(format!("Zooming to {}", AREAS[area]));
        self.travel_to(area)?;
        if self.open_scope()?.is_none() {
            return Ok(());
        }
        if self.look_at_place()? {
            self.travel_to(area)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Halt;
    use crate::controller::tests::{Cue, offline, playing};
    use wda_core::win::input::Press;
    use wda_core::win::session::Input;

    #[test]
    fn a_scope_just_short_of_the_end_still_zooms_in() {
        let scope = playing(["zoom-short-of-end.jpg"; 4].map(Cue::Show), true);
        let _ = scope.context.zoom_to_end(Duration::ZERO, || Ok(()));
        let held = Press::Key {
            vk: Key::W.vk(),
            extended: false,
        };
        let sent = [Input::Press(held), Input::Release(held)];
        assert_eq!(scope.sent(), sent, "it held W until the scope zoomed in");
    }

    #[test]
    fn a_scope_that_was_left_is_entered_again_before_zooming() {
        let left = offline(&["plot.jpg"; 6]);
        assert!(left.context.range_end().is_err());
        assert_eq!(left.status(), "Respawning");
    }
    use huss_fixtures::at_sizes;

    #[test]
    fn an_open_chat_is_named_when_the_zoom_fails() {
        let reason = |frame| {
            let scope = offline(&[frame; 3]);
            let failure: Outcome = scope.context.give_up_zooming("Never zoomed in");
            let Err(Halt::Failed(error)) = failure else {
                panic!("{frame}: no failure");
            };
            error.to_string()
        };
        assert_eq!(reason("zoom-full-chat.jpg"), CLOSE_THE_CHAT);
        assert_eq!(reason("zoom-full.jpg"), "Never zoomed in");
    }

    #[test]
    fn a_small_window_can_put_the_knob_beside_the_expected_column() {
        let mut frame = Image::new(1278, 688, vec![0; 1278 * 688 * 4]).expect("blank frame");
        assert_eq!(zoom_level(&frame), None);
        for column in 63..=65 {
            frame.data[(437 * 1278 + column) * 4 + 2] = 255;
        }
        assert_eq!(zoom_level(&frame), Some(0.0));
    }

    #[test]
    fn an_orange_wall_behind_the_slider_is_not_the_knob() {
        let mut frame = Image::new(1276, 783, vec![0; 1276 * 783 * 4]).expect("blank frame");
        let mut paint = |row: usize, [red, green, blue]: [u8; 3]| {
            let offset = (row * 1276 + 71) * 4;
            frame.data[offset..offset + 3].copy_from_slice(&[blue, green, red]);
        };
        for wall in [
            [201, 112, 22],
            [201, 107, 11],
            [214, 114, 18],
            [202, 106, 6],
        ] {
            paint(244, wall);
            paint(331, [255, 91, 44]);
            paint(332, [246, 78, 15]);
        }
        let level = zoom_level(&frame).expect("a knob");
        assert!((level - 0.658).abs() < 0.01, "{level}");
    }

    #[test]
    fn the_slider_knob_gives_the_zoom_level() {
        for (name, expected) in [
            ("range.jpg", 0.0),
            ("range-landscape.jpg", 0.0),
            ("range-maximized.jpg", 0.0),
            ("zoom-mid.jpg", 0.448),
            ("zoom-full.jpg", 1.0),
        ] {
            for frame in at_sizes(name) {
                let level = zoom_level(&frame).expect(name);
                assert!(
                    (level - expected).abs() < 0.02,
                    "{name} at {}x{}: {level}",
                    frame.width,
                    frame.height
                );
            }
        }
    }
}
