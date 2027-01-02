use crate::text;
use huss_notifier::game::RARITIES;
use huss_notifier::typos;
use wda_core::shape::{Connect, Mask, Run, Shape, find_shapes};
use wda_core::{Image, Rect};

pub const RANKS: usize = RARITIES.len() - 1;
const AREA: (i32, i32, i32, i32) = (-230, -190, 460, 230);
const LETTER_HEIGHT: std::ops::RangeInclusive<i32> = 14..=29;
const JOINED_LETTERS_WIDTH: std::ops::RangeInclusive<i32> = 2..=40;
const LINE_LETTERS: std::ops::RangeInclusive<usize> = 3..=14;
const LINE_WIDTH: std::ops::RangeInclusive<i32> = 45..=240;
const ROW_SLACK: i32 = 4;
const LETTER_GAP: i32 = 13;
const LETTER_SHADES: u8 = 28;
const DOT_REACH: u32 = 4;
const PADDING: i32 = 30;
const DRAWN: [i32; 2] = [2, 3];
const MISREAD_WIDTH_SLACK: i32 = 8;
const WIDTH_SLACK: i32 = 5;
// Labels are always drawn at one size, so each word has one width in pixels.
const WIDTHS: [i32; RANKS] = [
    133, 174, 75, 62, 171, 111, 111, 128, 95, 151, 109, 133, 155, 119,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    pub rank: usize,
    pub x: f64,
    pub y: f64,
}

struct Line {
    bounds: Rect,
    letters: usize,
    runs: Vec<Run>,
}

pub fn find_label(
    frame: &Image,
    lives_here: impl Fn(usize) -> bool,
) -> wda_core::Result<Option<Label>> {
    let (middle_x, middle_y) = (frame.width as i32 / 2, frame.height as i32 / 2);
    let area = Rect::new(middle_x + AREA.0, middle_y + AREA.1, AREA.2, AREA.3)
        .intersect(&Rect::new(0, 0, frame.width as i32, frame.height as i32));
    let mut best: Option<Label> = None;
    let crosshair = ((middle_x - area.x) as u32, (middle_y - area.y) as u32);
    for line in lines(&frame.crop(area)?, crosshair) {
        let Some(rank) = rank(&line, &lives_here)? else {
            continue;
        };
        if best.is_none_or(|best| rank > best.rank) {
            let bounds = line.bounds;
            best = Some(Label {
                rank,
                x: f64::from(area.x + bounds.x) + f64::from(bounds.width - 1) / 2.0,
                y: f64::from(area.y + bounds.y) + f64::from(bounds.height - 1) / 2.0,
            });
        }
    }
    Ok(best)
}

fn rank(line: &Line, lives_here: &impl Fn(usize) -> bool) -> wda_core::Result<Option<usize>> {
    for size in DRAWN {
        let text = text::read_all(&draw(line, size))?;
        if let Some(rank) = rank_read(&word(&text), line.bounds.width - 1) {
            return Ok(Some(rank).filter(|&rank| lives_here(rank)));
        }
    }
    Ok(rank_by_width(line).filter(|&rank| lives_here(rank)))
}

fn width_off(rank: usize, width: i32) -> i32 {
    (width - WIDTHS[rank]).abs()
}

// One letter apart, ETHEREAL and ETERNAL are told apart by how wide each one is.
fn rank_read(word: &str, width: i32) -> Option<usize> {
    if word.len() < 3 {
        return None;
    }
    (0..RANKS)
        .filter_map(|rank| {
            let name = RARITIES[rank];
            let is_part = word.len() >= 4 && name.contains(word);
            let off = if is_part { 0 } else { typos(word, name) };
            let allowed = if name.len() >= 6 { 2 } else { 1 };
            let fits = is_part || width_off(rank, width) <= MISREAD_WIDTH_SLACK;
            let key = (width_off(rank, width) > WIDTH_SLACK, off, name.len(), rank);
            (off <= allowed && fits).then_some(key)
        })
        .min()
        .map(|(.., rank)| rank)
}

// The crosshair can make a label unreadable, but each word always has the same width.
fn rank_by_width(line: &Line) -> Option<usize> {
    let mut close: Vec<(usize, usize)> = (0..RANKS)
        .filter(|&rank| width_off(rank, line.bounds.width - 1) <= 1)
        .map(|rank| (line.letters.abs_diff(RARITIES[rank].len()), rank))
        .filter(|&(letters_off, _)| letters_off <= 2)
        .collect();
    close.sort_unstable();
    match close[..] {
        [(first, _), (second, _), ..] if first == second => None,
        [(_, rank), ..] => Some(rank),
        [] => None,
    }
}

fn word(text: &str) -> String {
    text.to_uppercase()
        .replace('0', "O")
        .replace('1', "I")
        .chars()
        .filter(char::is_ascii_uppercase)
        .collect()
}

// The black outline closes every letter in, so each one is a separate shape.
fn lines(crop: &Image, crosshair: (u32, u32)) -> Vec<Line> {
    let mut open = Mask::of(crop, |pixel| !is_outline(pixel));
    hide_dot(&mut open, crop, crosshair);
    mend(&mut open, crop, crosshair);
    let mut letters: Vec<Shape> = find_shapes(&open, Connect::Sides)
        .into_iter()
        .filter(|shape| {
            LETTER_HEIGHT.contains(&shape.bounds.height)
                && JOINED_LETTERS_WIDTH.contains(&shape.bounds.width)
        })
        .collect();
    letters.sort_by_key(|letter| letter.bounds.x);
    let mut lines: Vec<Line> = Vec::new();
    for letter in letters {
        let near = |one: i32, other: i32| (one - other).abs() <= ROW_SLACK;
        let bounds = letter.bounds;
        let line = lines.iter_mut().find(|line| {
            near(line.bounds.y, bounds.y)
                && near(line.bounds.bottom(), bounds.bottom())
                && bounds.x - (line.bounds.right() - 1) <= LETTER_GAP
                && bounds.x > line.bounds.x
        });
        if let Some(line) = line {
            line.bounds = union(line.bounds, bounds);
            line.letters += 1;
            line.runs.extend(letter.runs);
        } else {
            lines.push(Line {
                bounds,
                letters: 1,
                runs: letter.runs,
            });
        }
    }
    lines.retain(|line| {
        LINE_LETTERS.contains(&line.letters) && LINE_WIDTH.contains(&(line.bounds.width - 1))
    });
    lines
}

fn union(one: Rect, other: Rect) -> Rect {
    let (left, top) = (one.x.min(other.x), one.y.min(other.y));
    Rect::new(
        left,
        top,
        one.right().max(other.right()) - left,
        one.bottom().max(other.bottom()) - top,
    )
}

fn is_outline([blue, green, red, _]: [u8; 4]) -> bool {
    red < 100 && green < 85 && blue < 120
}

fn is_one_letter(one: [u8; 4], other: [u8; 4]) -> bool {
    one.iter()
        .zip(other)
        .all(|(&one, other)| one.abs_diff(other) <= LETTER_SHADES)
}

fn hide_dot(open: &mut Mask, crop: &Image, crosshair: (u32, u32)) {
    for y in crosshair.1 - DOT_REACH..=crosshair.1 + DOT_REACH {
        for x in crosshair.0 - DOT_REACH..=crosshair.0 + DOT_REACH {
            let [blue, green, red, _] = crop.pixel(x, y);
            if red >= 150 && green <= 100 && blue <= 100 {
                open.set(x, y, false);
            }
        }
    }
}

// The crosshair is two pixels thick in every window and cuts the letters it runs through.
fn mend(open: &mut Mask, crop: &Image, (column, row): (u32, u32)) {
    let down = (0..open.height()).map(|y| ((column, y), (1, 0)));
    let across = (0..open.width()).map(|x| ((x, row), (0, 1)));
    for ((x, y), (right, below)) in down.chain(across) {
        for back in [2, 1] {
            let at = |step: u32| {
                (
                    x + right * step - right * back,
                    y + below * step - below * back,
                )
            };
            let [before, first, last, after] = [0, 1, 2, 3].map(at);
            let is_open = |(x, y): (u32, u32)| open.get(x, y);
            let is_cut = is_open(before) && !is_open(first) && !is_open(last) && is_open(after);
            if is_cut && is_one_letter(crop.pixel(before.0, before.1), crop.pixel(after.0, after.1))
            {
                open.set(first.0, first.1, true);
                open.set(last.0, last.1, true);
            }
        }
    }
}

fn draw(line: &Line, size: i32) -> Image {
    let bounds = line.bounds;
    let width = bounds.width * size + 2 * PADDING;
    let height = bounds.height * size + 2 * PADDING;
    let mut image = Image::filled(width as u32, height as u32, [255; 4]);
    for run in &line.runs {
        let left = (run.start as i32 - bounds.x) * size + PADDING;
        let right = (run.end as i32 - bounds.x) * size + PADDING;
        for row in 0..size {
            let start = ((run.y as i32 - bounds.y) * size + row + PADDING) * width;
            let (first, last) = ((start + left) as usize * 4, (start + right) as usize * 4);
            for pixel in image.data[first..last].as_chunks_mut::<4>().0 {
                *pixel = [0, 0, 0, 255];
            }
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;

    #[test]
    fn the_rarity_over_an_animal_is_read_through_the_crosshair() {
        for (name, rarity) in [
            ("label-rare.jpg", "RARE"),
            ("label-divine.jpg", "DIVINE"),
            ("label-ethereal.jpg", "ETHEREAL"),
            ("label-ethereal-cut.jpg", "ETHEREAL"),
            ("label-cosmic-cut.jpg", "COSMIC"),
            ("label-cosmic-on-line.jpg", "COSMIC"),
        ] {
            let label = find_label(&load(name), |_| true).expect("a clean read");
            assert_eq!(
                label.map(|label| RARITIES[label.rank]),
                Some(rarity),
                "{name}"
            );
        }
    }

    #[test]
    fn a_scope_on_no_animal_shows_no_rarity() {
        for name in ["zoom-full.jpg", "area-subzero.jpg", "area-circus.jpg"] {
            let label = find_label(&load(name), |_| true).expect("a clean read");
            assert_eq!(label, None, "{name}");
        }
    }

    #[test]
    fn a_misread_word_is_settled_by_its_width() {
        let read = |word: &str, width: i32| rank_read(word, width).map(|rank| RARITIES[rank]);
        assert_eq!(read("ETERNAL", 151), Some("ETHEREAL"));
        assert_eq!(read("ETERNAL", 133), Some("ETERNAL"));
        assert_eq!(read("CRET", 70), Some("SECRET"));
        assert_eq!(read("RANGE", 100), None);
    }
}
