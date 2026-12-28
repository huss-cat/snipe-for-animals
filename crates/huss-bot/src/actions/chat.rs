use crate::text::{Ink, ink_text, shapes};
use wda_core::{Image, Rect};

// Roblox draws its top bar in fixed pixels, whatever the window size.
const TOP_BAR: Rect = Rect::new(0, 0, 480, 120);
const ICON_FLOOR: u8 = 140;
const MENU_LINES: usize = 3;
const FILLED: f64 = 0.6;

// The chat icon comes right after the three lines of the menu icon. It is a filled bubble while the
// chat is open and an outline while it is closed.
pub fn is_chat_open(frame: &Image) -> wda_core::Result<bool> {
    let bounds = Rect::new(0, 0, frame.width as i32, frame.height as i32);
    let mut bar = frame.crop(TOP_BAR.intersect(&bounds))?;
    ink_text(&mut bar, Ink::White(ICON_FLOOR));
    let icons = shapes(&bar);
    let is_menu_line = |line: &Rect, first: &Rect| {
        line.width > line.height * 3
            && (line.x - first.x).abs() <= 1
            && (line.width - first.width).abs() <= 2
            && (line.y - first.y).abs() < first.width
    };
    let menu = icons.iter().map(|(icon, _)| icon).find(|first| {
        let lines = icons.iter().filter(|(icon, _)| is_menu_line(icon, first));
        lines.count() == MENU_LINES
    });
    let Some(menu) = menu else {
        return Ok(false);
    };
    let chat = icons.iter().find(|(icon, _)| {
        let gap = icon.x - menu.right();
        (menu.width / 2..menu.width * 2).contains(&gap)
            && (icon.width - menu.width).abs() * 4 <= menu.width
            && icon.height * 2 > icon.width
            && (icon.y..icon.bottom()).contains(&menu.y)
    });
    Ok(chat.is_some_and(|(icon, pixels)| {
        pixels.len() as f64 >= FILLED * f64::from(icon.width * icon.height)
    }))
}
