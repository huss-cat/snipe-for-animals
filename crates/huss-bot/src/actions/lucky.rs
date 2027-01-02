use super::range::{is_scope_open, shows_zoom_keys};
use crate::controller::{Context, Halt, Outcome};
use crate::text::{Ink, is_green, letters, read_area};
use huss_input::Key;
use std::time::Duration;
use wda_core::{Error, Image, Rect};

type Part = (f64, [f64; 4]);

// The rarities Settings offers a Lucky Snipe for. Each comes only when the game announces it, so
// the word over it in the announced zone says that it is the announced animal.
pub const LUCKY_RARITIES: [&str; 2] = ["ASCENDED", "INFINITE"];

const RIGHT_EDGE: f64 = 1.0;
const MIDDLE: f64 = 0.5;

const CARD: Part = (RIGHT_EDGE, [-0.26, -0.095, 0.37, 0.54]);
const CARD_WORD: Part = (RIGHT_EDGE, [-0.25, -0.10, 0.49, 0.545]);
const READY: Part = (RIGHT_EDGE, [-0.25, -0.09, 0.335, 0.39]);
// Black around the round scope in every window shape.
const CORNER: Part = (RIGHT_EDGE, [-0.1, -0.01, 0.9, 0.99]);
const BAR: Part = (MIDDLE, [-0.2, 0.2, 0.2, 0.27]);
const BAR_WORDS: Part = (MIDDLE, [-0.135, 0.195, 0.2, 0.265]);
const CARD_WORD_HEIGHT: f64 = 50.0;
const BAR_WORD_HEIGHT: f64 = 40.0;
const SHARE: f64 = 0.35;
const NONE: f64 = 0.05;
const BLACK: f64 = 0.98;
const NO_BAR: f64 = 0.2;
const DARK: i32 = 60;
const STEP: usize = 3;
const SPACE: f64 = 0.3;
const SHORTEST: i32 = 10;
const DIGITS: f64 = 1.3;
const APART: f64 = 0.4;
const WORD: f64 = 3.6;
const HOLE: f64 = 0.15;
const LOOKS: u32 = 4;
const TWICE: u32 = 2;
const TURN_TIMEOUT: Duration = Duration::from_millis(1500);
const UNSURE_FOR: Duration = Duration::from_secs(4);
const UNSURE: &str = "Lucky Snipe showed neither on nor off. Stopped so that none is used up";
const STAYED_ON: &str = "Lucky Snipe stayed on after Q. Press Q in the scope to turn it off";
const NOT_AS_MEANT: &str =
    "Lucky Snipe didn't show as it should on the frame of the shot. Not shooting";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lucky {
    Off,
    On,
    NotOwned,
    Unknown,
}

fn area(frame: &Image, (from, [left, right, top, bottom]): Part) -> Rect {
    let (width, height) = (f64::from(frame.width), f64::from(frame.height));
    let rect = Rect::new(
        (width * from + left * height) as i32,
        (top * height) as i32,
        ((right - left) * height) as i32,
        ((bottom - top) * height) as i32,
    );
    rect.intersect(&Rect::new(0, 0, frame.width as i32, frame.height as i32))
}

fn words(frame: &Image, part: Part, ink: Ink, height: f64) -> wda_core::Result<String> {
    let area = area(frame, part);
    let scale = height / f64::from(area.height.max(1));
    Ok(letters(&read_area(frame, area, ink, [scale])?.concat()))
}

fn share(frame: &Image, part: Part, is: impl Fn([i32; 3]) -> bool) -> f64 {
    let area = area(frame, part);
    let (mut count, mut total) = (0, 0);
    for y in (area.y..area.bottom()).step_by(STEP) {
        for x in (area.x..area.right()).step_by(STEP) {
            let [blue, green, red, _] = frame.pixel(x as u32, y as u32);
            total += 1;
            count += u32::from(is([blue, green, red].map(i32::from)));
        }
    }
    f64::from(count) / f64::from(total.max(1))
}

fn is_purple([blue, green, red]: [i32; 3]) -> bool {
    blue > 190 && blue - green > 100 && red - green > 40
}

fn is_gray(channels: [i32; 3]) -> bool {
    let (most, least) = (
        channels.into_iter().fold(0, i32::max),
        channels.into_iter().fold(255, i32::min),
    );
    most - least < 30 && (70..180).contains(&most)
}

fn is_dark(channels: [i32; 3]) -> bool {
    channels.into_iter().all(|channel| channel < DARK)
}

fn card(frame: &Image) -> wda_core::Result<Lucky> {
    let (purple, gray) = (share(frame, CARD, is_purple), share(frame, CARD, is_gray));
    let word = words(frame, CARD_WORD, Ink::White(170), CARD_WORD_HEIGHT)?;
    Ok(if gray >= SHARE && purple < NONE && word == "OFF" {
        Lucky::Off
    } else if purple >= SHARE && gray < NONE && word == "ON" {
        Lucky::On
    } else {
        Lucky::Unknown
    })
}

// LUCKY SNIPE OFF on black, or LUCKY SNIPE ON on purple. The zone's name can cover it.
fn bar(frame: &Image) -> wda_core::Result<Lucky> {
    let text = words(frame, BAR_WORDS, Ink::White(130), BAR_WORD_HEIGHT)?;
    Ok(
        if text.ends_with("SNIPEOFF") && share(frame, BAR, is_dark) >= SHARE {
            Lucky::Off
        } else if text.ends_with("SNIPEON") && share(frame, BAR, is_purple) >= SHARE {
            Lucky::On
        } else {
            Lucky::Unknown
        },
    )
}

// The game shows the card and the bar only to players who own a Lucky Snipe. The zoom keys come and
// go with the card, so without them it may only be hidden.
fn is_not_owned(frame: &Image) -> bool {
    shows_zoom_keys(frame)
        && share(frame, CORNER, is_dark) >= BLACK
        && share(frame, BAR, |pixel| is_dark(pixel) || is_purple(pixel)) < NO_BAR
}

pub fn lucky(frame: &Image) -> wda_core::Result<Lucky> {
    Ok(match (card(frame)?, bar(frame)?) {
        (Lucky::Unknown, Lucky::Unknown) if is_not_owned(frame) => Lucky::NotOwned,
        (seen, Lucky::Unknown) | (Lucky::Unknown, seen) => seen,
        (card, bar) if card == bar => card,
        _ => Lucky::Unknown,
    })
}

// A number shown not to be 0: one glyph clearly apart in front of a word as wide as READY, so that
// it is not the R, with ink where a 0 has its hole. The text reader misreads that number, as an 8
// or 21 for a 4, so only its shape counts. Anything doubtful is 0, also 10 or more.
pub fn has_one_ready(frame: &Image) -> bool {
    let area = area(frame, READY);
    let spans = spans(frame, area);
    let [digit, word, ..] = spans[..] else {
        return false;
    };
    let tall = f64::from(digit.tall());
    digit.left > area.x
        && digit.top > area.y
        && digit.bottom < area.bottom() - 1
        && word.right < area.right() - 1
        && digit.tall() >= SHORTEST
        && f64::from(digit.wide()) <= tall * DIGITS
        && f64::from(word.left - digit.right) >= tall * APART
        && f64::from(word.wide()) >= tall * WORD
        && digit.has_ink_in_hole(frame)
}

#[derive(Clone, Copy)]
struct Span {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

fn is_green_at(frame: &Image, x: i32, y: i32) -> bool {
    is_green(&frame.pixel(x as u32, y as u32))
}

fn spans(frame: &Image, area: Rect) -> Vec<Span> {
    let columns: Vec<Span> = (area.x..area.right())
        .filter_map(|x| {
            let mut inked = (area.y..area.bottom()).filter(|&y| is_green_at(frame, x, y));
            let top = inked.next()?;
            let bottom = inked.next_back().unwrap_or(top);
            Some(Span {
                left: x,
                right: x,
                top,
                bottom,
            })
        })
        .collect();
    let top = columns.iter().map(|column| column.top).min().unwrap_or(0);
    let bottom = columns
        .iter()
        .map(|column| column.bottom)
        .max()
        .unwrap_or(0);
    let space = (f64::from(bottom - top + 1) * SPACE).ceil() as i32;
    let mut spans: Vec<Span> = Vec::new();
    for column in columns {
        match spans.last_mut() {
            Some(span) if column.left - span.right <= space => {
                span.right = column.left;
                span.top = span.top.min(column.top);
                span.bottom = span.bottom.max(column.bottom);
            }
            _ => spans.push(column),
        }
    }
    spans
}

impl Span {
    fn tall(&self) -> i32 {
        self.bottom - self.top + 1
    }

    fn wide(&self) -> i32 {
        self.right - self.left + 1
    }

    fn has_ink_in_hole(&self, frame: &Image) -> bool {
        let middle = i32::midpoint(self.left, self.right);
        let reach = (f64::from(self.tall()) * HOLE) as i32;
        let center = i32::midpoint(self.top, self.bottom);
        (center - reach..=center + reach).any(|y| is_green_at(frame, middle, y))
    }
}

impl Context {
    fn needs_lucky_shown(&self) -> bool {
        let spawns = self.rare_spawns();
        let is_chosen = LUCKY_RARITIES
            .iter()
            .any(|rarity| spawns.uses_lucky_on(rarity));
        spawns.left_on || (spawns.hunt && is_chosen)
    }

    // A Lucky Snipe stays on for the next shot after it was used, and the player can turn one on too.
    // Q goes out once, after on showed twice. Some guns and skins never show it, so a view that shows
    // neither only stops the feature when Huss itself may have left one on, or after Q.
    pub fn see_lucky_off(&self) -> Outcome {
        if self.lucky.get() != Lucky::Unknown {
            return Ok(());
        }
        let deadline = self.signal.now() + UNSURE_FOR;
        let (mut last, mut times, mut pressed) = (Lucky::Unknown, 0, false);
        let mut new_frame = self.new_frames();
        while self.signal.now() < deadline {
            let frame = new_frame()?;
            // Nothing shows it and nothing can be shot, like in the animation after a hit.
            if !is_scope_open(&frame) {
                return Ok(());
            }
            let seen = lucky(&frame).map_err(Halt::Unreadable)?;
            if seen == Lucky::Unknown && !pressed && !self.needs_lucky_shown() {
                return Ok(());
            }
            times = if seen == last { times + 1 } else { 1 };
            last = seen;
            if matches!(seen, Lucky::Off | Lucky::NotOwned) && times == TWICE {
                if self.rare_spawns().left_on {
                    self.save_lucky_left_on(false);
                }
                self.lucky.set(seen);
                return Ok(());
            }
            if seen == Lucky::On && times == TWICE && !pressed {
                self.status("Saw Lucky Snipe on. Turning it off");
                self.tap_key(Key::Q)?;
                pressed = true;
            }
        }
        let error = if pressed { STAYED_ON } else { UNSURE };
        Err(Halt::Final(Error::new(error)))
    }

    // With none left the game offers to sell one, so Q goes out only on two frames that show it
    // off with a number before READY, and only once the mark that it did is on disk.
    pub fn lucky_on(&self) -> Outcome<bool> {
        let mut ready = 0;
        let mut new_frame = self.new_frames();
        for _ in 0..LOOKS {
            let frame = new_frame()?;
            let is_ready =
                lucky(&frame).map_err(Halt::Unreadable)? == Lucky::Off && has_one_ready(&frame);
            ready = if is_ready { ready + 1 } else { 0 };
            if ready == TWICE {
                break;
            }
        }
        if ready < TWICE {
            self.status("Saw no Lucky Snipe ready. Shooting without one");
            return Ok(false);
        }
        if !self.save_lucky_left_on(true) {
            self.status("Couldn't save the settings. Shooting without a Lucky Snipe");
            return Ok(false);
        }
        self.lucky.set(Lucky::Unknown);
        self.tap_key(Key::Q)?;
        let mut on = 0;
        let is_on = |frame: &Image| {
            on = if lucky(frame)? == Lucky::On {
                on + 1
            } else {
                0
            };
            Ok(on == TWICE)
        };
        if self.wait_until(is_on, TURN_TIMEOUT)? {
            self.lucky.set(Lucky::On);
            self.status("Saw Lucky Snipe on");
            return Ok(true);
        }
        self.see_lucky_off()?;
        Ok(false)
    }

    pub fn with_lucky<T>(&self, aim: impl FnOnce() -> Outcome<T>) -> Outcome<T> {
        let aimed = aim();
        self.lucky.set(Lucky::Unknown);
        aimed
    }

    pub fn shoot(&self, frame: &Image) -> Outcome<bool> {
        let meant = self.lucky.replace(Lucky::Unknown);
        let seen = lucky(frame).map_err(Halt::Unreadable)?;
        let is_as_meant = if meant == Lucky::Unknown {
            seen != Lucky::On && !self.needs_lucky_shown()
        } else {
            seen == meant
        };
        if !is_as_meant {
            self.status(NOT_AS_MEANT);
            return Ok(false);
        }
        if meant != Lucky::On {
            self.lucky.set(meant);
        }
        self.click_here()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::testing::{Cue, Offline, playing};
    use huss_fixtures::{at_sizes, load};

    const ON: &str = "lucky-on.jpg";
    const OFF: &str = "lucky-off.jpg";
    const ON_WITHOUT_SCOPE: &str = "lucky-on-bandit-six.jpg";
    const OFF_WITHOUT_SCOPE: &str = "lucky-off-bandit-six.jpg";
    const NO_CARD: &str = "range-no-lucky-snipe.png";
    const NOT_OWNED: &str = "lucky-not-owned.jpg";
    const PISTOL: &str = "range-spawn-banner-pistol.jpg";

    fn fill(frame: &mut Image, area: Rect, [blue, green, red]: [u8; 3]) {
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let at = ((y * frame.width as i32 + x) * 4) as usize;
                frame.data[at..at + 3].copy_from_slice(&[blue, green, red]);
            }
        }
    }

    fn paint_zero(frame: &mut Image) {
        let number = first(frame);
        let (wide, tall) = (
            number.right - number.left + 1,
            number.bottom - number.top + 1,
        );
        fill(
            frame,
            Rect::new(number.left, number.top, wide, tall),
            [20, 20, 20],
        );
        let ring = |x: i32, y: i32| {
            let (across, down) = (
                f64::from(2 * (x - number.left) - wide + 1) / f64::from(wide),
                f64::from(2 * (y - number.top) - tall + 1) / f64::from(tall),
            );
            (0.45..=1.0).contains(&across.hypot(down))
        };
        for y in number.top..=number.bottom {
            for x in number.left..=number.right {
                if ring(x, y) {
                    fill(frame, Rect::new(x, y, 1, 1), [60, 230, 90]);
                }
            }
        }
    }

    fn first(frame: &Image) -> Span {
        spans(frame, area(frame, READY))[0]
    }

    fn shows(names: &[&'static str]) -> Vec<Cue> {
        names.iter().map(|&name| Cue::Show(name)).collect()
    }

    fn many(name: &'static str) -> Vec<Cue> {
        (0..400).map(|_| Cue::Show(name)).collect()
    }

    fn error(outcome: Outcome) -> String {
        match outcome {
            Err(Halt::Unreadable(error) | Halt::Failed(error) | Halt::Final(error)) => {
                error.to_string()
            }
            Err(Halt::Aborted | Halt::Disconnected | Halt::Crashed(_) | Halt::Done(_)) => {
                "stopped".to_owned()
            }
            Ok(()) => "none".to_owned(),
        }
    }

    #[test]
    fn on_and_off_read_at_every_size_also_under_the_zone_name() {
        for (name, shown) in [
            (ON, Lucky::On),
            ("lucky-on-zone-name.jpg", Lucky::On),
            (ON_WITHOUT_SCOPE, Lucky::On),
            (OFF_WITHOUT_SCOPE, Lucky::Off),
            (OFF, Lucky::Off),
            ("lucky-off-banner.jpg", Lucky::Off),
            ("lucky-off-4-ready.jpg", Lucky::Off),
            ("zoom-full.jpg", Lucky::Off),
            ("range.jpg", Lucky::Off),
            ("range-maximized.jpg", Lucky::Off),
            ("area-subzero.jpg", Lucky::Off),
            ("label-divine.jpg", Lucky::Off),
        ] {
            for frame in at_sizes(name) {
                let size = frame.height;
                let seen = lucky(&frame).expect("a clean read");
                assert_eq!(seen, shown, "{name} at {size}");
            }
        }
    }

    #[test]
    fn a_missing_card_is_not_owned_never_off() {
        for name in [
            NOT_OWNED,
            NO_CARD,
            "area-swamp-no-lucky-snipe.png",
            "zone-subzero.jpg",
            "label-cosmic-cut.jpg",
        ] {
            for frame in at_sizes(name) {
                let size = frame.height;
                let seen = lucky(&frame).expect("a clean read");
                assert_eq!(seen, Lucky::NotOwned, "{name} at {size}");
                assert!(!has_one_ready(&frame), "{name}");
            }
        }
    }

    // A nearly square window, where the scope lies behind the place of the card.
    fn narrowed(frame: &Image) -> Image {
        let (width, height) = (frame.width as i32, frame.height as i32);
        let left = (width - height) / 2;
        let mut narrow = frame
            .crop(Rect::new(left, 0, height, height))
            .expect("a frame wider than high");
        for y in height / 5..height * 4 / 5 {
            for x in 0..height / 6 {
                let at = ((y * height + x) * 4) as usize;
                narrow.data[at..at + 4].copy_from_slice(&frame.pixel(x as u32, y as u32));
            }
        }
        narrow
    }

    #[test]
    fn a_missing_card_is_not_owned_also_where_the_scope_covers_its_place() {
        for name in [NOT_OWNED, NO_CARD, "zone-subzero.jpg", "zone-farm.jpg"] {
            let seen = lucky(&narrowed(&load(name))).expect("a clean read");
            assert_eq!(seen, Lucky::NotOwned, "{name}");
        }
    }

    #[test]
    fn no_card_without_zoom_keys_or_without_a_scope_is_unknown() {
        for name in ["scope-fading-after-shot.jpg", PISTOL] {
            for frame in at_sizes(name) {
                let size = frame.height;
                let seen = lucky(&frame).expect("a clean read");
                assert_eq!(seen, Lucky::Unknown, "{name} at {size}");
            }
        }
    }

    #[test]
    fn a_card_and_bar_that_disagree_are_unknown() {
        let mut frame = load(ON);
        let off = load(OFF);
        let bar_area = area(&frame, BAR);
        for y in bar_area.y..bar_area.bottom() {
            let at = ((y * frame.width as i32 + bar_area.x) * 4) as usize;
            let row = at..at + bar_area.width as usize * 4;
            frame.data[row.clone()].copy_from_slice(&off.data[row]);
        }
        assert_eq!(bar(&frame).expect("a clean read"), Lucky::Off);
        assert_eq!(card(&frame).expect("a clean read"), Lucky::On);
        assert_eq!(lucky(&frame).expect("a clean read"), Lucky::Unknown);
    }

    #[test]
    fn a_scope_fading_in_is_never_on() {
        for frame in at_sizes("lucky-off-fading.jpg") {
            assert_ne!(lucky(&frame).expect("a clean read"), Lucky::On);
        }
    }

    #[test]
    fn four_ready_is_ready_at_every_size() {
        for name in [
            OFF,
            ON,
            "range.jpg",
            "range-maximized.jpg",
            "area-subzero.jpg",
            "lucky-off-banner.jpg",
        ] {
            for frame in at_sizes(name) {
                let size = frame.height;
                let ready = has_one_ready(&frame);
                assert!(ready, "{name} at {size}");
            }
        }
    }

    #[test]
    fn a_4_without_ink_down_its_middle_is_doubtful() {
        for frame in at_sizes("zoom-full.jpg") {
            assert!(!has_one_ready(&frame), "at {}", frame.height);
        }
    }

    #[test]
    fn a_misread_4_is_ready_by_its_shape_unless_it_is_too_small_to_tell() {
        for frame in at_sizes("lucky-off-4-ready.jpg") {
            let size = frame.height;
            let ready = has_one_ready(&frame);
            assert_eq!(ready, size >= 606, "at {size}");
        }
    }

    #[test]
    fn a_ring_in_front_of_ready_is_none_ready() {
        for name in [
            OFF,
            "lucky-off-4-ready.jpg",
            "range.jpg",
            "zoom-full.jpg",
            "area-subzero.jpg",
        ] {
            for mut frame in at_sizes(name) {
                paint_zero(&mut frame);
                let size = frame.height;
                let ready = has_one_ready(&frame);
                assert!(!ready, "{name} at {size}");
            }
        }
    }

    #[test]
    fn ready_without_a_digit_is_none_ready() {
        for name in [
            OFF,
            "lucky-off-4-ready.jpg",
            "range.jpg",
            "zoom-full.jpg",
            "area-subzero.jpg",
        ] {
            for mut frame in at_sizes(name) {
                let digit = first(&frame);
                let (wide, tall) = (digit.right - digit.left + 1, digit.bottom - digit.top + 1);
                fill(
                    &mut frame,
                    Rect::new(digit.left, digit.top, wide, tall),
                    [20, 20, 20],
                );
                let size = frame.height;
                let ready = has_one_ready(&frame);
                assert!(!ready, "{name} at {size}");
            }
        }
    }

    #[test]
    fn the_r_of_ready_is_no_digit() {
        for name in [
            OFF,
            "lucky-off-4-ready.jpg",
            "range.jpg",
            "zoom-full.jpg",
            "area-subzero.jpg",
        ] {
            for mut frame in at_sizes(name) {
                let digit = first(&frame);
                let (wide, tall) = (digit.right - digit.left + 1, digit.bottom - digit.top + 1);
                fill(
                    &mut frame,
                    Rect::new(digit.left, digit.top, wide, tall),
                    [20, 20, 20],
                );
                let word = first(&frame);
                let after_r = word.left + tall * 4 / 5;
                fill(
                    &mut frame,
                    Rect::new(after_r, word.top, tall / 2, tall),
                    [20, 20, 20],
                );
                let size = frame.height;
                let ready = has_one_ready(&frame);
                assert!(!ready, "{name} at {size}");
            }
        }
    }

    fn shot(offline: &Offline, name: &str) -> bool {
        matches!(offline.context.shoot(&load(name)), Ok(true))
    }

    #[test]
    fn one_the_player_turned_on_is_turned_off_before_the_shot() {
        for (on, off) in [(ON, OFF), (ON_WITHOUT_SCOPE, OFF_WITHOUT_SCOPE)] {
            let offline = playing(shows(&[on, on, on, off, off]), true);
            assert_eq!(error(offline.context.see_lucky_off()), "none");
            assert_eq!(offline.keys(), [(Key::Q, on)]);
            assert!(shot(&offline, off));
            assert_eq!(offline.clicks().len(), 1);
        }
    }

    #[test]
    fn a_shot_whose_frame_shows_one_the_player_turned_on_is_held() {
        let offline = playing(shows(&[OFF, OFF]), true);
        assert!(!shot(&offline, ON));
        assert!(offline.context.see_lucky_off().is_ok());
        assert!(!shot(&offline, ON));
        assert_eq!(offline.clicks().len(), 0);
        assert_eq!(offline.keys().len(), 0);
    }

    #[test]
    fn a_gun_that_shows_neither_shoots_unless_huss_left_one_on() {
        let offline = playing(many(PISTOL), true);
        offline.use_lucky();
        offline.go_for_rare_spawns(false);
        assert_eq!(error(offline.context.see_lucky_off()), "none");
        assert!(shot(&offline, PISTOL));
        assert_eq!(offline.keys().len(), 0);
        offline.context.save_lucky_left_on(true);
        assert_eq!(error(offline.context.see_lucky_off()), UNSURE);
        assert!(!shot(&offline, PISTOL));
        assert_eq!(offline.clicks().len(), 1);
    }

    #[test]
    fn one_the_player_turned_on_that_stays_on_gets_one_q_and_no_shot() {
        let frames = [ON, ON].into_iter().chain([PISTOL; 400]);
        let offline = playing(frames.map(Cue::Show), true);
        assert_eq!(error(offline.context.see_lucky_off()), STAYED_ON);
        assert_eq!(offline.keys(), [(Key::Q, ON)]);
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn off_seen_twice_lets_every_shot_that_shows_off_go_without_another_look() {
        let offline = playing(shows(&[OFF, OFF]), true);
        offline.use_lucky();
        assert!(offline.context.see_lucky_off().is_ok());
        assert!(shot(&offline, OFF));
        assert!(shot(&offline, "lucky-off-banner.jpg"));
        assert_eq!(offline.clicks().len(), 2);
        assert_eq!(offline.keys().len(), 0);
    }

    #[test]
    fn a_player_who_owns_no_lucky_snipe_shoots_without_one() {
        let offline = playing(shows(&[NOT_OWNED; 6]), true);
        offline.use_lucky();
        assert_eq!(error(offline.context.see_lucky_off()), "none");
        assert!(matches!(offline.context.lucky_on(), Ok(false)));
        assert!(shot(&offline, NOT_OWNED));
        assert!(shot(&offline, NOT_OWNED));
        assert_eq!(offline.clicks().len(), 2);
        assert_eq!(offline.keys().len(), 0);
    }

    #[test]
    fn a_shot_whose_frame_shows_it_on_is_held_until_off_is_seen_again() {
        let offline = playing(shows(&[OFF, OFF]), true);
        offline.use_lucky();
        assert!(offline.context.see_lucky_off().is_ok());
        assert!(!shot(&offline, ON));
        assert!(!shot(&offline, OFF));
        assert_eq!(offline.clicks().len(), 0);
        assert_eq!(offline.keys().len(), 0);
    }

    #[test]
    fn a_shot_whose_frame_shows_neither_is_held() {
        let offline = playing(shows(&[OFF, OFF]), true);
        offline.use_lucky();
        assert!(offline.context.see_lucky_off().is_ok());
        assert!(!shot(&offline, NO_CARD));
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn one_left_on_is_turned_off_with_one_q_and_the_mark_goes_only_once_off_is_seen() {
        let offline = playing(shows(&[ON, ON, ON, ON, OFF, OFF]), true);
        offline.context.save_lucky_left_on(true);
        assert!(offline.context.see_lucky_off().is_ok());
        assert_eq!(offline.keys(), [(Key::Q, ON)]);
        assert!(!offline.context.rare_spawns().left_on);
        let unsure = playing(shows(&[ON, ON, OFF]), true);
        unsure.context.save_lucky_left_on(true);
        assert!(unsure.context.see_lucky_off().is_err());
        assert!(unsure.context.rare_spawns().left_on);
    }

    #[test]
    fn what_shows_neither_stops_after_a_while_without_q_or_a_shot() {
        let offline = playing(many(PISTOL), true);
        offline.use_lucky();
        assert_eq!(error(offline.context.see_lucky_off()), UNSURE);
        assert!(!shot(&offline, OFF));
        assert_eq!(offline.keys().len(), 0);
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn q_goes_out_once_when_it_stays_on() {
        let offline = playing(many(ON), true);
        offline.use_lucky();
        let outcome = offline.context.see_lucky_off();
        assert!(matches!(outcome, Err(Halt::Final(_))));
        assert_eq!(error(outcome), STAYED_ON);
        assert_eq!(offline.keys(), [(Key::Q, ON)]);
    }

    #[test]
    fn q_is_pressed_only_after_the_mark_is_on_disk() {
        let offline = playing(shows(&[OFF, OFF, OFF]), true);
        offline.block_settings();
        offline.use_lucky();
        assert!(matches!(offline.context.lucky_on(), Ok(false)));
        assert_eq!(offline.keys().len(), 0);
        let saved = playing(shows(&[OFF, OFF, ON, ON]), true);
        saved.use_lucky();
        assert!(matches!(saved.context.lucky_on(), Ok(true)));
        assert_eq!(saved.keys(), [(Key::Q, OFF)]);
        assert!(saved.context.rare_spawns().left_on);
    }

    #[test]
    fn the_shot_it_was_turned_on_for_goes_on_a_frame_with_it_on_and_the_next_needs_it_off() {
        let offline = playing(shows(&[OFF, OFF, ON, ON]), true);
        offline.use_lucky();
        assert!(matches!(offline.context.lucky_on(), Ok(true)));
        assert!(matches!(
            offline.context.with_lucky(|| Ok(shot(&offline, ON))),
            Ok(true)
        ));
        assert!(!shot(&offline, ON));
        assert!(!shot(&offline, OFF));
        assert_eq!(offline.clicks().len(), 1);
    }

    #[test]
    fn the_shot_it_was_turned_on_for_is_held_on_a_frame_with_it_off() {
        let offline = playing(shows(&[OFF, OFF, ON, ON]), true);
        offline.use_lucky();
        assert!(matches!(offline.context.lucky_on(), Ok(true)));
        assert!(matches!(
            offline.context.with_lucky(|| Ok(shot(&offline, OFF))),
            Ok(false)
        ));
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn an_aim_that_never_shot_leaves_no_shot_with_lucky_snipe() {
        let offline = playing(shows(&[OFF, OFF, ON, ON]), true);
        offline.use_lucky();
        assert!(matches!(offline.context.lucky_on(), Ok(true)));
        assert!(offline.context.with_lucky(|| Ok(())).is_ok());
        assert!(!shot(&offline, ON));
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn a_shot_in_a_scope_where_off_was_not_seen_is_held_without_pressing_q() {
        for (name, has_mark) in [("zoom-full.jpg", false), (ON, true), (NO_CARD, false)] {
            let offline = playing(shows(&[]), true);
            offline.use_lucky();
            offline.context.save_lucky_left_on(has_mark);
            assert!(!shot(&offline, name), "{name}");
            assert_eq!(offline.clicks().len(), 0, "{name}");
            assert_eq!(offline.keys().len(), 0, "{name}");
        }
    }

    #[test]
    fn a_lucky_snipe_on_from_before_is_never_taken_over() {
        let offline = playing((0..12).map(|_| Cue::Show(ON)), true);
        offline.use_lucky();
        assert!(!matches!(offline.context.lucky_on(), Ok(true)));
        assert!(!shot(&offline, ON));
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn the_animation_after_a_lucky_shot_is_no_reason_to_stop() {
        let offline = playing(many("lucky-shot.jpg"), true);
        offline.use_lucky();
        assert!(offline.context.see_lucky_off().is_ok());
        assert_eq!(offline.context.lucky.get(), Lucky::Unknown);
        assert!(!shot(&offline, OFF));
        assert_eq!(offline.keys().len(), 0);
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn three_ready_is_read_in_the_scope_after_a_lucky_shot() {
        for (name, expected) in [
            ("lucky-on-3-ready.jpg", Lucky::On),
            ("lucky-off-3-ready.jpg", Lucky::Off),
        ] {
            let frame = load(name);
            assert_eq!(lucky(&frame).expect("a clean read"), expected, "{name}");
            assert!(has_one_ready(&frame), "{name}");
        }
    }
}
