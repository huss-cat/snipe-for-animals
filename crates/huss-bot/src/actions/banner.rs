use super::catch_name::name_at_end;
use crate::text::{Ink, letters, read_area};
use huss_notifier::typos;
use wda_core::{Image, Rect};

const WIDTH: i32 = 480;
const TOP: i32 = 30;
const HEIGHT: i32 = 135;
const HEIGHT_SHARE: f64 = 0.17;
const TITLE_TYPOS: usize = 2;
const OUTLINED: Ink = Ink::Outlined { rows: 14 };
const OCR_SCALES: [f64; 3] = [1.3, 2.1, 2.9];

// The banner keeps its size in pixels, whatever the size of the window.
fn banner(frame: &Image) -> Rect {
    let (width, height) = (frame.width as i32, frame.height as i32);
    let shown = HEIGHT.max((f64::from(height) * HEIGHT_SHARE) as i32);
    let whole = WIDTH * shown / HEIGHT;
    Rect::new((width - whole) / 2 + whole / 8, TOP, whole * 7 / 8, shown)
        .intersect(&Rect::new(0, 0, width, height))
}

fn lines_in(frame: &Image, ink: Ink) -> wda_core::Result<Vec<String>> {
    let lines = read_area(frame, banner(frame), ink, OCR_SCALES)?;
    Ok(lines.iter().map(|line| letters(line)).collect())
}

fn name_in(lines: &[String]) -> Option<&'static str> {
    let names = lines.iter().filter_map(|line| name_at_end(line));
    names.max_by_key(|name| name.len())
}

pub fn caught(frame: &Image) -> wda_core::Result<Option<&'static str>> {
    let lines = lines_in(frame, Ink::NotGreen)?;
    let is_title = |line: &String| typos(line, "YOUCAUGHT") <= TITLE_TYPOS;
    if !lines.iter().any(is_title) {
        return Ok(None);
    }
    match name_in(&lines) {
        Some(name) => Ok(Some(name)),
        None => Ok(name_in(&lines_in(frame, OUTLINED)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;
    use huss_notifier::animals::MYSTERIES;

    #[test]
    fn the_banner_names_your_catch() {
        for (name, expected) in [
            ("banner-mystery.jpg", Some("Frost Giant King")),
            ("banner-genie.jpg", Some("Genie")),
            ("banner-rhino.jpg", Some("Glacier Rhino")),
            ("banner-behemoth.jpg", Some("Glacier Behemoth")),
            ("banner-bat.jpg", Some("Frost Bat")),
            ("banner-other-player.jpg", None),
            ("plot.jpg", None),
            ("respawn-plot.jpg", None),
        ] {
            let frame = load(name);
            let scaled = frame
                .resize(frame.width * 3 / 2, frame.height * 3 / 2)
                .expect("a resizable fixture");
            for frame in [frame, scaled] {
                let caught = caught(&frame).expect("a clean read");
                assert_eq!(caught, expected, "{name} at {}px", frame.width);
            }
        }
    }

    #[test]
    fn a_banner_that_is_hard_to_read_is_no_mystery() {
        let mut unnamed = load("banner-rhino.jpg");
        let width = unnamed.width as usize;
        for row in 96..122 {
            for column in 490..850 {
                unnamed.data.as_chunks_mut::<4>().0[row * width + column] = [230, 230, 120, 255];
            }
        }
        assert_eq!(caught(&unnamed).expect("a clean read"), None);
        for name in [
            "banner-rainbow.jpg",
            "banner-colossal.jpg",
            "banner-ruby.jpg",
            "banner-covered.jpg",
        ] {
            let caught = caught(&load(name)).expect("a clean read");
            assert!(
                caught.is_none_or(|caught| !MYSTERIES.contains(&caught)),
                "{name}"
            );
        }
    }
}
