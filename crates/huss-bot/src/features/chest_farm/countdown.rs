use crate::text::{Ink, Region, find_word, letters, read_area};
use std::time::Duration;
use wda_core::{Image, Rect, Result};

const LEFT: f64 = 0.78;
const TOP: f64 = 0.87;
const OCR_HEIGHTS: &[f64] = &[180.0, 260.0];
// Digits need to be larger than words to be told apart.
const DIGIT_HEIGHTS: [f64; 5] = [110.0, 180.0, 220.0, 320.0, 400.0];
const BETWEEN_CHESTS: u64 = 30 * 60;

const fn countdowns(ink: Ink) -> Region {
    Region {
        left: LEFT,
        top: TOP,
        width: 1.0 - LEFT,
        height: 1.0 - TOP,
        ocr_heights: OCR_HEIGHTS,
        ink,
    }
}

// The grass, trees and bricks behind the countdowns can be as bright as the words. No single way of
// reading them works in front of everything.
const CHEST_INKS: [Ink; 3] = [Ink::NotGreen, Ink::Bright(140), Ink::Bright(180)];
const RIFT_INKS: [Ink; 2] = [Ink::Bright(180), Ink::Bright(220)];

fn shows_word(frame: &Image, inks: &[Ink], word: &str) -> Result<bool> {
    for &ink in inks {
        if find_word(frame, &countdowns(ink), word)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn is_chest_next(frame: &Image) -> Result<bool> {
    shows_word(frame, &CHEST_INKS, "CHEST")
}

// The countdown to the next chest is gone while a chest can be entered. The one of the rift stays, and
// shows that the corner can be read.
pub fn can_enter(frame: &Image) -> Result<bool> {
    Ok(!is_chest_next(frame)? && shows_word(frame, &RIFT_INKS, "RIFT")?)
}

fn time_in(line: &str) -> Option<Duration> {
    let (_, after) = line
        .to_uppercase()
        .split_once("IN")
        .map(|(before, after)| (letters(before), after.to_owned()))
        .filter(|(before, _)| before.contains("CHEST"))?;
    let digits: Vec<u64> = after
        .chars()
        .filter_map(|sign| sign.to_digit(10))
        .map(u64::from)
        .collect();
    let (minutes, seconds) = match digits[..] {
        [one, tens, ones] => (one, tens * 10 + ones),
        [ten, one, tens, ones] => (ten * 10 + one, tens * 10 + ones),
        _ => return None,
    };
    let left = minutes * 60 + seconds;
    (seconds < 60 && left <= BETWEEN_CHESTS).then(|| Duration::from_secs(left))
}

pub fn next_chest(frame: &Image) -> Result<Option<Duration>> {
    let (width, height) = (f64::from(frame.width), f64::from(frame.height));
    let area = Rect::new(
        (width * LEFT) as i32,
        (height * TOP) as i32,
        (width * (1.0 - LEFT)) as i32,
        (height * (1.0 - TOP)) as i32,
    );
    let mut longest = None;
    for ink in CHEST_INKS {
        let scales = DIGIT_HEIGHTS.map(|tall| tall / f64::from(area.height));
        let lines = read_area(frame, area, ink, scales)?;
        // A digit that isn't read makes the time shorter.
        longest = longest.max(lines.iter().filter_map(|line| time_in(line)).max());
    }
    Ok(longest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::at_sizes;

    #[test]
    fn a_chest_can_be_entered_while_no_countdown_to_the_next_one_shows() {
        for (name, expected) in [("chest-here.jpg", true), ("chest-next.jpg", false)] {
            for frame in at_sizes(name) {
                let seen = can_enter(&frame).expect("a clean read");
                assert_eq!(seen, expected, "{name} at {}px", frame.width);
            }
        }
    }

    #[test]
    fn the_countdown_gives_the_time_to_the_next_chest() {
        assert_eq!(time_in("CHEST IN 9:07"), Some(Duration::from_secs(547)));
        for wrong in [
            "RIFT IN 12:33",
            "CHEST IN 12:73",
            "CHEST IN 45:00",
            "CHEST IN 5",
        ] {
            assert_eq!(time_in(wrong), None, "{wrong}");
        }
        for frame in at_sizes("chest-next.jpg") {
            let left = next_chest(&frame).expect("a clean read");
            assert_eq!(
                left,
                Some(Duration::from_secs(25 * 60 + 51)),
                "{}px",
                frame.width
            );
        }
    }
}
