use super::animals::{Spotted, area};
use huss_notifier::game::AREAS;
use std::collections::VecDeque;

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

const VISITS: usize = 5;
const FIRST_END: f64 = 3.0;
const LEAD: f64 = 2.0;
const NEXT_ZONE_SHARE: f64 = 0.25;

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

// The next end is only `level` zones away, so a look near the start of the slider hardly tells the
// ends apart and counts less.
pub fn votes(seen: &[Spotted], level: f64) -> [f64; AREAS.len()] {
    std::array::from_fn(|end| level * fit(seen, place(level, end)))
}

fn best(sums: &[f64]) -> usize {
    (0..sums.len()).fold(
        0,
        |best, end| if sums[end] > sums[best] { end } else { best },
    )
}

// In Farm the slider is at 0, where every end fits equally well, so only a clear lead replaces
// the known end.
#[derive(Default)]
pub struct Reach {
    end: Option<usize>,
    visits: VecDeque<[f64; AREAS.len()]>,
}

impl Reach {
    pub fn ending_in(end: usize) -> Self {
        Self {
            end: Some(end),
            visits: VecDeque::new(),
        }
    }

    pub fn end(&self) -> Option<usize> {
        self.end
    }

    fn sums(&self) -> [f64; AREAS.len()] {
        std::array::from_fn(|end| self.visits.iter().map(|visit| visit[end]).sum())
    }

    // A range can end between the places two ends stand for. Both then fit in part, and the next zone
    // starts right in front of the scope.
    pub fn reaches(&self, area: usize) -> bool {
        let sums = self.sums();
        self.end.is_some_and(|end| {
            area <= end || (area == end + 1 && sums[area] >= NEXT_ZONE_SHARE * sums[end])
        })
    }

    pub fn add(&mut self, votes: [f64; AREAS.len()]) -> bool {
        self.visits.push_back(votes);
        if self.visits.len() > VISITS {
            self.visits.pop_front();
        }
        let sums = self.sums();
        let leader = best(&sums);
        let end = match self.end {
            None => (sums[leader] >= FIRST_END).then_some(leader),
            Some(end) if sums[leader] >= sums[end] + LEAD => Some(leader),
            known => known,
        };
        std::mem::replace(&mut self.end, end) != end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::animals::{Detector, named};
    use crate::scope::zoom_level;
    use huss_fixtures::{at_sizes, load};
    use huss_notifier::animals::ANIMALS;

    fn standing(name: &str, feet: f64) -> Spotted {
        Spotted {
            animal: named(name).expect("an animal"),
            share: 0.9,
            left: -40.0,
            right: 40.0,
            top: feet - 80.0,
            feet,
        }
    }

    fn pointing_at(end: usize) -> [f64; AREAS.len()] {
        let mut votes = [0.0; AREAS.len()];
        votes[end] = 3.0;
        votes
    }

    #[test]
    fn the_animals_tell_where_the_range_ends() {
        let detector = Detector::load().expect("a model Windows can run");
        let pictures = [
            "aim-sabertooth.jpg",
            "aim-rhino-behind-sabertooth.jpg",
            "area-faded-announcement.jpg",
            "area-desert-announcement.jpg",
            "area-swamp-no-lucky-snipe.png",
            "zoom-mid.jpg",
        ]
        .map(at_sizes);
        for size in 0..pictures[0].len() {
            let mut sums = [0.0; AREAS.len()];
            for sized in &pictures {
                let frame = &sized[size];
                let level = zoom_level(frame).expect("a slider");
                let seen = detector.look(frame).expect("a model that runs").animals();
                for (sum, vote) in sums.iter_mut().zip(votes(&seen, level)) {
                    *sum += vote;
                }
            }
            let height = pictures[0][size].height;
            assert_eq!(AREAS[best(&sums)], "Subzero", "{height} high: {sums:?}");
        }
    }

    #[test]
    fn a_range_that_ends_where_a_zone_starts_reaches_that_zone() {
        let frame = load("zoom-full-robot-city.jpg");
        let level = zoom_level(&frame).expect("a slider");
        let detector = Detector::load().expect("a model Windows can run");
        let seen = detector.look(&frame).expect("a model that runs").animals();
        let mut reach = Reach::default();
        reach.add(votes(&seen, level));
        let farthest = (0..AREAS.len()).rfind(|&area| reach.reaches(area));
        assert_eq!(farthest.map(|area| AREAS[area]), Some("Robot City"));
    }

    #[test]
    fn one_odd_look_does_not_move_the_range_end() {
        let subzero = AREAS.len() - 1;
        let mut reach = Reach::default();
        assert!(reach.add(pointing_at(subzero)));
        assert!(!reach.add(pointing_at(subzero)));
        assert!(!reach.add(pointing_at(subzero - 1)));
        assert_eq!(reach.end(), Some(subzero));
    }

    #[test]
    fn a_range_that_grew_is_noticed() {
        let mut reach = Reach::default();
        reach.add(pointing_at(8));
        reach.add(pointing_at(8));
        assert_eq!(reach.end(), Some(8));
        let changes = (0..3).filter(|_| reach.add(pointing_at(9))).count();
        assert_eq!((reach.end(), changes), (Some(9), 1));
    }

    #[test]
    fn a_look_in_farm_leaves_the_range_end_alone() {
        let farm = ANIMALS
            .iter()
            .filter(|animal| area(animal) == 0)
            .map(|animal| standing(animal.name, 300.0))
            .take(3)
            .collect::<Vec<_>>();
        assert_eq!(usable(&farm), 3);
        let votes = votes(&farm, 0.0);
        assert!(
            votes
                .iter()
                .all(|vote| (vote - votes[0]).abs() < f64::EPSILON)
        );
        let mut reach = Reach::default();
        reach.add(pointing_at(18));
        for _ in 0..VISITS {
            assert!(!reach.add(votes));
        }
        assert_eq!(reach.end(), Some(18));
    }

    #[test]
    fn looks_near_the_start_of_the_slider_leave_the_range_end_alone() {
        let farm = ANIMALS
            .iter()
            .filter(|animal| area(animal) == 0)
            .map(|animal| standing(animal.name, 91.0))
            .take(3)
            .collect::<Vec<_>>();
        let in_forest = votes(&farm, 0.029);
        assert!(in_forest[7] > in_forest[18]);
        let mut reach = Reach::default();
        reach.add(pointing_at(18));
        for _ in 0..VISITS {
            assert!(!reach.add(in_forest));
        }
        assert_eq!(reach.end(), Some(18));
    }

    #[test]
    fn an_animal_with_cut_off_feet_says_nothing() {
        let (cut_off, whole) = (standing("Frost Wolf", 360.0), standing("Frost Wolf", 300.0));
        assert_eq!(usable(&[cut_off]), 0);
        assert!(votes(&[cut_off], 1.0).iter().all(|vote| *vote <= 0.0));
        assert!(votes(&[whole], 1.0).iter().any(|vote| *vote > 0.0));
    }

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
