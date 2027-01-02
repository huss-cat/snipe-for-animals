use crate::text::{Ink, ink_of};
use wda_core::shape::{Connect, Shape, find_shapes};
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
    let bar = frame.crop(TOP_BAR.intersect(&bounds))?;
    let icons = find_shapes(&ink_of(&bar, Ink::White(ICON_FLOOR)), Connect::Sides);
    let is_menu_line = |line: &Rect, first: &Rect| {
        line.width > line.height * 3
            && (line.x - first.x).abs() <= 1
            && (line.width - first.width).abs() <= 2
            && (line.y - first.y).abs() < first.width
    };
    let menu = icons.iter().map(|icon| icon.bounds).find(|first| {
        let lines = icons
            .iter()
            .filter(|icon| is_menu_line(&icon.bounds, first));
        lines.count() == MENU_LINES
    });
    let Some(menu) = menu else {
        return Ok(false);
    };
    let chat = icons.iter().find(|Shape { bounds: icon, .. }| {
        let gap = icon.x - menu.right();
        (menu.width / 2..menu.width * 2).contains(&gap)
            && (icon.width - menu.width).abs() * 4 <= menu.width
            && icon.height * 2 > icon.width
            && (icon.y..icon.bottom()).contains(&menu.y)
    });
    Ok(chat.is_some_and(|icon| {
        let Rect { width, height, .. } = icon.bounds;
        icon.pixels().count() as f64 >= FILLED * f64::from(width * height)
    }))
}
