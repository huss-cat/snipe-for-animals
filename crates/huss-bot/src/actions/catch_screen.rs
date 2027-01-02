use crate::text::{Ink, Region, WHITE_FLOOR, WordMatch, find_word, find_words};
use wda_core::Image;

const PROMPT: Region = Region {
    left: 0.25,
    top: 0.92,
    width: 0.5,
    height: 0.08,
    ocr_heights: &[112.0],
    ink: Ink::White(WHITE_FLOOR),
};
const DIM_PROMPT: Region = Region {
    ink: Ink::White(110),
    ..PROMPT
};
#[derive(Debug, PartialEq)]
pub enum Prompt {
    Continue,
    Skip,
}

pub fn prompt(frame: &Image) -> wda_core::Result<Option<Prompt>> {
    if find_word(frame, &PROMPT, "CONTINUE")?.is_some() {
        return Ok(Some(Prompt::Continue));
    }
    find_words(frame, &DIM_PROMPT, &["CONTINUE", "SKIP"], prompt_among)
}

fn prompt_among(found: &mut dyn Iterator<Item = WordMatch<'_>>) -> Option<Prompt> {
    let mut skip = None;
    for (word, _) in found {
        if word == "CONTINUE" {
            return Some(Prompt::Continue);
        }
        skip = Some(Prompt::Skip);
    }
    skip
}

pub fn is_catch_screen(frame: &Image) -> wda_core::Result<bool> {
    Ok(prompt(frame)? == Some(Prompt::Continue))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::scripted::{FAILURE, Read, left, only_misses, reads};
    use huss_fixtures::{at_sizes, load};

    #[test]
    fn the_luck_roll_skip_prompt_is_not_the_catch_screen() {
        for frame in at_sizes("luck-roll.png") {
            assert_eq!(prompt(&frame).expect("a clean read"), Some(Prompt::Skip));
            assert!(!is_catch_screen(&frame).expect("a clean read"));
        }
    }

    #[test]
    fn the_range_shows_no_catch_prompt() {
        for frame in at_sizes("range.jpg") {
            assert_eq!(prompt(&frame).expect("a clean read"), None);
        }
    }

    #[test]
    fn continue_wins_over_skip_in_either_reading_order() {
        let skip = ("SKIP", (10, 20));
        let continue_word = ("CONTINUE", (30, 40));
        for found in [[skip, continue_word], [continue_word, skip]] {
            assert_eq!(prompt_among(&mut found.into_iter()), Some(Prompt::Continue));
        }
        assert_eq!(prompt_among(&mut [skip].into_iter()), Some(Prompt::Skip));
        assert_eq!(prompt_among(&mut std::iter::empty()), None);
    }

    #[test]
    fn the_continue_prompt_is_the_catch_screen() {
        for name in [
            "catch-screen.png",
            "catch-screen-landscape.jpg",
            "catch-screen-dim.png",
        ] {
            for frame in at_sizes(name) {
                assert!(is_catch_screen(&frame).expect("a clean read"), "{name}");
            }
        }
    }

    #[test]
    fn ocr_a_failed_prompt_read_is_not_a_closed_catch_screen() {
        let roll = load("luck-roll.png");
        assert!(!is_catch_screen(&roll).expect("a clean read"));
        reads(&[Read::Fail]);
        let error = is_catch_screen(&roll).expect_err("a failed read");
        assert_eq!(error.to_string(), FAILURE);
    }

    #[test]
    fn ocr_a_failed_bright_prompt_read_skips_the_dim_read() {
        let frame = load("catch-screen.png");
        reads(&[Read::Fail, Read::Word("CONTINUE")]);
        assert!(prompt(&frame).is_err());
        assert_eq!(left(), 1);
        reads(&[Read::Miss, Read::Miss, Read::Fail]);
        assert!(prompt(&frame).is_err());
        reads(&[Read::Miss, Read::Miss, Read::Word("SKIP")]);
        assert_eq!(prompt(&frame).expect("a clean read"), Some(Prompt::Skip));
        only_misses();
        assert_eq!(prompt(&frame).expect("a clean read"), None);
        reads(&[Read::Word("CONTINUE"), Read::Fail]);
        assert!(matches!(
            prompt(&frame).expect("a clean read"),
            Some(Prompt::Continue)
        ));
        assert_eq!(left(), 1);
    }
}
