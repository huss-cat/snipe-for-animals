use crate::text::{Ink, Region, find_any_line};
use huss_notifier::game::AREAS;
use wda_core::Image;

const SCOPE_LABEL: Region = Region {
    left: 0.3,
    top: 0.05,
    width: 0.4,
    height: 0.3,
    ocr_heights: &[316.0],
    ink: Ink::Bright(200),
};

pub fn area_label(frame: &Image) -> wda_core::Result<Option<usize>> {
    find_any_line(frame, &SCOPE_LABEL, &AREAS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::scripted::{Read, reads};
    use huss_fixtures::{at_sizes, load};

    #[test]
    fn the_scope_label_names_the_area() {
        for (name, expected) in [
            ("area-alien-planet.jpg", Some("Alien Planet")),
            ("area-alien-planet-blizzard.png", Some("Alien Planet")),
            ("area-circus.jpg", Some("Circus")),
            ("area-farm.jpg", Some("Farm")),
            ("area-subzero.jpg", Some("Subzero")),
            ("zoom-mid.jpg", Some("Deep Sea")),
            ("area-swamp-no-lucky-snipe.png", Some("Swamp")),
            ("range.jpg", None),
            ("range-no-lucky-snipe.png", None),
        ] {
            for frame in at_sizes(name) {
                assert_eq!(
                    area_label(&frame)
                        .expect("a clean read")
                        .map(|area| AREAS[area]),
                    expected,
                    "{name} at {}x{}",
                    frame.width,
                    frame.height
                );
            }
        }
    }

    #[test]
    fn an_announcement_that_names_another_zone_is_not_the_label() {
        for (name, expected) in [
            ("area-desert-announcement.jpg", Some("Desert")),
            ("area-faded-announcement.jpg", None),
        ] {
            assert_eq!(
                area_label(&load(name))
                    .expect("a clean read")
                    .map(|area| AREAS[area]),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn ocr_a_failed_label_read_is_not_a_faded_label() {
        let range = load("range.jpg");
        assert_eq!(area_label(&range).expect("a clean read"), None);
        reads(&[Read::Fail]);
        assert!(area_label(&range).is_err());
    }
}
