use huss_input::Point;
use wda_core::{Image, Rect};

const HAND: [u8; 3] = [0x5d, 0xdc, 0xff];
const MIN_HAND_PIXELS: usize = 150;

pub fn find_popup(frame: &Image, origin: Rect) -> Option<Point> {
    let width = frame.width as usize;
    let (mut columns, rows): (Vec<_>, Vec<_>) = frame
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, bgra)| bgra[..3] == HAND)
        .map(|(pixel, _)| (pixel % width, pixel / width))
        .unzip();
    columns.sort_unstable();
    let middle = rows.len() / 2;
    (rows.len() >= MIN_HAND_PIXELS).then(|| {
        Point::new(
            f64::from(origin.x) + columns[middle] as f64,
            f64::from(origin.y) + rows[middle] as f64,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_pixels_of_the_hands_colour_elsewhere_dont_move_the_click() {
        let [blue, green, red] = HAND;
        let mut frame = Image::filled(2558, 1358, [0, 0, 0, 255]);
        let mut paint = |left: usize, top: usize, width: usize, height: usize| {
            for row in top..top + height {
                for column in left..left + width {
                    frame.data.as_chunks_mut::<4>().0[row * 2558 + column] =
                        [blue, green, red, 255];
                }
            }
        };
        paint(916, 485, 54, 74);
        paint(2520, 500, 8, 4);
        let popup = find_popup(&frame, Rect::new(1, 31, 2558, 1358)).expect("a popup");
        assert!((917.0..971.0).contains(&popup.x), "{}", popup.x);
        assert!((516.0..590.0).contains(&popup.y), "{}", popup.y);
    }
}
