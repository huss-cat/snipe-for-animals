use wda_core::shape::{Connect, Mask, Shape, find_shapes};
use wda_core::text::TextQuery;
use wda_core::win::ocr::{self, OcrLine, TextSearch};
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

    fn scales(&self, area: Rect) -> Vec<f64> {
        let heights = self.ocr_heights.iter();
        heights
            .map(|height| height / f64::from(area.height))
            .collect()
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
    let area = region.within(frame);
    let queries: Vec<(&str, TextQuery)> = words
        .iter()
        .map(|&word| {
            let query = TextQuery::word(word)
                .wrong_letters(word.len() / 4)
                .split_at_marks(true);
            (word, query)
        })
        .collect();
    let search = TextSearch {
        area: Some(area),
        scales: &region.scales(area),
        ink: Some(&|crop| ink_of(crop, region.ink)),
        skip_without_lines: true,
        ..TextSearch::default()
    };
    ocr::read_until(frame, &search, |result| {
        let mut matches = result
            .lines
            .iter()
            .flat_map(|line| &line.words)
            .filter_map(|read| {
                let (word, _) = queries
                    .iter()
                    .find(|(_, query)| query.matches(&read.text))?;
                let [x, y, width, height] = read.bounds;
                Some((*word, ((x + width / 2.0) as i32, (y + height / 2.0) as i32)))
            });
        select(&mut matches)
    })
}

const CENTER_SLACK: f64 = 0.04;

pub fn read_centered_lines(frame: &Image, region: &Region) -> wda_core::Result<Vec<String>> {
    let area = region.within(frame);
    let middle = f64::from(frame.width) / 2.0 - f64::from(area.x);
    let slack = f64::from(frame.width) * CENTER_SLACK;
    let lines = lines_in(frame, area, region.ink, region.scales(area))?;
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
    let page = ink_of(&frame.crop(area)?, ink).to_image();
    let mut lines = Vec::new();
    for scale in scales {
        lines.extend(ocr::recognize(&page, None, scale)?.lines);
    }
    Ok(lines)
}

pub(crate) fn read_all(image: &Image) -> wda_core::Result<String> {
    let result = ocr::recognize(image, None, 1.0)?;
    let words = result.lines.iter().flat_map(|line| &line.words);
    Ok(words.map(|word| word.text.as_str()).collect())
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

pub(crate) fn ink_of(crop: &Image, ink: Ink) -> Mask {
    let mut mask = Mask::of(crop, |pixel| {
        let mut colors = pixel[..3].iter();
        match ink {
            Ink::White(floor) => colors.all(|&channel| channel > floor),
            Ink::Bright(floor) => colors.any(|&channel| channel > floor),
            Ink::Outlined { .. } => colors.any(|&channel| channel > OUTLINE),
            Ink::NotGreen => {
                colors.any(|&channel| channel > 145) && pixel[2] >= pixel[1].saturating_sub(48)
            }
        }
    });
    if let Ink::Outlined { rows } = ink {
        keep_enclosed(&mut mask, rows);
    }
    mask
}

fn keep_enclosed(ink: &mut Mask, rows: i32) {
    let (width, height) = (ink.width() as i32, ink.height() as i32);
    let (letters, others): (Vec<Shape>, Vec<Shape>) = find_shapes(ink, Connect::Sides)
        .into_iter()
        .partition(|Shape { bounds, .. }| {
            bounds.x > 0
                && bounds.y > 0
                && bounds.right() < width
                && bounds.bottom() < height
                && bounds.height * rows >= height
        });
    let holes = letters.iter().filter(|Shape { bounds, .. }| {
        letters
            .iter()
            .any(|other| other.bounds != *bounds && other.bounds.intersect(bounds) == *bounds)
    });
    for (x, y) in others.iter().chain(holes).flat_map(Shape::pixels) {
        ink.set(x, y, false);
    }
}

const OUTLINE: u8 = 90;

#[cfg(test)]
pub(crate) mod scripted {
    use std::cell::RefCell;
    use wda_core::win::fake::{Attached, FakeDesktop};
    use wda_core::win::ocr::{OcrLine, OcrResult, OcrWord};
    use wda_core::{Error, Image};

    #[derive(Clone, Copy)]
    pub(crate) enum Read {
        Miss,
        Fail,
        Word(&'static str),
    }

    pub(crate) const FAILURE: &str = "the scripted OCR engine failed";
    pub(crate) const WORD_CENTER: (i32, i32) = (20, 15);

    thread_local! {
        static DESKTOP: RefCell<Option<(FakeDesktop, Attached)>> = const { RefCell::new(None) };
    }

    pub(crate) fn reads(reads: &[Read]) {
        let desktop = attach();
        for &read in reads {
            desktop.answer_ocr(answer(read));
        }
    }

    pub(crate) fn only_misses() {
        attach().answer_ocr_by_default(answer(Read::Miss));
    }

    pub(crate) fn left() -> usize {
        DESKTOP.with_borrow(|desktop| {
            desktop
                .as_ref()
                .map_or(0, |(desktop, _)| desktop.ocr_answers_left())
        })
    }

    fn attach() -> FakeDesktop {
        // A guard puts back what was attached before it, so the last one has to go first.
        DESKTOP.take();
        let desktop = FakeDesktop::new(Image::filled(1, 1, [0, 0, 0, 255]));
        DESKTOP.set(Some((desktop.clone(), desktop.attach())));
        desktop
    }

    fn answer(read: Read) -> wda_core::Result<OcrResult> {
        let lines = match read {
            Read::Fail => return Err(Error::new(FAILURE)),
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
        Ok(OcrResult {
            text: String::new(),
            lines,
            angle: None,
            language: String::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::scripted::{FAILURE, Read, WORD_CENTER, left, reads};
    use super::*;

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

    fn three_letters() -> Image {
        let mut frame = blank(40, 40);
        for left in [8, 16, 24] {
            for (x, y) in (left..left + 4).flat_map(|x| (10..20).map(move |y| (x, y))) {
                let pixel = (y * 40 + x) * 4;
                frame.data[pixel..pixel + 4].fill(255);
            }
        }
        frame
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
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_recognition_error_is_an_error_not_a_miss() {
        let frame = three_letters();
        reads(&[Read::Fail]);
        assert_eq!(failure(find_word(&frame, &THREE_SCALES, "CLAIM")), FAILURE);
    }

    #[test]
    fn ocr_a_successful_read_without_the_word_is_a_miss() {
        let frame = three_letters();
        reads(&[Read::Miss, Read::Word("OTHER"), Read::Miss, Read::Miss]);
        assert_eq!(
            find_word(&frame, &THREE_SCALES, "CLAIM").expect("a clean read"),
            None
        );
        assert_eq!(left(), 0);
    }

    #[test]
    fn ocr_a_clean_miss_tries_the_next_scale_and_stops_at_the_match() {
        let frame = three_letters();
        reads(&[Read::Miss, Read::Word("CLAIM"), Read::Fail]);
        assert_eq!(
            find_word(&frame, &THREE_SCALES, "CLAIM").expect("a clean read"),
            Some(WORD_CENTER)
        );
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_failure_after_a_clean_miss_stops_the_search() {
        let frame = three_letters();
        reads(&[Read::Miss, Read::Fail, Read::Word("CLAIM")]);
        assert_eq!(failure(find_word(&frame, &THREE_SCALES, "CLAIM")), FAILURE);
        assert_eq!(left(), 1);
    }

    #[test]
    fn ocr_a_word_is_found_when_a_mark_joins_it_to_the_next_one() {
        reads(&[Read::Word("SHOOT'AN")]);
        let found = find_word(&three_letters(), &THREE_SCALES, "SHOOT");
        assert_eq!(found.expect("a clean read"), Some(WORD_CENTER));
    }
}
