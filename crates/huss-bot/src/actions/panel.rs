use crate::text::{Ink, Region, WHITE_FLOOR, find_word};
use wda_core::Image;

const MIN_PIXELS: usize = 20_000;

// A window of Roblox itself, filled with one exact color.
pub(super) struct Panel {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

impl Panel {
    pub fn find(frame: &Image, color: [u8; 3]) -> Option<Self> {
        let width = frame.width as usize;
        let mut count = 0;
        let (mut left, mut right, mut top, mut bottom) = (usize::MAX, 0, usize::MAX, 0);
        for (pixel, bgra) in frame.data.as_chunks::<4>().0.iter().enumerate() {
            if bgra[..3] != color {
                continue;
            }
            count += 1;
            let (column, row) = (pixel % width, pixel / width);
            left = left.min(column);
            right = right.max(column);
            top = top.min(row);
            bottom = bottom.max(row);
        }
        (count >= MIN_PIXELS).then(|| Self {
            left: left as u32,
            top: top as u32,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        })
    }

    pub fn is_titled(&self, frame: &Image, word: &str, share: f64) -> wda_core::Result<bool> {
        let (width, height) = (f64::from(frame.width), f64::from(frame.height));
        let title = Region {
            left: f64::from(self.left) / width,
            top: f64::from(self.top) / height,
            width: f64::from(self.width) / width,
            height: f64::from(self.height) * share / height,
            ocr_heights: &[48.0, 72.0],
            ink: Ink::White(WHITE_FLOOR),
        };
        Ok(find_word(frame, &title, word)?.is_some())
    }

    pub fn at(&self, (across, down): (f64, f64)) -> (i32, i32) {
        (
            (f64::from(self.left) + f64::from(self.width) * across) as i32,
            (f64::from(self.top) + f64::from(self.height) * down) as i32,
        )
    }
}
