use wda_core::{Image, Result};

const PIXELS: f64 = 1_000_000.0;
const QUALITY: u8 = 70;

pub fn jpeg(picture: &Image) -> Result<Vec<u8>> {
    let pixels = f64::from(picture.width) * f64::from(picture.height);
    let scale = (PIXELS / pixels).sqrt().min(1.0);
    let small = picture.resize(
        (f64::from(picture.width) * scale) as u32,
        (f64::from(picture.height) * scale) as u32,
    )?;
    small.encode_jpeg(QUALITY)
}
