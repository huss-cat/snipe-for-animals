use std::ops::RangeInclusive;
use wda_core::Image;

const LENGTH: u32 = 90;
const HEIGHT: RangeInclusive<u32> = 35..=120;
const SHOWN: f64 = 0.9;
const WHITE: u8 = 225;
// The gap between the white ring and the blue differs from window to window. It is the same at the top
// and the bottom of a button, which a flash in a catch is not.
const INSIDE: RangeInclusive<u32> = 7..=20;
const BLUER: i32 = 55;
const MAIN_FROM: f64 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Menu {
    Main,
    Respawn,
}

pub fn menu(frame: &Image) -> Option<Menu> {
    let row = chosen_button(frame)?;
    Some(if f64::from(row) >= f64::from(frame.height) * MAIN_FROM {
        Menu::Main
    } else {
        Menu::Respawn
    })
}

fn chosen_button(frame: &Image) -> Option<u32> {
    let last = frame.height.saturating_sub(*HEIGHT.start());
    (0..last).find(|&row| {
        let mut length = 0;
        (0..frame.width).any(|column| {
            length = if is_white(frame, column, row) {
                length + 1
            } else {
                0
            };
            length == LENGTH && is_button(frame, column + 1 - LENGTH, row)
        })
    })
}

fn is_button(frame: &Image, left: u32, top: u32) -> bool {
    let share = |matches: &dyn Fn(u32) -> bool| {
        let count = (left..left + LENGTH).filter(|&column| matches(column));
        count.count() as f64 >= f64::from(LENGTH) * SHOWN
    };
    let is_blue_at = |row: u32| share(&|column| is_blue(frame, column, row));
    let blue_from: Vec<u32> = INSIDE
        .into_iter()
        .filter(|inside| is_blue_at(top + inside))
        .collect();
    !blue_from.is_empty()
        && HEIGHT
            .into_iter()
            .map(|height| top + height)
            .take_while(|&bottom| bottom < frame.height)
            .filter(|&bottom| share(&|column| is_white(frame, column, bottom)))
            .any(|bottom| blue_from.iter().any(|inside| is_blue_at(bottom - inside)))
}

fn is_white(frame: &Image, column: u32, row: u32) -> bool {
    let [blue, green, red, _] = frame.pixel(column, row);
    blue.min(green).min(red) >= WHITE
}

fn is_blue(frame: &Image, column: u32, row: u32) -> bool {
    let [blue, _, red, _] = frame.pixel(column, row).map(i32::from);
    blue - red >= BLUER
}
