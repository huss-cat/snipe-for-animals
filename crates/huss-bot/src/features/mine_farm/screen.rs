use super::miner::Free;
use crate::actions::equip::paw_button;
use crate::text::{Ink, letters, read_area};
use wda_core::{Image, Rect, Result};

// Everything is in window heights. The tank hangs at the right side of the window.
// The left top corner of where the index button can be and the size of that, in window heights.
const INDEX: (f64, f64) = (0.0, 0.46);
const INDEX_SIZE: f64 = 0.18;
const INDEX_LOOKS: u32 = 24;
const IS_INDEX: u32 = 10;
const TANK_COLUMNS: (f64, f64) = (0.12, 0.03);
const TANK_ROWS: (f64, f64) = (0.31, 0.64);
const TANK_LOOKS: u32 = 60;
const IS_TANK: f64 = 0.9;
// Where 0 and 3,000 liters are. The press at its foot hides the first 400.
const TANK_FOOT: f64 = 0.690;
const TANK_HIGH: f64 = 0.399;
const NEARLY_FULL: f64 = 0.96;
const PRESS_ROWS: (f64, f64) = (0.655, 0.76);
const PRESS_LOOKS: u32 = 50;
const IS_PRESS: f64 = 0.22;
const FULL: &str = "FULL";
const WORDS_ABOVE: [f64; 4] = [0.14, 0.235, 0.14, 0.06];
const PROMPT: [f64; 4] = [0.3, 0.25, 0.6, 0.5];
const PROMPT_SCALES: [f64; 2] = [2.0, 3.0];
const CLOSING: [f64; 4] = [0.35, 0.0, 0.35, 0.12];
const WORD_HEIGHTS: [f64; 2] = [60.0, 90.0];
const COUNTDOWN_HEIGHTS: [f64; 4] = [180.0, 220.0, 260.0, 320.0];
// The game draws the shop button and the bar with the items in pixels. From this width on they have their full size.
const FULL_SIZE_FROM: f64 = 1280.0;
const SHOP_WIDE: f64 = 140.0;
const TOP_BAR: f64 = 64.0;
// In window heights.
const TANK_WIDE: f64 = 0.13;
// Other sizes to try, in twentieths.
const ITEM_SIZES: std::ops::RangeInclusive<u32> = 10..=40;
// The sides of the white frame around the item in hand, in pixels, and how far above the lower edge they are.
const ITEM_WIDE: f64 = 65.0;
const ITEM_ABOVE: f64 = 18.0;
const ITEM_SIDE: (f64, f64) = (4.0, 52.0);
const ITEM_BAR: f64 = 340.0;
const ITEM_LOOKS: u32 = 24;
const ITEM_MISSES: usize = 3;
const ITEM_WHITE: u8 = 170;
const SIDE_WIDE: f64 = 3.0;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Empty,
    Gold,
    White,
}

fn part([blue, green, red, _]: [u8; 4]) -> Option<Part> {
    let (blue, green, red) = (f64::from(blue), f64::from(green), f64::from(red));
    if red > 190.0 && green > 125.0 && red >= green && green >= blue {
        return Some(if red - blue > 45.0 {
            Part::Gold
        } else {
            Part::White
        });
    }
    let is_brown =
        (42.0..=130.0).contains(&red) && (red * 0.4..red * 0.76).contains(&green) && blue < green;
    is_brown.then_some(Part::Empty)
}

fn area(frame: &Image, from_middle: bool, [x, y, wide, tall]: [f64; 4]) -> Rect {
    let height = f64::from(frame.height);
    let width = f64::from(frame.width);
    let left = if from_middle { width / 2.0 } else { width };
    Rect::new(
        (left + x * height) as i32,
        (y * height) as i32,
        (wide * height) as i32,
        (tall * height) as i32,
    )
    .intersect(&Rect::new(0, 0, frame.width as i32, frame.height as i32))
}

fn holds(frame: &Image, area: Rect, ink: Ink, scales: &[f64], word: &str) -> Result<bool> {
    for &scale in scales {
        let lines = read_area(frame, area, ink, [scale])?;
        if lines.iter().any(|line| letters(line).contains(word)) {
            return Ok(true);
        }
    }
    Ok(false)
}

struct Column {
    seen: usize,
    white: usize,
    empty: usize,
    is_in_order: bool,
}

impl Column {
    fn at(frame: &Image, column: u32) -> Self {
        let parts: Vec<Part> = (0..TANK_LOOKS)
            .filter_map(|number| {
                let share = (f64::from(number) + 0.5) / f64::from(TANK_LOOKS);
                let row = TANK_ROWS.0 + (TANK_ROWS.1 - TANK_ROWS.0) * share;
                part(frame.pixel(
                    column.min(frame.width - 1),
                    (row * f64::from(frame.height)) as u32,
                ))
            })
            .collect();
        let count = |wanted: Part| parts.iter().filter(|&&one| one == wanted).count();
        let empty = count(Part::Empty);
        let mixed = parts[..empty].iter().filter(|&&one| one != Part::Empty);
        Self {
            seen: parts.len(),
            white: count(Part::White),
            empty,
            is_in_order: mixed.count() * 20 <= parts.len(),
        }
    }

    fn is_tank(&self) -> bool {
        self.seen as f64 >= IS_TANK * f64::from(TANK_LOOKS) && self.is_in_order
    }
}

// How full the tank is, from 0 to 1, or nothing while no tank shows. Only the word makes it full, because
// the last 150 liters are above what shows. It turns white for a moment when it is full.
pub fn tank(frame: &Image) -> Result<Option<f64>> {
    let Some(column) = tank_column(frame) else {
        return Ok(None);
    };
    let gold = 1.0 - column.empty as f64 / column.seen as f64;
    if gold < 0.95 {
        let top = TANK_ROWS.1 - gold * (TANK_ROWS.1 - TANK_ROWS.0);
        let share = (TANK_FOOT - top) / TANK_HIGH;
        return Ok(Some(if gold < 0.03 { 0.0 } else { share }));
    }
    if words_above(frame)?.iter().any(|word| word.contains(FULL)) {
        return Ok(Some(1.0));
    }
    Ok((column.white * 2 < column.seen).then_some(NEARLY_FULL))
}

fn words_above(frame: &Image) -> Result<Vec<String>> {
    let [x, y, wide, tall] = WORDS_ABOVE;
    let above = area(frame, false, [-x, y, wide, tall]);
    let scales = WORD_HEIGHTS.map(|height| height / f64::from(above.height));
    let lines = read_area(frame, above, Ink::White(170), scales)?;
    Ok(lines.iter().map(|line| letters(line)).collect())
}

// The little golden press at the foot of the tank, between its dark lines.
fn has_press(frame: &Image, column: u32) -> bool {
    let height = f64::from(frame.height);
    let is_golden = |number: &u32| {
        let share = f64::from(*number) / f64::from(PRESS_LOOKS);
        let row = PRESS_ROWS.0 + (PRESS_ROWS.1 - PRESS_ROWS.0) * share;
        let [blue, green, red, _] = frame.pixel(column, (row * height) as u32);
        red > 190 && (125..235).contains(&green) && blue < 90
    };
    (0..PRESS_LOOKS).filter(is_golden).count() as f64 >= IS_PRESS * f64::from(PRESS_LOOKS)
}

// The shop is at the left, the tank at the right, and Roblox has its own buttons at the top.
pub fn free(frame: &Image) -> Free {
    let height = f64::from(frame.height);
    let covered = (SHOP_WIDE * bar_size(frame) / height).max(TANK_WIDE);
    Free {
        side: f64::from(frame.width) / 2.0 / height - covered,
        top: TOP_BAR / height - 0.5,
    }
}

fn bar_size(frame: &Image) -> f64 {
    (f64::from(frame.width) / FULL_SIZE_FROM).min(1.0)
}

// The game puts a white frame around the item in hand.
pub fn has_item_in_hand(frame: &Image) -> bool {
    let others = ITEM_SIZES.map(|size| f64::from(size) / 20.0);
    std::iter::once(bar_size(frame))
        .chain(others)
        .any(|size| has_item_frame(frame, size))
}

fn has_item_frame(frame: &Image, size: f64) -> bool {
    let (height, middle) = (f64::from(frame.height), f64::from(frame.width) / 2.0);
    let (low, high) = (ITEM_SIDE.0 * size, ITEM_SIDE.1 * size);
    let is_side = |&column: &u32| {
        let is_white = |number: &u32| {
            let share = f64::from(*number) / f64::from(ITEM_LOOKS - 1);
            let above = ITEM_ABOVE + low + (high - low) * share;
            let [blue, green, red, _] = frame.pixel(column, (height - above).max(0.0) as u32);
            blue.min(green).min(red) >= ITEM_WHITE
        };
        (0..ITEM_LOOKS).filter(is_white).count() + ITEM_MISSES >= ITEM_LOOKS as usize
    };
    let from = (middle - ITEM_BAR * size).max(0.0) as u32;
    let to = ((middle + ITEM_BAR * size) as u32).min(frame.width);
    let sides: Vec<u32> = (from..to).filter(is_side).collect();
    let is_slot = |wide: u32| (f64::from(wide) - ITEM_WIDE * size).abs() < SIDE_WIDE;
    sides.iter().enumerate().any(|(at, &left)| {
        let rights = &sides[at..];
        rights.iter().any(|&right| is_slot(right - left))
    })
}

// The tunnel to the mine has the paw button, like the plot, but no blue index button.
pub fn in_tunnel(frame: &Image) -> bool {
    let height = f64::from(frame.height);
    let looks = (0..INDEX_LOOKS * INDEX_LOOKS).map(|at| {
        let share = |number: u32| f64::from(number) / f64::from(INDEX_LOOKS);
        let x = INDEX.0 + INDEX_SIZE * share(at % INDEX_LOOKS);
        let y = INDEX.1 + INDEX_SIZE * share(at / INDEX_LOOKS);
        frame.pixel((x * height) as u32, (y * height) as u32)
    });
    let blue = looks
        .filter(|&[blue, green, red, _]| blue > 215 && green < 160 && red < 80)
        .count();
    !in_mine(frame) && paw_button(frame).is_some() && blue < IS_INDEX as usize
}

pub fn in_mine(frame: &Image) -> bool {
    tank_column(frame).is_some()
}

// Something brown behind the tank can pass for it, but has no press below.
fn tank_column(frame: &Image) -> Option<Column> {
    let (height, right) = (f64::from(frame.height), f64::from(frame.width));
    let from = (right - TANK_COLUMNS.0 * height) as u32;
    let to = (right - TANK_COLUMNS.1 * height) as u32;
    (from..to)
        .step_by(((height * 0.004) as usize).max(1))
        .map(|column| (column, Column::at(frame, column)))
        .filter(|(column, one)| one.is_tank() && has_press(frame, *column))
        .map(|(_, one)| one)
        .max_by_key(|one| one.seen)
}

// The box with the key keeps its size in pixels at every window size.
pub fn can_collect(frame: &Image) -> Result<bool> {
    let [x, y, wide, tall] = PROMPT;
    let around = area(frame, true, [-x, y, wide, tall]);
    holds(frame, around, Ink::White(150), &PROMPT_SCALES, "COLLECT")
}

// ENDS IN and a time show at the top right in the last five minutes. No text size reads the time in every window.
pub fn closes_in(frame: &Image) -> Result<Option<u64>> {
    let corner = area(frame, true, CLOSING);
    let mut left = None;
    for height in COUNTDOWN_HEIGHTS {
        let scale = height / f64::from(corner.height);
        let lines = read_area(frame, corner, Ink::Bright(150), [scale])?;
        if !lines.iter().any(|line| letters(line).contains("ENDS")) {
            break;
        }
        left = left.max(lines.iter().filter_map(|line| time_in(line)).max());
    }
    Ok(left)
}

fn time_in(line: &str) -> Option<u64> {
    let (minutes, seconds) = line.rsplit_once([':', '.'])?;
    let digits = |text: &str| -> Option<u64> {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    let (minutes, seconds) = (digits(minutes)?, digits(seconds)?);
    (minutes < 5 && seconds < 60).then_some(minutes * 60 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::{at_sizes, load};

    #[test]
    fn ocr_the_tank_is_read_at_every_size() {
        for (name, least, most) in [
            ("mine-tank-empty.jpg", 0.0, 0.0),
            ("mine-above.jpg", 0.33, 0.41),
            ("mine-tank-full.jpg", 1.0, 1.0),
        ] {
            for frame in at_sizes(name) {
                let level = tank(&frame).expect("a readable frame");
                assert!(
                    level.is_some_and(|level| (least..=most).contains(&level)),
                    "{name} at {}: {level:?}",
                    frame.width
                );
            }
        }
    }

    // The bar with the items and the countdown keep their size in pixels, so a resized picture isn't the same.
    #[test]
    fn ocr_everything_is_found_in_small_and_in_large_windows() {
        for (name, left) in [
            ("mine-916x616.jpg", Some(150)),
            ("mine-1038x775.jpg", Some(148)),
            ("mine-1294x727.jpg", Some(144)),
            ("mine-collect-2560.jpg", None),
        ] {
            let frame = load(name);
            assert!(in_mine(&frame), "{name}");
            assert!(has_item_in_hand(&frame), "{name}");
            assert_eq!(closes_in(&frame).expect("a frame"), left, "{name}");
        }
    }

    #[test]
    fn the_pointer_stays_off_the_buttons() {
        // The inner corners of the shop and of the last button at the top, in pixels.
        for (name, shop, top) in [
            ("mine-916x616.jpg", (91.0, 270.0), (364.0, 56.0)),
            ("mine-1038x775.jpg", (100.0, 340.0), (364.0, 56.0)),
            ("mine-1294x727.jpg", (119.0, 305.0), (364.0, 56.0)),
        ] {
            let frame = load(name);
            let (width, height) = (f64::from(frame.width), f64::from(frame.height));
            for button in [shop, top] {
                let place = ((button.0 - width / 2.0) / height, button.1 / height - 0.5);
                assert!(!free(&frame).holds(place, 0.0), "{name}: {button:?}");
            }
        }
    }

    #[test]
    fn the_mine_the_tunnel_and_the_plot_are_told_apart() {
        for (name, mine, tunnel) in [
            ("mine-above.jpg", true, false),
            ("mine-tunnel.jpg", false, true),
            ("plot.jpg", false, false),
            ("respawn-plot.jpg", false, false),
        ] {
            for frame in at_sizes(name) {
                let found = (in_mine(&frame), in_tunnel(&frame));
                assert_eq!(found, (mine, tunnel), "{name} at {}", frame.width);
            }
        }
    }

    #[test]
    fn it_sees_whether_there_is_something_in_hand() {
        for (name, has_item) in [
            ("mine-above.jpg", true),
            ("mine-tank-full.jpg", true),
            ("mine-empty-hand.jpg", false),
        ] {
            for frame in at_sizes(name) {
                let found = has_item_in_hand(&frame);
                assert_eq!(found, has_item, "{name} at {}", frame.width);
            }
        }
    }

    #[test]
    fn ocr_the_prompt_of_the_press_is_read() {
        // The game draws it equally big in every window.
        for name in ["mine-collect.jpg", "mine-collect-2560.jpg"] {
            assert!(can_collect(&load(name)).expect("a frame"), "{name}");
        }
        assert!(!can_collect(&load("mine-above.jpg")).expect("a frame"));
    }

    #[test]
    fn ocr_the_countdown_is_read() {
        for frame in at_sizes("mine-tunnel.jpg") {
            let left = closes_in(&frame).expect("a frame");
            assert_eq!(left, Some(36), "at {}", frame.width);
        }
        assert_eq!(closes_in(&load("mine-above.jpg")).expect("a frame"), None);
    }
}
