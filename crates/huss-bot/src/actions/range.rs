use super::cutscene::{is_black, shows_bars};
use super::health::shows_health_bar;
use super::lucky::Lucky;
use super::plot::on_plot;
use crate::controller::{Context, Halt, Outcome};
use crate::text::{Ink, Region, find_word};
use huss_input::{Key, hold, tap};
use std::ops::Range;
use std::time::{Duration, Instant};
use wda_core::{Error, Image};

const SHOOT_AN_ANIMAL: Region = Region {
    left: 0.1,
    top: 0.05,
    width: 0.8,
    height: 0.3,
    ocr_heights: &[211.0],
    ink: Ink::White(235),
};
const E_LEAVE: Region = Region {
    left: 0.85,
    top: 0.0,
    width: 0.15,
    height: 0.1,
    ocr_heights: &[90.0, 180.0],
    ink: Ink::White(200),
};
const ZOOM_KEYS: [(f64, f64); 2] = [(0.0934, 0.268), (0.0934, 0.731)];
const KEY_REACH: f64 = 0.02;
const KEY_CAP_SHARE: f64 = 0.4;
const KEY_LETTER_SHARE: f64 = 0.08;
const CROSSHAIR_REACH: f64 = 0.42;
const CROSSHAIR_SHOWN: f64 = 0.25;
const LINE_HALF_WIDTH: f64 = 0.006;
const LINE_DARKEST: i32 = 110;
const LINE_CONTRAST: i32 = 30;
const WALK_TIMEOUT: Duration = Duration::from_secs(30);
const WALKS: u32 = 3;
const EXTRA_RESPAWNS: u32 = 2;
const NEVER_IN_RANGE: &str = "Never saw the range";
const LEAVE_TIMEOUT: Duration = Duration::from_secs(5);
const CONFIRMATIONS: u32 = 3;
const CONFIRMATION_GAP: Duration = Duration::from_millis(50);

// The scope zooms in by itself unless S is still held when it opens. It opens after the picture
// has faded to black.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Still,
    ZoomingIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Shown,
    Covered,
    Gone,
}

fn luma(frame: &Image, x: i32, y: i32) -> i32 {
    let [blue, green, red, _] = frame.pixel(x as u32, y as u32);
    (114 * i32::from(blue) + 587 * i32::from(green) + 299 * i32::from(red)) / 1000
}

fn crosses_line(across: impl Fn(i32) -> i32, band: i32) -> bool {
    let darkest = |reach: i32| (-reach..=reach).map(&across).fold(i32::MAX, i32::min);
    let line = darkest(1);
    let scene = across(-2 * band - 1).min(across(2 * band + 1));
    line == darkest(band) && line < LINE_DARKEST && scene - line > LINE_CONTRAST
}

fn share_on_line(positions: Range<i32>, on_line: impl Fn(i32) -> bool) -> f64 {
    let total = positions.len();
    positions.filter(|&position| on_line(position)).count() as f64 / total as f64
}

fn shows_crosshair(frame: &Image) -> bool {
    let (width, height) = (frame.width as i32, frame.height as i32);
    let band = (f64::from(frame.height) * LINE_HALF_WIDTH).ceil() as i32 + 1;
    let reach = (f64::from(frame.height) * CROSSHAIR_REACH) as i32;
    let (center_x, center_y) = (width / 2, height / 2);
    let down = share_on_line(center_y - reach..center_y + reach, |y| {
        crosses_line(|offset| luma(frame, center_x + offset, y), band)
    });
    let across = share_on_line(
        (center_x - reach).max(0)..(center_x + reach).min(width),
        |x| crosses_line(|offset| luma(frame, x, center_y + offset), band),
    );
    down >= CROSSHAIR_SHOWN && across >= CROSSHAIR_SHOWN
}

pub(super) fn shows_zoom_keys(frame: &Image) -> bool {
    let height = f64::from(frame.height);
    ZOOM_KEYS.iter().all(|&(across, down)| {
        let side = |center: f64| {
            let (low, high) = (center - KEY_REACH, center + KEY_REACH);
            (height * low) as u32..(height * high) as u32
        };
        let (mut cap, mut letter, mut total) = (0, 0, 0);
        for row in side(down) {
            for column in side(across).filter(|&column| column < frame.width) {
                let [blue, green, red, _] = frame.pixel(column, row);
                let (darkest, lightest) = (blue.min(green).min(red), blue.max(green).max(red));
                total += 1;
                cap += u32::from(darkest > 140 && lightest - darkest < 40);
                letter += u32::from(lightest < 70);
            }
        }
        f64::from(cap) >= KEY_CAP_SHARE * f64::from(total)
            && f64::from(letter) >= KEY_LETTER_SHARE * f64::from(total)
    })
}

pub fn is_scope_open(frame: &Image) -> bool {
    shows_crosshair(frame) || shows_zoom_keys(frame)
}

fn scope_in(frame: &Image) -> wda_core::Result<Scope> {
    Ok(if find_word(frame, &SHOOT_AN_ANIMAL, "SHOOT")?.is_some() {
        Scope::Shown
    } else if is_scope_open(frame) {
        Scope::Covered
    } else {
        Scope::Gone
    })
}

pub fn is_range(frame: &Image) -> wda_core::Result<bool> {
    Ok(scope_in(frame)? == Scope::Shown)
}

// Shows with every gun, and no announcement covers it.
pub fn shows_leave(frame: &Image) -> wda_core::Result<bool> {
    Ok(find_word(frame, &E_LEAVE, "LEAVE")?.is_some())
}

fn settle<T: PartialEq>(
    context: &Context,
    wait: impl Fn(Duration) -> Outcome,
    observe: impl Fn(&Image) -> wda_core::Result<T>,
    mut result: T,
) -> Outcome<T> {
    for sample in 0..CONFIRMATIONS {
        if sample > 0 {
            wait(CONFIRMATION_GAP)?;
        }
        let frame = context.grab()?;
        let seen = observe(&frame).map_err(Halt::Unreadable)?;
        if seen != result {
            result = seen;
            break;
        }
    }
    if context.signal.is_aborted() {
        return Err(Halt::Aborted);
    }
    Ok(result)
}

impl Context {
    fn pause(&self, gap: Duration) -> Outcome {
        #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
        self.signal.sleep(gap)?;
        Ok(())
    }

    pub fn confirm(&self, matches: impl Fn(&Image) -> wda_core::Result<bool>) -> Outcome<bool> {
        settle(self, |gap| self.pause(gap), matches, true)
    }

    pub fn scope(&self) -> Outcome<Scope> {
        let scope = settle(self, |gap| self.pause(gap), scope_in, Scope::Gone)?;
        if scope == Scope::Gone {
            self.lucky.set(Lucky::Unknown);
        }
        Ok(scope)
    }

    fn has_cutscene_outlived_respawn(&self) -> Outcome<bool> {
        let mut has_outlived = false;
        let is_over = self.wait_until(
            |frame| {
                let is_playing = shows_bars(frame);
                has_outlived = is_playing && !shows_health_bar(frame);
                Ok(!is_playing || has_outlived)
            },
            WALK_TIMEOUT,
        )?;
        Ok(has_outlived || !is_over)
    }

    // Some guns play a cutscene between the black picture and the scope. Only the plot means that the
    // walk missed the range.
    fn has_scope_opened(&self) -> Outcome<bool> {
        let has_opened = self.wait_for(
            |frame| {
                if shows_zoom_keys(frame) {
                    return Ok(Some(true));
                }
                Ok((!is_black(frame) && on_plot(frame)?).then_some(false))
            },
            WALK_TIMEOUT,
        )?;
        Ok(has_opened.unwrap_or(false))
    }

    pub fn enter_range(&self) -> Outcome {
        self.enter_range_and(|_| Ok(()))
    }

    pub fn enter_range_and(&self, watch: impl FnMut(&Image) -> wda_core::Result<()>) -> Outcome {
        self.enter_range_as(Entry::Still, watch)
    }

    pub fn enter_range_as(
        &self,
        entry: Entry,
        mut watch: impl FnMut(&Image) -> wda_core::Result<()>,
    ) -> Outcome {
        self.lucky.set(Lucky::Unknown);
        self.aims_down.set(false);
        for walk in 1.. {
            // The game ends such a cutscene in front of the pen, from where S misses the range.
            // Another respawn ends it sooner.
            for _ in 0..EXTRA_RESPAWNS {
                if !self.has_cutscene_outlived_respawn()? {
                    break;
                }
                self.respawn()?;
            }
            self.status("Walking into range");
            // A new character walks sooner with S pressed once it stands than with S held before.
            self.wait_until(
                |frame| {
                    let is_dead = shows_health_bar(frame);
                    if is_dead {
                        watch(frame)?;
                    }
                    Ok(!is_dead)
                },
                WALK_TIMEOUT,
            )?;
            let has_arrived = hold(self, Key::S, || {
                Ok(
                    self.wait_until(|frame| Ok(!shows_zoom_keys(frame)), WALK_TIMEOUT)?
                        && self.wait_until(
                            |frame| {
                                let has_arrived = shows_zoom_keys(frame)
                                    || (entry == Entry::ZoomingIn && is_black(frame));
                                if !has_arrived {
                                    watch(frame)?;
                                }
                                Ok(has_arrived)
                            },
                            WALK_TIMEOUT,
                        )?,
                )
            })?;
            if has_arrived && self.has_scope_opened()? {
                return Ok(());
            }
            if walk == WALKS {
                break;
            }
            self.retry(NEVER_IN_RANGE);
            self.respawn()?;
        }
        Err(Error::new(NEVER_IN_RANGE).into())
    }

    pub fn leave_range(&self) -> Outcome<bool> {
        self.status("Leaving the range");
        tap(self, Key::E)?;
        let deadline = Instant::now() + LEAVE_TIMEOUT;
        while self.scope()? != Scope::Gone {
            if Instant::now() >= deadline {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Halt;
    use crate::controller::tests::{Cue, offline, playing};
    use crate::text::scripted::{Read, reads};
    use huss_fixtures::{at_sizes, load};
    use std::cell::{Cell, RefCell};

    fn confirmation<T: PartialEq>(
        frames: &[&'static str],
        observe: impl Fn(&Image) -> wda_core::Result<T>,
        settled: T,
        aborted_during_frame: Option<usize>,
    ) -> (Outcome<T>, Vec<&'static str>) {
        let offline = offline(frames);
        let steps = RefCell::new(Vec::new());
        let context = &offline.context;
        let outcome = settle(
            context,
            |gap| {
                assert_eq!(gap, CONFIRMATION_GAP);
                steps.borrow_mut().push("gap");
                context.pause(Duration::ZERO)
            },
            |frame| {
                steps.borrow_mut().push("frame");
                let seen = observe(frame);
                let frame_count = steps
                    .borrow()
                    .iter()
                    .filter(|&&step| step == "frame")
                    .count();
                if aborted_during_frame == Some(frame_count) {
                    offline.abort();
                }
                seen
            },
            settled,
        );
        (outcome, steps.into_inner())
    }

    #[test]
    fn confirmation_returns_a_deciding_first_frame_without_waiting() {
        let (left, steps) = confirmation(&["training.jpg"; 4], is_range, true, None);
        assert!(matches!(left, Ok(false)));
        assert_eq!(steps, ["frame"]);
        for (frame, shown) in [
            ("range.jpg", Scope::Shown),
            ("range-catch-banner.jpg", Scope::Covered),
        ] {
            let (seen, steps) = confirmation(&[frame; 4], scope_in, Scope::Gone, None);
            assert!(matches!(seen, Ok(seen) if seen == shown), "{frame}");
            assert_eq!(steps, ["frame"], "{frame}");
        }
    }

    #[test]
    fn confirmation_waits_once_before_a_deciding_second_frame() {
        let frames = ["training.jpg", "range.jpg", "range.jpg", "range.jpg"];
        let (seen, steps) = confirmation(&frames, scope_in, Scope::Gone, None);
        assert!(matches!(seen, Ok(Scope::Shown)));
        assert_eq!(steps, ["frame", "gap", "frame"]);
    }

    #[test]
    fn confirmation_waits_only_between_three_agreeing_frames() {
        let (closed, steps) = confirmation(&["training.jpg"; 4], scope_in, Scope::Gone, None);
        assert!(matches!(closed, Ok(Scope::Gone)));
        assert_eq!(steps, ["frame", "gap", "frame", "gap", "frame"]);
        let (arrived, steps) = confirmation(&["range.jpg"; 4], is_range, true, None);
        assert!(matches!(arrived, Ok(true)));
        assert_eq!(steps, ["frame", "gap", "frame", "gap", "frame"]);
    }

    #[test]
    fn confirmation_cancelled_in_a_gap_reads_no_more_frames() {
        for (frame, expected) in [
            (1, &["frame", "gap"][..]),
            (2, &["frame", "gap", "frame", "gap"]),
        ] {
            let (arrived, steps) = confirmation(&["range.jpg"; 4], is_range, true, Some(frame));
            assert!(matches!(arrived, Err(Halt::Aborted)), "{frame}");
            assert_eq!(steps, expected, "{frame}");
        }
    }

    #[test]
    fn confirmation_cancelled_during_the_final_read_decides_nothing() {
        let (arrived, steps) = confirmation(&["range.jpg"; 4], is_range, true, Some(3));
        assert!(matches!(arrived, Err(Halt::Aborted)));
        assert_eq!(steps, ["frame", "gap", "frame", "gap", "frame"]);
        let (closed, _) = confirmation(&["training.jpg"; 4], scope_in, Scope::Gone, Some(3));
        assert!(matches!(closed, Err(Halt::Aborted)));
        let frames = ["training.jpg", "training.jpg", "range.jpg"];
        let (shown, _) = confirmation(&frames, scope_in, Scope::Gone, Some(3));
        assert!(matches!(shown, Err(Halt::Aborted)));
    }

    #[test]
    fn ocr_a_failed_final_confirmation_read_decides_nothing() {
        let frames_read = Cell::new(0);
        let failing_third = |frame: &Image| {
            frames_read.set(frames_read.get() + 1);
            if frames_read.get() == 3 {
                reads(&[Read::Fail]);
            }
            is_range(frame)
        };
        let (arrived, steps) = confirmation(&["range.jpg"; 4], failing_third, true, None);
        assert!(matches!(arrived, Err(Halt::Unreadable(_))));
        assert_eq!(steps, ["frame", "gap", "frame", "gap", "frame"]);
    }

    #[test]
    fn a_cutscene_that_outlives_the_respawn_needs_another_one() {
        for (frames, expected) in [
            (&["luck-roll.png", "luck-roll.png"][..], Key::Escape),
            (
                &[
                    "respawn-red-flash.jpg",
                    "roll-outlives-respawn.jpg",
                    "roll-outlives-respawn.jpg",
                ],
                Key::Escape,
            ),
            (
                &[
                    "respawn-red-flash.jpg",
                    "roll-ends-after-respawn.jpg",
                    "roll-ends-after-respawn.jpg",
                ],
                Key::Escape,
            ),
            (
                &[
                    "respawn-red-flash.jpg",
                    "respawn-black.jpg",
                    "plot.jpg",
                    "plot.jpg",
                ],
                Key::S,
            ),
            (&["plot.jpg", "plot.jpg"], Key::S),
            (&["respawn-red.jpg", "plot.jpg"], Key::S),
        ] {
            let offline = playing(frames.iter().map(|&frame| Cue::Show(frame)), true);
            let _ = offline.context.enter_range();
            let first = offline.keys().first().map(|&(key, _)| key);
            assert_eq!(first, Some(expected), "{frames:?}");
        }
    }

    #[test]
    fn a_cutscene_goes_on_to_the_scope_and_the_plot_means_a_miss() {
        for (last, expected) in [("range.jpg", true), ("plot.jpg", false)] {
            let offline = offline(&["banner-colossal.jpg", "moth-catch.jpg", last]);
            let opened = offline.context.has_scope_opened();
            assert!(matches!(opened, Ok(opened) if opened == expected), "{last}");
        }
    }

    #[test]
    fn the_scope_is_the_range() {
        for name in [
            "range.jpg",
            "range-landscape.jpg",
            "range-maximized.jpg",
            "range-no-lucky-snipe.png",
            "range-alien-planet.png",
        ] {
            for frame in at_sizes(name) {
                assert!(is_range(&frame).expect("a clean read"), "{name}");
            }
        }
    }

    #[test]
    fn the_training_area_and_catch_animations_are_not_the_range() {
        for name in [
            "training.jpg",
            "moth-catch.jpg",
            "sell-prompt.jpg",
            "training-landscape.jpg",
            "catch-screen-landscape.jpg",
            "sell-confirm-landscape.jpg",
            "training-maximized.jpg",
            "sell-confirm-maximized.jpg",
        ] {
            for frame in at_sizes(name) {
                assert_eq!(
                    scope_in(&frame).expect("a clean read"),
                    Scope::Gone,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn another_players_catch_banner_covers_the_range() {
        for frame in at_sizes("range-catch-banner.jpg") {
            assert_eq!(scope_in(&frame).expect("a clean read"), Scope::Covered);
        }
    }

    #[test]
    fn a_spawn_announcement_covers_the_range() {
        for name in [
            "range-spawn-banner.png",
            "range-spawn-banner-myth.png",
            "range-spawn-banner-pistol.jpg",
        ] {
            let window_sizes = [(1239, 760), (1541, 946)]
                .map(|(width, height)| load(name).resize(width, height).expect(name));
            for frame in at_sizes(name).into_iter().chain(window_sizes) {
                assert_eq!(
                    scope_in(&frame).expect("a clean read"),
                    Scope::Covered,
                    "{name} at {}x{}",
                    frame.width,
                    frame.height
                );
            }
        }
    }

    #[test]
    fn ocr_a_failed_scope_read_is_not_a_closed_scope() {
        let training = load("training.jpg");
        assert_eq!(scope_in(&training).expect("a clean read"), Scope::Gone);
        reads(&[Read::Fail]);
        assert!(scope_in(&training).is_err());
        let closed = offline(&["training.jpg"; 3]);
        assert!(matches!(closed.context.scope(), Ok(Scope::Gone)));
        let unreadable = offline(&["training.jpg"]);
        reads(&[Read::Fail]);
        assert!(matches!(
            unreadable.context.scope(),
            Err(Halt::Unreadable(_))
        ));
    }

    #[test]
    fn ocr_a_failed_range_read_is_not_a_confirmed_departure() {
        let left = offline(&["training.jpg"]);
        assert!(matches!(left.context.confirm(is_range), Ok(false)));
        let unreadable = offline(&["range.jpg"]);
        reads(&[Read::Fail]);
        assert!(matches!(
            unreadable.context.confirm(is_range),
            Err(Halt::Unreadable(_))
        ));
    }
}
