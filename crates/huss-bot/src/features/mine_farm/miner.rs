// The choice of the next crystal, and walking on while one still burns, follow the Snipe For Animals Macro
// by Jackappleteam, https://github.com/jackappleteam/snipe-for-animals-macro, under the GPL-3.0 in LICENSE
// beside this file.
use super::map::{
    CRYSTALS, Field, HARD_TO_SEE, LIGHTS, Mine, PRESS, PRESS_MIDDLE, Spot, TILE, along, apart,
};
use super::place::{Kind, Pose};
use super::tracker::Tracker;
use crate::actions::walk::{HeldBy, Pathfinder, Place, Walked, Way, moved};
use std::collections::VecDeque;
use std::f64::consts::PI;

// In tiles a second.
const SPEED: f64 = 5.8;
// In window heights.
const TILE_IN_PICTURE: f64 = 0.0466;
// To the middle of a crystal. The flame melts it equally fast from up to 10.3 tiles, and not at all from 10.6.
const REACH: f64 = 9.9 * TILE;
const STANDS_WITHIN: f64 = 9.5 * TILE;
const TOO_CLOSE: f64 = 1.5 * TILE;
const PRESS_FRONT: f64 = 1.3 * TILE;
const PRESS_AREA: f64 = 6.0 * TILE;
// The pointer never goes on the buttons at the sides, at the top or at the bottom.
const AIM_SIDE: f64 = 0.62;
const AIM_TOP: f64 = -0.42;
const AIM_BOTTOM: f64 = 0.33;
// A wall that close behind the character pushes the camera in, and then it sees nothing.
const STANDS_INSIDE: f64 = 0.06;
const STARTS_INSIDE: f64 = 0.03;
const STARTS_CLEAR: f64 = 1.15;
const CLEAR_AT_GOAL: f64 = 0.75;
// The pointer takes a moment to get there.
const POINTER_ARRIVES: f64 = 0.5;
const CAMERA_ROOM: [f64; 3] = [1.0 * TILE, 2.0 * TILE, 3.0 * TILE];
const IN_THE_DARK: u32 = 4;
const NO_LIGHT_IN_SIGHT: u32 = 3;
const LIGHT_IN_SIGHT: (f64, f64) = (0.72, 0.4);
const SEEN_BEFORE_TURNING: usize = 3;
const SAME_CRYSTAL: f64 = 2.0 * TILE;
const NEAR_CRYSTAL: f64 = 3.0 * TILE;
const LOOKS_GONE: u32 = 4;
// Only its own flame melts them, and the model misses some for a while.
const LOOKS_LOST: u32 = 30;
const CLEAR_ROOM: f64 = 1.2;
const MELTS_IN: f64 = 1.8;
// While the flame is on it, a crystal loses at least this share of its whole size in that time.
const SHRINKS: f64 = 0.07;
const NO_SHRINKING: f64 = 0.5;
const BURNS_UNSEEN: f64 = 2.1;
const SURE_WITHOUT_SEEING: f64 = 0.7;
const LONGEST_BURN: f64 = 3.0;
const UNSEEN_FOR: f64 = 0.17;
// From the picture to the pointer. Until then the character has walked on.
const POINTER_LATE: f64 = 0.13;
const BAD_SPOT: f64 = 2.5 * TILE;
const FLIES_FOR: f64 = 4.2;
const A_CRYSTAL: f64 = 1.0 / 30.0;
// The press pays for every liter, so the last few aren't worth a walk.
const ENOUGH: f64 = 0.955;
const WORTH_IT: f64 = 0.35;
const TURNS_FOR: f64 = 0.4;
// What it costs when the tank isn't full after a whole round, for each crystal, in seconds.
const MISSING_COSTS: f64 = 8.0;
const ROUNDS_TRIED: usize = 2;
const STAYS_WITH_IT: f64 = 0.3;
const SHORTER: f64 = 0.05;
const CLOSER: f64 = 5.0;
const STEP_AHEAD: f64 = 1.2 * TILE;
// From the key to the picture that shows it. On a busy computer it takes even longer.
const KEYS_LATE: f64 = 0.15;
const HIT_AGAIN: f64 = 1.5;
const SHUT_FOR: f64 = 45.0;
const STUCK_AFTER: f64 = 1.6;
const STUCK_WITHIN: f64 = 1.0 * TILE;
const CAUGHT_WITHIN: f64 = 2.0 * TILE;
const CAUGHT_FOR: f64 = 5.0;
const SHAKES_FOR: f64 = 0.5;
const ALL_WAYS: [Way; 8] = [
    (1, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
];
const WAITS_AT_GOAL: f64 = 0.7;
const TRIES_AGAIN: f64 = 6.0;
const WANDERS_FOR: f64 = 2.0;
// In tiles.
const COMES_CLOSER: f64 = 1.0;
const GIVES_UP_AFTER: f64 = 4.0;
const SKIPS_FOR: f64 = 45.0;
// Then it tries it from another side.
const FIRST_MISS: f64 = 0.3;
const BLIND_AFTER: f64 = 0.4;
const LIGHT_COUNTS: f64 = 3.0;
const BLIND_AFTER_KNOWN: f64 = 1.0;
const BLIND_AFTER_IN_THE_OPEN: f64 = 3.0;
const TRIES_A_WAY_FOR: f64 = 1.5;
const JUMPS_IN_THE_DARK: f64 = 6.0;
const OUT_OF_THE_DARK: [Way; 4] = [(1, -1), (-1, -1), (0, -1), (1, 0)];
const TURNS_FROM: f64 = 7.0;
// Nobody turns the camera while it plays, so less than that is a mistake.
const TURNS_AGAIN_FROM: f64 = 20.0;
const SURE: f64 = 0.8;
const SURE_BEFORE_TURNING: f64 = 1.5;
const ROUGHLY_THERE: f64 = 0.4;
const KNOWS_PLACE: f64 = 0.5;
const KEEPS_PLACE: f64 = 0.25;
const WANDERS_AHEAD: f64 = 8.0;
const LONGEST_SCENE: f64 = 9.0;
const SCENE_STARTS: f64 = 0.6;
const SAME_PLACE: f64 = 0.02;
// It slides on after it pressed. In 23 real scenes nothing looked this similar before 3 s.
const SLID_ON: f64 = 0.06;
const SLIDES_UNTIL: f64 = 2.5;
// The flame takes a crystal down to this share of its size, evenly and in so many seconds. Then it breaks.
const BREAKS_AT: f64 = 0.42;
const WHOLE_MELTS_IN: f64 = 3.0;

// How far from the middle no button covers the picture, in window heights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Free {
    pub side: f64,
    pub top: f64,
}

impl Free {
    const USUAL: Self = Self {
        side: f64::INFINITY,
        top: f64::NEG_INFINITY,
    };

    pub fn holds(self, place: Place, edge: f64) -> bool {
        let (side, top) = (self.side.min(AIM_SIDE), self.top.max(AIM_TOP));
        place.0.abs() < side - edge && (top + edge..AIM_BOTTOM - edge).contains(&place.1)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Crystal {
    pub middle: Place,
    pub size: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Look {
    pub crystals: Vec<Crystal>,
    pub lights: Vec<Place>,
    pub press: Option<Place>,
    // From 0 to 1.
    pub tank: f64,
    pub can_collect: bool,
    // The mine closes so soon that this press is the last one.
    pub is_closing: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Act {
    pub way: Way,
    pub jumps: bool,
    pub burns: Option<Place>,
    pub collects: bool,
    // By how many degrees to the right.
    pub turns: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum There {
    Unknown,
    Yes,
    Gone(f64),
}

struct Known {
    there: There,
    seen_at: f64,
    // How big it is before it melts.
    whole: f64,
    looks_gone: u32,
    // When it last looked and the crystal wasn't there.
    empty_at: f64,
    skip_until: f64,
    misses: u32,
    bad: Vec<Spot>,
    field: Field,
}

struct Burn {
    known: Option<usize>,
    at: Spot,
    place: Place,
    since: f64,
    // When it saw it, and how big.
    sizes: Vec<(f64, f64)>,
    whole: f64,
    seen_at: f64,
}

impl Burn {
    // The middle one of a few looks up to then, because a firework can cover half of it.
    fn size_at(&self, time: f64) -> Option<f64> {
        let end = self.sizes.partition_point(|one| one.0 <= time);
        let last = &self.sizes[end.saturating_sub(5)..end];
        let mut sizes: Vec<f64> = last.iter().map(|one| one.1).collect();
        sizes.sort_by(f64::total_cmp);
        sizes.get(sizes.len() / 2).copied()
    }

    fn is_melting(&self) -> bool {
        let before = self.size_at(self.seen_at - NO_SHRINKING);
        let sizes = before.zip(self.size_at(self.seen_at));
        sizes.is_none_or(|(before, now)| before - now > SHRINKS * self.whole)
    }
}

pub struct Miner {
    mine: Mine,
    pose: Option<Pose>,
    tracker: Tracker,
    share: f64,
    sure_for: f64,
    is_straight: bool,
    crystals: Vec<Known>,
    press: Field,
    // The size of the way from one crystal to where the flame gets the next one.
    between: Vec<Vec<f64>>,
    to_press: Vec<f64>,
    // What a step costs on every square.
    costs: Vec<u32>,
    made_for: (u32, i32),
    free: Free,
    path: Pathfinder,
    // The ways it held, and since when.
    held: VecDeque<(f64, Way)>,
    now: f64,
    last: Look,
    way: Way,
    burn: Option<Burn>,
    goal: Option<usize>,
    // The goal, how close it came to it and when.
    closest: Option<(usize, f64, f64)>,
    thought_at: f64,
    flying: Vec<f64>,
    goes_to_press: bool,
    blind_for: f64,
    hit_at: f64,
    stood: (Spot, f64),
    at_goal_since: Option<f64>,
    missed_at: f64,
    pressed_at: Option<f64>,
    wanders_until: f64,
    wanders: u32,
    // The order in which it wants to melt them.
    plan: Vec<usize>,
    // Where it got caught, how often in a row, and when last.
    caught: (Spot, usize, f64),
    shakes: (Way, f64),
}

// What share of them is back after so many seconds, from 243 of them in our recordings.
const GROWS_BACK: [(f64, f64); 12] = [
    (45.0, 0.00),
    (50.0, 0.12),
    (55.0, 0.26),
    (60.0, 0.33),
    (65.0, 0.43),
    (70.0, 0.53),
    (75.0, 0.59),
    (80.0, 0.71),
    (85.0, 0.82),
    (90.0, 0.89),
    (100.0, 0.96),
    (110.0, 0.98),
];

fn regrown(seconds: f64) -> f64 {
    let ends = GROWS_BACK.windows(2).find(|ends| seconds < ends[1].0);
    ends.map_or(0.98, |ends| {
        let (from, to) = (ends[0], ends[1]);
        let share = (seconds - from.0).max(0.0) / (to.0 - from.0);
        from.1 + (to.1 - from.1) * share
    })
}

fn seen_things(look: &Look) -> Vec<(Kind, Place)> {
    let crystals = look.crystals.iter().map(|one| (Kind::Crystal, one.middle));
    let lights = look.lights.iter().map(|&place| (Kind::Light, place));
    let press = look.press.iter().map(|&place| (Kind::Press, place));
    crystals.chain(lights).chain(press).collect()
}

fn is_dark(mine: &Mine, at: Spot, yaw: f64) -> bool {
    CAMERA_ROOM
        .iter()
        .any(|&far| mine.is_wall(along(at, yaw + PI, far)))
}

impl Miner {
    pub fn new() -> Self {
        let mine = Mine::new();
        let known = |_| Known {
            there: There::Unknown,
            seen_at: f64::NEG_INFINITY,
            whole: 0.0,
            looks_gone: 0,
            empty_at: 0.0,
            skip_until: 0.0,
            misses: 0,
            bad: Vec::new(),
            field: mine.field(&[], |_| 1),
        };
        Self {
            pose: None,
            tracker: Tracker::new(&mine),
            share: 0.0,
            sure_for: 0.0,
            is_straight: false,
            crystals: (0..CRYSTALS.len()).map(known).collect(),
            press: mine.field(&[], |_| 1),
            between: Vec::new(),
            to_press: Vec::new(),
            costs: vec![1; mine.count()],
            made_for: (u32::MAX, 0),
            free: Free::USUAL,
            path: Pathfinder::default(),
            held: VecDeque::new(),
            now: 0.0,
            last: Look::default(),
            way: (0, 0),
            burn: None,
            goal: None,
            closest: None,
            thought_at: f64::NEG_INFINITY,
            flying: Vec::new(),
            goes_to_press: false,
            blind_for: 0.0,
            hit_at: f64::NEG_INFINITY,
            stood: ((0.0, 0.0), 0.0),
            at_goal_since: None,
            missed_at: f64::NEG_INFINITY,
            pressed_at: None,
            wanders_until: 0.0,
            wanders: 0,
            plan: (0..CRYSTALS.len()).collect(),
            caught: ((0.0, 0.0), 0, f64::NEG_INFINITY),
            shakes: ((0, 0), f64::NEG_INFINITY),
            mine,
        }
    }

    // Everywhere the flame gets to a crystal from, with the crystal well inside the picture and the camera
    // out of the walls.
    fn field_to(&self, number: usize, yaw: f64) -> Field {
        let crystal = CRYSTALS[number];
        let known = &self.crystals[number];
        let view = |at: Spot| Pose {
            at,
            ..self.pose.unwrap_or_else(|| Pose::level(at, yaw))
        };
        // Better a few spots than a crystal that it never gets to.
        let goals = [(CLEAR_ROOM, 4), (1.0, 4), (STARTS_CLEAR, 1)]
            .into_iter()
            .find_map(|(room, least)| {
                let goals: Vec<Spot> = self
                    .mine
                    .squares_around(crystal, STANDS_WITHIN)
                    .filter(|&at| {
                        apart(at, crystal) > TOO_CLOSE
                            && !self.mine.is_tight(at)
                            && !is_dark(&self.mine, at, yaw)
                            && self.mine.is_clear(at, crystal, room)
                            && self.free.holds(view(at).place(crystal), STANDS_INSIDE)
                            && known.bad.iter().all(|&bad| apart(bad, at) > BAD_SPOT)
                    })
                    .collect();
                (goals.len() >= least).then_some(goals)
            })
            .unwrap_or_default();
        self.way_field(&goals)
    }

    fn way_field(&self, goals: &[Spot]) -> Field {
        self.mine
            .field(goals, |at| self.costs[self.mine.square(at)])
    }

    // With no light in the picture it soon doesn't know where it is.
    fn cost(&self, at: Spot, yaw: f64) -> u32 {
        let pose = Pose {
            at,
            ..self.pose.unwrap_or_else(|| Pose::level(at, yaw))
        };
        let is_lit = || {
            LIGHTS.iter().any(|&light| {
                let place = pose.place(light);
                place.0.abs() < LIGHT_IN_SIGHT.0.min(self.free.side)
                    && place.1.abs() < LIGHT_IN_SIGHT.1
            })
        };
        if is_dark(&self.mine, at, yaw) {
            IN_THE_DARK
        } else if !is_lit() {
            NO_LIGHT_IN_SIGHT
        } else {
            1
        }
    }

    fn make_fields(&mut self, yaw: f64) {
        let made_for = (self.mine.changes, (yaw.to_degrees() / 10.0).round() as i32);
        if made_for == self.made_for {
            return;
        }
        self.made_for = made_for;
        let squares = (0..self.mine.count()).map(|square| self.mine.middle(square));
        self.costs = squares.map(|at| self.cost(at, yaw)).collect();
        for number in 0..self.crystals.len() {
            self.crystals[number].field = self.field_to(number, yaw);
        }
        let front: Vec<Spot> = self.mine.squares_around(PRESS, PRESS_FRONT).collect();
        self.press = self.way_field(&front);
        let to_press = |&from: &Spot| self.mine.left(&self.press, from).unwrap_or(f64::INFINITY);
        self.to_press = CRYSTALS.iter().map(to_press).collect();
        let left = |from: Spot, known: &Known| self.mine.left(&known.field, from);
        self.between = CRYSTALS
            .iter()
            .map(|&from| {
                self.crystals
                    .iter()
                    .map(|known| left(from, known).unwrap_or(f64::INFINITY))
                    .collect()
            })
            .collect();
    }

    // The picture shows what the keys did a moment ago.
    fn way_in_picture(&mut self) -> Way {
        let then = self.now - KEYS_LATE;
        while self.held.get(1).is_some_and(|next| next.0 <= then) {
            self.held.pop_front();
        }
        let held = self.held.front().filter(|held| held.0 <= then);
        held.map_or((0, 0), |held| held.1)
    }

    // How far it walked is what the things it sees moved. With nothing in sight it goes by its keys.
    fn walked(&self, look: &Look, way: Way, seconds: f64) -> Place {
        let middles = |look: &Look| {
            look.crystals
                .iter()
                .map(|one| one.middle)
                .collect::<Vec<_>>()
        };
        let kinds = [
            (middles(&self.last), middles(look)),
            (self.last.lights.clone(), look.lights.clone()),
            (
                self.last.press.into_iter().collect(),
                look.press.into_iter().collect(),
            ),
        ];
        if kinds
            .iter()
            .any(|(before, after)| !before.is_empty() && !after.is_empty())
        {
            return moved(&kinds);
        }
        let (across, down) = (f64::from(way.0), f64::from(way.1));
        let far = SPEED * TILE * seconds / across.hypot(down).max(1.0);
        let pose = self.pose.unwrap_or_else(|| Pose::level((0.0, 0.0), 0.0));
        let ahead =
            Pose { yaw: 0.0, ..pose }.place((pose.at.0 + across * far, pose.at.1 - down * far));
        (ahead.0, ahead.1)
    }

    fn find_place(&mut self, look: &Look, walked: Place, seconds: f64) {
        let seen = seen_things(look);
        // One look with something in it doesn't end the dark.
        self.blind_for = if seen.is_empty() {
            self.blind_for + seconds
        } else {
            (self.blind_for - LIGHT_COUNTS * seconds).max(0.0)
        };
        self.tracker.step(&self.mine, &seen, walked, seconds);
        let (pose, share) = self.tracker.best();
        self.share = share;
        if share < SURE || !self.tracker.fits() {
            self.sure_for = 0.0;
        } else if !seen.is_empty() {
            self.sure_for += seconds;
        }
        let least = if self.pose.is_some() {
            KEEPS_PLACE
        } else {
            KNOWS_PLACE
        };
        let pose = if share >= least {
            pose
        } else {
            let (pose, share) = self.tracker.roughly();
            if self.pose.is_none() || share < ROUGHLY_THERE {
                self.pose = None;
                return;
            }
            pose
        };
        if self.pose.is_none() {
            self.made_for = (u32::MAX, 0);
        }
        self.pose = Some(pose);
    }

    fn see_crystals(&mut self, look: &Look, pose: Pose) {
        let burning = self.burn.as_ref().and_then(|burn| burn.known);
        // On the open floor nothing in sight means that nothing is there. Beside a wall it means nothing.
        let sees_nothing = look.lights.is_empty()
            && look.crystals.is_empty()
            && (self.share < SURE || is_dark(&self.mine, pose.at, pose.yaw));
        let free = self.free;
        for (number, known) in self.crystals.iter_mut().enumerate() {
            let place = pose.place(CRYSTALS[number]);
            if !free.holds(place, 0.0) || burning == Some(number) {
                continue;
            }
            let nearest = look
                .crystals
                .iter()
                .map(|one| apart(pose.spot(one.middle), CRYSTALS[number]))
                .fold(f64::INFINITY, f64::min);
            if nearest < SAME_CRYSTAL {
                known.looks_gone = 0;
                known.seen_at = self.now;
                known.there = There::Yes;
                continue;
            }
            // Smoke and the flame hide what is behind them.
            let is_hidden = self
                .burn
                .as_ref()
                .is_some_and(|burn| (burn.place.0 - place.0).hypot(burn.place.1 - place.1) < 0.15);
            // Its own place can be a bit off for a moment.
            let is_beside = nearest < NEAR_CRYSTAL;
            if is_hidden || is_beside || sees_nothing || HARD_TO_SEE.contains(&number) {
                continue;
            }
            known.looks_gone += 1;
            if known.looks_gone >= LOOKS_GONE {
                known.empty_at = self.now;
            }
            if known.looks_gone >= LOOKS_LOST && !matches!(known.there, There::Gone(_)) {
                known.there = There::Gone(self.now - 20.0);
            }
        }
    }

    // How likely a crystal is there in so many seconds.
    fn chance(&self, number: usize, seconds: f64) -> f64 {
        let known = &self.crystals[number];
        let chance = match known.there {
            _ if known.skip_until > self.now + seconds => 0.0,
            There::Yes => 1.0,
            There::Unknown => 0.8,
            There::Gone(since) => {
                let empty = regrown(known.empty_at.max(since) - since);
                ((regrown(self.now - since + seconds) - empty) / (1.0 - empty)).max(0.0)
            }
        };
        if HARD_TO_SEE.contains(&number) && chance < SURE_WITHOUT_SEEING {
            return 0.0;
        }
        chance
    }

    fn needed(&self) -> f64 {
        ((ENOUGH - self.last.tank) / A_CRYSTAL - self.flying.len() as f64).max(1.0)
    }

    // How long it takes to fill the tank in this order and to get to the press. The walks from here are in seconds.
    fn time_for(&self, order: &[usize], from_here: &[f64]) -> f64 {
        let needed = self.needed();
        let mut last: Option<usize> = None;
        let (mut time, mut melts) = (0.0, 0.0);
        for &next in order {
            if melts >= needed {
                break;
            }
            let walk = last.map_or(from_here[next], |last| self.between[last][next] / SPEED);
            let chance = self.chance(next, time + walk);
            if !walk.is_finite() || chance < WORTH_IT {
                continue;
            }
            // While one melts, it already walks to the next.
            let melting = if last.is_some() {
                (walk + TURNS_FOR).max(MELTS_IN)
            } else {
                walk + MELTS_IN
            };
            time += melting * chance + walk * (1.0 - chance);
            melts += chance;
            last = Some(next);
        }
        let to_press = last.map_or(0.0, |last| self.to_press[last] / SPEED);
        time + to_press.max(FLIES_FOR) + (needed - melts).max(0.0) * MISSING_COSTS
    }

    // Shortens the order it had, and the best ones that go round as the table does.
    fn choose(&mut self, pose: Pose) {
        self.thought_at = self.now;
        let burning = self.burn.as_ref().and_then(|burn| burn.known);
        let walk = |(number, known): (usize, &Known)| {
            let left = self.mine.left(&known.field, pose.at);
            let left = left.filter(|_| burning != Some(number));
            left.map_or(f64::INFINITY, |left| left / SPEED)
        };
        let from_here: Vec<f64> = self.crystals.iter().enumerate().map(walk).collect();
        let cost = |order: &[usize]| self.time_for(order, &from_here);
        let count = CRYSTALS.len();
        let round = |(first, step): (usize, usize)| -> Vec<usize> {
            (0..count).map(|at| (first + at * step) % count).collect()
        };
        let mut starts: Vec<(f64, Vec<usize>)> = (0..count)
            .flat_map(|first| [(first, 1), (first, count - 1)])
            .map(round)
            .map(|order| (cost(&order), order))
            .collect();
        starts.sort_by(|one, other| one.0.total_cmp(&other.0));
        starts.truncate(ROUNDS_TRIED);
        starts.push((cost(&self.plan) - STAYS_WITH_IT, self.plan.clone()));
        let shorter = starts
            .into_iter()
            .map(|(time, order)| shorten(order, time, cost));
        let Some((_, plan)) = shorter.min_by(|one, other| one.0.total_cmp(&other.0)) else {
            return;
        };
        let is_there = |&&number: &&usize| {
            from_here[number].is_finite() && self.chance(number, from_here[number]) >= WORTH_IT
        };
        self.goal = plan.iter().find(is_there).copied();
        self.plan = plan;
    }

    fn start_burning(&mut self, look: &Look, pose: Option<Pose>) {
        let mut best: Option<(f64, Burn)> = None;
        for one in &look.crystals {
            let view = pose.unwrap_or_else(|| Pose::level((0.0, 0.0), 0.0));
            let at = view.spot(one.middle);
            let known = pose.and_then(|_| {
                (0..CRYSTALS.len()).find(|&number| apart(CRYSTALS[number], at) < SAME_CRYSTAL)
            });
            let far = apart(known.map_or(at, |number| CRYSTALS[number]), view.at);
            if far > REACH || !self.free.holds(one.middle, STARTS_INSIDE) {
                continue;
            }
            let is_goal = known.is_some() && known == self.goal;
            // Without a place on the table, everything in reach is worth a try.
            if pose.is_some() {
                let Some(number) = known else { continue };
                let crystal = &self.crystals[number];
                let room = if is_goal && self.way == (0, 0) {
                    CLEAR_AT_GOAL
                } else {
                    STARTS_CLEAR
                };
                if crystal.skip_until > self.now
                    || crystal
                        .bad
                        .iter()
                        .any(|&bad| apart(bad, view.at) < BAD_SPOT)
                    || !self.mine.is_clear(view.at, CRYSTALS[number], room)
                {
                    continue;
                }
            }
            let cost = far / TILE - if is_goal { 3.0 } else { 0.0 };
            if best.as_ref().is_none_or(|other| cost < other.0) {
                best = Some((
                    cost,
                    Burn {
                        known,
                        at,
                        place: one.middle,
                        since: self.now,
                        sizes: vec![(self.now, one.size)],
                        whole: known.map_or(0.0, |number| self.crystals[number].whole),
                        seen_at: self.now,
                    },
                ));
            }
        }
        self.burn = best
            .map(|one| one.1)
            .or_else(|| pose.and_then(|pose| self.burn_unseen(pose)));
    }

    // The table says that it stands there, and the model is known to miss it.
    fn burn_unseen(&self, pose: Pose) -> Option<Burn> {
        let number = self.goal.filter(|goal| HARD_TO_SEE.contains(goal))?;
        let (at, crystal) = (CRYSTALS[number], &self.crystals[number]);
        let place = pose.place(at);
        let is_in_reach = apart(at, pose.at) < STANDS_WITHIN
            && self.free.holds(place, STARTS_INSIDE)
            && self.mine.is_clear(pose.at, at, STARTS_CLEAR);
        let is_bad = crystal
            .bad
            .iter()
            .any(|&bad| apart(bad, pose.at) < BAD_SPOT);
        if !is_in_reach || is_bad || self.share < SURE || self.chance(number, 0.0) <= 0.0 {
            return None;
        }
        Some(Burn {
            known: Some(number),
            at,
            place,
            since: self.now,
            sizes: Vec::new(),
            whole: crystal.whole,
            seen_at: self.now,
        })
    }

    fn keep_burning(&mut self, look: &Look, walked: Place) {
        let Some(burn) = &mut self.burn else { return };
        burn.place = (burn.place.0 - walked.0, burn.place.1 - walked.1);
        // When the camera jumps, it is somewhere else in the picture at once.
        let expected = self
            .pose
            .filter(|_| burn.known.is_some())
            .map(|pose| pose.place(burn.at));
        if let (true, Some(place)) = (burn.sizes.is_empty(), expected) {
            burn.place = place;
        }
        let places = [Some(burn.place), expected];
        let away = |one: &Crystal| {
            let places = places.iter().flatten();
            let far = places.map(|at| (one.middle.0 - at.0).hypot(one.middle.1 - at.1));
            far.fold(f64::INFINITY, f64::min)
        };
        let seen = look
            .crystals
            .iter()
            .min_by(|one, other| away(one).total_cmp(&away(other)))
            .filter(|one| away(one) < 0.07);
        if let Some(one) = seen {
            burn.place = one.middle;
            burn.seen_at = self.now;
            burn.sizes.push((self.now, one.size));
            burn.whole = burn.whole.max(burn.size_at(self.now).unwrap_or(0.0));
            if let Some(number) = burn.known {
                self.crystals[number].whole = burn.whole;
            }
        }
        let time = self.now - burn.since;
        let unseen_for = self.now - burn.seen_at;
        // The smoke hides it for a while too, so it is only gone once the flame had the time for the rest.
        let is_gone = if let Some(last) = burn.sizes.last() {
            let rest = (last.1 / burn.whole - BREAKS_AT).max(0.0) * WHOLE_MELTS_IN;
            unseen_for > UNSEEN_FOR.max(rest)
        } else {
            time > BURNS_UNSEEN
        };
        let is_stuck =
            time > POINTER_ARRIVES + NO_SHRINKING && unseen_for < UNSEEN_FOR && !burn.is_melting();
        let is_out = !self.free.holds(burn.place, 0.0);
        if !is_gone && !is_stuck && !is_out && time < LONGEST_BURN {
            return;
        }
        let (known, here) = (burn.known, self.pose.map(|pose| pose.at));
        let was_seen = !burn.sizes.is_empty();
        self.burn = None;
        if is_gone && was_seen {
            self.flying.push(self.now);
        }
        let (Some(number), Some(here)) = (known, here) else {
            self.missed_at = if is_gone { self.missed_at } else { self.now };
            return;
        };
        if is_out && !is_gone {
            return;
        }
        if !is_gone {
            self.give_up(number, here);
            return;
        }
        let crystal = &mut self.crystals[number];
        crystal.there = There::Gone(self.now);
        crystal.misses = 0;
        crystal.bad.clear();
        self.thought_at = f64::NEG_INFINITY;
        if self.goal == known {
            self.goal = None;
        }
    }

    // Whether the flame still gets there after a step that way.
    fn keeps(&self, pose: Pose, way: Way) -> bool {
        let Some(burn) = &self.burn else { return true };
        let next = Pose {
            at: step_from(pose, way, STEP_AHEAD),
            ..pose
        };
        let crystal = burn.known.map_or(burn.at, |number| CRYSTALS[number]);
        let far = apart(next.at, crystal);
        // It sees the middle of the crystal, which is higher up than its foot.
        let (from, to) = (pose.place(crystal), next.place(crystal));
        let place = (burn.place.0 + to.0 - from.0, burn.place.1 + to.1 - from.1);
        (far < REACH || far < apart(pose.at, crystal))
            && self.mine.is_clear(next.at, crystal, STARTS_CLEAR)
            && self.free.holds(place, STARTS_INSIDE)
    }

    fn way_along(&self, field: &Field, pose: Pose) -> Option<Way> {
        let left = self.mine.left(field, pose.at)?;
        if left < 0.6 {
            return Some((0, 0));
        }
        let goal = (left - CLOSER).max(0.4);
        let is_inside = !self.mine.is_open(pose.at);
        self.path.way_to(
            |place| {
                let spot = pose.spot(place);
                if self.mine.is_open(spot) {
                    Some(if self.mine.is_tight(spot) { 2 } else { 1 })
                } else {
                    (is_inside && !self.mine.is_wall(spot)).then_some(8)
                }
            },
            |place| {
                self.mine
                    .left(field, pose.spot(place))
                    .is_some_and(|left| left <= goal)
            },
            f64::INFINITY,
        )
    }

    fn walk(&mut self, look: &Look, pose: Pose) -> Way {
        self.make_fields(pose.yaw);
        // Another one on the way burned it already, or it isn't there after all.
        let burning = self.burn.as_ref().and_then(|burn| burn.known);
        let is_over = self.goal.is_some_and(|goal| {
            if burning == Some(goal) {
                return true;
            }
            let left = self
                .mine
                .left(&self.crystals[goal].field, pose.at)
                .unwrap_or(0.0);
            self.chance(goal, left / SPEED) < WORTH_IT
        });
        if !self.goes_to_press && (self.goal.is_none() || is_over) {
            self.choose(pose);
        }
        let field = |miner: &Self| {
            if miner.goes_to_press {
                miner.way_along(&miner.press, pose)
            } else {
                let number = miner.goal?;
                miner.way_along(&miner.crystals[number].field, pose)
            }
        };
        let mut way = field(self);
        if way.is_none() && self.path.forget_walls() {
            way = field(self);
        }
        // Everything it bumped into together can shut it in.
        if way.is_none() && self.mine.reopen(f64::INFINITY) {
            self.make_fields(pose.yaw);
            if !self.goes_to_press && self.goal.is_none() {
                self.choose(pose);
            }
            way = field(self);
        }
        if way.is_none()
            && let Some(number) = self.goal.take()
        {
            self.crystals[number].skip_until = self.now + 20.0;
        }
        let way = way.unwrap_or_default();
        self.leave_what_does_not_burn(way, pose);
        self.leave_what_does_not_come_closer(pose);
        if look.can_collect && self.goes_to_press {
            return (0, 0);
        }
        if self.goes_to_press && way == (0, 0) {
            return toward(pose.place(PRESS_MIDDLE));
        }
        // While something burns, it goes on as far as the flame still reaches it, or a bit to the side.
        beside(way)
            .into_iter()
            .find(|&way| self.keeps(pose, way))
            .unwrap_or_default()
    }

    // It stands where the flame should get to the crystal, sees it, and still nothing burns.
    // The place it measures moves a bit even while it only pushes against something.
    fn leave_what_does_not_come_closer(&mut self, pose: Pose) {
        let Some(number) = self.goal.filter(|_| !self.goes_to_press) else {
            self.closest = None;
            return;
        };
        let left = self.mine.left(&self.crystals[number].field, pose.at);
        let left = left.unwrap_or(f64::INFINITY);
        let is_closer = self
            .closest
            .is_none_or(|(before, least, _)| before != number || left < least - COMES_CLOSER);
        if is_closer || self.burn.is_some() {
            self.closest = Some((number, left, self.now));
        } else if self
            .closest
            .is_some_and(|one| self.now - one.2 > GIVES_UP_AFTER)
        {
            self.crystals[number].skip_until = self.now + SKIPS_FOR;
            self.goal = None;
            self.closest = None;
        }
    }

    fn leave_what_does_not_burn(&mut self, way: Way, pose: Pose) {
        let waits_for = self
            .goal
            .filter(|_| way == (0, 0) && self.burn.is_none() && !self.goes_to_press);
        let Some(number) = waits_for else {
            self.at_goal_since = None;
            return;
        };
        if self.now - *self.at_goal_since.get_or_insert(self.now) > WAITS_AT_GOAL {
            self.at_goal_since = None;
            if self.now - self.crystals[number].seen_at < WAITS_AT_GOAL {
                self.give_up(number, pose.at);
            } else {
                self.crystals[number].there = There::Gone(match self.crystals[number].there {
                    There::Gone(since) => since,
                    _ => self.now - 20.0,
                });
                self.crystals[number].empty_at = self.now;
                self.goal = None;
            }
        }
    }

    fn give_up(&mut self, number: usize, here: Spot) {
        let crystal = &mut self.crystals[number];
        crystal.misses += 1;
        crystal.skip_until = self.now + if crystal.misses > 1 { 60.0 } else { FIRST_MISS };
        crystal.bad.push(here);
        self.made_for = (u32::MAX, 0);
        self.goal = self.goal.filter(|&goal| goal != number);
        self.thought_at = f64::NEG_INFINITY;
    }

    // Away from the walls there can be nothing to see for a while, and it still knows the way.
    fn is_blind(&self, pose: Pose) -> bool {
        let after = if is_dark(&self.mine, pose.at, pose.yaw) {
            BLIND_AFTER_KNOWN
        } else {
            BLIND_AFTER_IN_THE_OPEN
        };
        self.blind_for > after
    }

    // Straight at what it sees, until it knows where it is.
    fn wander(&mut self, look: &Look, has_hit: bool) -> Way {
        // Beside a wall the camera is right behind the character, and up in the picture leads away from it.
        if self.blind_for > BLIND_AFTER {
            let turn = (self.blind_for / TRIES_A_WAY_FOR) as usize;
            return match turn.checked_sub(OUT_OF_THE_DARK.len()) {
                None => OUT_OF_THE_DARK[turn],
                Some(turn) => ALL_WAYS[turn % ALL_WAYS.len()],
            };
        }
        if has_hit {
            self.wanders_until = self.now + WANDERS_FOR;
            self.wanders += 1;
        }
        let away = |one: &Crystal| one.middle.0.hypot(one.middle.1);
        let nearest = look
            .crystals
            .iter()
            .min_by(|one, other| away(one).total_cmp(&away(other)))
            .map(|one| one.middle)
            .filter(|place| place.0.hypot(place.1) > 0.2 && self.now > self.wanders_until);
        let to = nearest.unwrap_or_else(|| {
            let turn = ((self.now / WANDERS_AHEAD).floor() + f64::from(self.wanders)) * 2.4;
            (turn.cos(), turn.sin())
        });
        if self.burn.is_some() {
            return (0, 0);
        }
        toward(to)
    }

    fn get_unstuck(&mut self, pose: Pose, hit: Option<Way>) -> bool {
        let is_standing = self.way == (0, 0);
        if apart(pose.at, self.stood.0) > STUCK_WITHIN || self.burn.is_some() || is_standing {
            self.stood = (pose.at, self.now);
        }
        let is_stuck = self.now - self.stood.1 > STUCK_AFTER;
        if hit.is_none() && !is_stuck {
            return false;
        }
        let is_again = self.now - self.hit_at < HIT_AGAIN;
        self.hit_at = self.now;
        if is_again || is_stuck {
            let ahead = step_from(pose, hit.unwrap_or(self.way), STEP_AHEAD);
            self.mine.shut(ahead, self.now + SHUT_FOR);
            self.path.forget_walls();
            self.stood.1 = self.now;
            self.shake_loose(pose.at);
        }
        true
    }

    // Beside a corner it can take the wrong side for the one it is on, and then every way it knows is shut.
    fn shake_loose(&mut self, here: Spot) {
        let (place, times, last) = self.caught;
        let is_same = apart(here, place) < CAUGHT_WITHIN && self.now - last < CAUGHT_FOR;
        let times = if is_same { times + 1 } else { 0 };
        self.caught = (here, times, self.now);
        if times > 0 {
            let way = ALL_WAYS[(times - 1) % ALL_WAYS.len()];
            self.shakes = (way, self.now + SHAKES_FOR);
        }
    }

    // Reading the prompt takes longer than everything else, so only where it can show.
    pub fn came_in(&mut self) {
        self.tracker.came_in();
        self.burn = None;
        self.last = Look {
            tank: self.last.tank,
            ..Look::default()
        };
    }

    // The window can get another shape while it plays.
    pub fn sees_through(&mut self, free: Free) {
        if free != self.free {
            self.free = free;
            self.tracker.side = free.side;
            self.made_for = (u32::MAX, 0);
        }
    }

    pub fn is_at_press(&self) -> bool {
        self.goes_to_press
            && self
                .pose
                .is_some_and(|pose| apart(pose.at, PRESS) < PRESS_AREA)
    }

    // The scene of the press shows the mine from somewhere else.
    fn sees_the_same(&self, look: &Look, within: f64) -> bool {
        let (before, now) = (seen_things(&self.last), seen_things(look));
        let is_there = |&&(kind, place): &&(Kind, Place)| {
            now.iter()
                .any(|&(other, at)| other == kind && apart(at, place) < within)
        };
        let same = before.iter().filter(is_there).count();
        same > 1 && same * 2 > before.len()
    }

    // It has to be sure of the way the camera looks, and then assumes that it turned as asked.
    fn straighten(&mut self) -> Option<f64> {
        let pose = self.pose?;
        let off = pose.off_usual();
        let seen = self.last.crystals.len() + self.last.lights.len();
        let is_sure = self.sure_for > SURE_BEFORE_TURNING && seen >= SEEN_BEFORE_TURNING;
        if !is_sure || self.burn.is_some() {
            return None;
        }
        let from = if self.is_straight {
            TURNS_AGAIN_FROM
        } else {
            TURNS_FROM
        };
        self.is_straight |= off.abs() < TURNS_FROM;
        if off.abs() < from {
            return None;
        }
        self.tracker.turned(off);
        self.sure_for = 0.0;
        self.pose = Some(self.tracker.best().0);
        self.last = Look {
            tank: self.last.tank,
            ..Look::default()
        };
        self.way = (0, 0);
        self.path.forget_walls();
        Some(off)
    }

    pub fn next(&mut self, look: &Look, seconds: f64) -> Act {
        self.held.push_back((self.now, self.way));
        self.now += seconds;
        self.mine.reopen(self.now);
        // The press plays a scene. The character stands where it was afterwards, and the tank is empty.
        if let Some(pressed_at) = self.pressed_at {
            let time = self.now - pressed_at;
            let is_empty = look.tank < self.last.tank - 0.3;
            let within = if time < SLIDES_UNTIL {
                SLID_ON
            } else {
                SAME_PLACE
            };
            let has_failed = time > SCENE_STARTS && self.sees_the_same(look, within);
            if !is_empty && !has_failed && time < LONGEST_SCENE {
                return Act::default();
            }
            self.pressed_at = None;
            self.goal = None;
            self.stood = (self.stood.0, self.now);
            self.flying.clear();
            self.last = Look {
                tank: look.tank,
                ..Look::default()
            };
            self.way = (0, 0);
        }
        let way_then = self.way_in_picture();
        let walked = self.walked(look, way_then, seconds);
        let has_hit = self.path.feel_walls(
            Walked {
                way: way_then,
                moved: walked,
                seconds,
                speed: SPEED * TILE_IN_PICTURE,
            },
            HeldBy::Nothing,
        );
        self.find_place(look, walked, seconds);
        if let Some(off) = self.straighten() {
            return Act {
                turns: Some(off),
                ..Act::default()
            };
        }
        let now = self.now;
        self.flying.retain(|&since| now - since < FLIES_FOR);
        if look.tank < self.last.tank - 0.3 {
            self.flying.clear();
        }
        // What it just melted is on its way to the tank. When that fills it, it goes already.
        self.goes_to_press = look.tank + self.flying.len() as f64 * A_CRYSTAL >= ENOUGH
            || look.is_closing && look.tank > 0.0;
        let is_close_to_press = self
            .pose
            .is_some_and(|pose| apart(pose.at, PRESS) < PRESS_AREA);
        // The press takes no more than a full tank, so that crystal is better left for the next one.
        let is_enough = look.tank >= ENOUGH;
        if is_enough {
            self.burn = None;
        }
        self.keep_burning(look, walked);
        if let Some(pose) = self.pose {
            self.see_crystals(look, pose);
        }
        let has_just_missed = self.pose.is_none() && self.now - self.missed_at < TRIES_AGAIN;
        if self.burn.is_none() && !is_enough && !has_just_missed {
            self.start_burning(look, self.pose);
        }
        let (way, jumps) = match self.pose {
            Some(pose) if self.is_blind(pose) => (self.wander(look, has_hit), false),
            Some(pose) => {
                let jumps = self.get_unstuck(pose, has_hit.then_some(way_then));
                let way = self.walk(look, pose);
                let is_shaking = self.now < self.shakes.1 && way != (0, 0);
                (if is_shaking { self.shakes.0 } else { way }, jumps)
            }
            None => {
                let jumps = has_hit || self.blind_for > JUMPS_IN_THE_DARK;
                (self.wander(look, has_hit), jumps)
            }
        };
        self.last = look.clone();
        let is_worth_it = is_enough || look.is_closing && look.tank > 0.0;
        // It slides on for a moment, and at the edge the prompt is gone again before the press starts.
        let is_standing = self.way == (0, 0);
        let collects = look.can_collect && is_close_to_press && is_worth_it && is_standing;
        self.way = way;
        if collects {
            self.pressed_at = Some(self.now);
            self.burn = None;
            return Act {
                collects,
                ..Act::default()
            };
        }
        Act {
            way,
            jumps,
            burns: self.burn.as_ref().map(|burn| ahead_of(burn.place, way)),
            collects,
            turns: None,
        }
    }
}

fn toward(place: Place) -> Way {
    let far = place.0.hypot(place.1).max(f64::EPSILON);
    let part = |one: f64| (one / far * 1.3).round() as i32;
    (part(place.0), part(place.1))
}

// Moves one crystal to another place, or goes a part of the way backward, as long as that makes it shorter.
fn shorten(
    mut order: Vec<usize>,
    mut time: f64,
    cost: impl Fn(&[usize]) -> f64,
) -> (f64, Vec<usize>) {
    loop {
        let before = time;
        for from in 0..order.len() {
            for to in 0..order.len() {
                let mut moved = order.clone();
                let one = moved.remove(from);
                moved.insert(to, one);
                let mut turned = order.clone();
                turned[from.min(to)..=from.max(to)].reverse();
                for other in [moved, turned] {
                    let needs = cost(&other);
                    if needs < time {
                        (time, order) = (needs, other);
                    }
                }
            }
        }
        if time > before - SHORTER {
            return (time, order);
        }
    }
}

// Where a crystal will be in the picture when the pointer gets there.
fn ahead_of(place: Place, way: Way) -> Place {
    let (across, down) = (f64::from(way.0), f64::from(way.1));
    let far = SPEED * TILE_IN_PICTURE * POINTER_LATE / across.hypot(down).max(1.0);
    (place.0 - across * far, place.1 - down * far)
}

fn step_from(pose: Pose, way: Way, far: f64) -> Spot {
    if way == (0, 0) {
        return pose.at;
    }
    along(
        pose.at,
        pose.yaw + f64::from(way.0).atan2(f64::from(-way.1)),
        far,
    )
}

// The way itself, then the ones at 45 degrees to it.
fn beside(way: Way) -> Vec<Way> {
    if way == (0, 0) {
        return vec![way];
    }
    let turned = |sign: i32| {
        let side = (-way.1 * sign, way.0 * sign);
        ((way.0 + side.0).signum(), (way.1 + side.1).signum())
    };
    vec![way, turned(1), turned(-1)]
}

#[cfg(test)]
mod tests {
    use super::super::map::{ENTRANCE, HARD_TO_SEE, HIGH_CRYSTALS, LIGHTS};
    use super::*;

    const LOOK: f64 = 1.0 / 30.0;
    // From the key to the picture that shows it.
    const LATE: usize = 4;
    // In every recording the camera looked this way.
    const REAL_YAW: f64 = 351.0;
    const PUSHED_IN: f64 = 2.3 * TILE;
    const TABLE_OFF: f64 = 0.4 * TILE;
    const TRUE_REACH: f64 = 10.4 * TILE;
    // How much of a crystal melts in a second. Without the flame it stays as it is.
    const TRUE_MELT: f64 = 0.41;
    const TRUE_BREAK: f64 = 0.42;
    const LITERS: f64 = 1.0 / 30.0;
    const PRESS_SCENE: f64 = 6.0;
    const COLLECT_WITHIN: f64 = 3.0 * TILE;
    const POINTER_SPEED: f64 = 3.0;
    const POINTED: f64 = 0.045;
    const BODY: f64 = 0.4 * TILE;
    const HIDDEN_THINGS: usize = 14;
    const NEVER_MELT: usize = 2;
    // How often a second.
    const SMOKES: f64 = 0.5;

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }

        fn between(&mut self, low: f64, high: f64) -> f64 {
            low + (high - low) * self.roll()
        }
    }

    struct World {
        mine: Mine,
        true_crystals: Vec<Spot>,
        true_high: Vec<Spot>,
        true_lights: Vec<Spot>,
        things: Vec<Spot>,
        stubborn: Vec<usize>,
        at: Spot,
        yaw: f64,
        now: f64,
        // How much of each crystal is there, and when a melted one is back.
        crystals: Vec<(f64, f64)>,
        flying: Vec<f64>,
        tank: f64,
        scene_until: f64,
        empties: bool,
        pointer: Place,
        dice: Dice,
        tanks: Vec<f64>,
        tank_since: f64,
        melted_at: f64,
        still: (Spot, f64),
        longest_still: (f64, f64, Spot),
        flame: Option<Place>,
        jumped_at: f64,
        smoke_until: f64,
        melted: u32,
        is_ideal: bool,
    }

    impl World {
        fn new(seed: u64) -> Self {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mine = Mine::new();
            let start = (-0.1, -0.75);
            let mut things = Vec::new();
            while things.len() < HIDDEN_THINGS {
                let spot = (dice.between(-2.2, 2.4), dice.between(-1.0, 3.0));
                if mine.is_open(spot) && apart(spot, start) > 0.2 && apart(spot, PRESS) > 0.2 {
                    things.push(spot);
                }
            }
            let stubborn = (0..NEVER_MELT)
                .map(|_| (dice.roll() * CRYSTALS.len() as f64) as usize)
                .collect();
            // Some players turned the camera on their way in.
            let turned = if seed % 2 == 0 {
                dice.between(-60.0, 60.0)
            } else {
                0.0
            };
            let yaw = (REAL_YAW + turned).to_radians();
            let mut moved = |spots: &[Spot]| -> Vec<Spot> {
                let off = TABLE_OFF;
                spots
                    .iter()
                    .map(|spot| {
                        (
                            spot.0 + dice.between(-off, off),
                            spot.1 + dice.between(-off, off),
                        )
                    })
                    .collect()
            };
            let (true_crystals, true_high, true_lights) =
                (moved(&CRYSTALS), moved(&HIGH_CRYSTALS), moved(&LIGHTS));
            Self {
                true_crystals,
                true_high,
                true_lights,
                mine,
                things,
                stubborn,
                at: start,
                yaw,
                now: 0.0,
                crystals: vec![(1.0, 0.0); CRYSTALS.len()],
                flying: Vec::new(),
                tank: 0.0,
                scene_until: 0.0,
                empties: false,
                pointer: (0.0, 0.0),
                dice,
                tanks: Vec::new(),
                tank_since: 0.0,
                melted_at: 0.0,
                still: (start, 0.0),
                longest_still: (0.0, 0.0, start),
                flame: None,
                jumped_at: -10.0,
                smoke_until: 0.0,
                melted: 0,
                is_ideal: false,
            }
        }

        // Nothing is left to luck, so only the way round counts.
        fn ideal(at: Spot) -> Self {
            Self {
                at,
                true_crystals: CRYSTALS.to_vec(),
                true_high: HIGH_CRYSTALS.to_vec(),
                true_lights: LIGHTS.to_vec(),
                things: Vec::new(),
                stubborn: Vec::new(),
                is_ideal: true,
                ..Self::new(1)
            }
        }

        // The ceiling is higher in one place than in another.
        fn pose(&self) -> Pose {
            let share = 1.0 + 0.05 * (self.at.0 * 2.3).sin() * (self.at.1 * 1.9).cos();
            Pose::new(self.at, self.yaw, share)
        }

        fn is_pushed_in(&self) -> bool {
            let back = along(self.at, self.yaw + PI, PUSHED_IN);
            self.mine.is_wall(back) || self.mine.is_wall(self.at)
        }

        fn is_free(&self, at: Spot) -> bool {
            let is_over = self.now - self.jumped_at < 0.6;
            self.mine.is_open(at)
                && self
                    .things
                    .iter()
                    .all(|&thing| is_over || apart(thing, at) > 0.6 * TILE + BODY)
        }

        fn seen(&mut self) -> Look {
            let mut look = Look {
                // The bar looks the same from there on until it is full.
                tank: if self.tank > 0.95 && self.tank < 1.0 {
                    0.96
                } else {
                    self.tank
                },
                can_collect: apart(self.at, PRESS) < COLLECT_WITHIN,
                ..Look::default()
            };
            if self.now < self.scene_until || self.is_pushed_in() {
                look.can_collect = false;
                return look;
            }
            let pose = self.pose();
            let flame = self.flame;
            let is_ideal = self.is_ideal;
            // Now and then the smoke hides the crystal for a while.
            if !is_ideal && self.now > self.smoke_until + 0.3 && self.dice.roll() < SMOKES * LOOK {
                self.smoke_until = self.now + self.dice.between(0.2, 0.6);
            }
            let is_thick = self.now < self.smoke_until;
            let mut see = |spot: Spot, share: f64| {
                let place = pose.place(spot);
                let is_behind = place.1 > 0.36 && place.0.abs() < 0.45;
                let is_in = place.0.abs() < 0.76 && place.1.abs() < 0.48 && !is_behind;
                let is_smoky =
                    flame.is_some_and(|flame| (flame.0 - place.0).hypot(flame.1 - place.1) < 0.08);
                let least = match is_smoky {
                    _ if is_ideal => share.floor(),
                    true if is_thick => 1.0,
                    true => 0.35,
                    false => share,
                };
                let off = (
                    self.dice.between(-0.006, 0.006),
                    self.dice.between(-0.006, 0.006),
                );
                (is_in && self.dice.roll() > least).then_some((place.0 + off.0, place.1 + off.1))
            };
            for (number, &spot) in self.true_crystals.iter().enumerate() {
                let size = self.crystals[number].0;
                // It misses these for seconds at a time.
                let phase = (self.now * 0.7 + number as f64 * 0.37).sin();
                let is_missed = !is_ideal && HARD_TO_SEE.contains(&number) && phase < 0.6;
                if size > 0.0 && !is_missed {
                    look.crystals.extend(see(spot, 0.08).map(|middle| Crystal {
                        middle,
                        size: size * 0.11,
                    }));
                }
            }
            for &spot in &self.true_high {
                look.crystals
                    .extend(see(spot, 0.08).map(|middle| Crystal { middle, size: 0.11 }));
            }
            let wrong = if is_ideal { 1.0 } else { 0.995 };
            for &spot in &self.true_lights {
                look.lights.extend(see(spot, 0.2));
                // Now and then it takes a lamp for a crystal.
                look.crystals
                    .extend(see(spot, wrong).map(|middle| Crystal { middle, size: 0.09 }));
            }
            look
        }

        fn melt(&mut self, burns: Option<Place>) {
            self.flame = burns;
            let Some(to) = burns else { return };
            let (across, down) = (to.0 - self.pointer.0, to.1 - self.pointer.1);
            let far = across.hypot(down);
            let share = (POINTER_SPEED * LOOK / far.max(1e-9)).min(1.0);
            self.pointer = (
                self.pointer.0 + across * share,
                self.pointer.1 + down * share,
            );
            let pose = self.pose();
            let hit = (0..CRYSTALS.len()).find(|&number| {
                let place = pose.place(self.true_crystals[number]);
                (place.0 - self.pointer.0).hypot(place.1 - self.pointer.1) < POINTED
                    && self.crystals[number].0 > 0.0
                    && !self.stubborn.contains(&number)
                    && apart(self.at, self.true_crystals[number]) < TRUE_REACH
                    && self.mine.is_clear(self.at, self.true_crystals[number], 1.0)
            });
            let Some(number) = hit else {
                return;
            };
            self.melted_at = self.now;
            self.crystals[number].0 -= TRUE_MELT * LOOK;
            if self.crystals[number].0 <= TRUE_BREAK {
                let roll = if self.is_ideal { 0.8 } else { self.dice.roll() };
                let back = grown_back(roll);
                self.crystals[number] = (0.0, self.now + back);
                self.flying.push(self.now + 3.0);
                self.melted += 1;
            }
        }

        fn act(&mut self, act: Act) {
            self.now += LOOK;
            for crystal in &mut self.crystals {
                if crystal.0 == 0.0 && self.now > crystal.1 {
                    *crystal = (1.0, 0.0);
                }
            }
            let landed = self.flying.iter().filter(|&&at| at <= self.now).count();
            self.tank = (self.tank + landed as f64 * LITERS).min(1.0);
            let now = self.now;
            self.flying.retain(|&at| at > now);
            if self.empties && self.now > self.scene_until - 0.2 {
                self.empties = false;
                self.tank = 0.0;
            }
            if self.now < self.scene_until {
                self.still = (self.at, self.now);
                self.melted_at = self.now;
                return;
            }
            if act.collects && apart(self.at, PRESS) < COLLECT_WITHIN {
                self.tanks.push(self.now + PRESS_SCENE - self.tank_since);
                self.tank_since = self.now + PRESS_SCENE;
                self.scene_until = self.now + PRESS_SCENE;
                self.empties = true;
                return;
            }
            if let Some(turns) = act.turns {
                self.yaw += (turns * self.dice.between(0.9, 1.1)).to_radians();
                return;
            }
            if act.jumps && self.now - self.jumped_at > 0.9 {
                self.jumped_at = self.now;
            }
            if act.way != (0, 0) {
                let turn = self.yaw + f64::from(act.way.0).atan2(f64::from(-act.way.1));
                let far = SPEED * TILE * LOOK;
                let (across, up) = (far * turn.sin(), far * turn.cos());
                for step in [(across, 0.0), (0.0, up)] {
                    let next = (self.at.0 + step.0, self.at.1 + step.1);
                    if self.is_free(next) {
                        self.at = next;
                    }
                }
            }
            self.melt(act.burns);
            if apart(self.at, self.still.0) > 1.0 * TILE || self.now - self.melted_at < 0.1 {
                self.still = (self.at, self.now);
            }
            let stood = self.now - self.still.1;
            if stood > self.longest_still.0 {
                self.longest_still = (stood, self.now, self.at);
            }
        }
    }

    // When a crystal is back, for a number from 0 to 1.
    fn grown_back(roll: f64) -> f64 {
        let ends = GROWS_BACK.windows(2).find(|ends| roll < ends[1].1);
        ends.map_or(110.0, |ends| {
            let (from, to) = (ends[0], ends[1]);
            from.0 + (to.0 - from.0) * (roll - from.1) / (to.1 - from.1)
        })
    }

    fn visit(seed: u64, seconds: f64) -> World {
        let mut world = World::new(seed);
        play(&mut world, seconds);
        world
    }

    fn play(world: &mut World, seconds: f64) {
        play_late(world, seconds, LATE);
    }

    // Returns how often it jumped.
    fn play_late(world: &mut World, seconds: f64, late: usize) -> usize {
        let mut miner = Miner::new();
        let mut late = vec![Act::default(); late];
        let mut jumps = 0;
        while world.now < seconds {
            let look = world.seen();
            late.push(miner.next(&look, LOOK));
            let act = late.remove(0);
            jumps += usize::from(act.jumps);
            world.act(act);
        }
        jumps
    }

    fn setting(name: &str, usual: u32) -> u32 {
        std::env::var(name).map_or(usual, |value| value.parse().expect("a whole number"))
    }

    // It went from one crystal to the next best one, back and forth, and then needed 112 seconds here.
    #[test]
    fn it_knows_a_short_way_round() {
        let runs = [ENTRANCE, (1.0, 1.2), (1.9, 0.0), (-1.0, 0.1)].map(|start| {
            std::thread::spawn(move || {
                let mut world = World::ideal(start);
                play(&mut world, 250.0);
                world.tanks
            })
        });
        let tanks: Vec<f64> = runs
            .into_iter()
            .flat_map(|run| run.join().expect("a visit"))
            .collect();
        let average = tanks.iter().sum::<f64>() / tanks.len() as f64;
        assert!(average < 107.0, "{average:.1} s: {tanks:.0?}");
    }

    // On a busy computer the picture shows what the keys did a quarter of a second ago.
    #[test]
    fn it_feels_no_walls_where_there_are_none() {
        let jumps: usize = [1, 3, 5]
            .into_iter()
            .map(|seed| {
                let mut world = World::new(seed);
                world.things.clear();
                play_late(&mut world, 120.0, 2 * LATE)
            })
            .sum();
        assert!(jumps < 10, "it jumped {jumps} times");
    }

    // Nobody turns the camera while it plays. In a live test it turned by seven degrees for nothing, and
    // then back again.
    #[test]
    fn it_leaves_the_camera_alone_once_it_is_straight() {
        let mut miner = Miner::new();
        let mut turns = |degrees: f64| {
            miner.sure_for = 5.0;
            miner.last.lights = vec![(0.1, 0.1); SEEN_BEFORE_TURNING];
            miner.pose = Some(Pose::level(
                (0.0, 0.0),
                Pose::usual().yaw + degrees.to_radians(),
            ));
            miner.straighten().is_some()
        };
        assert!(turns(8.0));
        assert!(!turns(1.0));
        assert!(!turns(8.0) && !turns(-15.0));
        assert!(turns(30.0));
    }

    #[test]
    fn it_does_not_hunt_for_the_last_liters() {
        let mut world = World::new(1);
        world.tank = 0.96;
        world.stubborn = (0..CRYSTALS.len()).collect();
        play(&mut world, 60.0);
        assert_eq!(world.tanks.len(), 1);
    }

    // Where burns stopped in the recordings of the live tests, and some where they never did.
    #[test]
    fn it_knows_what_stopped_the_flame() {
        let mine = Mine::new();
        let stopped = [
            ((0.79, 0.26), (1.153, 0.018)),
            ((1.93, 0.8), (1.57, 0.864)),
            ((0.85, 0.36), (0.636, 0.671)),
            // Barrels, the edge of the steps, a fence and ice.
            ((2.07, 1.07), (1.896, 1.449)),
            ((-0.23, 1.75), (-0.642, 1.618)),
            ((-0.31, 1.26), (-0.642, 1.618)),
            ((1.92, 1.8), (2.406, 1.731)),
            ((-0.62, -0.58), (-1.128, -0.458)),
            // The row of carts, and the lamp of a statue.
            ((1.92, 0.7), (1.57, 0.864)),
            ((1.98, 0.78), (2.463, 0.897)),
        ];
        for (from, crystal) in stopped {
            assert!(
                !mine.is_clear(from, crystal, 1.0),
                "{from:?} to {crystal:?}"
            );
        }
        for (from, crystal) in [
            ((1.1, -0.28), (1.153, 0.018)),
            ((-0.64, -0.38), (-0.811, -0.726)),
            ((1.92, -0.05), (1.606, -0.149)),
            ((-0.65, -0.49), (-1.128, -0.458)),
        ] {
            assert!(mine.is_clear(from, crystal, 1.0), "{from:?} to {crystal:?}");
        }
    }

    // All statues are the same one, turned.
    #[test]
    fn no_flame_goes_through_a_statue() {
        let mine = Mine::new();
        for (x, y) in [
            (1.21, 0.52),
            (0.53, 0.78),
            (0.95, -1.0),
            (2.18, 0.87),
            (2.07, 0.06),
        ] {
            for beside in [-0.05, 0.0, 0.05] {
                let (from, to) = ((x + beside, y - 0.3), (x + beside, y + 0.3));
                assert!(!mine.is_clear(from, to, 1.0), "{from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn it_tries_another_side_when_the_flame_is_stopped() {
        let (mut miner, pose) = miner_before(23, (1.45, 0.6));
        miner.give_up(23, pose.at);
        miner.now += 0.5;
        miner.make_fields(pose.yaw);
        assert!(
            miner.chance(23, 0.0) > WORTH_IT,
            "it leaves the crystal alone"
        );
        let left = miner.mine.left(&miner.crystals[23].field, pose.at);
        assert!(left.is_some_and(|left| left > 1.0), "it stays where it is");
    }

    fn miner_before(number: usize, at: Spot) -> (Miner, Pose) {
        let mut miner = Miner::new();
        let pose = Pose::level(at, Pose::usual().yaw);
        miner.pose = Some(pose);
        miner.share = 1.0;
        miner.goal = Some(number);
        (miner, pose)
    }

    #[test]
    fn it_fires_wherever_it_stands_for_its_goal() {
        for number in 0..CRYSTALS.len() {
            let (mut miner, pose) = miner_before(number, (0.0, 0.0));
            miner.make_fields(pose.yaw);
            let field = &miner.crystals[number].field;
            let around = miner.mine.squares_around(CRYSTALS[number], STANDS_WITHIN);
            let goals: Vec<Spot> = around
                .filter(|&at| miner.mine.left(field, at) == Some(0.0))
                .collect();
            for (at, beside) in goals.into_iter().flat_map(|at| [(at, -0.4), (at, 0.4)]) {
                let pose = Pose::level((at.0 + beside * TILE, at.1), pose.yaw);
                if apart(pose.at, CRYSTALS[number]) > REACH {
                    continue;
                }
                let middle = pose.place(CRYSTALS[number]);
                let look = Look {
                    crystals: vec![Crystal { middle, size: 0.1 }],
                    ..Look::default()
                };
                miner.start_burning(&look, Some(pose));
                let burns = miner.burn.take().and_then(|burn| burn.known);
                assert_eq!(burns, Some(number), "from {:?}", pose.at);
            }
        }
    }

    // In live tests it burned the bare floor beside the rails for two seconds in every other round.
    #[test]
    fn it_burns_nothing_where_it_sees_that_nothing_is_there() {
        let (mut miner, pose) = miner_before(28, (1.5, -0.25));
        let look = Look {
            lights: LIGHTS.map(|light| pose.place(light)).to_vec(),
            ..Look::default()
        };
        for _ in 0..LOOKS_LOST {
            miner.see_crystals(&look, pose);
        }
        assert!(miner.chance(28, 0.0) < WORTH_IT);
    }

    #[test]
    fn it_melts_a_crystal_that_the_model_misses() {
        let (mut miner, _) = miner_before(20, (2.08, 1.4));
        miner.start_burning(&Look::default(), miner.pose);
        assert_eq!(miner.burn.as_ref().and_then(|burn| burn.known), Some(20));
        for _ in 0..(1.8 / LOOK) as usize {
            miner.now += LOOK;
            miner.keep_burning(&Look::default(), (0.0, 0.0));
        }
        assert!(miner.burn.is_some(), "it left it half melted");
        for _ in 0..(0.6 / LOOK) as usize {
            miner.now += LOOK;
            miner.keep_burning(&Look::default(), (0.0, 0.0));
        }
        assert!(matches!(miner.crystals[20].there, There::Gone(_)));
    }

    #[test]
    fn it_does_not_drop_a_crystal_that_it_misses_for_a_moment() {
        let (mut miner, pose) = miner_before(4, (-1.3, 0.2));
        let look = Look {
            lights: vec![(0.1, 0.1)],
            ..Look::default()
        };
        for _ in 0..(0.5 / LOOK) as usize {
            miner.now += LOOK;
            miner.see_crystals(&look, pose);
        }
        assert!(!matches!(miner.crystals[4].there, There::Gone(_)));
        for _ in 0..(1.0 / LOOK) as usize {
            miner.now += LOOK;
            miner.see_crystals(&look, pose);
        }
        assert!(matches!(miner.crystals[4].there, There::Gone(_)));
    }

    #[test]
    fn a_crystal_beside_its_place_is_not_gone() {
        let (mut miner, pose) = miner_before(4, (-1.3, 0.2));
        let spot = CRYSTALS[4];
        let look = Look {
            crystals: vec![Crystal {
                middle: pose.place((spot.0 + 2.4 * TILE, spot.1)),
                size: 0.1,
            }],
            ..Look::default()
        };
        for _ in 0..20 {
            miner.now += LOOK;
            miner.see_crystals(&look, pose);
        }
        assert!(!matches!(miner.crystals[4].there, There::Gone(_)));
    }

    // Only number 26 stands behind a statue.
    #[test]
    fn there_is_a_way_to_the_crystals() {
        let mut miner = Miner::new();
        miner.make_fields(Pose::usual().yaw);
        let has_no_way = |&number: &usize| {
            let field = &miner.crystals[number].field;
            miner.mine.left(field, ENTRANCE).is_none()
        };
        let without: Vec<usize> = (0..CRYSTALS.len()).filter(has_no_way).collect();
        assert_eq!(without, [26]);
    }

    // Looks around from there until it knows its place.
    fn miner_at(world: &mut World, at: Spot) -> Miner {
        world.at = at;
        let mut miner = Miner::new();
        while miner.share < SURE || miner.now < 1.0 {
            miner.next(&world.seen(), LOOK);
            assert!(miner.now < 10.0, "it doesn't find its place");
        }
        miner
    }

    #[test]
    fn it_walks_on_where_there_is_nothing_to_see() {
        let mut world = World::new(1);
        let mut miner = miner_at(&mut world, (-0.3, 0.2));
        miner.burn = None;
        miner.goal = Some(15);
        let start = miner.pose.expect("a place").at;
        for _ in 0..(2.5 / LOOK) as usize {
            miner.next(&Look::default(), LOOK);
        }
        let end = miner.pose.expect("a place").at;
        assert!(apart(start, end) > 9.0 * TILE, "{start:?} to {end:?}");
    }

    #[test]
    fn it_leaves_a_crystal_for_the_next_tank_when_this_one_is_full() {
        let mut world = World::new(1);
        let mut miner = miner_at(&mut world, (0.3, 0.55));
        let mut look = world.seen();
        assert!(miner.next(&look, LOOK).burns.is_some());
        look.tank = 0.96;
        let act = miner.next(&look, LOOK);
        assert!(act.burns.is_none() && act.way != (0, 0));
    }

    // At the edge of where the prompt shows, it slid on while it pressed, and nothing happened.
    #[test]
    fn it_presses_again_when_the_press_did_not_start() {
        let mut world = World::new(1);
        let mut miner = miner_at(&mut world, (PRESS.0, PRESS.1 - 1.0 * TILE));
        let look = |world: &mut World, can_collect: bool| Look {
            tank: 0.96,
            can_collect,
            ..world.seen()
        };
        let pressed = (0..10).any(|_| miner.next(&look(&mut world, true), LOOK).collects);
        assert!(pressed, "it doesn't press");
        let is_on_its_way = (0..(1.0 / LOOK) as usize).any(|_| {
            let act = miner.next(&look(&mut world, false), LOOK);
            act.way != (0, 0)
        });
        assert!(is_on_its_way, "it waits for nothing");
        assert!((0..10).any(|_| miner.next(&look(&mut world, true), LOOK).collects));
    }

    #[test]
    fn it_presses_again_when_it_slid_on_after_the_press() {
        let mut world = World::new(1);
        let mut miner = miner_at(&mut world, (PRESS.0, PRESS.1 - 1.0 * TILE));
        let look = |world: &mut World, can_collect: bool| Look {
            tank: 0.96,
            can_collect,
            ..world.seen()
        };
        assert!((0..10).any(|_| miner.next(&look(&mut world, true), LOOK).collects));
        world.at.0 += 0.7 * TILE;
        let is_on_its_way = (0..(1.5 / LOOK) as usize)
            .any(|_| miner.next(&look(&mut world, false), LOOK).way != (0, 0));
        assert!(is_on_its_way, "it waits for nothing");
    }

    #[test]
    fn it_stops_before_it_presses() {
        let mut world = World::new(1);
        let mut miner = miner_at(&mut world, (PRESS.0, PRESS.1 - 4.0 * TILE));
        let mut look = world.seen();
        look.tank = 0.96;
        while miner.way == (0, 0) {
            miner.next(&look, LOOK);
        }
        look.can_collect = true;
        let act = miner.next(&look, LOOK);
        assert!(!act.collects && act.way == (0, 0));
        assert!(miner.next(&look, LOOK).collects);
    }

    // From there the flame only takes the outside off, and then the crystal grows back.
    #[test]
    fn it_does_not_burn_what_is_too_far_to_break() {
        let mine = Mine::new();
        let beside = |crystal: Spot, tiles: f64| (crystal.0 - tiles * TILE, crystal.1);
        let has_free_line = |&crystal: &Spot| {
            [10.3, 8.5]
                .iter()
                .all(|&tiles| mine.is_clear(beside(crystal, tiles), crystal, STARTS_CLEAR))
        };
        let crystal = CRYSTALS.into_iter().find(has_free_line);
        let crystal = crystal.expect("a free line");
        for (tiles, is_near) in [(10.3, false), (8.5, true)] {
            let mut miner = Miner::new();
            let pose = Pose::level(beside(crystal, tiles), 0.0);
            miner.pose = Some(pose);
            let middle = pose.place(crystal);
            assert!(miner.free.holds(middle, STARTS_INSIDE));
            let look = Look {
                crystals: vec![Crystal { middle, size: 0.11 }],
                ..Look::default()
            };
            miner.start_burning(&look, miner.pose);
            assert_eq!(miner.burn.is_some(), is_near, "from {tiles} tiles");
        }
    }

    #[test]
    fn smoke_over_a_crystal_does_not_end_the_burn() {
        let mut miner = Miner::new();
        let pose = Pose::level((1.45, 0.6), Pose::usual().yaw);
        let middle = pose.place(CRYSTALS[23]);
        let shown = |size: f64| Look {
            crystals: vec![Crystal { middle, size }],
            ..Look::default()
        };
        miner.pose = Some(pose);
        miner.start_burning(&shown(0.11), miner.pose);
        // It shrinks evenly and breaks at less than half its size.
        for number in 0..27 {
            miner.now += LOOK;
            let share = 1.0 - f64::from(number) * LOOK / 3.0;
            miner.keep_burning(&shown(0.11 * share), (0.0, 0.0));
        }
        let hidden_for = |miner: &mut Miner, looks: u32| {
            for _ in 0..looks {
                miner.now += LOOK;
                miner.keep_burning(&Look::default(), (0.0, 0.0));
            }
            miner.burn.is_some()
        };
        assert!(hidden_for(&mut miner, 12), "it gave up in the smoke");
        assert!(!hidden_for(&mut miner, 20), "it burns on for nothing");
        assert!(matches!(miner.crystals[23].there, There::Gone(_)));
    }

    // Burns at crystal 23 and shows it in these sizes, in hundredths of the window height. 0 is a look without it.
    fn burn_through(miner: &mut Miner, sizes: &[f64]) {
        let (_, pose) = miner_before(23, (1.45, 0.6));
        let middle = pose.place(CRYSTALS[23]);
        miner.pose = Some(pose);
        for size in sizes.iter().map(|size| size / 100.0) {
            let crystals = (size > 0.0).then_some(Crystal { middle, size });
            let look = Look {
                crystals: crystals.into_iter().collect(),
                ..Look::default()
            };
            miner.now += 0.055;
            miner.keep_burning(&look, (0.0, 0.0));
            if miner.burn.is_none() {
                miner.start_burning(&look, miner.pose);
            }
        }
    }

    // Two burns from a live test. Something covered half of the crystal in one look, and in the first ones.
    #[test]
    fn a_crystal_that_was_half_covered_still_melts() {
        let in_one_look = [
            13.2, 13.2, 13.1, 13.0, 13.0, 13.0, 12.8, 12.4, 12.1, 8.1, 0.0, 0.0, 11.9, 11.6, 11.4,
            11.3, 10.7, 10.2, 10.0, 9.5, 9.4, 9.1, 8.6, 8.7, 8.2, 7.7,
        ];
        let at_first = [
            7.0, 13.1, 16.8, 18.5, 18.0, 17.1, 16.1, 15.8, 15.5, 15.3, 14.9, 14.6, 14.2, 13.7,
            13.3, 13.0, 12.6, 12.8, 12.3, 11.6, 11.3, 10.9, 10.0, 9.8, 9.5,
        ];
        for sizes in [&in_one_look[..], &at_first] {
            let mut miner = Miner::new();
            burn_through(&mut miner, sizes);
            assert_eq!(miner.crystals[23].misses, 0, "it gave up on {sizes:?}");
        }
    }

    // Something low hid the last bit of it from the flame.
    #[test]
    fn it_soon_leaves_a_crystal_that_no_longer_melts() {
        let sizes = [
            13.3, 13.3, 13.3, 13.3, 13.1, 12.9, 12.7, 12.3, 12.0, 11.9, 11.6, 11.3, 11.1, 10.8,
            10.8, 10.3, 10.3, 10.4, 10.2, 10.1, 9.8, 9.3, 8.9, 8.5, 8.3, 7.9, 7.7, 7.2, 7.0, 6.5,
            6.3, 6.1, 6.0, 6.0, 6.1, 6.1, 6.1, 6.0, 6.1, 6.1, 6.2, 6.2, 6.1, 5.8, 5.7, 5.7,
        ];
        let mut miner = Miner::new();
        burn_through(&mut miner, &sizes);
        assert_eq!(miner.crystals[23].misses, 1);
    }

    // It takes no longer than the rest of it, because it doesn't grow back.
    #[test]
    fn it_does_not_wait_long_for_a_crystal_that_was_half_melted() {
        let mut miner = Miner::new();
        burn_through(
            &mut miner,
            &[13.2, 13.2, 13.1, 13.0, 13.0, 12.8, 12.4, 12.1],
        );
        miner.burn = None;
        burn_through(
            &mut miner,
            &[6.9, 6.9, 6.8, 6.7, 6.8, 6.6, 6.4, 5.9, 5.7, 5.4],
        );
        assert!(!matches!(miner.crystals[23].there, There::Gone(_)));
        burn_through(&mut miner, &[0.0; 6]);
        assert!(matches!(miner.crystals[23].there, There::Gone(_)));
    }

    // The table has the foot of a crystal, and it sees the middle of it higher up.
    #[test]
    fn it_does_not_walk_until_the_crystal_is_out_of_sight() {
        let (mut miner, pose) = miner_before(23, (1.57, 0.43));
        let place = pose.place(CRYSTALS[23]);
        let middle = (place.0, AIM_TOP + 0.05);
        assert!(place.1 > middle.1 + 0.01, "{place:?}");
        let look = Look {
            crystals: vec![Crystal { middle, size: 0.12 }],
            ..Look::default()
        };
        miner.start_burning(&look, Some(pose));
        assert!(miner.burn.is_some());
        assert!(!miner.keeps(pose, (0, 1)), "it walks away from it");
        assert!(miner.keeps(pose, (0, -1)));
    }

    // 243 crystals in our recordings.
    #[test]
    fn it_does_not_expect_a_crystal_too_early() {
        for (seconds, share) in [(45.0, 0.02), (60.0, 0.33), (70.0, 0.53), (90.0, 0.89)] {
            let guess = regrown(seconds);
            assert!((guess - share).abs() < 0.05, "{guess} after {seconds} s");
        }
    }

    #[test]
    fn it_walks_on_after_it_shut_itself_in() {
        let mut miner = Miner::new();
        let pose = Pose::level((2.08, 1.44), Pose::usual().yaw);
        let around: Vec<Spot> = miner.mine.squares_around(pose.at, 0.2).collect();
        for at in around.into_iter().filter(|&at| apart(at, pose.at) > 0.04) {
            miner.mine.shut(at, 90.0);
        }
        // Far away, so that it has to get out.
        miner.goal = Some(0);
        assert_ne!(miner.walk(&Look::default(), pose), (0, 0));
        assert_eq!(miner.goal, Some(0));
    }

    // The bar for a release is 120 s for a tank and never 3 s in one place without melting. This only holds
    // what works so far. VISITS and MINUTES make it longer, and --nocapture shows every visit.
    #[test]
    fn it_fills_tanks_and_never_gets_lost_for_good() {
        let (visits, minutes) = (setting("VISITS", 4), setting("MINUTES", 7));
        let worlds: Vec<World> = std::thread::scope(|scope| {
            let visits: Vec<_> = (1..=visits)
                .map(|seed| scope.spawn(move || visit(u64::from(seed), f64::from(minutes) * 60.0)))
                .collect();
            let end = |visit: std::thread::ScopedJoinHandle<_>| visit.join().expect("a visit");
            visits.into_iter().map(end).collect()
        });
        for world in &worlds {
            let average = world.tanks.iter().sum::<f64>() / world.tanks.len() as f64;
            let slowest = world.tanks.iter().copied().fold(0.0, f64::max);
            let (stood, at, spot) = world.longest_still;
            println!(
                "{} tanks, {average:.0} s on average, {slowest:.0} s the slowest, {} melted, \
                 stood still for {stood:.1} s at {at:.0} s at {spot:.2?}",
                world.tanks.len(),
                world.melted,
            );
        }
        let tanks: Vec<f64> = worlds
            .iter()
            .flat_map(|world| world.tanks.clone())
            .collect();
        let average = tanks.iter().sum::<f64>() / tanks.len() as f64;
        assert!(average < 165.0, "{average:.0} s for a tank");
        assert!(
            worlds.iter().all(|world| world.tanks.len() >= 2),
            "got lost"
        );
        let stood = worlds.iter().map(|world| world.longest_still.0);
        let stood = stood.fold(0.0, f64::max);
        assert!(stood < 6.0, "stood still for {stood:.0} s");
    }

    // A file of what the model saw. Each line is one look: the recording, the number of the look, and then
    // the kind, the middle and the size of each thing in window heights.
    fn recordings(text: &str) -> Vec<(&str, Vec<Look>)> {
        let mut recordings: Vec<(&str, Vec<Look>)> = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let name = words.next().expect("a recording");
            let numbers: Vec<f64> = words
                .skip(1)
                .map(|word| word.parse().expect("a number"))
                .collect();
            let mut look = Look::default();
            for thing in numbers.as_chunks::<4>().0 {
                let middle = (thing[1], thing[2]);
                match thing[0] as u32 {
                    0 => look.crystals.push(Crystal {
                        middle,
                        size: thing[3],
                    }),
                    1 => look.lights.push(middle),
                    _ => look.press = Some(middle),
                }
            }
            if recordings.last().is_none_or(|last| last.0 != name) {
                recordings.push((name, Vec::new()));
            }
            recordings.last_mut().expect("a recording").1.push(look);
        }
        recordings
    }

    fn follow(miner: &mut Miner, look: &Look, seconds: f64) {
        miner.now += seconds;
        let walked = miner.walked(look, miner.way, seconds);
        miner.find_place(look, walked, seconds);
        miner.last = look.clone();
    }

    // The start of a live test, six looks a second. A firework hid what would have shown the way.
    #[test]
    fn a_firework_does_not_change_which_way_the_camera_looks() {
        let (_, looks) = recordings(include_str!("firework.txt")).remove(0);
        let mut miner = Miner::new();
        for (number, look) in looks.iter().enumerate() {
            follow(&mut miner, look, 0.163);
            if number > 2 {
                let pose = miner.pose.expect("a place");
                let off = (pose.yaw - (-20.0_f64).to_radians()).cos();
                assert!(off > 0.98, "look {number}: {pose:?}");
            }
        }
    }

    // Two recordings, five looks a second.
    #[test]
    fn it_finds_its_place_in_the_recordings_at_low_graphics() {
        let recordings = recordings(include_str!("low-graphics.txt"));
        let (mut starts, mut right) = (0, 0);
        for (_, looks) in recordings {
            for start in (0..looks.len()).step_by(100) {
                let mut miner = Miner::new();
                let found = looks[start..].iter().take(300).find_map(|look| {
                    follow(&mut miner, look, 0.2);
                    miner.pose.filter(|_| miner.sure_for >= SURE_BEFORE_TURNING)
                });
                starts += 1;
                let is_right = |pose: Pose| (pose.yaw - REAL_YAW.to_radians()).cos() > 0.98;
                right += u32::from(found.is_some_and(is_right));
            }
        }
        println!("the right way after {right} of {starts} starts");
        assert!(right * 10 >= starts * 8, "only {right} of {starts}");
    }
}
