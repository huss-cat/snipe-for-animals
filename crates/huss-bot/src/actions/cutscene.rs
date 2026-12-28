use wda_core::Image;

const BAR_ROW: f64 = 0.985;
const BAR_BRIGHTEST: u8 = 12;
const BLACK_BRIGHTNESS: u32 = 9;

pub fn shows_bars(frame: &Image) -> bool {
    let row = (f64::from(frame.height) * BAR_ROW) as u32;
    let columns = (frame.width / 6..frame.width / 2).step_by(4);
    let total = columns.len();
    let lit = columns
        .filter(|&column| {
            let [blue, green, _, _] = frame.pixel(column, row);
            blue.max(green) > BAR_BRIGHTEST
        })
        .count();
    lit * 2 < total
}

pub fn is_black(frame: &Image) -> bool {
    let (mut sum, mut total) = (0, 0);
    for row in (frame.height * 3 / 10..frame.height * 7 / 10).step_by(4) {
        for column in (frame.width / 5..frame.width * 4 / 5).step_by(4) {
            let [blue, green, red, _] = frame.pixel(column, row).map(u32::from);
            sum += blue + green + red;
            total += 3;
        }
    }
    sum < BLACK_BRIGHTNESS * total
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::at_sizes;

    #[test]
    fn a_cutscene_has_black_bars() {
        for (name, expected) in [
            ("moth-catch.jpg", true),
            ("luck-roll.png", true),
            ("catch-red-flash.jpg", true),
            ("respawn-red-flash.jpg", true),
            ("plot.jpg", false),
            ("training.jpg", false),
        ] {
            for frame in at_sizes(name) {
                assert_eq!(shows_bars(&frame), expected, "{name} at {}px", frame.width);
            }
        }
    }
}
