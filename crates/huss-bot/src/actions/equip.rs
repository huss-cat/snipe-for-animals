use super::{empty_ground, failed};
use crate::controller::{Context, Outcome};
use crate::scope::view::{Rgb, View};
use crate::text::{Ink, Region, WHITE_FLOOR, find_word};
use std::time::Duration;
use wda_core::Image;

const PAW_SIDE: f64 = 0.12;
const PAW_ROWS: (f64, f64) = (0.35, 0.7);
const LEAST_PAW_REACH: f64 = 30.0;
// In window heights.
const PAW_REACH: f64 = 0.03;
const MIN_PAW: i32 = 150;
const MIN_BUTTON: i32 = 150;
const EQUIP_CLICKS: u32 = 2;
const OPEN_TIMEOUT: Duration = Duration::from_millis(1200);
const EQUIP_BEST: Region = Region {
    left: 0.55,
    top: 0.6,
    width: 0.45,
    height: 0.35,
    ocr_heights: &[240.0, 360.0],
    ink: Ink::White(WHITE_FLOOR),
};

fn is_paw(color: Rgb) -> bool {
    color.blue > 200 && color.red * 4 < color.blue && color.green > 90
}

fn is_button(color: Rgb) -> bool {
    color.red > 200 && (101..240).contains(&color.green) && color.blue < 110
}

// The blue paw on its orange button, at the right side of the plot.
pub fn paw_button(frame: &Image) -> Option<(i32, i32)> {
    let view = View::new(frame);
    let color = |x: i32, y: i32| view.pixel(f64::from(x), f64::from(y));
    let (width, height) = (frame.width as i32, frame.height as i32);
    let left = width - (f64::from(width) * PAW_SIDE) as i32;
    let rows = (f64::from(height) * PAW_ROWS.0) as i32..(f64::from(height) * PAW_ROWS.1) as i32;
    let paw: Vec<(i32, i32)> = rows
        .flat_map(|y| (left..width).map(move |x| (x, y)))
        .filter(|&(x, y)| is_paw(color(x, y)))
        .collect();
    let count = paw.len() as i32;
    if count < MIN_PAW {
        return None;
    }
    let mut columns: Vec<i32> = paw.iter().map(|&(x, _)| x).collect();
    let mut rows: Vec<i32> = paw.iter().map(|&(_, y)| y).collect();
    columns.sort_unstable();
    rows.sort_unstable();
    let (x, y) = (columns[paw.len() / 2], rows[paw.len() / 2]);
    let reach = (f64::from(height) * PAW_REACH).max(LEAST_PAW_REACH) as i32;
    let around = (y - reach..=y + reach)
        .flat_map(|row| (x - reach..=x + reach).map(move |column| (column, row)));
    let orange = around.filter(|&(x, y)| is_button(color(x, y))).count() as i32;
    (orange >= MIN_BUTTON).then_some((x, y))
}

fn equip_button(frame: &Image) -> wda_core::Result<Option<(i32, i32)>> {
    find_word(frame, &EQUIP_BEST, "EQUIP")
}

fn is_open(frame: &Image) -> wda_core::Result<bool> {
    Ok(equip_button(frame)?.is_some())
}

impl Context {
    pub fn equip_when_due(&self) -> Outcome {
        if !self.take_equip_due() {
            return Ok(());
        }
        self.go_to_plot()?;
        self.status("Equipping your best animals");
        let closed_paw = |frame: &Image| {
            Ok(if is_open(frame)? {
                None
            } else {
                paw_button(frame)
            })
        };
        if !self.press(closed_paw, is_open)? {
            self.status("Couldn't equip your best animals");
            return Ok(());
        }
        // Nothing on the screen tells whether the game took a click on EQUIP BEST. A second one
        // changes nothing.
        for _ in 0..EQUIP_CLICKS {
            let frame = self.grab()?;
            self.hover(empty_ground(&frame))?;
            if let Some(button) = self.wait_for_still(equip_button, OPEN_TIMEOUT)? {
                self.click(button)?;
            }
        }
        let ground = |frame: &Image| Ok(Some(empty_ground(frame)));
        if self.press(ground, |frame| Ok(!is_open(frame)?))? {
            return Ok(());
        }
        failed("Couldn't close My Animals")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;

    #[test]
    fn the_paw_button_is_found_on_the_plot() {
        let (x, y) = paw_button(&load("plot.jpg")).expect("the paw button");
        assert!(
            (1215..1255).contains(&x) && (345..385).contains(&y),
            "{x},{y}"
        );
        for name in [
            "range.jpg",
            "zoom-full.jpg",
            "area-subzero.jpg",
            "catch-rare.jpg",
        ] {
            assert_eq!(paw_button(&load(name)), None, "{name}");
        }
    }

    #[test]
    fn the_blue_cave_behind_the_paw_button_does_not_move_the_click() {
        let (x, y) = paw_button(&load("plot-cave-behind-paw.jpg")).expect("the paw button");
        assert!(
            (1160..1190).contains(&x) && (428..458).contains(&y),
            "{x},{y}"
        );
    }

    #[test]
    fn my_animals_is_open_while_equip_best_shows() {
        for (name, open) in [
            ("my-animals.jpg", true),
            ("plot.jpg", false),
            ("range.jpg", false),
            ("welcome-back.png", false),
        ] {
            assert_eq!(is_open(&load(name)).expect("a clean read"), open, "{name}");
        }
    }
}
