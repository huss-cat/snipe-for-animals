use std::ops::RangeInclusive;
use wda_core::Image;

const SCALES: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
const SEARCH_WIDTH: f64 = 200.0;
const SEARCH_HEIGHT: f64 = 40.0;
const BAR_HEIGHT: f64 = 19.0;
const BAR_LENGTH: f64 = 100.0;
const BAR_SHOWN: f64 = 0.5;
const OUTLINE: f64 = 4.0;
// The bar is see-through, but over any background its inside is this much lighter than its outline.
const CONTRAST: RangeInclusive<i32> = 35..=110;

// Roblox's own health bar in the top right corner, which only shows while the character is hurt or dead.
pub fn shows_health_bar(frame: &Image) -> bool {
    SCALES.iter().any(|&scale| shows_bar(frame, scale))
}

fn shows_bar(frame: &Image, scale: f64) -> bool {
    let pixels = |length: f64| (length * scale).round() as u32;
    let (outline, height) = (pixels(OUTLINE), pixels(BAR_HEIGHT));
    let is_lighter = |column: u32, inside: u32, edge: u32| {
        let (inside, edge) = (frame.pixel(column, inside), frame.pixel(column, edge));
        (0..3).all(|channel| {
            CONTRAST.contains(&(i32::from(inside[channel]) - i32::from(edge[channel])))
        })
    };
    let rows = pixels(SEARCH_HEIGHT).min(frame.height.saturating_sub(height));
    (0..rows).any(|top| {
        let bottom = top + height;
        let on_bar: Vec<bool> = (frame.width.saturating_sub(pixels(SEARCH_WIDTH))..frame.width)
            .map(|column| {
                is_lighter(column, top + outline, top)
                    && is_lighter(column, bottom - outline, bottom)
            })
            .collect();
        on_bar.windows(pixels(BAR_LENGTH) as usize).any(|bar| {
            let shown = bar.iter().filter(|&&column| column).count();
            shown as f64 >= BAR_SHOWN * bar.len() as f64
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;

    #[test]
    fn the_health_bar_shows_while_the_character_is_dead() {
        for name in [
            "respawn-red.jpg",
            "respawn-plot.jpg",
            "respawn-low-graphics.jpg",
        ] {
            let frame = load(name);
            assert!(shows_health_bar(&frame), "{name}");
            for percent in [150, 200] {
                let (width, height) = (frame.width * percent / 100, frame.height * percent / 100);
                let scaled = frame.resize(width, height).expect(name);
                assert!(shows_health_bar(&scaled), "{name} at {percent}%");
            }
        }
        for name in [
            "plot.jpg",
            "range.jpg",
            "range-alien-planet.png",
            "range-spawn-banner.png",
            "training.jpg",
            "my-animals.jpg",
            "catch-rare.jpg",
            "moth-catch.jpg",
            "welcome-back.png",
            "loading.png",
        ] {
            assert!(!shows_health_bar(&load(name)), "{name}");
        }
    }
}
