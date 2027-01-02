use crate::scope::view::{MIDDLE, Rgb, View};
use crate::text::{letters, read_all};
use huss_notifier::animals::ANIMALS;
use huss_notifier::game::AREAS;
use huss_notifier::typos;
use wda_core::Image;

// Places in the window are measured from the left top corner of its blue bar. The list shows one
// zone below the other, always this far apart: a card with its name, rows of four animals and a
// bar that shows how many you have.
pub const ZONE_PITCH: f64 = 490.0;
pub const ROW_PITCH: f64 = 204.0;
const COLUMN_PITCH: f64 = 193.0;
const FIRST_COLUMN: f64 = 289.0;
const WIDTH: f64 = 1505.0;
// The index grows with the width of the Roblox window, not its height, so these are shares of it.
const PROBES: [f64; 3] = [-0.018, 0.207, 0.24];
const WIDTHS: std::ops::RangeInclusive<f64> = 0.4..=0.8;
const BAR_HEIGHT: f64 = 122.0;
const CLOSE: (f64, f64) = (1454.0, 64.0);
const ABOVE_CROSS: f64 = 28.0;
// A bit more than the X. The game behind the window can be orange too.
const CLOSE_WIDTH: f64 = 100.0;
const TABS: f64 = 200.0;
const OPEN_TAB: f64 = 0.25;
const REWARD: (f64, f64) = (1296.0, 829.0);
const CARD: (f64, f64) = (160.0, 250.0);
const LIST: (f64, f64) = (660.0, 530.0);
const LIST_BOX: Part = Part {
    x: 60.0,
    y: 270.0,
    width: 1010.0,
    height: 520.0,
};
const REWARD_BOX: Part = Part {
    x: 1140.0,
    y: 270.0,
    width: 310.0,
    height: 600.0,
};
const UNLOCKED: Part = Part {
    x: 300.0,
    y: 828.0,
    width: 520.0,
    height: 70.0,
};
const SAMPLES: u32 = 40;
const CHANGED: i32 = 40;
const SAME: usize = 16;
const NOTCH: (f64, f64) = (120.0, 100.0);
const FULL_BAR: u32 = 67;
const BAR_STEPS: u32 = 68;
const BAR_LENGTH: f64 = 758.0;
const MISSING_BLACK: f64 = 0.12;
const DRAWN: i32 = 50;
const MIN_DRAWN: f64 = 0.3;
const PADDING: i32 = 20;
pub const SHOWN: usize = 8;

pub type Unlocked = (u32, u32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndexWindow {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reward {
    Claim,
    Locked,
    Claimed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tab {
    World,
    Mystery,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Self::World => "World",
            Self::Mystery => "Mystery",
        }
    }

    fn middle(self) -> f64 {
        match self {
            Self::World => 195.0,
            Self::Mystery => 552.0,
        }
    }
}

#[derive(Clone, Copy)]
enum Ink {
    White,
    WhiteSoft,
    Dark,
}

impl Ink {
    fn gray(self, color: Rgb) -> u8 {
        let darkest = color.red.min(color.green).min(color.blue);
        let is_ink = match self {
            Self::WhiteSoft => return (255 - darkest) as u8,
            Self::White => darkest > 205,
            Self::Dark => color.brightest() < 90,
        };
        if is_ink { 0 } else { 255 }
    }
}

struct CardLooks {
    black: f64,
    drawn: f64,
    is_named: bool,
}

struct Part {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn is_bar(color: Rgb) -> bool {
    color.blue > 200
        && (31..118).contains(&color.red)
        && (116..200).contains(&color.green)
        && color.blue - color.green > 45
}

// The black border around the bar is wider than the gaps in its pattern.
fn bar_end(view: &View, x: f64, y: f64, across: f64, down: f64) -> f64 {
    let (mut x, mut y, mut misses) = (x, y, 0);
    let mut end = if across == 0.0 { y } else { x };
    while misses < 6 && (100.0..2460.0).contains(&x) && (10.0..900.0).contains(&y) {
        x += across;
        y += down;
        if is_bar(view.at(x, y)) {
            end = if across == 0.0 { y } else { x };
            misses = 0;
        } else {
            misses += 1;
        }
    }
    end
}

// The banner of a catch can cover the middle of the bar.
pub fn find(frame: &Image) -> Option<IndexWindow> {
    let view = View::new(frame);
    PROBES
        .iter()
        .find_map(|across| find_at(&view, MIDDLE.0 + across * view.width()))
}

fn find_at(view: &View, probe: f64) -> Option<IndexWindow> {
    let mut y = 40.0;
    while y < 700.0 {
        if is_bar(view.at(probe, y)) {
            let top = bar_end(view, probe, y, 0.0, -1.0);
            let bottom = bar_end(view, probe, y, 0.0, 1.0);
            if let Some(window) = window_at(view, probe, top, bottom) {
                return Some(window);
            }
            y = y.max(bottom);
        }
        y += 12.0;
    }
    None
}

fn is_orange(color: Rgb) -> bool {
    color.red > 200 && color.green > 25 && color.blue < 110
}

// The orange X is the only orange thing on the bar. It covers the right end of the bar, which
// in wide windows goes up to its upper edge. Above where the white lines cross, they are thin.
fn close_middle(view: &View, probe: f64, y: f64, widest: f64) -> Option<f64> {
    let orange = |from: f64, to: f64| {
        (from as i32..to.min(2460.0) as i32)
            .map(f64::from)
            .filter(|&x| is_orange(view.at(x, y)))
    };
    let first = orange(probe, 2460.0).next()?;
    let last = orange(first, first + widest).next_back()?;
    Some(f64::midpoint(first, last))
}

fn window_at(view: &View, probe: f64, top: f64, bottom: f64) -> Option<IndexWindow> {
    // The title can be in the way on the left.
    let left = [top + 6.0, bottom - 8.0, bottom - 4.0]
        .map(|y| bar_end(view, probe, y, -1.0, 0.0))
        .into_iter()
        .fold(f64::MAX, f64::min);
    let by_height = (bottom - top + 1.0) / BAR_HEIGHT;
    let middle = close_middle(
        view,
        probe,
        top + (CLOSE.1 - ABOVE_CROSS) * by_height,
        CLOSE_WIDTH * by_height,
    )?;
    let scale = (middle - left) / CLOSE.0;
    if !WIDTHS.contains(&(scale * WIDTH / view.width()))
        || (scale - by_height).abs() > 0.05 * by_height
    {
        return None;
    }
    let window = IndexWindow {
        x: left,
        y: top,
        scale,
    };
    let around = [
        (-42.0, 0.0),
        (42.0, 0.0),
        (-38.0, -28.0),
        (38.0, -28.0),
        (0.0, -40.0),
        (0.0, 40.0),
    ];
    let orange = around
        .iter()
        .filter(|(across, down)| is_orange(window.color(view, CLOSE.0 + across, CLOSE.1 + down)));
    (orange.count() >= 4).then_some(window)
}

impl IndexWindow {
    fn place(&self, x: f64, y: f64) -> (f64, f64) {
        (self.x + x * self.scale, self.y + y * self.scale)
    }

    fn color(&self, view: &View, x: f64, y: f64) -> Rgb {
        let (x, y) = self.place(x, y);
        view.at(x, y)
    }

    fn pixel(&self, frame: &Image, (x, y): (f64, f64)) -> (i32, i32) {
        let (x, y) = self.place(x, y);
        let (x, y) = View::new(frame).pixels(x, y);
        (x.round() as i32, y.round() as i32)
    }

    pub fn close_button(&self, frame: &Image) -> (i32, i32) {
        self.pixel(frame, CLOSE)
    }

    pub fn reward_button(&self, frame: &Image) -> (i32, i32) {
        self.pixel(frame, REWARD)
    }

    pub fn tab_button(&self, frame: &Image, tab: Tab) -> (i32, i32) {
        self.pixel(frame, (tab.middle(), TABS))
    }

    // The tab that is open is colored, the others are gray. How much of a tab its word covers
    // depends on the window.
    pub fn shows(&self, frame: &Image, tab: Tab) -> bool {
        let view = View::new(frame);
        let places: Vec<(i32, i32)> = (-150..=165)
            .step_by(7)
            .flat_map(|across| (-34..=34).step_by(4).map(move |down| (across, down)))
            .collect();
        let colored = places
            .iter()
            .filter(|&&(across, down)| {
                let (x, y) = (tab.middle() + f64::from(across), TABS + f64::from(down));
                let color = self.color(&view, x, y);
                color.blue > 150 && color.spread() > 70
            })
            .count();
        colored as f64 > places.len() as f64 * OPEN_TAB
    }

    pub fn list(&self, frame: &Image) -> (i32, i32) {
        self.pixel(frame, LIST)
    }

    // One notch moves the list 100 pixels, whatever the size of the window.
    pub fn wheel(&self, frame: &Image, down: f64) -> i32 {
        let pixels = down * self.scale * View::new(frame).scale;
        (-pixels * NOTCH.0 / NOTCH.1).round() as i32
    }

    fn is_same(&self, part: &Part, before: &Image, after: &Image) -> bool {
        let (before, after) = (View::new(before), View::new(after));
        let share = |step: u32| (f64::from(step) + 0.5) / f64::from(SAMPLES);
        let changed = (0..SAMPLES * SAMPLES)
            .filter(|at| {
                let x = part.x + part.width * share(at % SAMPLES);
                let y = part.y + part.height * share(at / SAMPLES);
                let (one, other) = (self.color(&before, x, y), self.color(&after, x, y));
                (one.red - other.red).abs() > CHANGED
                    || (one.green - other.green).abs() > CHANGED
                    || (one.blue - other.blue).abs() > CHANGED
            })
            .count();
        changed <= SAME
    }

    pub fn shows_same_list(&self, before: &Image, after: &Image) -> bool {
        self.is_same(&LIST_BOX, before, after)
    }

    pub fn shows_same_reward(&self, before: &Image, after: &Image) -> bool {
        self.is_same(&REWARD_BOX, before, after)
    }

    pub fn card(&self, frame: &Image, top: f64) -> (i32, i32) {
        self.pixel(frame, (CARD.0, top + CARD.1))
    }

    pub fn is_at(&self, other: &Self) -> bool {
        (self.x - other.x).abs() < 3.0
            && (self.y - other.y).abs() < 3.0
            && (self.scale - other.scale).abs() < 0.01
    }

    fn text(&self, view: &View, part: &Part, size: i32, ink: Ink) -> wda_core::Result<String> {
        Ok(letters(&self.read(view, part, size, ink)?))
    }

    fn read(&self, view: &View, part: &Part, size: i32, ink: Ink) -> wda_core::Result<String> {
        let (left, top) = self.place(part.x, part.y);
        let (left, top) = view.pixels(left, top);
        let length = |length: f64| (length * self.scale * view.scale).round() as i32;
        let (width, height) = (length(part.width), length(part.height));
        let (drawn_width, drawn_height) = (width * size + 2 * PADDING, height * size + 2 * PADDING);
        let mut image = Image::filled(drawn_width as u32, drawn_height as u32, [255; 4]);
        for row in 0..height * size {
            for column in 0..width * size {
                let x = left.round() + f64::from(column / size);
                let y = top.round() + f64::from(row / size);
                let gray = ink.gray(view.pixel(x, y));
                let at = ((row + PADDING) * drawn_width + column + PADDING) as usize * 4;
                image.data[at..at + 3].fill(gray);
            }
        }
        read_all(&image)
    }

    // The bar at the bottom says how many you have, like Unlocked: 194/175. The game counts more
    // than the total.
    pub fn unlocked(&self, frame: &Image) -> wda_core::Result<Option<Unlocked>> {
        let view = View::new(frame);
        for (ink, size) in [(Ink::White, 2), (Ink::WhiteSoft, 2), (Ink::White, 1)] {
            if let Some(count) = count_in(&self.read(&view, &UNLOCKED, size, ink)?) {
                return Ok(Some(count));
            }
        }
        Ok(None)
    }

    pub fn list_top(&self, frame: &Image) -> Option<f64> {
        let pitch = ZONE_PITCH as i32;
        let phase = self.phase(
            frame,
            pitch,
            |offset| matches!(offset, 191..202 | 395..406 | 467..487),
            |offset| matches!(offset, 3..186 | 207..390),
        )?;
        Some(f64::from(if phase < 160 { phase + pitch } else { phase }))
    }

    pub fn rows_phase(&self, frame: &Image) -> Option<f64> {
        let phase = self.phase(
            frame,
            ROW_PITCH as i32,
            |offset| (191..202).contains(&offset),
            |offset| (3..186).contains(&offset),
        )?;
        Some(f64::from(phase))
    }

    // Everything repeats at the same distance, so this looks for the place where all the dark
    // gaps between the boxes fit. That works for every zone, also with black animals.
    fn phase(
        &self,
        frame: &Image,
        pitch: i32,
        is_gap: impl Fn(i32) -> bool,
        is_box: impl Fn(i32) -> bool,
    ) -> Option<i32> {
        const FIRST: i32 = 262;
        const LAST: i32 = 806;
        let view = View::new(frame);
        let dark: Vec<(i32, f64)> = (FIRST..=LAST)
            .step_by(2)
            .map(|y| {
                let count = (0..4)
                    .flat_map(|column| [14.0, 164.0].map(|side| (column, side)))
                    .filter(|&(column, side)| {
                        let x = FIRST_COLUMN + f64::from(column) * COLUMN_PITCH + side;
                        self.color(&view, x, f64::from(y)).brightest() < 62
                    })
                    .count();
                (y, count as f64 / 8.0)
            })
            .collect();
        let mut best: Option<(f64, i32)> = None;
        for phase in (0..pitch).step_by(2) {
            let (mut gap, mut gap_count, mut filled, mut box_count) = (0.0, 0.0, 0.0, 0.0);
            for &(y, share) in &dark {
                let offset = (y - phase).rem_euclid(pitch);
                if is_gap(offset) {
                    (gap, gap_count) = (gap + share, gap_count + 1.0);
                } else if is_box(offset) {
                    (filled, box_count) = (filled + share, box_count + 1.0);
                }
            }
            if gap_count < 5.0 || box_count < 1.0 {
                continue;
            }
            let score = gap / gap_count - filled / box_count;
            if best.is_none_or(|(highest, _)| score > highest) {
                best = Some((score, phase));
            }
        }
        best.filter(|&(score, _)| score >= 0.35)
            .map(|(_, phase)| phase)
    }

    pub fn zone(&self, frame: &Image, top: f64) -> wda_core::Result<Option<usize>> {
        let view = View::new(frame);
        for (size, down, height, ink) in [
            (1, 22.0, 58.0, Ink::White),
            (2, 22.0, 58.0, Ink::White),
            (1, 14.0, 74.0, Ink::White),
            (2, 14.0, 74.0, Ink::Dark),
            (3, 14.0, 74.0, Ink::White),
            (2, 22.0, 58.0, Ink::WhiteSoft),
            (4, 22.0, 58.0, Ink::White),
            (2, 14.0, 74.0, Ink::White),
            (3, 14.0, 74.0, Ink::Dark),
        ] {
            let part = Part {
                x: 52.0,
                y: top + down,
                width: 218.0,
                height,
            };
            if let Some(zone) = zone_named(&self.text(&view, &part, size, ink)?) {
                return Ok(Some(zone));
            }
        }
        Ok(None)
    }

    pub fn bar_fill(&self, frame: &Image, top: f64) -> u32 {
        let view = View::new(frame);
        (1..=BAR_STEPS)
            .filter(|&step| {
                let x = FIRST_COLUMN + f64::from(step) * 10.0;
                let color = self.color(&view, x, top + 414.0);
                color.green > 175 && color.blue < 150
            })
            .max()
            .unwrap_or(0)
    }

    // An animal you don't have is a black shape named ???.
    fn card_looks(
        &self,
        frame: &Image,
        top: f64,
        place: usize,
        name: &str,
    ) -> wda_core::Result<CardLooks> {
        let view = View::new(frame);
        let x = FIRST_COLUMN + (place % 4) as f64 * COLUMN_PITCH;
        let y = top + (place / 4) as f64 * ROW_PITCH;
        let background = self.color(&view, x + 10.0, y + 100.0);
        let picture: Vec<Rgb> = (1..=14)
            .flat_map(|row| (1..=20).map(move |column| (row, column)))
            .map(|(row, column)| {
                let across = x + 18.0 + f64::from(column) * 7.0;
                let down = y + 48.0 + f64::from(row) * 6.0;
                self.color(&view, across, down)
            })
            .collect();
        let share = |count: usize| count as f64 / picture.len() as f64;
        let black = share(picture.iter().filter(|color| color.brightest() < 9).count());
        let drawn = share(
            picture
                .iter()
                .filter(|color| {
                    (color.red - background.red).abs() > DRAWN
                        || (color.green - background.green).abs() > DRAWN
                        || (color.blue - background.blue).abs() > DRAWN
                })
                .count(),
        );
        let part = Part {
            x: x + 4.0,
            y: y + 14.0,
            width: 170.0,
            height: 38.0,
        };
        let read = self.text(&view, &part, 2, Ink::White)?;
        let name = letters(name);
        let is_named = typos(&read, &name) as f64 <= name.len() as f64 * 0.45;
        Ok(CardLooks {
            black,
            drawn,
            is_named,
        })
    }

    pub fn missing_score(
        &self,
        frame: &Image,
        top: f64,
        place: usize,
        name: &str,
    ) -> wda_core::Result<f64> {
        let looks = self.card_looks(frame, top, place, name)?;
        Ok(looks.black - MISSING_BLACK - if looks.is_named { 1.0 } else { 0.0 })
    }

    // None while the card shows only its background, as a picture can come late.
    pub fn lacks(
        &self,
        frame: &Image,
        top: f64,
        place: usize,
        name: &str,
    ) -> wda_core::Result<Option<bool>> {
        let looks = self.card_looks(frame, top, place, name)?;
        Ok(if looks.is_named {
            Some(false)
        } else if looks.black > MISSING_BLACK {
            Some(true)
        } else {
            (looks.drawn > MIN_DRAWN).then_some(false)
        })
    }

    pub fn reward(&self, frame: &Image) -> wda_core::Result<Option<Reward>> {
        let view = View::new(frame);
        let part = Part {
            x: 1130.0,
            y: 786.0,
            width: 332.0,
            height: 86.0,
        };
        for (ink, size) in [
            (Ink::White, 1),
            (Ink::White, 2),
            (Ink::Dark, 1),
            (Ink::Dark, 2),
        ] {
            let text = self.text(&view, &part, size, ink)?;
            let says = |word: &str, piece: &str, slack: usize| {
                text.contains(piece) || typos(&text, word) <= slack
            };
            if says("CLAIM", "CLAIM", 1) {
                return Ok(Some(Reward::Claim));
            }
            if says("LOCKED", "LOCK", 2) {
                return Ok(Some(Reward::Locked));
            }
            if says("EQUIP", "EQUI", 1) || text.contains("QUIP") {
                return Ok(Some(Reward::Claimed));
            }
        }
        Ok(None)
    }
}

fn count_in(text: &str) -> Option<Unlocked> {
    let (have, total) = text.rsplit_once('/')?;
    let have = have
        .rsplit(|letter: char| !letter.is_ascii_digit())
        .next()?;
    let number = |text: &str, lengths: std::ops::RangeInclusive<usize>| {
        let is_number = text.chars().all(|letter| letter.is_ascii_digit());
        text.parse()
            .ok()
            .filter(|_| is_number && lengths.contains(&text.len()))
    };
    Some((number(have, 1..=4)?, number(total, 2..=4)?))
}

fn zone_named(text: &str) -> Option<usize> {
    if text.len() < 3 {
        return None;
    }
    AREAS
        .iter()
        .enumerate()
        .map(|(zone, name)| (zone, letters(name)))
        .map(|(zone, name)| (typos(text, &name), zone, if name.len() > 5 { 2 } else { 1 }))
        .filter(|&(off, _, allowed)| off <= allowed)
        .min()
        .map(|(_, zone, _)| zone)
}

pub fn animals_of(zone: usize) -> Vec<&'static str> {
    ANIMALS
        .iter()
        .filter(|animal| animal.area == AREAS[zone])
        .map(|animal| animal.name)
        .collect()
}

pub fn is_full(fill: u32) -> bool {
    fill >= FULL_BAR
}

// The trail icon covers the end of the bar, so 11 of 12 already looks full.
pub fn owned(fill: u32, animals: usize) -> Option<usize> {
    if is_full(fill) {
        (animals <= SHOWN).then_some(animals)
    } else {
        Some(((f64::from(fill) * 10.0 + 5.0) / BAR_LENGTH * animals as f64).round() as usize)
    }
}

pub fn needed(names: &[&'static str], points: &[f64], owned: Option<usize>) -> Vec<&'static str> {
    let mut places: Vec<usize> = (0..points.len()).collect();
    if let Some(owned) = owned {
        places.sort_by(|&one, &other| points[other].total_cmp(&points[one]));
        places.truncate(points.len().saturating_sub(owned));
        places.sort_unstable();
    } else {
        places.retain(|&place| points[place] > 0.0);
    }
    places.into_iter().map(|place| names[place]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::{at_sizes, load};
    use huss_notifier::animals::MYSTERIES;

    #[test]
    fn the_index_is_not_seen_on_other_screens() {
        for name in [
            "range.jpg",
            "zoom-full.jpg",
            "area-subzero.jpg",
            "welcome-back.png",
            "training-maximized.jpg",
            "catch-screen.png",
        ] {
            for frame in at_sizes(name) {
                assert_eq!(find(&frame), None, "{name}");
            }
        }
    }

    #[test]
    fn the_bar_decides_how_many_animals_are_missing() {
        let names = ["Chick", "Bunny", "Pig", "Sheep"];
        let points = [-0.9, 0.3, -0.2, 0.1];
        assert_eq!(needed(&names, &points, None), ["Bunny", "Sheep"]);
        assert_eq!(needed(&names, &points, Some(1)), ["Bunny", "Pig", "Sheep"]);
        assert_eq!(needed(&names, &points, Some(3)), ["Bunny"]);
        assert_eq!(needed(&names, &points, Some(4)), [] as [&str; 0]);
        assert_eq!(owned(68, 8), Some(8));
        assert_eq!(owned(37, 8), Some(4));
        assert_eq!(owned(0, 8), Some(0));
        assert_eq!(owned(68, 12), None);
    }

    #[test]
    fn a_zone_in_the_list_is_read_and_scrolled_by_the_right_distance() {
        for frame in at_sizes("index-top.jpg") {
            let window = find(&frame).expect("the index");
            let top = window.list_top(&frame).expect("a zone");
            assert!((270.0..285.0).contains(&top), "{top}");
            assert_eq!(window.zone(&frame, top).expect("a clean read"), Some(0));
            assert!(is_full(window.bar_fill(&frame, top)));
        }
        let frame = load("index-top.jpg");
        let window = find(&frame).expect("the index");
        let wheel = window.wheel(&frame, ZONE_PITCH);
        assert!((-325..=-305).contains(&wheel), "{wheel}");
    }

    #[test]
    fn the_one_animal_missing_at_the_end_of_the_list_is_found() {
        let frame = load("index-end.jpg");
        let window = find(&frame).expect("the index");
        let subzero = AREAS.iter().position(|&zone| zone == "Subzero");
        let names = animals_of(subzero.expect("Subzero"));
        let points: Vec<f64> = (4..names.len())
            .map(|place| {
                window
                    .missing_score(&frame, 125.0, place, names[place])
                    .expect("a clean read")
            })
            .collect();
        let owned = owned(window.bar_fill(&frame, 125.0 + ROW_PITCH), names.len());
        assert_eq!(needed(&names[4..], &points, owned), ["Frost Hydra"]);
    }

    #[test]
    fn the_unlocked_count_is_read_at_every_size() {
        for name in ["index-top.jpg", "index-end.jpg"] {
            for frame in at_sizes(name) {
                let window = find(&frame).expect("the index");
                assert_eq!(
                    window.unlocked(&frame).expect("a clean read"),
                    Some((194, 175))
                );
            }
        }
        assert_eq!(count_in("Unlocked:194/175"), Some((194, 175)));
        assert_eq!(count_in("Unlocked:194/176"), Some((194, 176)));
        assert_eq!(count_in("Unlocked:19/175"), Some((19, 175)));
        assert_ne!(count_in("Unlocked:194/175"), count_in("Unlocked:194/176"));
        assert_eq!(count_in("Unlocked:194/1"), None);
        assert_eq!(count_in("Unlocked:194"), None);
        assert_eq!(count_in("Unlocked:/175"), None);
    }

    #[test]
    fn the_index_is_found_in_a_wide_window() {
        for name in ["index-mystery-top.png", "index-mystery-end.png"] {
            for frame in at_sizes(name) {
                let window = find(&frame).expect("the index");
                assert!(
                    (window.scale - 0.954).abs() < 0.005,
                    "{name} {}",
                    window.scale
                );
            }
        }
    }

    #[test]
    fn the_open_tab_is_seen_at_every_size() {
        for (name, tab, other) in [
            ("index-top.jpg", Tab::World, Tab::Mystery),
            ("index-mystery-top.png", Tab::Mystery, Tab::World),
            ("index-mystery-end.png", Tab::Mystery, Tab::World),
        ] {
            for frame in at_sizes(name) {
                let window = find(&frame).expect("the index");
                assert!(window.shows(&frame, tab), "{name}");
                assert!(!window.shows(&frame, other), "{name}");
            }
        }
    }

    #[test]
    fn every_mystery_you_have_is_read_as_yours() {
        for (name, first, places) in [
            ("index-mystery-top.png", 1, 0..8),
            ("index-mystery-end.png", -2, 12..19),
        ] {
            for frame in at_sizes(name) {
                let window = find(&frame).expect("the index");
                let phase = window.rows_phase(&frame).expect("rows");
                let top = phase + f64::from(first) * ROW_PITCH;
                for place in places.clone() {
                    let lacks = window.lacks(&frame, top, place, MYSTERIES[place]);
                    assert_eq!(lacks.expect("a clean read"), Some(false), "{name} {place}");
                }
            }
        }
        for frame in at_sizes("index-end.jpg") {
            let window = find(&frame).expect("the index");
            let lacks = |place, name| {
                window
                    .lacks(&frame, 125.0, place, name)
                    .expect("a clean read")
            };
            assert_eq!(lacks(10, "Mammoth Titan"), Some(false));
            assert_eq!(lacks(11, "Frost Hydra"), Some(true));
        }
    }

    #[test]
    fn a_misread_zone_name_is_still_that_zone() {
        let zone = |text: &str| zone_named(text).map(|zone| AREAS[zone]);
        assert_eq!(zone("ALIENPLANFT"), Some("Alien Planet"));
        assert_eq!(zone("DINO"), Some("Dino"));
        assert_eq!(zone("CRYSTALCAVES"), None);
        assert_eq!(zone("SN"), None);
    }

    #[test]
    fn a_catch_banner_over_the_title_does_not_hide_the_index() {
        for frame in at_sizes("index-banner.png") {
            let window = find(&frame).expect("the index");
            let top = window.list_top(&frame).expect("a zone");
            assert_eq!(window.zone(&frame, top).expect("a clean read"), Some(0));
        }
    }

    #[test]
    fn an_orange_glow_behind_the_index_does_not_hide_it() {
        let frame = load("index-glow.png");
        let window = find(&frame).expect("the index");
        assert!((0.88..0.90).contains(&window.scale), "{window:?}");
    }

    #[test]
    fn the_index_is_read_in_a_square_window() {
        for frame in at_sizes("index-square.jpg") {
            let window = find(&frame).expect("the index");
            assert!(window.shows(&frame, Tab::World));
            let top = window.list_top(&frame).expect("a zone");
            assert_eq!(window.zone(&frame, top).expect("a clean read"), Some(0));
            assert!(is_full(window.bar_fill(&frame, top)));
            assert_eq!(
                window.unlocked(&frame).expect("a clean read"),
                Some((148, 156))
            );
        }
    }

    #[test]
    fn the_missing_mysteries_are_read_in_a_square_window() {
        for frame in at_sizes("index-mystery-square.jpg") {
            let window = find(&frame).expect("the index");
            assert!(window.shows(&frame, Tab::Mystery));
            assert!(!window.shows(&frame, Tab::World));
            let top = window.rows_phase(&frame).expect("rows") + ROW_PITCH;
            let missing: Vec<&str> = (0..8)
                .filter(|&place| {
                    window
                        .lacks(&frame, top, place, MYSTERIES[place])
                        .expect("a clean read")
                        .expect("a drawn card")
                })
                .map(|place| AREAS[place])
                .collect();
            assert_eq!(missing, ["Desert", "Snow", "Swamp"]);
        }
    }
}
