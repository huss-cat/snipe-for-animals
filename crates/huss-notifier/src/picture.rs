use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use wda_core::{Error, Image, Result};

const PIXELS: f64 = 1_000_000.0;
const QUALITY: u8 = 70;

pub fn jpeg(picture: &Image) -> Result<Vec<u8>> {
    let pixels = f64::from(picture.width) * f64::from(picture.height);
    let scale = (PIXELS / pixels).sqrt().min(1.0);
    let small = picture.resize(
        (f64::from(picture.width) * scale) as u32,
        (f64::from(picture.height) * scale) as u32,
    )?;
    let rgb: Vec<u8> = small
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
        .collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .encode(&rgb, small.width, small.height, ExtendedColorType::Rgb8)
        .map_err(|error| Error::new(error.to_string()))?;
    Ok(jpeg)
}
