#![allow(clippy::missing_panics_doc)]

use wda_core::Image;

pub const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");

pub fn load(name: &str) -> Image {
    let path = format!("{DIR}/{name}");
    Image::load(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

pub fn at_sizes(name: &str) -> Vec<Image> {
    let frame = load(name);
    [0.7, 1.0, 1.4]
        .iter()
        .map(|scale| {
            frame
                .resize(
                    (f64::from(frame.width) * scale) as u32,
                    (f64::from(frame.height) * scale) as u32,
                )
                .expect("a resizable fixture")
        })
        .collect()
}
