use super::room::{Area, Place, Room};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

// Measured in the recordings, in window heights a second.
const SPEED: f64 = 0.127;
const STEP: f64 = 0.01;
const REACH: i32 = 50;
const SIDE: i32 = 2 * REACH + 1;
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
// How far the gun reaches depends on the way to the middle of a pile. In the recordings 9 of 10 hits
// landed from within 0.084, and at the corners, right beside the pile but from 0.093 on, none did.
const CLOSE_ENOUGH: f64 = 0.075;
const STILL_CLOSE: f64 = 0.1;
// A hit lands every 0.27 s.
const HITTING_FOR: f64 = 0.6;
const AHEAD: f64 = 0.03;
const PUSH_FOR: f64 = 2.5;
const SKIP_FOR: f64 = 10.0;
const THROUGH_PILE: u32 = 12;
const IN_DANGER: f64 = 0.02;
const CLEAR: f64 = 0.035;
// An attack lands 2 s after its warning shows. The character walks this far in 1.3 s.
const IN_TIME: f64 = 0.17;
// Whoever touches the dragon loses a fifth of the health and is knocked away.
const TOUCHES_DRAGON: f64 = -0.02;
const THROUGH_DRAGON: u32 = 40;
// Every bite in 13 rounds landed within 0.07 of the way to the circle.
const DIVE_WIDE: f64 = 0.1;
const CIRCLE_MOST: f64 = 0.2;
// A flash of a pile beside it can look like one big dragon on top of both, for up to 0.1 s.
const DRAGON_LEAPS: f64 = 0.06;
const LEAP_LASTS: f64 = 0.12;
// After its touch the character can't move for 1.6 s, just like at a wall.
const STUNNED: f64 = 1.5;
const RING_CLOSE: f64 = 0.1;
// Walking changes how fast a ring comes closer, and with that when to jump.
const STAND_FOR_RING: f64 = 0.15;
const SAME_THING: f64 = 0.05;
const TURNED_AFTER: f64 = 0.15;
const BUMP_AFTER: f64 = 0.3;
const BUMPED: f64 = 0.3;
const NEAR_WALL: f64 = 0.03;
const WALL_FORGOTTEN: f64 = 0.1;

pub type Way = (i32, i32);

// Near a wall the camera ends up behind it and sees nothing. It comes out again as the character walks
// back.
const UP: Way = (0, -1);
const NEAR_SIDE: f64 = 0.45;
const NEAR_BOTTOM: f64 = 0.25;
// In the recordings that began 0.39 below the entrance, where every round starts.
const LOWEST: f64 = 0.33;
// To the sides it began at 0.67.
const WIDEST: f64 = 0.6;
const PILES_ANYWHERE: usize = 2;
const BLIND_AFTER: f64 = 0.4;
const LOST_AFTER: f64 = 2.5;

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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Step {
    pub way: Way,
    pub jumps: bool,
}

#[derive(Default, Clone, Copy)]
struct Push {
    way: i32,
    seconds: f64,
    moved: f64,
}

type Walls = [[Option<f64>; 2]; 2];

// The walls don't look like anything the model knows. Walking against one shows where it is.
#[derive(Default)]
pub struct Walker {
    last: Room,
    way: Way,
    pushes: [Push; 2],
    walls: Walls,
    since_hit: f64,
    pushed_for: f64,
    skipped: Option<(Place, f64)>,
    in_danger_for: f64,
    stunned_for: f64,
    dragon: Option<Area>,
    leaping_for: f64,
    // On top of the character it turns see-through, and the model loses it.
    dragon_at: Option<Place>,
    blind_for: f64,
    below_start: f64,
    beside_start: f64,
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

// Everything lies still, so the character moved the other way.
fn moved(last: &Room, now: &Room) -> Place {
    let mut moves = (Vec::new(), Vec::new());
    for (before, after) in [(&last.piles, &now.piles), (&last.warnings, &now.warnings)] {
        for thing in after {
            let away = |other: &Area| {
                let (across, down) = (
                    other.middle.0 - thing.middle.0,
                    other.middle.1 - thing.middle.1,
                );
                across.hypot(down)
            };
            let same = before
                .iter()
                .min_by(|one, other| away(one).total_cmp(&away(other)))
                .filter(|other| away(other) < SAME_THING);
            if let Some(same) = same {
                moves.0.push(same.middle.0 - thing.middle.0);
                moves.1.push(same.middle.1 - thing.middle.1);
            }
        }
    }
    (middle_of(moves.0), middle_of(moves.1))
}

fn nearest(gaps: impl Iterator<Item = f64>) -> f64 {
    gaps.fold(f64::INFINITY, f64::min)
}

fn from_warnings(room: &Room, place: Place) -> f64 {
    nearest(room.warnings.iter().map(|one| one.gap_round(place)))
}

fn from_dragon(room: &Room, place: Place) -> f64 {
    nearest(room.dragon.iter().map(|one| one.gap_round(place)))
}

// The dragon dives onto a circle and bites whoever stands on its way there.
fn dive(from: Place, circle: Place, wide: f64) -> Area {
    let (across, down) = (circle.0 - from.0, circle.1 - from.1);
    let middle = (
        f64::midpoint(from.0, circle.0),
        f64::midpoint(from.1, circle.1),
    );
    Area::new(middle, down.atan2(across), across.hypot(down) + wide, wide)
}

fn from_piles(room: &Room, place: Place) -> f64 {
    nearest(room.piles.iter().map(|one| one.gap(place)))
}

fn is_in_pile(room: &Room, place: Place) -> bool {
    room.piles.iter().any(|one| one.is_in_pile(place))
}

fn effort(room: &Room, place: Place) -> u32 {
    if from_dragon(room, place) <= 0.0 {
        THROUGH_DRAGON
    } else if is_in_pile(room, place) {
        THROUGH_PILE
    } else {
        1
    }
}

impl Walker {
    fn is_behind_wall(&self, place: Place) -> bool {
        if place.1 > 0.0 && self.below_start + place.1 > LOWEST {
            return true;
        }
        if place.0 * self.beside_start > 0.0 && (self.beside_start + place.0).abs() > WIDEST {
            return true;
        }
        (0..2).any(|number| {
            let at = axis(place, number);
            self.walls[number][side(at.signum() as i32)].is_some_and(|wall| at.abs() > wall)
        })
    }

    fn steady_dragon(&mut self, seen: Option<Area>, seconds: f64) -> Option<Area> {
        let leaps = self
            .dragon
            .zip(seen)
            .is_some_and(|(last, now)| last.middle_gap(now.middle) > DRAGON_LEAPS);
        self.leaping_for = if leaps {
            self.leaping_for + seconds
        } else {
            0.0
        };
        if !leaps || self.leaping_for > LEAP_LASTS {
            self.leaping_for = 0.0;
            self.dragon = seen;
        }
        self.dragon
    }

    fn with_dive(&mut self, room: &Room) -> Room {
        let mut room = room.clone();
        if let Some(dragon) = room.dragon {
            self.dragon_at = Some(dragon.middle);
        }
        if let (&[circle], Some(from)) = (room.warnings.as_slice(), self.dragon_at)
            && circle.long < CIRCLE_MOST
        {
            room.warnings.push(dive(from, circle.middle, DIVE_WIDE));
        }
        room
    }

    fn feel_walls(&mut self, room: &Room, seconds: f64) {
        let moved = moved(&self.last, room);
        self.dragon_at = self
            .dragon_at
            .map(|place| (place.0 - moved.0, place.1 - moved.1));
        // Behind a wall the camera moves by itself, and faster than the character ever does.
        let most = 2.0 * SPEED * seconds;
        self.below_start += moved.1.clamp(-most, most);
        self.beside_start += moved.0.clamp(-most, most);
        self.skipped = self
            .skipped
            .map(|(place, left)| ((place.0 - moved.0, place.1 - moved.1), left - seconds))
            .filter(|(_, left)| *left > 0.0);
        for number in 0..2 {
            let along = axis(moved, number);
            for (toward, wall) in [-1.0, 1.0].into_iter().zip(&mut self.walls[number]) {
                *wall = wall
                    .map(|away| away - toward * along)
                    .filter(|away| (-NEAR_WALL..WALL_FORGOTTEN).contains(away))
                    .map(|away| away.max(0.0));
            }
            let way = if number == 0 { self.way.0 } else { self.way.1 };
            let push = &mut self.pushes[number];
            let is_stunned = self.stunned_for > 0.0;
            if is_stunned || way != push.way {
                *push = Push {
                    way,
                    ..Push::default()
                };
            }
            if is_stunned {
                continue;
            }
            push.seconds += seconds;
            // Until the game has drawn the turn, the character still goes where it went before.
            if way == 0 || push.seconds < TURNED_AFTER {
                continue;
            }
            push.moved += along * f64::from(way);
            if push.seconds < BUMP_AFTER {
                continue;
            }
            let is_straight = self.way.0 == 0 || self.way.1 == 0;
            let speed = if is_straight {
                SPEED
            } else {
                SPEED / 2_f64.sqrt()
            };
            let has_bumped = push.moved < BUMPED * speed * (push.seconds - TURNED_AFTER);
            *push = Push {
                way,
                seconds: TURNED_AFTER,
                moved: 0.0,
            };
            // Beside a pile, it is the pile that stops the character.
            if has_bumped && from_piles(room, (0.0, 0.0)) > NEAR_WALL {
                self.walls[number][side(way)] = Some(0.0);
            }
        }
    }

    fn way_to(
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

    fn leave(&self, room: &Room) -> Option<Way> {
        let is_safe = |place: Place| {
            from_warnings(room, place) > CLEAR
                && from_dragon(room, place) > 0.0
                && !is_in_pile(room, place)
        };
        let cost = |place: Place| Some(effort(room, place));
        let is_beside_pile = |place: Place| {
            room.piles
                .iter()
                .any(|pile| !self.is_skipped(pile) && pile.middle_gap(place) <= CLOSE_ENOUGH)
        };
        let is_best = |place: Place| is_safe(place) && is_beside_pile(place);
        let in_time = (IN_TIME - self.in_danger_for * SPEED).max(0.0);
        self.way_to(cost, is_best, in_time)
            .or_else(|| self.way_to(cost, is_safe, f64::INFINITY))
    }

    fn is_skipped(&self, pile: &Area) -> bool {
        self.skipped.is_some_and(|(place, _)| {
            (pile.middle.0 - place.0).hypot(pile.middle.1 - place.1) < SAME_THING
        })
    }

    // Only the flash of a pile shows that it is close enough. Until then the character walks on, right
    // against the pile.
    fn push(&mut self, room: &Room, seconds: f64) -> Option<Way> {
        let pile = *room.nearest_pile()?;
        let away = pile.middle_gap((0.0, 0.0));
        if self.is_skipped(&pile) || away > STILL_CLOSE {
            self.pushed_for = 0.0;
            return None;
        }
        if self.since_hit < HITTING_FOR && away <= CLOSE_ENOUGH {
            self.pushed_for = 0.0;
            return Some((0, 0));
        }
        if away > CLOSE_ENOUGH {
            return None;
        }
        self.pushed_for += seconds;
        if self.pushed_for > PUSH_FOR {
            self.pushed_for = 0.0;
            self.skipped = Some((pile.middle, SKIP_FOR));
            return None;
        }
        let (across, down) = pile.middle;
        let far = across.hypot(down).max(f64::EPSILON);
        let toward = |along: f64| (along / far * 1.3).round() as i32;
        let way = (toward(across), toward(down));
        let ahead = (f64::from(way.0) * AHEAD, f64::from(way.1) * AHEAD);
        if from_dragon(room, ahead) <= TOUCHES_DRAGON {
            return None;
        }
        Some(if from_warnings(room, ahead) <= IN_DANGER {
            (0, 0)
        } else {
            way
        })
    }

    fn go_to_pile(&self, room: &Room) -> Option<Way> {
        let from_wanted = |place| {
            nearest(
                room.piles
                    .iter()
                    .filter(|pile| !self.is_skipped(pile))
                    .map(|pile| pile.middle_gap(place)),
            )
        };
        self.way_to(
            |place| {
                let is_free = from_warnings(room, place) > IN_DANGER;
                is_free.then(|| effort(room, place))
            },
            |place| from_wanted(place) <= CLOSE_ENOUGH && from_dragon(room, place) > 0.0,
            f64::INFINITY,
        )
    }

    fn to_the_middle(&self) -> Way {
        let way = (
            if self.beside_start.abs() > NEAR_SIDE {
                -self.beside_start.signum() as i32
            } else {
                0
            },
            if self.below_start > NEAR_BOTTOM {
                -1
            } else {
                0
            },
        );
        if way == (0, 0) { UP } else { way }
    }

    pub fn is_lost(&self) -> bool {
        self.blind_for > LOST_AFTER
    }

    pub fn walk_on(&mut self) {
        self.blind_for = 0.0;
    }

    pub fn next(&mut self, room: &Room, seconds: f64) -> Step {
        let room = &Room {
            dragon: self.steady_dragon(room.dragon, seconds),
            ..room.clone()
        };
        self.blind_for = if room.piles_from_above() < PILES_ANYWHERE {
            self.blind_for + seconds
        } else {
            0.0
        };
        self.stunned_for = if from_dragon(room, (0.0, 0.0)) <= 0.0 {
            STUNNED
        } else {
            self.stunned_for - seconds
        };
        self.feel_walls(room, seconds);
        let seen = room;
        let room = &self.with_dive(seen);
        let is_closer = |ring: f64| self.last.ring.is_none_or(|last| ring < last);
        let coming = room.ring.filter(|&ring| is_closer(ring));
        let jumps = coming.is_some_and(|ring| ring <= RING_CLOSE);
        let waits_for_ring = coming.is_some_and(|ring| ring <= STAND_FOR_RING);
        self.since_hit = if room.is_hitting {
            0.0
        } else {
            self.since_hit + seconds
        };
        let is_in_danger = from_warnings(room, (0.0, 0.0)) <= IN_DANGER
            || from_dragon(room, (0.0, 0.0)) <= TOUCHES_DRAGON;
        self.in_danger_for = if is_in_danger {
            self.in_danger_for + seconds
        } else {
            0.0
        };
        let find = |walker: &Self| {
            if is_in_danger {
                walker.leave(room)
            } else {
                walker.go_to_pile(room)
            }
        };
        let push = if is_in_danger {
            None
        } else {
            self.push(room, seconds)
        };
        let mut way = push.or_else(|| find(self));
        if way.is_none() && self.walls != Walls::default() {
            self.walls = Walls::default();
            way = find(self);
        }
        if waits_for_ring && !is_in_danger {
            way = None;
        }
        if self.blind_for > BLIND_AFTER && !is_in_danger {
            way = Some(self.to_the_middle());
        }
        self.last = seen.clone();
        self.way = way.unwrap_or_default();
        Step {
            way: self.way,
            jumps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const LOOK: f64 = 1.0 / 30.0;
    const LATE: usize = 3;
    const ROUND: f64 = 120.0;
    const SEEN: Place = (0.8, 0.5);
    const WALLS: (Place, Place) = ((-0.8, -0.93), (0.82, 0.62));
    // Measured in five rounds: the box the model draws, and how near its middle the character gets, along
    // the pile and beside it. The corners are round.
    const PILE: Place = (0.152, 0.11);
    const PILE_BODY: Place = (0.07, 0.042);
    const PILE_BACK: f64 = 18.1;
    const HITS: f64 = 11.0 * 0.267;
    const GUN: f64 = 0.084;
    const FLASH: f64 = 0.13;
    const DRAGON: Place = (0.18, 0.14);
    // About 20 times a round, a flash beside the dragon made the model draw one box around both.
    const LIT_UP: f64 = 0.35;
    const LIT_FOR: f64 = 0.07;
    const LIT_SHARE: f64 = 0.2;
    const FLIGHT: f64 = 0.3;
    const BUMPS_EVERY: f64 = 2.4;
    // Measured in 71 circles of 13 rounds.
    const DIVES_FOR: f64 = 0.8;
    const BITES: f64 = 0.07;
    const KNOCKED: f64 = 1.6;
    const AIRBORNE: f64 = 0.51;
    const RING_SPEED: f64 = 0.25;
    const BLIND_FROM: f64 = 0.42;
    const BLIND_BESIDE: f64 = 0.66;
    // The piles of round 3, from where the character started.
    const PILES: [Place; 32] = [
        (-0.65, 0.24),
        (-0.63, -0.27),
        (-0.6, -0.02),
        (-0.58, -0.7),
        (-0.57, -0.5),
        (-0.45, 0.34),
        (-0.39, -0.18),
        (-0.35, 0.03),
        (-0.34, -0.67),
        (-0.31, -0.44),
        (-0.2, 0.22),
        (-0.13, -0.23),
        (-0.12, -0.03),
        (-0.11, -0.76),
        (-0.01, 0.37),
        (0.13, 0.05),
        (0.14, -0.17),
        (0.17, -0.68),
        (0.22, 0.25),
        (0.37, -0.45),
        (0.37, 0.01),
        (0.4, -0.22),
        (0.42, -0.73),
        (0.62, 0.1),
        (0.63, -0.35),
        (0.66, -0.12),
        (0.67, -0.59),
        (0.68, -0.81),
        (0.45, 0.33),
        (0.65, 0.42),
        (0.24, 0.5),
        (-0.25, 0.5),
    ];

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

    struct Attack {
        at: f64,
        shapes: Vec<Area>,
        lands: (f64, f64),
        rings: bool,
        has_hit: bool,
        hits: u32,
        dives_from: Option<Place>,
    }

    fn attack(at: f64, here: Place, dice: &mut Dice) -> Attack {
        let circle = |middle: Place, size: f64| Area::new(middle, 0.0, size, size);
        let kind = dice.roll();
        let (shapes, lands, rings) = if kind < 0.55 {
            let long = dice.between(0.35, 0.56);
            let off = dice.between(-0.25, 0.25) * long;
            let turn = dice.between(0.0, TAU);
            let middle = (here.0 + off * turn.cos(), here.1 + off * turn.sin());
            let lane = Area::new(middle, turn, long, dice.between(0.11, 0.145));
            (vec![lane], (2.0, 3.0), false)
        } else if kind < 0.83 {
            (vec![circle(here, 0.14)], (2.3, 2.4), false)
        } else if kind < 0.9 {
            let mut shapes = vec![circle(here, 0.105)];
            let start = dice.between(0.0, TAU);
            for number in 0..5 {
                let turn = start + f64::from(number) * TAU / 5.0;
                let middle = (here.0 + 0.115 * turn.cos(), here.1 + 0.115 * turn.sin());
                shapes.push(circle(middle, 0.105));
            }
            (shapes, (2.1, 2.6), false)
        } else {
            let (turn, off) = (dice.between(0.0, TAU), dice.between(0.0, 0.25));
            let middle = (here.0 + off * turn.cos(), here.1 + off * turn.sin());
            (vec![circle(middle, 0.09)], (2.0, 2.1), true)
        };
        Attack {
            at,
            shapes,
            lands,
            rings,
            has_hit: false,
            hits: 0,
            dives_from: None,
        }
    }

    struct Game {
        now: f64,
        here: Place,
        jumped: Option<f64>,
        broken: [f64; PILES.len()],
        hit_for: [f64; PILES.len()],
        attacks: Vec<Attack>,
        dice: Dice,
        broke: u32,
        flashes: bool,
        lit_until: f64,
        first_hit: Option<f64>,
        dragon: Area,
        flies_to: Place,
        bumped: Option<f64>,
        bumps: u32,
    }

    fn pile(number: usize, size: Place) -> Area {
        Area::new(PILES[number], 0.0, size.0, size.1)
    }

    fn is_in_body(middle: Place, place: Place) -> bool {
        ((place.0 - middle.0) / PILE_BODY.0).hypot((place.1 - middle.1) / PILE_BODY.1) < 1.0
    }

    fn lit_up_with(dragon: Place) -> Area {
        let (across, down) = dragon;
        let long = across.hypot(down) + DRAGON.0;
        Area::new((across / 2.0, down / 2.0), down.atan2(across), long, 0.2)
    }

    impl Game {
        fn stands(&self, number: usize) -> bool {
            self.now - self.broken[number] > PILE_BACK
        }

        fn is_free(&self, place: Place) -> bool {
            let ((left, top), (right, bottom)) = WALLS;
            (left..=right).contains(&place.0)
                && (top..=bottom).contains(&place.1)
                && (0..PILES.len()).all(|one| !self.stands(one) || !is_in_body(PILES[one], place))
        }

        fn rings(attack: &Attack, now: f64) -> impl Iterator<Item = f64> {
            let since = now - attack.at - attack.lands.1;
            let count = if attack.rings { 2 } else { 0 };
            (0..count)
                .map(move |ring| (since - f64::from(ring)) * RING_SPEED)
                .filter(|size| (0.01..0.9).contains(size))
        }

        fn seen(&mut self) -> Room {
            let here = self.here;
            let mut noise = |area: Area| {
                let middle = (
                    area.middle.0 - here.0 + self.dice.between(-0.002, 0.002),
                    area.middle.1 - here.1 + self.dice.between(-0.002, 0.002),
                );
                let is_seen = middle.0.abs() < SEEN.0 && middle.1.abs() < SEEN.1;
                (is_seen && self.dice.roll() > 0.02).then_some(Area { middle, ..area })
            };
            let now = self.now;
            let mut room = Room {
                is_hitting: self.flashes,
                dragon: noise(Area {
                    long: self.dragon.long * 1.2,
                    wide: self.dragon.wide * 1.2,
                    ..self.dragon
                }),
                ..Room::default()
            };
            if now < self.lit_until {
                let (x, y) = self.dragon.middle;
                room.dragon = Some(lit_up_with((x - here.0, y - here.1)));
            }
            for (number, broken) in self.broken.iter().enumerate() {
                if now - broken > PILE_BACK {
                    room.piles.extend(noise(pile(number, PILE)));
                }
            }
            for attack in &self.attacks {
                if (attack.at..attack.at + attack.lands.1).contains(&now) {
                    room.warnings
                        .extend(attack.shapes.iter().filter_map(|&shape| noise(shape)));
                }
                let middle = attack.shapes[0].middle;
                let away = (middle.0 - here.0).hypot(middle.1 - here.1);
                for size in Self::rings(attack, now) {
                    let line = (away - size).abs();
                    room.ring = Some(room.ring.map_or(line, |other: f64| other.min(line)));
                }
            }
            room
        }

        fn act(&mut self, step: Step) {
            if self.jumped.is_some_and(|at| self.now - at > AIRBORNE) {
                self.jumped = None;
            }
            if step.jumps && self.jumped.is_none() {
                self.jumped = Some(self.now);
            }
            let to = (
                self.flies_to.0 - self.dragon.middle.0,
                self.flies_to.1 - self.dragon.middle.1,
            );
            let left = to.0.hypot(to.1);
            if left > 0.01 {
                let share = (FLIGHT * LOOK / left).min(1.0);
                self.dragon.middle.0 += to.0 * share;
                self.dragon.middle.1 += to.1 * share;
                self.dragon.turn = if to.0.abs() > to.1.abs() {
                    0.0
                } else {
                    TAU / 4.0
                };
            }
            let after_touch = self.bumped.map_or(f64::INFINITY, |at| self.now - at);
            // Flying past, it did no harm in the recordings.
            let is_resting = left <= 0.01;
            if is_resting && self.dragon.gap_round(self.here) < 0.0 && after_touch > BUMPS_EVERY {
                self.bumped = Some(self.now);
                self.bumps += 1;
            }
            let is_knocked = self.bumped.is_some_and(|at| self.now - at < KNOCKED);
            let (x, y) = if is_knocked {
                (0.0, 0.0)
            } else {
                (f64::from(step.way.0), f64::from(step.way.1))
            };
            let far = SPEED * LOOK / x.hypot(y).max(1.0);
            for (across, down) in [(x * far, 0.0), (0.0, y * far)] {
                let place = (self.here.0 + across, self.here.1 + down);
                if self.is_free(place) {
                    self.here = place;
                }
            }
            let was_flashing = std::mem::take(&mut self.flashes);
            let near = (0..PILES.len())
                .filter(|&one| self.stands(one))
                .min_by(|&one, &other| {
                    let gap = |number| pile(number, PILE).middle_gap(self.here);
                    gap(one).total_cmp(&gap(other))
                });
            if let Some(near) = near.filter(|&one| pile(one, PILE).middle_gap(self.here) <= GUN) {
                self.flashes = self.hit_for[near] % 0.267 < FLASH;
                let is_near = self.dragon.middle_gap(self.here) < LIT_UP;
                if self.flashes && !was_flashing && is_near && self.dice.roll() < LIT_SHARE {
                    self.lit_until = self.now + LIT_FOR;
                }
                self.hit_for[near] += LOOK;
                self.first_hit.get_or_insert(self.now);
                if self.hit_for[near] >= HITS {
                    self.hit_for[near] = 0.0;
                    self.broken[near] = self.now;
                    self.broke += 1;
                }
            }
            let since_jump = self.jumped.map_or(0.0, |at| self.now - at);
            let is_high = (0.05..0.46).contains(&since_jump);
            for attack in &mut self.attacks {
                let since = self.now - attack.at;
                let is_circle = attack.shapes.len() == 1 && attack.shapes[0].long < 0.2;
                if is_circle && attack.dives_from.is_none() && since > attack.lands.0 - DIVES_FOR {
                    attack.dives_from = Some(self.dragon.middle);
                }
                if let Some(from) = attack.dives_from
                    && (attack.lands.0..attack.lands.0 + LOOK).contains(&since)
                {
                    let circle = attack.shapes[0].middle;
                    self.flies_to = circle;
                    if dive(from, circle, 2.0 * BITES).gap_round(self.here) < 0.0 {
                        self.bumped = Some(self.now);
                        self.bumps += 1;
                    }
                }
                let is_landing = (attack.lands.0..attack.lands.1).contains(&since);
                let is_inside = attack
                    .shapes
                    .iter()
                    .any(|shape| shape.gap_round(self.here) < 0.0);
                if is_landing && is_inside && !attack.has_hit {
                    attack.has_hit = true;
                    attack.hits += 1;
                }
                let middle = attack.shapes[0].middle;
                let away = (middle.0 - self.here.0).hypot(middle.1 - self.here.1);
                let touches = Self::rings(attack, self.now)
                    .any(|size| (away - size).abs() < RING_SPEED * LOOK / 2.0);
                if touches && !is_high {
                    attack.hits += 1;
                }
            }
            self.now += LOOK;
        }
    }

    fn play(seed: u64) -> (usize, usize, u32, u32, u32) {
        let mut game = Game {
            now: 0.0,
            here: (0.0, 0.0),
            jumped: None,
            broken: [-100.0; PILES.len()],
            hit_for: [0.0; PILES.len()],
            attacks: Vec::new(),
            dice: Dice(seed),
            broke: 0,
            flashes: false,
            lit_until: 0.0,
            first_hit: None,
            dragon: Area::new((0.0, -0.5), 1.5, DRAGON.0, DRAGON.1),
            flies_to: (0.0, -0.5),
            bumped: None,
            bumps: 0,
        };
        let mut walker = Walker::default();
        let mut blind = 0;
        let mut late = vec![Step::default(); LATE];
        while game.now < ROUND {
            // The dragon starts with the first hit.
            if game
                .first_hit
                .is_some_and(|hit| game.now > hit + 4.0 + 7.4 * game.attacks.len() as f64)
            {
                let attack = attack(game.now, game.here, &mut game.dice);
                let (turn, off) = (game.dice.between(0.0, TAU), game.dice.between(0.2, 0.35));
                game.flies_to = (
                    game.here.0 + off * turn.cos(),
                    game.here.1 + off * turn.sin(),
                );
                game.attacks.push(attack);
            }
            let room = if game.here.1 > BLIND_FROM || game.here.0.abs() > BLIND_BESIDE {
                blind += 1;
                Room::default()
            } else {
                game.seen()
            };
            late.push(walker.next(&room, LOOK));
            let step = late.remove(0);
            game.act(step);
        }
        let hurt = game.attacks.iter().filter(|one| one.hits > 0).count();
        (game.attacks.len(), hurt, game.broke, game.bumps, blind)
    }

    #[test]
    fn it_walks_back_when_a_wall_hides_everything_and_then_asks_for_the_view() {
        let mut walker = Walker::default();
        let looks = |walker: &mut Walker, seconds: f64| {
            let count = (seconds / LOOK) as usize;
            (0..count)
                .map(|_| walker.next(&Room::default(), LOOK))
                .last()
                .expect("a look")
        };
        assert_eq!(looks(&mut walker, 1.0).way, UP);
        assert!(!walker.is_lost());
        walker.beside_start = 0.6;
        assert_eq!(looks(&mut walker, 0.1).way, (-1, 0));
        looks(&mut walker, 2.0);
        assert!(walker.is_lost());
        let two = [(0.3, 0.0), (0.0, 0.3)].map(|middle| Area::new(middle, 0.0, PILE.0, PILE.1));
        let room = Room {
            piles: two.to_vec(),
            ..Room::default()
        };
        walker.next(&room, LOOK);
        assert!(!walker.is_lost());
    }

    // The camera slides along the wall and shows some piles for a moment, much closer than usual.
    #[test]
    fn it_still_knows_the_way_back_after_a_glimpse_through_the_wall() {
        let mut walker = Walker {
            beside_start: -0.63,
            ..Walker::default()
        };
        let glimpse = |across: f64| Room {
            piles: [(0.3, -0.3), (0.5, 0.1), (0.6, -0.1)]
                .map(|(x, y)| Area::new((x + across, y), 0.0, PILE.0, PILE.1))
                .to_vec(),
            ..Room::default()
        };
        for number in 0..8 {
            walker.next(&glimpse(-0.03 * f64::from(number)), LOOK);
        }
        let looks = (1.0 / LOOK) as usize;
        let step = (0..looks)
            .map(|_| walker.next(&Room::default(), LOOK))
            .last();
        assert_eq!(step.expect("a look").way, (1, 0));
    }

    #[test]
    fn it_never_walks_to_where_a_side_wall_hides_everything() {
        for side in [-1.0, 1.0] {
            let mut walker = Walker {
                beside_start: side * 0.59,
                ..Walker::default()
            };
            let room = Room {
                piles: vec![Area::new((side * 0.2, 0.0), 0.0, PILE.0, PILE.1)],
                ..Room::default()
            };
            assert_eq!(walker.next(&room, LOOK).way, (0, 0));
        }
    }

    #[test]
    fn it_keeps_hitting_when_a_flash_lights_up_the_dragon() {
        let mut walker = Walker::default();
        let room = |dragon: Area, is_hitting: bool| Room {
            piles: vec![Area::new((0.0, 0.065), 0.0, PILE.0, PILE.1)],
            dragon: Some(dragon),
            is_hitting,
            ..Room::default()
        };
        let beside = (0.25, 0.05);
        let dragon = Area::new(beside, 0.0, DRAGON.0, DRAGON.1);
        assert_eq!(walker.next(&room(dragon, true), LOOK).way, (0, 0));
        for _ in 0..2 {
            let step = walker.next(&room(lit_up_with(beside), true), LOOK);
            assert_eq!(step.way, (0, 0));
        }
        let near = Area::new((0.05, 0.0), 0.0, DRAGON.0, DRAGON.1);
        let ways = (0..8).map(|_| walker.next(&room(near, true), LOOK).way);
        assert_ne!(ways.last(), Some((0, 0)), "a dragon that stays is real");
    }

    #[test]
    fn it_steps_back_into_reach_right_after_a_hit() {
        let mut walker = Walker::default();
        let room = |down: f64, is_hitting: bool| Room {
            piles: vec![Area::new((0.0, down), 0.0, PILE.0, PILE.1)],
            is_hitting,
            ..Room::default()
        };
        assert_eq!(walker.next(&room(0.07, true), LOOK).way, (0, 0));
        assert_eq!(walker.next(&room(0.09, false), LOOK).way, (0, 1));
    }

    #[test]
    fn it_hits_a_pile_from_its_corner() {
        let mut walker = Walker::default();
        let room = Room {
            piles: vec![Area::new((-0.075, -0.045), 0.0, PILE.0, PILE.1)],
            ..Room::default()
        };
        assert_eq!(walker.next(&room, LOOK).way, (-1, -1));
    }

    #[test]
    fn it_takes_no_stun_for_a_wall() {
        let mut walker = Walker::default();
        let pile = Area::new((0.2, 0.0), 0.0, PILE.0, PILE.1);
        let dragon = |gap: f64| Area::new((-0.07 - gap, 0.0), 0.0, DRAGON.1, DRAGON.1);
        let room = |gap: f64| Room {
            piles: vec![pile, Area::new((-0.2, 0.3), 0.0, PILE.0, PILE.1)],
            dragon: Some(dragon(gap)),
            ..Room::default()
        };
        walker.next(&room(-0.01), LOOK);
        let looks = (KNOCKED / LOOK) as usize;
        assert!((0..looks).all(|_| walker.next(&room(0.01), LOOK).way == (1, 0)));
    }

    #[test]
    fn it_stays_out_of_the_way_of_the_diving_dragon() {
        let mut walker = Walker::default();
        let circle = Area::new((0.0, 0.0), 0.0, 0.14, 0.14);
        let toward_dragon = Area::new((0.17, 0.0), 0.0, PILE.0, PILE.1);
        let behind = Area::new((-0.27, 0.0), 0.0, PILE.0, PILE.1);
        let room = |dragon| Room {
            piles: vec![toward_dragon, behind],
            warnings: vec![circle],
            dragon,
            ..Room::default()
        };
        let dragon = Area::new((0.32, 0.0), 0.0, DRAGON.0, DRAGON.1);
        assert!(walker.next(&room(Some(dragon)), LOOK).way.0 <= 0);
        assert!(walker.next(&room(None), LOOK).way.0 <= 0, "see-through");
    }

    #[test]
    fn it_gets_out_of_nine_of_ten_attacks_and_still_breaks_piles() {
        let rounds: Vec<_> = std::thread::scope(|scope| {
            let games: Vec<_> = (1..=20)
                .map(|seed| scope.spawn(move || play(seed * 0x9E37_79B9)))
                .collect();
            let end = |game: std::thread::ScopedJoinHandle<_>| game.join().expect("a whole round");
            games.into_iter().map(end).collect()
        });
        let attacks: usize = rounds.iter().map(|round| round.0).sum();
        let hurt: usize = rounds.iter().map(|round| round.1).sum();
        let broke: u32 = rounds.iter().map(|round| round.2).sum();
        let bumps: u32 = rounds.iter().map(|round| round.3).sum();
        let blind: u32 = rounds.iter().map(|round| round.4).sum();
        assert_eq!(blind, 0, "looks behind a wall");
        assert!(bumps <= 4 * rounds.len() as u32, "{bumps} bumps");
        assert!(hurt * 10 <= attacks, "{hurt} of {attacks} attacks hit");
        assert!(broke >= 20 * rounds.len() as u32, "only {broke} piles");
    }
}
