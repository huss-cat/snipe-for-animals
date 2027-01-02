use super::grid::Grid;
use wda_core::shape::{Connect, Mask, find_shapes};
use wda_core::{Image, Rect};

const BAND_TOP: f64 = 0.03;
const BAND_BOTTOM: f64 = 0.3;
const MIN_WORKING_HEIGHT: u32 = 1000;
const FILL_LEVELS: [u8; 3] = [35, 70, 140];
const SMALLEST_DOT: i32 = 2;
const MAX_BAND_SHARE: f32 = 0.5;

pub struct Band {
    pub width: usize,
    height: usize,
    brightness: Vec<u8>,
}

pub struct Shape {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub grid: Grid,
}

impl Band {
    pub fn of(frame: &Image) -> Self {
        let step = (frame.height / MIN_WORKING_HEIGHT).max(1) as usize;
        let top = (f64::from(frame.height) * BAND_TOP) as usize;
        let bottom = (f64::from(frame.height) * BAND_BOTTOM) as usize;
        let width = frame.width as usize / step;
        let height = (bottom - top) / step;
        let stride = frame.width as usize * 4;
        let mut brightness = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                let mut total = 0;
                for source_row in top + row * step..top + (row + 1) * step {
                    let start = source_row * stride + column * step * 4;
                    for pixel in frame.data[start..start + step * 4].as_chunks::<4>().0 {
                        total += u32::from(pixel[0].max(pixel[1]).max(pixel[2]));
                    }
                }
                brightness.push((total / (step * step) as u32) as u8);
            }
        }
        Self {
            width,
            height,
            brightness,
        }
    }

    pub fn picture(frame: &Image) -> Option<Image> {
        let top = (f64::from(frame.height) * BAND_TOP) as i32;
        let bottom = (f64::from(frame.height) * BAND_BOTTOM) as i32;
        frame
            .crop(Rect::new(0, top, frame.width as i32, bottom - top))
            .ok()
    }

    pub fn shapes(&self) -> Vec<Shape> {
        let tallest = self.height as f32 * MAX_BAND_SHARE;
        let mut shapes = Vec::new();
        for level in FILL_LEVELS {
            let lit = Mask::from_fn(self.width as u32, self.height as u32, |x, y| {
                self.brightness[y as usize * self.width + x as usize] > level
            })
            .expect("a band is smaller than its frame");
            for shape in find_shapes(&lit, Connect::Sides) {
                let bounds = shape.bounds;
                let inside = bounds.x > 0
                    && bounds.y > 0
                    && bounds.right() < self.width as i32
                    && bounds.bottom() < self.height as i32;
                let height = bounds.height;
                if inside && height >= SMALLEST_DOT && (height as f32) < tallest {
                    shapes.push(Shape {
                        left: bounds.x as f32,
                        top: bounds.y as f32,
                        width: bounds.width as f32,
                        height: height as f32,
                        grid: Grid::of(&shape),
                    });
                }
            }
        }
        shapes
    }
}
