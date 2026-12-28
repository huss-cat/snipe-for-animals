use crate::controller::{Context, Outcome};
use crate::text::{Ink, Region, letters, read_centered_lines};
use huss_notifier::animals::{ANIMALS, MYSTERIES};
use huss_notifier::typos;
use std::time::Duration;
use wda_core::Image;

const NAME_TIMEOUT: Duration = Duration::from_millis(3500);
const NAME: Region = Region {
    left: 0.2,
    top: 0.08,
    width: 0.6,
    height: 0.2,
    ocr_heights: &[187.0, 280.0],
    ink: Ink::Bright(200),
};
const DIM_NAME: Region = Region {
    ink: Ink::Bright(140),
    ..NAME
};

const OUTLINED_NAME: Region = Region {
    left: 0.05,
    width: 0.9,
    ink: Ink::Outlined { rows: 6 },
    ..NAME
};

impl Context {
    // The name appears letter by letter, so it counts when it reads the same twice.
    pub fn catch_name(&self) -> Outcome<Option<&'static str>> {
        let mut last = None;
        self.wait_for(
            |frame| {
                let now = name_in(frame)?;
                let same = now.filter(|_| now == last);
                last = now;
                Ok(same)
            },
            NAME_TIMEOUT,
        )
    }
}

// A half typed name starts where the whole one will, so only a whole one is in the middle.
fn name_in(frame: &Image) -> wda_core::Result<Option<&'static str>> {
    for region in [OUTLINED_NAME, NAME, DIM_NAME] {
        let lines = read_centered_lines(frame, &region)?;
        if let Some(name) = lines.iter().find_map(|line| name_at_end(&letters(line))) {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

// Special animals have a word in front, like SILVER MOOSE, so this takes the longest name the
// line ends with. ZOMBIE COW is a Mystery and no kind of COW.
pub fn name_at_end(line: &str) -> Option<&'static str> {
    let line: Vec<char> = line.chars().collect();
    let animals = ANIMALS.iter().map(|animal| animal.name);
    animals
        .chain(MYSTERIES)
        .filter_map(|name| {
            let wanted = letters(name);
            let length = wanted.len();
            if line.len() + 1 < length {
                return None;
            }
            let end: String = line[line.len().saturating_sub(length)..].iter().collect();
            let off = typos(&end, &wanted);
            let allowed = match length {
                ..=4 => 0,
                5..=7 => 1,
                _ => 2,
            };
            (off <= allowed).then_some((length as i32 - 3 * off as i32, name))
        })
        .max_by_key(|&(fit, _)| fit)
        .map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::at_sizes;
    use huss_notifier::game::AREAS;

    #[test]
    fn the_caught_animal_is_named_with_or_without_a_word_in_front() {
        for (screen, animal) in [
            ("catch-ancient.jpg", Some("Griffin")),
            ("catch-divine.jpg", Some("Cerberus")),
            ("catch-rare.jpg", Some("Anaconda")),
            ("catch-screen.png", Some("Owl")),
            ("catch-silver.jpg", Some("Mushroom Man")),
            ("catch-mystery.jpg", None),
        ] {
            for frame in at_sizes(screen) {
                let name = name_in(&frame).expect("a clean read");
                assert_eq!(name, animal, "{screen} at {}px", frame.width);
            }
        }
    }

    #[test]
    fn a_half_typed_name_is_not_taken_for_a_shorter_one() {
        for frame in at_sizes("catch-half-typed.jpg") {
            let name = name_in(&frame).expect("a clean read");
            assert_eq!(name, None, "at {}px", frame.width);
        }
    }

    #[test]
    fn a_mystery_that_ends_like_an_animal_is_no_such_animal() {
        for (line, expected) in [
            ("ZOMBIECOW", "Zombie Cow"),
            ("HUGEWIZARDOWL", "Wizard Owl"),
            ("GOLDCANNONELEPHANT", "Cannon Elephant"),
            ("HOLOGRAMDRAGON", "Hologram Dragon"),
            ("SILVERMASSIVECOMETDRAGON", "Comet Dragon"),
            ("HUGECOW", "Cow"),
            ("UFOCOW", "UFO Cow"),
            ("ONI", "Oni"),
        ] {
            assert_eq!(name_at_end(line), Some(expected), "{line}");
        }
        for (mystery, area) in MYSTERIES.iter().zip(AREAS) {
            assert_eq!(name_at_end(&letters(mystery)), Some(*mystery), "{area}");
        }
    }
}
