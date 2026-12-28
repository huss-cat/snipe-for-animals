use super::components::{Component, components, ink};
use super::grid::Grid;
use fontdue::FontSettings;
use std::cmp::Reverse;
use std::sync::LazyLock;

const FREDOKA_ONE: &[u8] = include_bytes!("FredokaOne-Regular.ttf");
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!";
const EM: f32 = 200.0;
const HALF_COVERED: u8 = 128;

pub static FONT: LazyLock<Font> = LazyLock::new(Font::new);

pub struct Font {
    pub templates: Vec<Template>,
    pub space: f32,
}

pub struct Template {
    pub text: String,
    pub advance: f32,
    pub outline: Outline,
    pub marks: Vec<Outline>,
    pub grid: Grid,
}

#[derive(Clone, Copy)]
pub struct Outline {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

struct Raster {
    text: String,
    advance: f32,
    left: i32,
    top: i32,
    width: usize,
    lit: Vec<bool>,
}

struct Glyph {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

impl Font {
    fn new() -> Self {
        let font = fontdue::Font::from_bytes(FREDOKA_ONE, FontSettings::default())
            .expect("the bundled font parses");
        let mut templates = Vec::new();
        let mut one_shape_letters = Vec::new();
        for letter in LETTERS.chars() {
            let raster = Raster::of(&font, &letter.to_string());
            let mut parts = components(&raster.lit, raster.width);
            parts.sort_by_key(|part| Reverse(part.height));
            let (body, marks) = parts.split_first().expect("every letter has ink");
            if marks.is_empty() {
                one_shape_letters.push(letter);
            } else {
                // A small dot can touch its stem, which makes the whole letter one shape.
                templates.push(raster.template(&raster.whole(), &[]));
            }
            templates.push(raster.template(body, marks));
        }
        // Letters that nearly touch become one shape at small sizes, so each pair is read too.
        for first in &one_shape_letters {
            for second in one_shape_letters
                .iter()
                .filter(|letter| letter.is_lowercase())
            {
                let raster = Raster::of(&font, &format!("{first}{second}"));
                templates.push(raster.template(&raster.whole(), &[]));
            }
        }
        templates.sort_by(|one, other| one.aspect().total_cmp(&other.aspect()));
        Self {
            templates,
            space: font.metrics(' ', 1.0).advance_width,
        }
    }
}

impl Template {
    pub fn aspect(&self) -> f32 {
        self.outline.width / self.outline.height
    }
}

impl Raster {
    fn of(font: &fontdue::Font, text: &str) -> Self {
        let mut pen = 0.0;
        let mut glyphs = Vec::new();
        for letter in text.chars() {
            let (metrics, coverage) = font.rasterize(letter, EM);
            glyphs.push(Glyph {
                left: pen as i32 + metrics.xmin,
                top: -(metrics.ymin + metrics.height as i32),
                width: metrics.width,
                height: metrics.height,
                coverage,
            });
            pen += metrics.advance_width;
        }
        let left = glyphs.iter().map(|glyph| glyph.left).min().unwrap_or(0);
        let top = glyphs.iter().map(|glyph| glyph.top).min().unwrap_or(0);
        let right = glyphs
            .iter()
            .map(|glyph| glyph.left + glyph.width as i32)
            .max()
            .unwrap_or(0);
        let bottom = glyphs
            .iter()
            .map(|glyph| glyph.top + glyph.height as i32)
            .max()
            .unwrap_or(0);
        let width = (right - left) as usize;
        let mut lit = vec![false; width * (bottom - top) as usize];
        for glyph in &glyphs {
            for (row, line) in glyph.coverage.chunks_exact(glyph.width.max(1)).enumerate() {
                let start =
                    ((glyph.top - top) as usize + row) * width + (glyph.left - left) as usize;
                for (column, &value) in line.iter().enumerate() {
                    lit[start + column] |= value >= HALF_COVERED;
                }
            }
        }
        Self {
            text: text.to_owned(),
            advance: pen / EM,
            left,
            top,
            width,
            lit,
        }
    }

    fn whole(&self) -> Component {
        ink(&self.lit, self.width)
    }

    fn outline(&self, part: &Component) -> Outline {
        Outline {
            left: (self.left + part.left as i32) as f32 / EM,
            top: (self.top + part.top as i32) as f32 / EM,
            width: part.width as f32 / EM,
            height: part.height as f32 / EM,
        }
    }

    fn template(&self, shape: &Component, marks: &[Component]) -> Template {
        Template {
            text: self.text.clone(),
            advance: self.advance,
            outline: self.outline(shape),
            marks: marks.iter().map(|mark| self.outline(mark)).collect(),
            grid: Grid::of(shape),
        }
    }
}
