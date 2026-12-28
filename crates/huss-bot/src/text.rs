use wda_core::win::ocr::{self, OcrLine, OcrResult};
use wda_core::{Image, Rect};

pub struct Region {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub ocr_heights: &'static [f64],
    pub ink: Ink,
}

#[derive(Clone, Copy)]
pub enum Ink {
    White(u8),
    Bright(u8),
    NotGreen,
    Outlined { rows: i32 },
}

impl Region {
    fn within(&self, frame: &Image) -> Rect {
        let width = f64::from(frame.width);
        let height = f64::from(frame.height);
        Rect::new(
            (width * self.left) as i32,
            (height * self.top) as i32,
            (width * self.width) as i32,
            (height * self.height) as i32,
        )
    }
}

pub fn find_word(
    frame: &Image,
    region: &Region,
    word: &str,
) -> wda_core::Result<Option<(i32, i32)>> {
    Ok(find_any_word(frame, region, &[word])?.map(|(_, center)| center))
}

pub fn find_any_word<'word>(
    frame: &Image,
    region: &Region,
    words: &[&'word str],
) -> wda_core::Result<Option<(&'word str, (i32, i32))>> {
    find_words(frame, region, words, |matches| matches.next())
}

pub(crate) type WordMatch<'a> = (&'a str, (i32, i32));

pub(crate) fn find_words<'word, T>(
    frame: &Image,
    region: &Region,
    words: &[&'word str],
    select: impl Fn(&mut dyn Iterator<Item = WordMatch<'word>>) -> Option<T>,
) -> wda_core::Result<Option<T>> {
    read_region(frame, region, |result, left, top| {
        let mut matches = result
            .lines
            .iter()
            .flat_map(|line| &line.words)
            .filter_map(|read| {
                let word = words.iter().find(|word| holds_word(&read.text, word))?;
                let [x, y, width, height] = read.bounds;
                Some((
                    *word,
                    (
                        left + (x + width / 2.0) as i32,
                        top + (y + height / 2.0) as i32,
                    ),
                ))
            });
        select(&mut matches)
    })
}

const STRAY_LETTERS: usize = 4;
const CENTER_SLACK: f64 = 0.04;

pub fn find_any_line(
    frame: &Image,
    region: &Region,
    lines: &[&str],
) -> wda_core::Result<Option<usize>> {
    read_region(frame, region, |result, _, _| {
        result.lines.iter().find_map(|read| {
            let read = letters(&read.text);
            lines.iter().position(|line| {
                let line = letters(line);
                read.contains(&line) && read.len() <= line.len() + STRAY_LETTERS
            })
        })
    })
}

pub fn read_centered_lines(frame: &Image, region: &Region) -> wda_core::Result<Vec<String>> {
    let area = region.within(frame);
    let scales = region
        .ocr_heights
        .iter()
        .map(|height| height / f64::from(area.height));
    let middle = f64::from(frame.width) / 2.0 - f64::from(area.x);
    let slack = f64::from(frame.width) * CENTER_SLACK;
    let lines = lines_in(frame, area, region.ink, scales)?;
    Ok(lines
        .into_iter()
        .filter(|line| {
            let [x, _, width, _] = line.bounds;
            (x + width / 2.0 - middle).abs() <= slack
        })
        .map(|line| line.text)
        .collect())
}

pub fn read_area(
    frame: &Image,
    area: Rect,
    ink: Ink,
    scales: impl IntoIterator<Item = f64>,
) -> wda_core::Result<Vec<String>> {
    let lines = lines_in(frame, area, ink, scales)?;
    Ok(lines.into_iter().map(|line| line.text).collect())
}

fn lines_in(
    frame: &Image,
    area: Rect,
    ink: Ink,
    scales: impl IntoIterator<Item = f64>,
) -> wda_core::Result<Vec<OcrLine>> {
    let mut crop = frame.crop(area)?;
    ink_text(&mut crop, ink);
    let mut lines = Vec::new();
    for scale in scales {
        lines.extend(recognize(&crop, scale)?.lines);
    }
    Ok(lines)
}

fn read_region<T>(
    frame: &Image,
    region: &Region,
    select: impl Fn(&OcrResult, i32, i32) -> Option<T>,
) -> wda_core::Result<Option<T>> {
    let area = region.within(frame);
    let mut crop = frame.crop(area)?;
    ink_text(&mut crop, region.ink);
    let is_scripted = is_scripted();
    let lines = if is_scripted {
        Vec::new()
    } else {
        text_lines(&crop)
    };
    if lines.is_empty() && !is_scripted {
        return Ok(None);
    }
    for &ocr_height in region.ocr_heights {
        let result = recognize(&crop, ocr_height / f64::from(crop.height))?;
        if let Some(found) = select(&result, area.x, area.y) {
            return Ok(Some(found));
        }
    }
    for line in lines {
        let result = recognize(&crop.crop(line)?, LINE_OCR_HEIGHT / f64::from(line.height))?;
        if let Some(found) = select(&result, area.x + line.x, area.y + line.y) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
fn is_scripted() -> bool {
    scripted::left() > 0
}

#[cfg(not(test))]
fn is_scripted() -> bool {
    false
}

pub(crate) fn read_all(image: &Image) -> wda_core::Result<String> {
    let result = recognize(image, 1.0)?;
    let words = result.lines.iter().flat_map(|line| &line.words);
    Ok(words.map(|word| word.text.as_str()).collect())
}

fn recognize(crop: &Image, scale: f64) -> wda_core::Result<OcrResult> {
    #[cfg(test)]
    if let Some(read) = scripted::next() {
        return read;
    }
    ocr::recognize(crop, None, scale)
}

pub(crate) fn letters(text: &str) -> String {
    text.to_uppercase()
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect()
}

pub const WHITE_FLOOR: u8 = 170;

pub fn is_green(pixel: &[u8; 4]) -> bool {
    let [blue, green, red, _] = pixel.map(i32::from);
    green > 150 && green - blue > 60 && green - red > 50
}

pub(crate) fn ink_text(crop: &mut Image, ink: Ink) {
    for pixel in crop.data.as_chunks_mut::<4>().0 {
        let lit = match ink {
            Ink::White(floor) => pixel[..3].iter().all(|&channel| channel > floor),
            Ink::Bright(floor) => pixel[..3].iter().any(|&channel| channel > floor),
            Ink::Outlined { .. } => pixel[..3].iter().any(|&channel| channel > OUTLINE),
            Ink::NotGreen => {
                pixel[..3].iter().any(|&channel| channel > 145)
                    && pixel[2] >= pixel[1].saturating_sub(48)
            }
        };
        pixel[..3].fill(if lit { 0 } else { 255 });
    }
    if let Ink::Outlined { rows } = ink {
        keep_enclosed(crop, rows);
    }
}

fn keep_enclosed(inked: &mut Image, rows: i32) {
    let (width, height) = (inked.width as i32, inked.height as i32);
    let letters: Vec<(Rect, Vec<usize>)> = shapes(inked)
        .into_iter()
        .filter(|(bounds, _)| {
            bounds.x > 0
                && bounds.y > 0
                && bounds.right() < width
                && bounds.bottom() < height
                && bounds.height * rows >= height
        })
        .collect();
    for pixel in inked.data.as_chunks_mut::<4>().0 {
        pixel[..3].fill(255);
    }
    for (bounds, pixels) in &letters {
        let is_hole = letters
            .iter()
            .any(|(other, _)| other != bounds && other.intersect(bounds) == *bounds);
        if is_hole {
            continue;
        }
        for &at in pixels {
            inked.data[at * 4..at * 4 + 3].fill(0);
        }
    }
}

const OUTLINE: u8 = 90;
const LETTERS: usize = 3;
const LETTER_MIN_HEIGHT: i32 = 5;
const LINE_OCR_HEIGHT: f64 = 56.0;

fn is_letter(shape: &Rect) -> bool {
    shape.height >= LETTER_MIN_HEIGHT
        && shape.width <= shape.height * 2
        && shape.height <= shape.width * 8
}

fn follows(letter: &Rect, last: &Rect) -> bool {
    let (tall, short) = (
        letter.height.max(last.height),
        letter.height.min(last.height),
    );
    let overlap = letter.bottom().min(last.bottom()) - letter.y.max(last.y);
    short * 5 >= tall * 3 && overlap * 2 > short && letter.x - last.right() <= tall
}

fn text_lines(inked: &Image) -> Vec<Rect> {
    let mut letters: Vec<Rect> = shapes(inked)
        .into_iter()
        .map(|(bounds, _)| bounds)
        .filter(is_letter)
        .collect();
    letters.sort_by_key(|letter| letter.x);
    let mut lines: Vec<Vec<Rect>> = Vec::new();
    for letter in letters {
        match lines
            .iter_mut()
            .find(|line| line.last().is_some_and(|last| follows(&letter, last)))
        {
            Some(line) => line.push(letter),
            None => lines.push(vec![letter]),
        }
    }
    let frame = Rect::new(0, 0, inked.width as i32, inked.height as i32);
    lines
        .iter()
        .filter(|line| line.len() >= LETTERS)
        .map(|line| bounds(line, &frame))
        .collect()
}

fn bounds(line: &[Rect], frame: &Rect) -> Rect {
    let edge = |side: fn(&Rect) -> i32| line.iter().map(side);
    let left = edge(|letter| letter.x).min().unwrap_or(0);
    let top = edge(|letter| letter.y).min().unwrap_or(0);
    let right = edge(Rect::right).max().unwrap_or(0);
    let bottom = edge(Rect::bottom).max().unwrap_or(0);
    let margin = ((bottom - top) / 5).max(2);
    Rect::new(
        left - margin,
        top - margin,
        right - left + 2 * margin,
        bottom - top + 2 * margin,
    )
    .intersect(frame)
}

pub(crate) fn flood(mut open: Vec<bool>, width: usize) -> Vec<Vec<usize>> {
    let mut found = Vec::new();
    for start in 0..open.len() {
        if !std::mem::take(&mut open[start]) {
            continue;
        }
        let mut reached = vec![start];
        let mut next = 0;
        while let Some(&at) = reached.get(next) {
            next += 1;
            let column = at % width;
            let neighbours = [
                (column > 0).then(|| at - 1),
                (column + 1 < width).then_some(at + 1),
                (at >= width).then(|| at - width),
                (at + width < open.len()).then_some(at + width),
            ];
            for near in neighbours.into_iter().flatten() {
                if std::mem::take(&mut open[near]) {
                    reached.push(near);
                }
            }
        }
        found.push(reached);
    }
    found
}

pub(crate) fn shapes(inked: &Image) -> Vec<(Rect, Vec<usize>)> {
    let (width, height) = (inked.width as usize, inked.height as usize);
    let ink: Vec<bool> = inked
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[0] == 0)
        .collect();
    flood(ink, width)
        .into_iter()
        .map(|reached| {
            let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
            for at in &reached {
                let (column, row) = (at % width, at / width);
                left = left.min(column);
                right = right.max(column);
                top = top.min(row);
                bottom = bottom.max(row);
            }
            let bounds = Rect::new(
                left as i32,
                top as i32,
                (right - left + 1) as i32,
                (bottom - top + 1) as i32,
            );
            (bounds, reached)
        })
        .collect()
}

fn holds_word(read: &str, word: &str) -> bool {
    resembles(read, word)
        || read
            .split(|character: char| !character.is_alphanumeric())
            .any(|part| resembles(part, word))
}

fn resembles(read: &str, word: &str) -> bool {
    let read: Vec<char> = read
        .to_uppercase()
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect();
    read.len() == word.len()
        && read
            .iter()
            .zip(word.chars())
            .filter(|&(&read, expected)| read != expected)
            .count()
            <= word.len() / 4
}

#[cfg(test)]
pub(crate) mod scripted {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use wda_core::Error;
    use wda_core::win::ocr::{OcrLine, OcrResult, OcrWord};

    #[derive(Clone, Copy)]
    pub(crate) enum Read {
        Miss,
        Fail,
        Word(&'static str),
    }

    pub(crate) const FAILURE: &str = "the scripted OCR engine failed";
    pub(crate) const WORD_CENTER: (i32, i32) = (20, 15);

    thread_local! {
        static READS: RefCell<VecDeque<Read>> = const { RefCell::new(VecDeque::new()) };
    }

    pub(crate) fn reads(reads: &[Read]) {
        READS.set(reads.iter().copied().collect());
    }

    pub(crate) fn left() -> usize {
        READS.with_borrow(VecDeque::len)
    }

    pub(super) fn next() -> Option<wda_core::Result<OcrResult>> {
        let lines = match READS.with_borrow_mut(VecDeque::pop_front)? {
            Read::Fail => return Some(Err(Error::new(FAILURE))),
            Read::Miss => Vec::new(),
            Read::Word(text) => vec![OcrLine {
                text: text.to_owned(),
                words: vec![OcrWord {
                    text: text.to_owned(),
                    bounds: [10.0, 10.0, 20.0, 10.0],
                }],
                bounds: [10.0, 10.0, 20.0, 10.0],
            }],
        };
        Some(Ok(OcrResult {
            text: String::new(),
            lines,
            angle: None,
            language: String::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::scripted::{FAILURE, Read, WORD_CENTER, left, reads};
    use super::*;
    use huss_fixtures::load;

    const THREE_SCALES: Region = Region {
        left: 0.0,
        top: 0.0,
        width: 1.0,
        height: 1.0,
        ocr_heights: &[10.0, 20.0, 30.0],
        ink: Ink::White(WHITE_FLOOR),
    };

    fn blank(width: u32, height: u32) -> Image {
        Image::new(width, height, vec![0; (width * height * 4) as usize]).expect("a blank frame")
    }

    fn failure(read: wda_core::Result<Option<impl std::fmt::Debug>>) -> String {
        read.expect_err("a failed read").to_string()
    }

    #[test]
    fn ocr_a_crop_outside_the_frame_is_an_error_not_a_miss() {
        let narrow = Region {
            width: 0.5,
            ..THREE_SCALES
        };
        reads(&[Read::Word("CLAIM")]);
        let frame = blank(1, 1);
        assert!(failure(find_word(&frame, &narrow, "CLAIM")).contains("outside"));
        assert!(failure(find_any_line(&frame, &narrow, &["CLAIM"])).contains("outside"));
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_recognition_error_is_an_error_not_a_miss() {
        let frame = blank(40, 40);
        reads(&[Read::Fail]);
        assert_eq!(failure(find_word(&frame, &THREE_SCALES, "CLAIM")), FAILURE);
        reads(&[Read::Fail]);
        assert_eq!(
            failure(find_any_line(&frame, &THREE_SCALES, &["CLAIM"])),
            FAILURE
        );
    }

    #[test]
    fn ocr_a_successful_read_without_the_word_is_a_miss() {
        let frame = blank(40, 40);
        reads(&[Read::Miss, Read::Word("OTHER"), Read::Miss]);
        assert_eq!(
            find_word(&frame, &THREE_SCALES, "CLAIM").expect("a clean read"),
            None
        );
        reads(&[Read::Miss, Read::Word("OTHER"), Read::Miss]);
        assert_eq!(
            find_any_line(&frame, &THREE_SCALES, &["CLAIM"]).expect("a clean read"),
            None
        );
        assert_eq!(left(), 0);
    }

    #[test]
    fn ocr_a_clean_miss_tries_the_next_scale_and_stops_at_the_match() {
        let frame = blank(40, 40);
        reads(&[Read::Miss, Read::Word("CLAIM"), Read::Fail]);
        assert_eq!(
            find_word(&frame, &THREE_SCALES, "CLAIM").expect("a clean read"),
            Some(WORD_CENTER)
        );
        assert_eq!(left(), 1);
        reads(&[Read::Miss, Read::Word("CLAIM"), Read::Fail]);
        assert_eq!(
            find_any_line(&frame, &THREE_SCALES, &["CLAIM"]).expect("a clean read"),
            Some(0)
        );
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_failure_after_a_clean_miss_stops_the_search() {
        let frame = blank(40, 40);
        reads(&[Read::Miss, Read::Fail, Read::Word("CLAIM")]);
        assert_eq!(failure(find_word(&frame, &THREE_SCALES, "CLAIM")), FAILURE);
        assert_eq!(left(), 1);
        reads(&[Read::Miss, Read::Fail, Read::Word("CLAIM")]);
        assert_eq!(
            failure(find_any_line(&frame, &THREE_SCALES, &["CLAIM"])),
            FAILURE
        );
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_word_is_found_when_a_mark_joins_it_to_the_next_one() {
        reads(&[Read::Word("SHOOT'AN")]);
        let found = find_word(&blank(100, 100), &THREE_SCALES, "SHOOT");
        assert_eq!(found.expect("a clean read"), Some(WORD_CENTER));
    }

    #[test]
    fn text_that_is_small_for_its_window_is_read() {
        for (name, area) in [
            ("area-alien-planet.jpg", "Alien Planet"),
            ("area-farm.jpg", "Farm"),
            ("area-circus.jpg", "Circus"),
            ("area-swamp-no-lucky-snipe.png", "Swamp"),
        ] {
            let picture = load(name);
            let (width, height) = (picture.width, picture.height);
            let label = picture
                .crop(Rect::new(
                    (width * 3 / 10) as i32,
                    (height / 20) as i32,
                    (width * 4 / 10) as i32,
                    (height * 3 / 10) as i32,
                ))
                .expect("the label");
            let mut window = blank(label.width * 5 / 2, label.height * 5 / 2);
            let row = label.width as usize * 4;
            for (index, pixels) in label.data.chunks_exact(row).enumerate() {
                let start = (index * window.width as usize) * 4;
                window.data[start..start + row].copy_from_slice(pixels);
            }
            let region = Region {
                ocr_heights: &[316.0],
                ink: Ink::Bright(200),
                ..THREE_SCALES
            };
            assert_eq!(
                find_any_line(&window, &region, &[area]).expect("a clean read"),
                Some(0),
                "{name}"
            );
        }
    }
}
