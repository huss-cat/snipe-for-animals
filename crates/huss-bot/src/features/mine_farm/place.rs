use super::map::{CRYSTALS, HIGH_CRYSTALS, LIGHTS, Mine, Spot, TILE, apart};
use crate::actions::walk::Place;

// In window heights, for the 70 degrees that Roblox shows from top to bottom.
const FOCAL: f64 = 0.714;
// All the way down, the camera still looks 10 degrees ahead.
const TILT: f64 = 10.0;
// The camera is about 13 tiles above the floor. The ceiling pushes it down by up to a tenth.
const HIGH: f64 = 12.97 * TILE;
const LEAST_HIGH: f64 = 0.85 * HIGH;
const MOST_HIGH: f64 = 1.12 * HIGH;
const FAR_ENOUGH: f64 = 0.3;
const FITS: f64 = 1.3 * TILE;
const GATE: f64 = 1.3 * TILE;
const TRUE_GAP: f64 = 0.8 * TILE;
// One thing alone can be another one that stands close by.
const LEARNS_FROM_ONE: f64 = 0.4;
const STRANGE: f64 = 0.5;
const LEAST_FITS: usize = 4;
const LEAST_FITS_AGAIN: usize = 3;
const LEAST_FITS_NEAR: usize = 2;
const AHEAD_OF_OTHERS: f64 = 0.7;
const ELSEWHERE: f64 = 0.25;
const LEARNS_HIGH: f64 = 0.1;
// One wrong match must not turn or move it far.
// The camera never turns. This only takes out what the first guess was off by.
const MOST_TURN: f64 = 0.002;
const LEARNS_TURN: f64 = 0.05;
const MOST_MOVE: f64 = 0.7 * TILE;

// On the floor as the camera sees it: to the right and up, in heights of the camera.
fn on_floor(place: Place) -> (f64, f64) {
    let (sine, cosine) = TILT.to_radians().sin_cos();
    let deep = sine * place.1 + cosine * FOCAL;
    let down = (cosine * place.1 - sine * FOCAL) / deep + TILT.to_radians().tan();
    (place.0 / deep, -down)
}

fn in_picture((right, up): (f64, f64)) -> Place {
    let (sine, cosine) = TILT.to_radians().sin_cos();
    let down = -up - TILT.to_radians().tan();
    let y = FOCAL * (sine + down * cosine) / (cosine - down * sine);
    (right * (sine * y + cosine * FOCAL), y)
}

fn surest(tries: &[(f64, usize, Pose)], least: usize) -> Option<Pose> {
    let &(sum, count, pose) = tries
        .iter()
        .max_by(|one, other| one.0.total_cmp(&other.0))?;
    let second = tries
        .iter()
        .filter(|(_, _, other)| {
            apart(other.at, pose.at) > ELSEWHERE || (other.yaw - pose.yaw).cos() < 0.9
        })
        .map(|one| one.0)
        .fold(0.0, f64::max);
    (count >= least && sum - second > AHEAD_OF_OTHERS).then_some(pose)
}

// Where the character stands, and which way of the table is up in the picture.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub at: Spot,
    pub yaw: f64,
    pub high: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Crystal,
    Light,
}

impl Kind {
    fn known(self) -> impl Iterator<Item = Spot> {
        let (some, more): (&[Spot], &[Spot]) = match self {
            Self::Crystal => (&CRYSTALS, &HIGH_CRYSTALS),
            Self::Light => (&LIGHTS, &[]),
        };
        some.iter().chain(more).copied()
    }

    fn nearest(self, to: Spot) -> Option<(f64, Spot)> {
        self.known()
            .map(|spot| (apart(spot, to), spot))
            .min_by(|one, other| one.0.total_cmp(&other.0))
    }
}

impl Pose {
    pub fn level(at: Spot, yaw: f64) -> Self {
        Self {
            at,
            yaw,
            high: HIGH,
        }
    }

    #[cfg(test)]
    pub fn new(at: Spot, yaw: f64, share: f64) -> Self {
        Self {
            at,
            yaw,
            high: HIGH * share,
        }
    }

    pub fn spot(&self, place: Place) -> Spot {
        self.moved_by(on_floor(place))
    }

    fn moved_by(&self, (right, up): (f64, f64)) -> Spot {
        let (sine, cosine) = self.yaw.sin_cos();
        (
            self.at.0 + self.high * (right * cosine + up * sine),
            self.at.1 + self.high * (up * cosine - right * sine),
        )
    }

    pub fn place(&self, spot: Spot) -> Place {
        let (sine, cosine) = self.yaw.sin_cos();
        let (across, up) = (
            (spot.0 - self.at.0) / self.high,
            (spot.1 - self.at.1) / self.high,
        );
        in_picture((across * cosine - up * sine, across * sine + up * cosine))
    }

    fn score(&self, seen: &[(Kind, Place)]) -> (f64, usize) {
        seen.iter().fold((0.0, 0), |(sum, count), &(kind, place)| {
            match kind.nearest(self.spot(place)) {
                Some((gap, _)) if gap < FITS => (sum + 1.0 - gap / FITS / 2.0, count + 1),
                _ => (sum - STRANGE, count),
            }
        })
    }

    // The camera never turns, so once it knew the way it looks, one thing it sees gives a place to try.
    // Close to where it should be, less is enough to be sure.
    pub fn find_near(&self, mine: &Mine, seen: &[(Kind, Place)], room: f64) -> Option<Self> {
        let tries: Vec<_> = self
            .places_that_fit(mine, seen)
            .into_iter()
            .filter(|one| apart(one.2.at, self.at) < room)
            .collect();
        surest(&tries, LEAST_FITS_NEAR)
    }

    pub fn find_again(&self, mine: &Mine, seen: &[(Kind, Place)]) -> Option<Self> {
        surest(&self.places_that_fit(mine, seen), LEAST_FITS_AGAIN)
    }

    fn places_that_fit(&self, mine: &Mine, seen: &[(Kind, Place)]) -> Vec<(f64, usize, Self)> {
        let mut tries: Vec<(f64, usize, Self)> = Vec::new();
        for &(kind, place) in seen {
            for known in kind.known() {
                let mut pose = Self {
                    at: (0.0, 0.0),
                    ..*self
                };
                let off = pose.spot(place);
                pose.at = (known.0 - off.0, known.1 - off.1);
                if !mine.is_wall(pose.at) {
                    let (sum, count) = pose.score(seen);
                    tries.push((sum, count, pose));
                }
            }
        }
        tries
    }

    // Lays every two things it sees on every two of the table that are as far apart.
    pub fn find(mine: &Mine, seen: &[(Kind, Place)]) -> Option<Self> {
        let flat: Vec<(Kind, (f64, f64))> = seen
            .iter()
            .map(|&(kind, place)| (kind, on_floor(place)))
            .collect();
        let mut tries: Vec<(f64, usize, Self)> = Vec::new();
        for (index, &(kind, one)) in flat.iter().enumerate() {
            for &(other_kind, other) in &flat[index + 1..] {
                let between = (other.0 - one.0, other.1 - one.1);
                let long = between.0.hypot(between.1);
                if long < FAR_ENOUGH {
                    continue;
                }
                for start in kind.known() {
                    for end in other_kind.known() {
                        let real = (end.0 - start.0, end.1 - start.1);
                        let high = real.0.hypot(real.1) / long;
                        if !(LEAST_HIGH..MOST_HIGH).contains(&high) {
                            continue;
                        }
                        let yaw = real.0.atan2(real.1) - between.0.atan2(between.1);
                        let mut pose = Self {
                            at: (0.0, 0.0),
                            yaw,
                            high,
                        };
                        let off = pose.moved_by(one);
                        pose.at = (start.0 - off.0, start.1 - off.1);
                        if mine.is_wall(pose.at) {
                            continue;
                        }
                        let (sum, count) = pose.score(seen);
                        tries.push((sum, count, pose));
                    }
                }
            }
        }
        let mut pose = surest(&tries, LEAST_FITS)?;
        pose.follow(seen);
        Some(pose)
    }

    // Moves and turns so that what it sees lies where the table has it. Returns how much of it was right
    // there already.
    pub fn follow(&mut self, seen: &[(Kind, Place)]) -> usize {
        let mut pairs = Vec::new();
        let mut right = 0;
        for &(kind, place) in seen {
            if let Some((gap, known)) = kind
                .nearest(self.spot(place))
                .filter(|(gap, _)| *gap < GATE)
            {
                right += usize::from(gap < TRUE_GAP);
                let (across, up) = on_floor(place);
                let share = if kind == Kind::Light { 1.0 } else { 0.6 };
                pairs.push((self.spot(place), known, share / (0.2 + across.hypot(up))));
            }
        }
        let all: f64 = pairs.iter().map(|pair| pair.2).sum();
        if pairs.is_empty() {
            return 0;
        }
        let middle = |pick: fn(&(Spot, Spot, f64)) -> Spot| {
            pairs.iter().fold((0.0, 0.0), |sum, pair| {
                let spot = pick(pair);
                (sum.0 + spot.0 * pair.2 / all, sum.1 + spot.1 * pair.2 / all)
            })
        };
        let (here, there) = (middle(|pair| pair.0), middle(|pair| pair.1));
        let (mut beside, mut ahead, mut spread) = (0.0, 0.0, 0.0);
        for (one, other, share) in &pairs {
            let from = (one.0 - here.0, one.1 - here.1);
            let to = (other.0 - there.0, other.1 - there.1);
            ahead += share * (from.0 * to.0 + from.1 * to.1);
            beside += share * (from.1 * to.0 - from.0 * to.1);
            spread += share * (from.0 * from.0 + from.1 * from.1);
        }
        let turn = if pairs.len() > 1 && right == seen.len() {
            (beside.atan2(ahead) * LEARNS_TURN).clamp(-MOST_TURN, MOST_TURN)
        } else {
            0.0
        };
        let grown = if pairs.len() > 2 {
            (ahead.hypot(beside) / spread - 1.0) * LEARNS_HIGH
        } else {
            0.0
        };
        let (sine, cosine) = turn.sin_cos();
        let from = (self.at.0 - here.0, self.at.1 - here.1);
        let to = (
            there.0 + from.0 * cosine + from.1 * sine,
            there.1 + from.1 * cosine - from.0 * sine,
        );
        let trust = if pairs.len() > 1 {
            1.0
        } else {
            LEARNS_FROM_ONE
        };
        let share = trust * MOST_MOVE / apart(self.at, to).max(MOST_MOVE);
        self.at = (
            self.at.0 + (to.0 - self.at.0) * share,
            self.at.1 + (to.1 - self.at.1) * share,
        );
        self.yaw += turn;
        self.high = (self.high * (1.0 + grown)).clamp(LEAST_HIGH, MOST_HIGH);
        right
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_picture_goes_to_the_floor_and_back() {
        let pose = Pose::new((0.4, 0.9), 0.7, 0.95);
        for place in [(0.0, 0.0), (0.6, -0.4), (-0.5, 0.35)] {
            let back = pose.place(pose.spot(place));
            assert!(
                (back.0 - place.0).hypot(back.1 - place.1) < 1e-9,
                "{place:?}"
            );
        }
        assert!(apart(pose.spot((0.0, 0.0)), pose.at) < 1e-9);
    }
}
