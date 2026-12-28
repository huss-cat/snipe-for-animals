use super::sentence::Read;
use super::{Spawn, Watch, names, rarity, read, vote};
use crate::animals::ANIMALS;
use crate::game::{AREAS, RARITIES};
use huss_fixtures::{at_sizes, load};
use std::time::{Duration, Instant};
use wda_core::Image;

const ICE_SHARK: &str = "popup-ascended-ice-shark.png";
const MAMMOTH_TITAN: &str = "popup-infinite-mammoth-titan.png";

fn spawn(rarity: &str, animal: &str, zone: &str) -> Spawn {
    Spawn {
        rarity: rarity.to_owned(),
        animal: animal.to_owned(),
        zone: zone.to_owned(),
    }
}

fn text(reads: &[Read]) -> String {
    reads.iter().map(|read| read.character).collect()
}

fn reads(text: &str, likeness: f32) -> Vec<Read> {
    text.chars()
        .map(|character| Read {
            character,
            likeness,
        })
        .collect()
}

fn reports(feed: &[(u64, &Image)]) -> Vec<Spawn> {
    let mut watch = Watch::new();
    let start = Instant::now();
    feed.iter()
        .filter_map(|&(after, frame)| watch.see(frame, start + Duration::from_millis(after)))
        .map(|sighting| sighting.spawn)
        .collect()
}

#[test]
fn reports_ascended_and_infinite_pop_ups_from_one_frame() {
    let pop_ups = [
        (ICE_SHARK, spawn("Ascended", "Ice Shark", "Subzero")),
        (MAMMOTH_TITAN, spawn("Infinite", "Mammoth Titan", "Subzero")),
    ];
    for (name, expected) in pop_ups {
        let seen = Watch::new()
            .see(&load(name), Instant::now())
            .map(|sighting| sighting.spawn);
        assert_eq!(seen, Some(expected), "{name}");
    }
}

#[test]
fn reads_pop_ups_at_every_size_over_other_text_and_on_two_lines() {
    let pop_ups = [
        (ICE_SHARK, "Ascended", "Ice Shark", "Subzero"),
        (MAMMOTH_TITAN, "Infinite", "Mammoth Titan", "Subzero"),
        (
            "range-spawn-banner-pistol.jpg",
            "Eternal",
            "Blizzard Dragon",
            "Subzero",
        ),
        (
            "range-spawn-banner.png",
            "Eternal",
            "Antenna Elk",
            "Alien Planet",
        ),
        (
            "range-spawn-banner-myth.png",
            "Cosmic",
            "Thunder Dragon",
            "Myth",
        ),
    ];
    for (name, rarity, animal, zone) in pop_ups {
        for frame in at_sizes(name) {
            let sentence = read(&frame).expect("a readable pop-up");
            let found = (
                sentence.rarity.to_owned(),
                text(&sentence.animal),
                text(&sentence.zone),
            );
            let expected = (rarity.to_uppercase(), animal.to_owned(), zone.to_owned());
            assert_eq!(
                found, expected,
                "{name} at {}x{}",
                frame.width, frame.height
            );
        }
    }
}

#[test]
fn ignores_rarities_that_are_not_global() {
    for name in ["range-spawn-banner.png", "range-spawn-banner-myth.png"] {
        let frame = load(name);
        let feed = [(0, &frame), (100, &frame), (2_000, &frame), (4_000, &frame)];
        assert_eq!(reports(&feed), [], "{name}");
    }
}

#[test]
fn reports_nothing_without_a_pop_up() {
    let fixtures = std::fs::read_dir(huss_fixtures::DIR)
        .expect("the fixtures folder")
        .map(|entry| {
            entry
                .expect("a fixture")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| !name.contains("spawn") && !name.starts_with("popup"));
    let mut watch = Watch::new();
    let start = Instant::now();
    for name in fixtures {
        for frame in at_sizes(&name) {
            let seen = watch.see(&frame, start).map(|sighting| sighting.spawn);
            assert_eq!(seen, None, "{name} at {}x{}", frame.width, frame.height);
        }
    }
}

#[test]
fn reports_each_pop_up_once_even_when_hidden_for_a_while() {
    let shark = load(ICE_SHARK);
    let titan = load(MAMMOTH_TITAN);
    let cutscene = load("catch-rare.jpg");
    let feed = [
        (0, &shark),
        (100, &shark),
        (1_000, &cutscene),
        (3_300, &shark),
        (6_400, &shark),
        (6_500, &titan),
        (6_600, &titan),
    ];
    let expected = [
        spawn("Ascended", "Ice Shark", "Subzero"),
        spawn("Infinite", "Mammoth Titan", "Subzero"),
    ];
    assert_eq!(reports(&feed), expected);
}

#[test]
fn reports_a_pop_up_never_read_clearly_once_after_frames_stop() {
    let full = load(ICE_SHARK);
    let small = full
        .resize(full.width * 3 / 5, full.height * 3 / 5)
        .expect("a smaller window");
    let cutscene = load("catch-rare.jpg");
    let feed = [
        (0, &small),
        (100, &small),
        (200, &small),
        (1_600, &cutscene),
        (3_000, &small),
        (3_100, &full),
    ];
    assert_eq!(reports(&feed), [spawn("Ascended", "Ice Shark", "Subzero")]);
}

#[test]
fn agrees_on_each_letter_across_readings() {
    let readings = [
        reads("Mammath Titan", 0.7),
        reads("Mammoth Titan", 0.8),
        reads("Mammoth Titan", 0.75),
        reads("Mammoth Titan!x", 0.9),
    ];
    let readings: Vec<&[Read]> = readings.iter().map(Vec::as_slice).collect();
    assert_eq!(vote::agreed(&readings), "Mammoth Titan");
}

#[test]
fn snaps_a_misread_zone_to_the_one_close_area() {
    assert_eq!(names::zone("Subzcro"), "Subzero");
    assert_eq!(names::zone("Alien Planct"), "Alien Planet");
    assert_eq!(names::zone("Crystal Caves"), "Crystal Caves");
}

#[test]
fn snaps_a_misread_animal_to_the_one_close_animal_of_its_rarity() {
    assert_eq!(names::animal("Ascended", "Ice Sharh"), "Ice Shark");
    assert_eq!(names::animal("Infinite", "Mammoth Titon"), "Mammoth Titan");
    assert_eq!(names::animal("Infinite", "Ice Sharh"), "Ice Sharh");
    assert_eq!(names::animal("Ascended", "Lava Serpent"), "Lava Serpent");
}

#[test]
fn every_animal_has_one_row_with_a_known_area_and_rarity() {
    for (index, animal) in ANIMALS.iter().enumerate() {
        assert!(AREAS.contains(&animal.area), "{}", animal.name);
        assert!(RARITIES.contains(&animal.rarity), "{}", animal.name);
        assert!(
            ANIMALS[..index]
                .iter()
                .all(|other| other.name != animal.name),
            "{}",
            animal.name
        );
    }
}

#[test]
fn takes_a_rarity_only_when_no_other_rarity_is_close() {
    assert_eq!(rarity::certain("An", "Ascendcd"), Some("ASCENDED"));
    assert_eq!(rarity::certain("An", "Eternal"), Some("ETERNAL"));
    assert_eq!(rarity::certain("An", "Ascenzzz"), None);
    assert_eq!(rarity::global("ASCENDED"), Some("Ascended"));
    assert_eq!(rarity::global("INFINITE"), Some("Infinite"));
    assert_eq!(rarity::global("ETERNAL"), None);
}
