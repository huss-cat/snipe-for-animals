// The table of the mine and the ways through it come from the Snipe For Animals Macro by Jackappleteam,
// https://github.com/jackappleteam/snipe-for-animals-macro at acd4e41, under the GPL-3.0 in LICENSE beside
// this file. The places of the lights and crystals are corrected with our own recordings.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

// In the table, 1 is 18.2 floor tiles. The first number goes to the right and the second one up.
pub type Spot = (f64, f64);

pub const TILE: f64 = 1.0 / 18.2;
const LEFT: f64 = -2.44;
const BOTTOM: f64 = -1.24;
const SQUARE: f64 = 0.08;
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
const TIGHT: u32 = 2;
const NOWHERE: u32 = u32::MAX;
// A statue leans over the light beside it.
const LEANS: f64 = 0.17;

// # is a wall, I stops the flame, o is something low, g is gold and . is free floor.
const FLOOR: [&str; 60] = [
    "##################################################################",
    "##################################################################",
    "######################################o###########################",
    "##################################oooo..ooooo#####################",
    "################################oooooo..ooooIII###################",
    "##############################...oooooo.ooooIIIo.#################",
    "#############################....oooooo...ooIIIg..################",
    "############################......ooooo...ooooII...###############",
    "############################......oooo.....oooIIoo..##############",
    "###########################..........................#############",
    "###########################....................oo.....############",
    "###########################.....................o.oo..oo##########",
    "###########################.......................oo..Ioo#########",
    "##########################............................IIgg########",
    "##########################............oo..............IIgg########",
    "#######...##############....oo........oo...............oooo#######",
    "######.....................oooo..........oo............ooooo######",
    "#####......................oooo.....gg...oo............oooooo#####",
    "####........................oo......gg...oogg.....g....oooooo#####",
    "###.....................................oo.g......gg...ooooooo####",
    "##.....................................................oooooooo###",
    "#............................II........................oooo.ooo###",
    "#............................II........................ooo..ggo###",
    "#....................................................oo.....g..###",
    "#....................II.................I............oo....o...###",
    "#....IIIII..........III...........oo...IIIg...............oo...###",
    "##...IIIIIIII.......III..........oooo...Iggg.........gg.....o..###",
    "##..IIIIIIIII......IIIII.........ooo..........gg.....gg...oog..###",
    "##..IIIIIIIII......IIIIIo.........oo..................oooooogg.###",
    "##..oIIIIIIII......IIIIIooo.....o..................oo..o..oo...###",
    "##..IIIIIIIII......IIIIIoooo.....oooo..............oo.....o....###",
    "##..IIIIIIIII......IIIII.oo........oo......oo......oo.....I....###",
    "##...IIIIIIII......IIIII...........................oo....III...###",
    "##...IIIIIIIo........I...............I...........ggoo....oIoggo###",
    "##.....oooooo.......................II..o........ggoo....oooogo###",
    "##.....oooooo....oo.oo..............II..o................oooooo###",
    "##.....oooooo...ooo.oo...............goo..................ooooo###",
    "##.....goo...........ooo...II.........oo.....II...........oooII###",
    "####.................oooo..II.........o.......Ioo.........oooII###",
    "######..........gg...ooo...II...................oo....gg..ooooI###",
    "#######..........g....................................gg.ooooo####",
    "#######oooo.......ooo................oo...................ooo#####",
    "########ooooo.....oo.................o.....o............Iogo######",
    "########oooooo............oo...............o...........IIIgg######",
    "#########oooo..............ooo..............gg....oo...II.o#######",
    "#########oogo........gg......g..............gg....oo......########",
    "##########oIIooo.....gg.....gg....................gg..ooo#########",
    "###########IIoooo.................................g....o##########",
    "############oooooo.....................................###########",
    "#############ooooo....................................############",
    "##############oggoooo............................ooog#############",
    "###############ogooooo.......o.........oo........oII##############",
    "################oooooo......oo..................ooII##############",
    "#################ooogooo........................ooI###############",
    "##################oggoooo....................ooooo################",
    "####################ooIIo....................oooo#################",
    "#######################IIgg.............gIIIooooo#################",
    "#########################go..gII........ggIIoooo##################",
    "############################ggI###.....###########################",
    "##################################################################",
];

pub const LIGHTS: [Spot; 19] = [
    (1.167, 0.473),
    (0.026, -0.96),
    (0.472, 0.674),
    (0.956, -0.889),
    (0.89, 1.429),
    (-0.106, 0.509),
    (2.157, 0.884),
    (2.024, 0.158),
    (-1.35, -0.099),
    (1.59, -0.536),
    (1.883, 2.351),
    (1.202, 2.827),
    (0.053, 1.735),
    (-0.702, 1.419),
    (-1.845, 1.057),
    (-1.284, -0.453),
    (-0.863, 1.45),
    (-1.924, 1.655),
    (-2.029, 1.117),
];

// In the order of a round through the whole mine, so it is never far from one to the next.
pub const CRYSTALS: [Spot; 28] = [
    (-0.087, -1.089),
    (-0.399, -0.984),
    (-0.807, -0.766),
    (-1.183, -0.486),
    (-1.522, -0.104),
    (-1.834, 0.628),
    (-1.072, 0.448),
    (-0.686, -0.039),
    (-0.06, -0.124),
    (0.603, 0.66),
    (0.966, 1.461),
    (0.495, 2.131),
    (1.041, 2.037),
    (1.579, 2.007),
    (1.342, 2.996),
    (2.127, 2.417),
    (2.406, 1.731),
    (2.423, 1.286),
    (1.891, 1.425),
    (1.315, 1.38),
    (1.562, 0.852),
    (1.99, 0.362),
    (2.471, 0.875),
    (2.252, 0.088),
    (1.604, -0.197),
    (1.748, -0.546),
    (1.197, -0.072),
    (0.816, -1.033),
];

// Up on the steps, where the flame doesn't get from below. They only help to tell the place.
pub const HIGH_CRYSTALS: [Spot; 19] = [
    (-1.729, 1.1),
    (-1.591, 1.262),
    (-2.046, 1.579),
    (-1.828, 1.632),
    (-1.6, 1.7),
    (-2.131, 1.24),
    (0.66, 3.21),
    (-1.719, 1.387),
    (-1.885, 1.276),
    (-0.93, 1.567),
    (-1.948, 1.336),
    (-1.899, 0.743),
    (-0.788, 1.968),
    (-1.184, 0.57),
    (-0.642, 1.618),
    (-0.594, 1.983),
    (-0.196, -0.06),
    (-1.792, 0.931),
    (-0.658, 1.92),
];

// What the flame doesn't get past, and how large it is.
const TALL: [(f64, f64, f64); 23] = [
    (1.21, 0.52, 0.06),
    (0.53, 0.78, 0.06),
    (0.95, -1.0, 0.06),
    (0.8, 1.52, 0.06),
    (0.04, -1.07, 0.06),
    (2.25, 0.95, 0.05),
    (2.07, 0.06, 0.06),
    (-0.2, 0.5, 0.07),
    (-1.47, -0.19, 0.06),
    (1.65, -0.63, 0.06),
    (1.95, 2.46, 0.06),
    (1.3, 2.92, 0.06),
    (-0.05, 1.8, 0.06),
    (-0.7, 1.53, 0.07),
    (-0.6, -0.95, 0.09),
    (2.57, 0.5, 0.08),
    (1.2, 3.12, 0.1),
    (-0.72, 1.08, 0.16),
    (-0.72, 1.3, 0.16),
    (-1.6, 1.05, 0.17),
    (-1.6, 1.3, 0.17),
    (-1.85, 1.05, 0.2),
    (-1.85, 1.35, 0.2),
];

pub const PRESS: Spot = (-0.585, 0.885);

pub fn apart(one: Spot, other: Spot) -> f64 {
    (one.0 - other.0).hypot(one.1 - other.1)
}

pub fn along(from: Spot, turn: f64, far: f64) -> Spot {
    (from.0 + far * turn.sin(), from.1 + far * turn.cos())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    Wall,
    Thing,
    Tight,
    Free,
}

struct Shut {
    square: usize,
    was: Ground,
    until: f64,
}

// How far it is to walk from every square to the nearest goal.
pub struct Field(Vec<u32>);

pub struct Mine {
    ground: Vec<Ground>,
    wide: usize,
    tall: Vec<(f64, f64, f64)>,
    shut: Vec<Shut>,
    pub changes: u32,
}

impl Mine {
    pub fn new() -> Self {
        let wide = FLOOR[0].len();
        let mut ground: Vec<Ground> = FLOOR
            .iter()
            .rev()
            .flat_map(|row| row.bytes())
            .map(|sign| match sign {
                b'#' => Ground::Wall,
                b'.' => Ground::Free,
                _ => Ground::Thing,
            })
            .collect();
        let tight: Vec<usize> = (wide..ground.len() - wide)
            .filter(|&at| {
                let beside = [at - 1, at + 1, at - wide, at + wide];
                ground[at] == Ground::Free
                    && beside
                        .iter()
                        .any(|&other| matches!(ground[other], Ground::Wall | Ground::Thing))
            })
            .collect();
        for at in tight {
            ground[at] = Ground::Tight;
        }
        let mut tall = Vec::new();
        for (x, y, size) in TALL {
            let light = LIGHTS
                .into_iter()
                .find(|&light| apart(light, (x, y)) < LEANS);
            match light {
                None => tall.push((x, y, size)),
                Some(light) => tall.extend((0..4).map(|step| {
                    let share = f64::from(step) / 3.0;
                    (x + (light.0 - x) * share, y + (light.1 - y) * share, size)
                })),
            }
        }
        Self {
            ground,
            wide,
            tall,
            shut: Vec::new(),
            changes: 0,
        }
    }

    fn square(&self, at: Spot) -> usize {
        let column = ((at.0 - LEFT) / SQUARE).clamp(0.0, self.wide as f64 - 1.0) as usize;
        let row = ((at.1 - BOTTOM) / SQUARE).clamp(0.0, FLOOR.len() as f64 - 1.0) as usize;
        row * self.wide + column
    }

    fn middle(&self, square: usize) -> Spot {
        (
            LEFT + ((square % self.wide) as f64 + 0.5) * SQUARE,
            BOTTOM + ((square / self.wide) as f64 + 0.5) * SQUARE,
        )
    }

    pub fn is_wall(&self, at: Spot) -> bool {
        self.ground[self.square(at)] == Ground::Wall
    }

    pub fn is_open(&self, at: Spot) -> bool {
        matches!(self.ground[self.square(at)], Ground::Free | Ground::Tight)
    }

    pub fn is_tight(&self, at: Spot) -> bool {
        self.ground[self.square(at)] == Ground::Tight
    }

    // Something is there that isn't in the table, or only for a while.
    pub fn shut(&mut self, at: Spot, until: f64) {
        let square = self.square(at);
        if self.is_open(at) {
            self.shut.push(Shut {
                square,
                was: self.ground[square],
                until,
            });
            self.ground[square] = Ground::Thing;
            self.changes += 1;
        }
    }

    pub fn reopen(&mut self, now: f64) {
        while let Some(at) = self.shut.iter().position(|one| one.until <= now) {
            let one = self.shut.remove(at);
            self.ground[one.square] = one.was;
            self.changes += 1;
        }
    }

    // Whether nothing that stops the flame is in the straight line between two places.
    pub fn is_clear(&self, from: Spot, to: Spot, room: f64) -> bool {
        let (across, up) = (to.0 - from.0, to.1 - from.1);
        let long = (across * across + up * up).max(f64::EPSILON);
        self.tall.iter().all(|&(x, y, size)| {
            let share = (((x - from.0) * across + (y - from.1) * up) / long).clamp(0.0, 1.0);
            let nearest = (from.0 + share * across, from.1 + share * up);
            apart(nearest, (x, y)) >= size * room
        })
    }

    pub fn squares_around(&self, at: Spot, far: f64) -> impl Iterator<Item = Spot> + '_ {
        let steps = (far / SQUARE).ceil() as i32;
        (-steps..=steps).flat_map(move |up| {
            (-steps..=steps).filter_map(move |across| {
                let near = (
                    at.0 + f64::from(across) * SQUARE,
                    at.1 + f64::from(up) * SQUARE,
                );
                let middle = self.middle(self.square(near));
                (self.is_open(middle) && apart(middle, at) <= far).then_some(middle)
            })
        })
    }

    // The effort says how many times harder a place is to cross.
    pub fn field(&self, goals: &[Spot], effort: impl Fn(Spot) -> u32) -> Field {
        let mut far = vec![NOWHERE; self.ground.len()];
        let mut open = BinaryHeap::new();
        for &goal in goals {
            far[self.square(goal)] = 0;
            open.push(Reverse((0, self.square(goal))));
        }
        while let Some(Reverse((spent, at))) = open.pop() {
            if spent > far[at] {
                continue;
            }
            for up in -1_i32..=1 {
                for across in -1_i32..=1 {
                    let place = self.middle(at);
                    let next = (
                        place.0 + f64::from(across) * SQUARE,
                        place.1 + f64::from(up) * SQUARE,
                    );
                    let cuts_corner = up != 0
                        && across != 0
                        && !(self.is_open((next.0, place.1)) && self.is_open((place.0, next.1)));
                    if (up, across) == (0, 0) || !self.is_open(next) || cuts_corner {
                        continue;
                    }
                    let length = if up == 0 || across == 0 {
                        STRAIGHT
                    } else {
                        DIAGONAL
                    };
                    let tight = if self.is_tight(next) { TIGHT } else { 1 };
                    let total = spent + length * tight * effort(next);
                    let square = self.square(next);
                    if total < far[square] {
                        far[square] = total;
                        open.push(Reverse((total, square)));
                    }
                }
            }
        }
        Field(far)
    }

    // In tiles. Also from a place that is a bit inside of something.
    pub fn left(&self, field: &Field, from: Spot) -> Option<f64> {
        [0, 1, 3].into_iter().find_map(|ring: i32| {
            let mut best: Option<f64> = None;
            for up in -ring..=ring + 1 {
                for across in -ring..=ring + 1 {
                    let near = (
                        from.0 + (f64::from(across) - 0.5) * SQUARE,
                        from.1 + (f64::from(up) - 0.5) * SQUARE,
                    );
                    let square = self.square(near);
                    if field.0[square] < NOWHERE {
                        let gap = apart(self.middle(square), from);
                        let total = f64::from(field.0[square]) / f64::from(STRAIGHT) * SQUARE + gap;
                        best = Some(best.map_or(total, |other| other.min(total)));
                    }
                }
            }
            best.map(|total| total / TILE)
        })
    }
}
