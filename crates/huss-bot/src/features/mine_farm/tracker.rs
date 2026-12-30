use super::map::{ENTRANCE, Mine, Spot, TILE, apart};
use super::place::{Kind, Pose};
use crate::actions::walk::Place;
use std::f64::consts::TAU;
use std::sync::LazyLock;

const GUESSES: usize = 4000;
// Enough once most of them agree.
const SETTLED_GUESSES: usize = 1000;
const SETTLED: f64 = 0.9;
// In degrees, around the way the camera usually looks.
const USUAL_SPREAD: f64 = 9.0;
const ANY_WAY: f64 = 0.2;
const TRIES: usize = 8;
const HIGH_SPREAD: f64 = 0.02;
const LOOKS_FITTING: f64 = 0.8 * TILE;
const STRAY: f64 = 0.12;
const IN_WALL: f64 = 0.3;
const MISSING: f64 = 0.6;
// A light is well in sight up to there, in window heights from the middle.
const SIGHT: (f64, f64) = (0.7, 0.36);
// From the same place it sees the same again, which proves nothing new. Most of it counts by how far
// it walked, in window heights.
const LOOKS_A_SECOND: f64 = 1.0;
const LOOKS_A_HEIGHT: f64 = 28.0;
const DRIFTS: f64 = 0.5 * TILE;
const SLIPS_SEEN: f64 = 0.06;
const SLIPS_BLIND: f64 = 0.25;
const TURNS: f64 = 0.4;
const SAME_PLACE: f64 = 1.5 * TILE;
const ROUGHLY: f64 = 4.0 * TILE;
// How many guesses a second start over.
const FRESH: f64 = 0.16;
const FRESH_IF_POOR: f64 = 1.0;
const POOR_FIT: f64 = -1.2;
// In seconds.
const FIT_OVER: f64 = 2.0;
const SPEED: f64 = 5.8 * TILE;
const GIVE_OR_TAKE: f64 = 8.0 * TILE;
// Once it knows the way the camera looks, in degrees.
const KNOWN_SPREAD: f64 = 3.0;
const SURE_SHARE: f64 = 0.85;
const ENOUGH_IN_SIGHT: usize = 2;
const SURE_AFTER: f64 = 1.0;
// Only Huss turns the camera, so it still looks the same way long after the place is lost.
const FORGETS_AFTER: f64 = 8.0;
const SAME_WAY: f64 = 0.98;
const PROVEN: f64 = 8.0;
const MOST_PROVEN: f64 = 20.0;
const FORGETS_WAY_AFTER: f64 = 60.0;
const FEW_LEFT: f64 = 0.5;
// For the search through all places: how many ways it tries, and how much better than any other place
// the best one has to fit. In four live tests every place this clear was the right one.
const WAYS: usize = 120;
const CLEARLY: f64 = 3.0;
const POOR_THING: f64 = -1.5;
const SAME_VIEW: f64 = 0.95;
// In seconds.
const SEARCHES_EVERY: f64 = 0.3;

// How well a thing fits at every place of the mine, as a logarithm.
struct Fits(Vec<f32>);

impl Fits {
    const LOW: Spot = (-3.2, -2.0);
    const STEP: f64 = TILE / 4.0;
    const WIDE: usize = 500;
    const HIGH: usize = 480;

    fn new(kind: Kind) -> Self {
        let spots = (0..Self::WIDE * Self::HIGH).map(|at| {
            let (x, y) = (
                (at % Self::WIDE) as f64 + 0.5,
                (at / Self::WIDE) as f64 + 0.5,
            );
            let spot = (Self::LOW.0 + x * Self::STEP, Self::LOW.1 + y * Self::STEP);
            let gap = kind.nearest(spot).map_or(1.0, |one| one.0) / LOOKS_FITTING;
            (STRAY + (1.0 - STRAY) * (-gap * gap / 2.0).exp()).ln() as f32
        });
        Self(spots.collect())
    }

    fn at(&self, spot: Spot) -> f64 {
        let x = (spot.0 - Self::LOW.0) / Self::STEP;
        let y = (spot.1 - Self::LOW.1) / Self::STEP;
        if x < 0.0 || y < 0.0 || x >= Self::WIDE as f64 || y >= Self::HIGH as f64 {
            return STRAY.ln();
        }
        f64::from(self.0[y as usize * Self::WIDE + x as usize])
    }
}

static FITS: LazyLock<[Fits; 3]> =
    LazyLock::new(|| [Kind::Crystal, Kind::Light, Kind::Press].map(Fits::new));

#[derive(Clone, Copy)]
struct Guess {
    pose: Pose,
    weight: f64,
}

// Where it was sure to be, and how long ago. It can't have walked further than that allows.
#[derive(Clone, Copy)]
struct Anchor {
    pose: Pose,
    since: f64,
}

pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> Option<&'a T> {
        from.get((self.roll() * from.len() as f64) as usize)
    }

    fn around(&mut self, spread: f64) -> f64 {
        // Three rolls together are close enough to a bell curve.
        spread * 2.0 * (self.roll() + self.roll() + self.roll() - 1.5)
    }
}

// A light that should be well in sight there, but isn't.
fn is_missing(place: Place, seen: &[(Kind, Place)], side: f64) -> bool {
    place.0.abs() < side.min(SIGHT.0)
        && place.1.abs() < SIGHT.1
        && !seen
            .iter()
            .any(|&(kind, other)| kind == Kind::Light && apart(other, place) < 0.1)
}

fn is_near(one: Pose, other: Pose) -> bool {
    apart(one.at, other.at) < ROUGHLY && (one.yaw - other.yaw).cos() > SAME_VIEW
}

// The only place in the whole mine that explains this look, whatever it believed before.
fn only_place(mine: &Mine, seen: &[(Kind, Place)], side: f64) -> Option<Pose> {
    let least = POOR_THING * seen.len() as f64;
    let mut places: Vec<(f64, Pose)> = Vec::new();
    for way in 0..WAYS {
        let yaw = way as f64 * TAU / WAYS as f64;
        let from = Pose::level((0.0, 0.0), yaw);
        let offs: Vec<(Kind, Spot)> = seen
            .iter()
            .map(|&(kind, place)| (kind, from.spot(place)))
            .collect();
        for &(kind, off) in &offs {
            for spot in kind.known() {
                let at = (spot.0 - off.0, spot.1 - off.1);
                let fit = |&(kind, off): &(Kind, Spot)| {
                    FITS[kind as usize].at((at.0 + off.0, at.1 + off.1))
                };
                let fits: f64 = offs.iter().map(fit).sum();
                if fits > least && mine.is_open(at) {
                    let pose = Pose { at, ..from };
                    places.push((fits + missing_lights(pose, seen, side), pose));
                }
            }
        }
    }
    let best = *places
        .iter()
        .max_by(|one, other| one.0.total_cmp(&other.0))?;
    let others = places.iter().filter(|one| !is_near(one.1, best.1));
    let second = others.map(|one| one.0).fold(least, f64::max);
    (best.0 - second > CLEARLY).then_some(best.1)
}

fn missing_lights(pose: Pose, seen: &[(Kind, Place)], side: f64) -> f64 {
    let is_missed = |&light: &Spot| {
        apart(light, pose.at) < pose.high && is_missing(pose.place(light), seen, side)
    };
    MISSING.ln() * Kind::Light.known().filter(is_missed).count() as f64
}

// Follows many guesses of where the character is, and keeps the ones that fit what it sees.
pub struct Tracker {
    guesses: Vec<Guess>,
    dice: Dice,
    share: f64,
    has_seen: bool,
    fit: f64,
    sure_for: f64,
    proven: f64,
    anchor: Option<Anchor>,
    searched: f64,
    elsewhere: Option<Pose>,
    // How far to the side nothing covers the picture, in window heights.
    pub side: f64,
}

impl Tracker {
    pub fn new(mine: &Mine) -> Self {
        let mut tracker = Self {
            guesses: Vec::new(),
            dice: Dice::new(0x9E37_79B9_7F4A_7C15),
            share: 0.0,
            has_seen: false,
            fit: 0.0,
            sure_for: 0.0,
            proven: 0.0,
            anchor: None,
            searched: 0.0,
            elsewhere: None,
            side: f64::INFINITY,
        };
        let even = 1.0 / GUESSES as f64;
        for _ in 0..GUESSES {
            let pose = tracker.anywhere(mine, &[]);
            tracker.guesses.push(Guess { pose, weight: even });
        }
        tracker
    }

    // Somewhere that explains one of the things in sight, if there are any.
    fn anywhere(&mut self, mine: &Mine, seen: &[(Kind, Place)]) -> Pose {
        let usual = Pose::usual();
        let mut pose = Pose {
            at: (0.0, 0.0),
            yaw: usual.yaw + self.dice.around(USUAL_SPREAD.to_radians()),
            high: usual.high * (1.0 + self.dice.around(HIGH_SPREAD)),
        };
        let anchor = self.anchor;
        if let Some(anchor) = anchor {
            pose.yaw = anchor.pose.yaw + self.dice.around(KNOWN_SPREAD.to_radians());
        } else if self.dice.roll() < ANY_WAY {
            pose.yaw = self.dice.roll() * TAU;
        }
        let is_in_reach = |at: Spot| {
            anchor.is_none_or(|one| apart(at, one.pose.at) < GIVE_OR_TAKE + one.since * SPEED)
        };
        for _ in 0..TRIES {
            let Some(&(kind, place)) = self.dice.pick(seen) else {
                break;
            };
            let known: Vec<Spot> = kind.known().collect();
            let spot = *self.dice.pick(&known).unwrap_or(&(0.0, 0.0));
            let off = pose.spot(place);
            let at = (
                spot.0 - off.0 + self.dice.around(DRIFTS),
                spot.1 - off.1 + self.dice.around(DRIFTS),
            );
            if mine.is_open(at) && is_in_reach(at) {
                return Pose { at, ..pose };
            }
        }
        for _ in 0..TRIES {
            pose.at = mine.open_spot(self.dice.roll(), self.dice.roll());
            if is_in_reach(pose.at) {
                return pose;
            }
        }
        pose.at = anchor.map_or(pose.at, |one| one.pose.at);
        pose
    }

    // The camera turned by so many degrees, or nearly.
    pub fn turned(&mut self, degrees: f64) {
        for guess in &mut self.guesses {
            guess.pose.yaw += (degrees + self.dice.around(3.0)).to_radians();
        }
        if let Some(anchor) = &mut self.anchor {
            anchor.pose.yaw += degrees.to_radians();
        }
    }

    // It just walked in from the tunnel.
    pub fn came_in(&mut self) {
        self.has_seen = true;
        if let Some(anchor) = &mut self.anchor {
            anchor.pose.at = ENTRANCE;
            anchor.since = 0.0;
        }
        for guess in &mut self.guesses {
            guess.pose.at = (
                ENTRANCE.0 + self.dice.around(1.5 * TILE),
                ENTRANCE.1 + self.dice.around(1.5 * TILE),
            );
        }
    }

    fn set_anchor(&mut self, seen: usize, seconds: f64) {
        let is_sure = self.share > SURE_SHARE && self.fits();
        if !is_sure {
            self.sure_for = 0.0;
        } else if seen >= ENOUGH_IN_SIGHT {
            self.sure_for += seconds;
        }
        let kept = self.anchor;
        if self.sure_for > SURE_AFTER {
            let pose = self.best().0;
            let is_same_way = kept.is_none_or(|one| (one.pose.yaw - pose.yaw).cos() > SAME_WAY);
            if !is_same_way {
                self.proven = 0.0;
            } else if seen > ENOUGH_IN_SIGHT {
                self.proven = (self.proven + seconds).min(MOST_PROVEN);
            }
            self.anchor = Some(Anchor { pose, since: 0.0 });
        } else if let Some(anchor) = &mut self.anchor {
            anchor.since += seconds;
            if seen > ENOUGH_IN_SIGHT {
                self.proven -= 1.0 * seconds;
            }
            let is_proven = self.proven > PROVEN;
            let keeps_for = if is_proven {
                FORGETS_WAY_AFTER
            } else {
                FORGETS_AFTER
            };
            if anchor.since > keeps_for {
                self.anchor = None;
                self.proven = 0.0;
            }
        }
    }

    pub fn step(&mut self, mine: &Mine, seen: &[(Kind, Place)], walked: Place, seconds: f64) {
        self.set_anchor(seen.len(), seconds);
        let far = walked.0.hypot(walked.1);
        if !self.has_seen && !seen.is_empty() {
            self.has_seen = true;
            for at in 0..self.guesses.len() {
                self.guesses[at].pose = self.anywhere(mine, seen);
            }
        }
        let slips = if seen.is_empty() {
            SLIPS_BLIND
        } else {
            SLIPS_SEEN
        };
        let drift = DRIFTS * seconds.sqrt() + slips * far;
        let count = (seconds * LOOKS_A_SECOND + far * LOOKS_A_HEIGHT).min(1.0);
        let mut fit = 0.0;
        for guess in &mut self.guesses {
            let pose = &mut guess.pose;
            pose.at = pose.spot(walked);
            pose.at.0 += self.dice.around(drift);
            pose.at.1 += self.dice.around(drift);
            pose.yaw += self.dice.around((TURNS * seconds.sqrt()).to_radians());
            let mut fits = if mine.is_wall(pose.at) {
                IN_WALL.ln()
            } else {
                0.0
            };
            for &(kind, place) in seen {
                let one = FITS[kind as usize].at(pose.spot(place));
                fit += guess.weight * one / seen.len() as f64;
                fits += one;
            }
            if !seen.is_empty() {
                fits += missing_lights(*pose, seen, self.side);
            }
            guess.weight *= (fits * count).exp();
        }
        if !seen.is_empty() {
            self.fit += (fit - self.fit) * (seconds / FIT_OVER).min(1.0);
        }
        self.even_out(mine, seen, seconds);
        self.search(mine, seen, seconds);
    }

    // Guesses can settle on a wrong place that fits for a moment, and never leave it again.
    fn search(&mut self, mine: &Mine, seen: &[(Kind, Place)], seconds: f64) {
        self.searched += seconds;
        let is_lost = self.share < SURE_SHARE || !self.fits();
        if seen.is_empty() || !is_lost && self.searched < SEARCHES_EVERY {
            return;
        }
        self.searched = 0.0;
        let Some(pose) = only_place(mine, seen, self.side) else {
            return;
        };
        if is_near(pose, self.best().0) {
            self.elsewhere = None;
        } else if is_lost || self.elsewhere.is_some_and(|one| is_near(one, pose)) {
            self.start_at(pose);
        } else {
            self.elsewhere = Some(pose);
        }
    }

    fn start_at(&mut self, pose: Pose) {
        let even = 1.0 / GUESSES as f64;
        self.guesses.clear();
        for _ in 0..GUESSES {
            let at = (
                pose.at.0 + self.dice.around(DRIFTS),
                pose.at.1 + self.dice.around(DRIFTS),
            );
            let yaw = pose.yaw + self.dice.around(KNOWN_SPREAD.to_radians());
            let high = pose.high * (1.0 + self.dice.around(HIGH_SPREAD));
            self.guesses.push(Guess {
                pose: Pose { at, yaw, high },
                weight: even,
            });
        }
        self.anchor = Some(Anchor { pose, since: 0.0 });
        self.elsewhere = None;
        self.proven = 0.0;
        self.sure_for = 0.0;
        self.fit = 0.0;
    }

    fn even_out(&mut self, mine: &Mine, seen: &[(Kind, Place)], seconds: f64) {
        let all: f64 = self.guesses.iter().map(|one| one.weight).sum();
        for guess in &mut self.guesses {
            guess.weight /= all;
        }
        let squares: f64 = self.guesses.iter().map(|one| one.weight * one.weight).sum();
        let count = if self.share > SETTLED {
            SETTLED_GUESSES
        } else {
            GUESSES
        };
        let before = self.guesses.len();
        if 1.0 / squares > FEW_LEFT * before as f64 && count == before {
            return;
        }
        let even = 1.0 / count as f64;
        let mut next = Vec::with_capacity(count);
        let mut upto = 0.0;
        let mut at = 0;
        let start = self.dice.roll() * even;
        for number in 0..count {
            let wanted = start + number as f64 * even;
            while upto + self.guesses[at].weight < wanted && at + 1 < before {
                upto += self.guesses[at].weight;
                at += 1;
            }
            next.push(Guess {
                weight: even,
                ..self.guesses[at]
            });
        }
        let fresh = if self.fits() { FRESH } else { FRESH_IF_POOR };
        let fresh = (fresh * count as f64 * seconds.min(1.0)) as usize;
        for _ in 0..fresh.min(count / 4) {
            let place = (self.dice.roll() * count as f64) as usize;
            let pose = self.anywhere(mine, seen);
            next[place.min(count - 1)].pose = pose;
        }
        self.guesses = next;
    }

    // Whether most of what it saw lately is where it should be.
    pub fn fits(&self) -> bool {
        self.fit > POOR_FIT
    }

    // Where most of the guesses are, and what share of them.
    pub fn best(&mut self) -> (Pose, f64) {
        let (pose, share) = self.most_within(SAME_PLACE);
        self.share = share;
        (pose, share)
    }

    // While it sees nothing its guesses spread, but it still roughly knows where it is.
    pub fn roughly(&self) -> (Pose, f64) {
        self.most_within(ROUGHLY)
    }

    fn most_within(&self, far: f64) -> (Pose, f64) {
        let step = self.guesses.len() / 40;
        let near = |middle: Pose| {
            self.guesses.iter().filter(move |one| {
                apart(one.pose.at, middle.at) < far && (one.pose.yaw - middle.yaw).cos() > 0.95
            })
        };
        let share = |middle: Pose| near(middle).map(|one| one.weight).sum::<f64>();
        let (middle, share) = self
            .guesses
            .iter()
            .step_by(step)
            .map(|one| (one.pose, share(one.pose)))
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .unwrap_or((Pose::usual(), 0.0));
        let mut pose = Pose {
            at: (0.0, 0.0),
            yaw: 0.0,
            high: 0.0,
        };
        let (mut sine, mut cosine) = (0.0, 0.0);
        for one in near(middle) {
            let part = one.weight / share;
            pose.at.0 += one.pose.at.0 * part;
            pose.at.1 += one.pose.at.1 * part;
            pose.high += one.pose.high * part;
            sine += one.pose.yaw.sin() * part;
            cosine += one.pose.yaw.cos() * part;
        }
        pose.yaw = sine.atan2(cosine);
        (pose, share)
    }
}
