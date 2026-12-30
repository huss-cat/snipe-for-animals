use super::animals::{Spotted, area};
use huss_notifier::game::AREAS;

// Measured in all 19 zones: at this spot the zone starts right in front of the scope.
const BEFORE_AREA: f64 = 0.5;
const BEYOND_DEEPEST: f64 = 0.2;

const HORIZON: f64 = -359.7;
const DEPTH: f64 = 724.1;
const SPOT: f64 = 1.407;
const NEAR_HORIZON: f64 = 7.9;
// Lower down, the picture ends and cuts the feet off.
const LOWEST_FEET: f64 = 345.4;
const FARTHEST: f64 = 2.5;
const TOLERANCE: f64 = 0.25;

// The slider covers the zones the player's range reaches, from the second one on.
pub fn zones_on_slider(deepest: usize) -> f64 {
    deepest as f64 + BEYOND_DEEPEST
}

pub fn zoom_target(area: usize, deepest: usize) -> f64 {
    ((area as f64 - BEFORE_AREA) / zones_on_slider(deepest)).clamp(0.0, 1.0)
}

pub fn place(level: f64, end: usize) -> f64 {
    level * zones_on_slider(end) + BEFORE_AREA
}

fn stretch(spotted: &Spotted) -> Option<(f64, f64)> {
    let below = spotted.feet - HORIZON;
    if !spotted.is_sure() || below < NEAR_HORIZON || spotted.feet > LOWEST_FEET {
        return None;
    }
    let ahead = DEPTH / below - SPOT;
    if ahead > FARTHEST {
        return None;
    }
    let zone = area(spotted.animal) as f64;
    Some((zone - ahead, zone + 1.0 - ahead))
}

pub fn usable(seen: &[Spotted]) -> usize {
    seen.iter().filter(|one| stretch(one).is_some()).count()
}

pub fn fit(seen: &[Spotted], place: f64) -> f64 {
    seen.iter()
        .filter_map(stretch)
        .map(|(from, to)| {
            let off = (from - place).max(place - to).max(0.0);
            (1.0 - off / TOLERANCE).max(0.0)
        })
        .sum()
}

pub fn votes(seen: &[Spotted], level: f64) -> [f64; AREAS.len()] {
    std::array::from_fn(|end| fit(seen, place(level, end)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spots_are_the_measured_ones() {
        let measured = [
            (1, 0.036),
            (3, 0.146),
            (5, 0.246),
            (9, 0.470),
            (13, 0.692),
            (17, 0.908),
        ];
        for (area, level) in measured {
            let off = (zoom_target(area, 18) - level).abs();
            assert!(off < 0.01, "{}: {off}", AREAS[area]);
        }
    }

    #[test]
    fn a_shorter_range_puts_the_same_zone_further_up_the_slider() {
        let desert = 4;
        assert!((zoom_target(desert, 18) - 0.2).abs() < 0.01);
        assert!((zoom_target(desert, 8) - 0.43).abs() < 0.01);
        for deepest in 1..AREAS.len() {
            assert!(zoom_target(0, deepest).abs() < f64::EPSILON);
            let levels: Vec<f64> = (0..=deepest)
                .map(|area| zoom_target(area, deepest))
                .collect();
            assert!(levels.is_sorted() && levels[deepest] <= 1.0, "{levels:?}");
        }
    }
}
