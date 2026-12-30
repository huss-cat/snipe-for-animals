use huss_input::{Key, Press};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const STEP: f64 = 0.01;
const REACH: i32 = 50;
const SIDE: i32 = 2 * REACH + 1;
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
const SAME_THING: f64 = 0.05;
const TURNED_AFTER: f64 = 0.15;
const BUMP_AFTER: f64 = 0.3;
const BUMPED: f64 = 0.3;
pub const NEAR_WALL: f64 = 0.03;
const WALL_FORGOTTEN: f64 = 0.1;

// Every length here is a share of the window's height. Places are seen from the character, which
// always stands in the middle, with the first number to the right and the second one down.
pub type Place = (f64, f64);
pub type Way = (i32, i32);

const WAYS: [Way; 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

#[derive(Default, Clone, Copy)]
struct Push {
    way: i32,
    seconds: f64,
    moved: f64,
}

type Walls = [[Option<f64>; 2]; 2];

// What the character did since the last look. The speed is how far it walks in a second when nothing
// holds it back.
#[derive(Clone, Copy)]
pub struct Walked {
    pub way: Way,
    pub moved: Place,
    pub seconds: f64,
    pub speed: f64,
}

// What else than a wall can hold the character back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    Nothing,
    Thing,
    Stun,
}

// Walls don't look like anything a model knows. Walking against one shows where it is.
#[derive(Default)]
pub struct Pathfinder {
    pushes: [Push; 2],
    walls: Walls,
}

fn axis(place: Place, number: usize) -> f64 {
    if number == 0 { place.0 } else { place.1 }
}

fn side(way: i32) -> usize {
    usize::from(way > 0)
}

fn middle_of(mut moves: Vec<f64>) -> f64 {
    if moves.is_empty() {
        return 0.0;
    }
    moves.sort_by(f64::total_cmp);
    // The upper one of two in the middle would add up to a walk that never happened.
    f64::midpoint(moves[(moves.len() - 1) / 2], moves[moves.len() / 2])
}

// Everything lies still, so the character moved the other way. Each pair is one kind of thing, before
// and after.
pub fn moved(kinds: &[(Vec<Place>, Vec<Place>)]) -> Place {
    let mut moves = (Vec::new(), Vec::new());
    for (before, after) in kinds {
        for thing in after {
            let away = |other: &Place| (other.0 - thing.0).hypot(other.1 - thing.1);
            let same = before
                .iter()
                .min_by(|one, other| away(one).total_cmp(&away(other)))
                .filter(|other| away(other) < SAME_THING);
            if let Some(same) = same {
                moves.0.push(same.0 - thing.0);
                moves.1.push(same.1 - thing.1);
            }
        }
    }
    (middle_of(moves.0), middle_of(moves.1))
}

pub fn keys(way: Way) -> impl Iterator<Item = Press> {
    [
        (way.0 < 0, Key::A),
        (way.0 > 0, Key::D),
        (way.1 < 0, Key::W),
        (way.1 > 0, Key::S),
    ]
    .into_iter()
    .filter_map(|(is_held, key)| is_held.then_some(Press::Key(key)))
}

impl Pathfinder {
    fn is_behind_wall(&self, place: Place) -> bool {
        (0..2).any(|number| {
            let at = axis(place, number);
            self.walls[number][side(at.signum() as i32)].is_some_and(|wall| at.abs() > wall)
        })
    }

    // Returns whether it just walked against one.
    pub fn feel_walls(&mut self, walked: Walked, held_by: HeldBy) -> bool {
        let mut has_hit_wall = false;
        for number in 0..2 {
            let along = axis(walked.moved, number);
            for (toward, wall) in [-1.0, 1.0].into_iter().zip(&mut self.walls[number]) {
                *wall = wall
                    .map(|away| away - toward * along)
                    .filter(|away| (-NEAR_WALL..WALL_FORGOTTEN).contains(away))
                    .map(|away| away.max(0.0));
            }
            let way = if number == 0 {
                walked.way.0
            } else {
                walked.way.1
            };
            let push = &mut self.pushes[number];
            let is_stunned = held_by == HeldBy::Stun;
            if is_stunned || way != push.way {
                *push = Push {
                    way,
                    ..Push::default()
                };
            }
            if is_stunned {
                continue;
            }
            push.seconds += walked.seconds;
            // Until the game has drawn the turn, the character still goes where it went before.
            if way == 0 || push.seconds < TURNED_AFTER {
                continue;
            }
            push.moved += along * f64::from(way);
            if push.seconds < BUMP_AFTER {
                continue;
            }
            let is_straight = walked.way.0 == 0 || walked.way.1 == 0;
            let speed = if is_straight {
                walked.speed
            } else {
                walked.speed / 2_f64.sqrt()
            };
            let has_bumped = push.moved < BUMPED * speed * (push.seconds - TURNED_AFTER);
            *push = Push {
                way,
                seconds: TURNED_AFTER,
                moved: 0.0,
            };
            if has_bumped && held_by == HeldBy::Nothing {
                self.walls[number][side(way)] = Some(0.0);
                has_hit_wall = true;
            }
        }
        has_hit_wall
    }

    // A wall it felt can be a mistake. Returns whether it knew any.
    pub fn forget_walls(&mut self) -> bool {
        std::mem::take(&mut self.walls) != Walls::default()
    }

    // The first step of the cheapest way to a goal. Nobody can walk where there is no cost.
    pub fn way_to(
        &self,
        cost: impl Fn(Place) -> Option<u32>,
        is_goal: impl Fn(Place) -> bool,
        farthest: f64,
    ) -> Option<Way> {
        let limit = (farthest / STEP * f64::from(STRAIGHT)).round() as u32;
        let index = |(x, y): Way| ((y + REACH) * SIDE + x + REACH) as usize;
        let place = |(x, y): Way| (f64::from(x) * STEP, f64::from(y) * STEP);
        let mut best = vec![u32::MAX; (SIDE * SIDE) as usize];
        let mut open = BinaryHeap::from([Reverse((0, (0, 0), (0, 0)))]);
        best[index((0, 0))] = 0;
        while let Some(Reverse((spent, at, first))) = open.pop() {
            if spent > best[index(at)] {
                continue;
            }
            if spent > limit {
                return None;
            }
            if is_goal(place(at)) {
                return Some(first);
            }
            for way in WAYS {
                let next = (at.0 + way.0, at.1 + way.1);
                if next.0.abs() > REACH || next.1.abs() > REACH || self.is_behind_wall(place(next))
                {
                    continue;
                }
                let Some(times) = cost(place(next)) else {
                    continue;
                };
                let length = if way.0 == 0 || way.1 == 0 {
                    STRAIGHT
                } else {
                    DIAGONAL
                };
                let total = spent + length * times;
                if total < best[index(next)] {
                    best[index(next)] = total;
                    let first = if at == (0, 0) { way } else { first };
                    open.push(Reverse((total, next, first)));
                }
            }
        }
        None
    }
}
