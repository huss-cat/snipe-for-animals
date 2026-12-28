use super::aim::FLOOR_AIM;
use super::area::area_label;
use super::chat::is_chat_open;
use super::range::Entry;
use crate::controller::{Context, Outcome};
use huss_input::{Key, hold};
use huss_notifier::game::AREAS;
use std::time::Duration;
use wda_core::{Error, Image};

const ZOOM_PER_SECOND: f64 = 0.600;
// Measured in all 19 zones: at this spot the zone starts right in front of the scope.
const BEFORE_AREA: f64 = 0.5;
const BEYOND_DEEPEST: f64 = 0.2;
const LONG_ENOUGH_TO_AIM: f64 = 0.25;
const AIM_TIME: Duration = Duration::from_millis(300);
const ROLL_ON: f64 = 0.04;
const FRAMES_AT_REST: u32 = 2;
const NUDGES: u32 = 4;
const AT_LEVEL: f64 = 0.01;
const END: f64 = 0.98;
const MOVING: f64 = 0.005;
const STARTS_WITHIN: Duration = Duration::from_millis(300);
const END_TIMEOUT: Duration = Duration::from_secs(4);
const AREA_TRIES: u32 = 5;
const SHORT_STEP: f64 = 0.5;
const SMALL_STEP: f64 = 0.2;
const STEPS_BACK: u32 = 7;
const INSIDE: f64 = 0.15;
const AREA_TIMEOUT: Duration = Duration::from_millis(1500);
const NAME_TIMEOUT: Duration = Duration::from_millis(400);
const SLIDER_TIMEOUT: Duration = Duration::from_secs(5);

const CLOSE_THE_CHAT: &str =
    "The Roblox chat is open and can cover the zoom slider. Close it, then start again";

const TRACK_COLUMN: f64 = 0.0913;
const KNOB_AT_NONE: f64 = 0.6327;
const KNOB_AT_FULL: f64 = 0.3136;
const SEARCH_MARGIN: f64 = 0.03;

fn is_knob_red(pixel: &[u8]) -> bool {
    let (blue, green, red) = (pixel[0], pixel[1], pixel[2]);
    red > 200 && green < 120 && blue < 120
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

pub struct ZoneMap {
    deepest: usize,
    proven: [Option<f64>; AREAS.len()],
}

impl ZoneMap {
    pub fn new(deepest: usize) -> Self {
        Self {
            deepest,
            proven: [None; AREAS.len()],
        }
    }

    pub fn deepest(&self) -> usize {
        self.deepest
    }

    fn level(&self, area: usize) -> f64 {
        self.proven[area].unwrap_or_else(|| zoom_target(area, self.deepest))
    }
}

// The slider covers the zones the player's range reaches, from the second one on.
fn zones_on_slider(deepest: usize) -> f64 {
    deepest as f64 + BEYOND_DEEPEST
}

fn zoom_target(area: usize, deepest: usize) -> f64 {
    ((area as f64 - BEFORE_AREA) / zones_on_slider(deepest)).clamp(0.0, 1.0)
}

// The name only shows when the scope enters a zone. Without one it is still in the last one, a bit
// short of the next. A name of the zone beside it means that its border is close.
fn correction(
    seen: Option<usize>,
    last: Option<usize>,
    area: usize,
    deepest: usize,
) -> Option<(usize, f64)> {
    let here = seen.or(last)?;
    let zones = area as f64 - here as f64;
    let step = zones - zones.signum() * SHORT_STEP;
    Some((here, step / zones_on_slider(deepest)))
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

    // The scope rolls on a little after the key goes up.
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

    pub fn zoom_to_deepest(&self) -> Outcome<Option<usize>> {
        loop {
            if self.open_scope()?.is_some() {
                self.status("Zooming to max range");
                self.zoom_to_end(Duration::ZERO, || Ok(()))?;
                let area = self.wait_for(area_label, AREA_TIMEOUT)?;
                if area.is_some() || self.open_scope()?.is_some() {
                    return Ok(area);
                }
            }
            self.respawn()?;
            self.enter_range()?;
        }
    }

    // The name of the zone before can still show when the scope reaches the end.
    fn deepest_name(&self) -> Outcome<Option<usize>> {
        let mut deepest = None;
        self.wait_until(
            |frame| {
                deepest = area_label(frame)?.max(deepest);
                Ok(deepest == Some(AREAS.len() - 1))
            },
            AREA_TIMEOUT,
        )?;
        Ok(deepest)
    }

    fn step_until(&self, step: f64, is_there: impl Fn(usize) -> bool) -> Outcome<bool> {
        for _ in 0..STEPS_BACK {
            self.zoom_by(step)?;
            self.wait_for_zoom_to_rest()?;
            if self.wait_until(
                |frame| Ok(area_label(frame)?.is_some_and(&is_there)),
                NAME_TIMEOUT,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // The name shows in the whole zone, but only where it begins is the zone in front of the scope.
    fn back_to_start(&self, area: usize, deepest: usize) -> Outcome {
        let step = SMALL_STEP / zones_on_slider(deepest);
        let reached = self.level_at_rest()?;
        let is_at_start = self.step_until(-step, |name| name < area)?
            && self.step_until(step, |name| name >= area)?;
        if let Some(level) = reached.filter(|_| !is_at_start) {
            self.nudge_to(level)?;
        }
        Ok(())
    }

    pub fn map_zones(&self) -> Outcome<ZoneMap> {
        let first = self.zoom_to_deepest()?;
        let deepest = self
            .deepest_name()?
            .max(first)
            .ok_or_else(|| Error::new("Can't read the zone name in the scope"))?;
        let mut map = ZoneMap::new(deepest);
        if deepest > 0 {
            map.proven[deepest] = Some(1.0);
        }
        Ok(map)
    }

    pub fn entry_for(area: usize, map: Option<&ZoneMap>) -> Entry {
        if map.is_none_or(|map| area > 0 && area == map.deepest) {
            Entry::ZoomingIn
        } else {
            Entry::Still
        }
    }

    pub fn zoom_to_area(&self, area: usize, map: &mut ZoneMap) -> Outcome {
        let deepest = map.deepest;
        if area > deepest {
            let (wanted, last) = (AREAS[area], AREAS[deepest]);
            let error = format!("Your range ends in {last} and doesn't reach {wanted}");
            return Err(Error::new(error).into());
        }
        self.status(format!("Zooming to {}", AREAS[area]));
        let aim = || {
            if self.aims_down.replace(true) {
                return Ok(());
            }
            self.aim_down(FLOOR_AIM, AIM_TIME)
        };
        if area == deepest && area > 0 {
            self.zoom_to_end(AIM_TIME, aim)?;
        } else {
            self.zoom_toward_and(map.level(area), aim)?;
            self.nudge_to(map.level(area))?;
        }
        let mut corrections = 0;
        let mut last = None;
        loop {
            let mut seen = None;
            let timeout = if map.proven[area].is_some() {
                NAME_TIMEOUT
            } else {
                AREA_TIMEOUT
            };
            let is_there = self.wait_until(
                |frame| {
                    seen = area_label(frame)?.or(seen);
                    Ok(seen == Some(area))
                },
                timeout,
            )?;
            // The name fades. At a spot where it was right before, only another name counts.
            if is_there || (seen.is_none() && map.proven[area].is_some()) {
                if map.proven[area].is_none() {
                    let mut inside = 0.0;
                    if area > 0 {
                        self.back_to_start(area, deepest)?;
                        inside = INSIDE / zones_on_slider(deepest);
                    }
                    map.proven[area] = self.level_at_rest()?.map(|level| level + inside);
                }
                return Ok(());
            }
            if self.open_scope()?.is_none() {
                return Ok(());
            }
            if corrections == AREA_TRIES {
                return self.give_up_zooming(format!("Couldn't zoom to {}", AREAS[area]));
            }
            corrections += 1;
            map.proven[area] = None;
            let now = self.level_at_rest()?.unwrap_or(0.0);
            let Some((here, step)) = correction(seen, last, area, deepest) else {
                // Leaving the zone and coming back makes the game show its name again.
                let away = if area == 0 { 1.0 } else { -1.0 } / zones_on_slider(deepest);
                self.nudge_to((now + away).clamp(0.0, 1.0))?;
                self.nudge_to(now)?;
                continue;
            };
            self.status(format!("{}, zooming to {}", AREAS[here], AREAS[area]));
            self.nudge_to((now + step).clamp(0.0, 1.0))?;
            last = Some(here);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Halt;
    use crate::controller::tests::offline;

    #[test]
    fn a_scope_just_short_of_the_end_still_zooms_in() {
        let scope = offline(&["zoom-short-of-end.jpg"; 4]);
        let zoomed = scope.context.zoom_to_end(Duration::ZERO, || Ok(()));
        assert!(matches!(zoomed, Err(Halt::Aborted)), "it pressed nothing");
    }

    #[test]
    fn the_name_of_the_zone_before_can_still_show_at_the_end_of_the_range() {
        let scope = offline(&["area-alien-planet.jpg", "area-subzero.jpg"]);
        let deepest = scope.context.deepest_name();
        assert_eq!(deepest.ok().flatten(), Some(AREAS.len() - 1));
    }

    #[test]
    fn a_scope_that_was_left_is_entered_again_before_zooming() {
        let left = offline(&["plot.jpg"; 6]);
        assert!(left.context.zoom_to_deepest().is_err());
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
    fn the_spots_are_the_measured_ones() {
        let measured = [
            (1, 0.036),
            (3, 0.146),
            (5, 0.246),
            (9, 0.470),
            (13, 0.692),
            (17, 0.908),
        ];
        for (area, level) in measured {
            let off = (zoom_target(area, 18) - level).abs();
            assert!(off < 0.01, "{}: {off}", AREAS[area]);
        }
    }

    #[test]
    fn a_shorter_range_puts_the_same_zone_further_up_the_slider() {
        let desert = 4;
        assert!((zoom_target(desert, 18) - 0.2).abs() < 0.01);
        assert!((zoom_target(desert, 8) - 0.43).abs() < 0.01);
        for deepest in 1..AREAS.len() {
            assert!(zoom_target(0, deepest).abs() < f64::EPSILON);
            let levels: Vec<f64> = (0..=deepest)
                .map(|area| zoom_target(area, deepest))
                .collect();
            assert!(levels.is_sorted() && levels[deepest] <= 1.0, "{levels:?}");
        }
    }

    #[test]
    fn a_zone_that_was_found_is_found_at_the_same_spot_again() {
        let (jungle, desert) = (3, 4);
        let mut map = ZoneMap::new(18);
        map.proven[desert] = Some(0.23);
        assert!((map.level(desert) - 0.23).abs() < f64::EPSILON);
        assert!((map.level(jungle) - zoom_target(jungle, 18)).abs() < f64::EPSILON);
    }

    #[test]
    fn a_zoom_that_ends_short_of_the_zone_goes_on_without_a_name() {
        let (jungle, desert) = (3, 4);
        let (here, step) = correction(Some(jungle), None, desert, 18).expect("a step");
        assert!(here == jungle && step > 0.0);
        let (here, short) = correction(None, Some(jungle), desert, 18).expect("a step");
        assert!(here == jungle && short > 0.0);
        let (_, far) = correction(Some(0), None, desert, 18).expect("a step");
        assert!(far > 3.0 * step);
        let (_, back) = correction(None, Some(desert), jungle, 18).expect("a step");
        assert!(back < 0.0);
        assert_eq!(correction(None, None, desert, 18), None);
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
