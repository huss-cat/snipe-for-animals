use crate::model::{Model, Part};
use wda_core::{Image, Result};

const MODEL: &[u8] = include_bytes!("../../../model/chest.onnx");
const WIDTH: u32 = 1024;
const TALL: u32 = 640;
const WHOLE_WINDOW: Part = Part {
    window: 640.0,
    top: 0.0,
};
const BOX_ROWS: usize = 4;
const KINDS: usize = 6;
const SURE: f32 = 0.5;
// The line of a ring is thin and long, so the model is less sure where a piece of it ends.
const SURE_OF_RING: f32 = 0.2;
// The corners of its box hold only the tips of its wings.
const DRAGON_BODY: f64 = 0.85;
const PILE_FROM_ABOVE: std::ops::Range<f64> = 0.09..0.24;
const PILE_BODY: Place = (0.46, 0.38);
const RING_PIECE_HALF: f64 = 0.0074;
const SAME: f64 = 0.5;
const FLASH_BLUE: u8 = 55;
const BLINKING: usize = 3;

// Every length here is a share of the window's height. Places are seen from the character, which
// always stands in the middle, with the first number to the right and the second one down.
pub type Place = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pile,
    Circle,
    Lane,
    Ring,
    Chest,
    Dragon,
}

const ORDER: [Kind; KINDS] = [
    Kind::Pile,
    Kind::Circle,
    Kind::Lane,
    Kind::Ring,
    Kind::Chest,
    Kind::Dragon,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub middle: Place,
    pub turn: f64,
    pub long: f64,
    pub wide: f64,
}

impl Area {
    pub fn new(middle: Place, turn: f64, long: f64, wide: f64) -> Self {
        if long >= wide {
            return Self {
                middle,
                turn,
                long,
                wide,
            };
        }
        Self {
            middle,
            turn: turn + std::f64::consts::FRAC_PI_2,
            long: wide,
            wide: long,
        }
    }

    fn seen_from(&self, place: Place) -> (f64, f64) {
        let (across, down) = (place.0 - self.middle.0, place.1 - self.middle.1);
        let (sine, cosine) = self.turn.sin_cos();
        (
            (across * cosine + down * sine).abs(),
            (down * cosine - across * sine).abs(),
        )
    }

    pub fn middle_gap(&self, place: Place) -> f64 {
        (self.middle.0 - place.0).hypot(self.middle.1 - place.1)
    }

    pub fn gap(&self, place: Place) -> f64 {
        let (along, beside) = self.seen_from(place);
        (along - self.long / 2.0)
            .max(0.0)
            .hypot((beside - self.wide / 2.0).max(0.0))
    }

    // The character gets this near to the middle of a pile. Its corners are round.
    pub fn is_in_pile(&self, place: Place) -> bool {
        let (along, beside) = self.seen_from(place);
        (along / (self.long * PILE_BODY.0)).hypot(beside / (self.wide * PILE_BODY.1)) < 1.0
    }

    // Circles and lanes have round ends. Below zero is inside.
    pub fn gap_round(&self, place: Place) -> f64 {
        let (along, beside) = self.seen_from(place);
        (along - (self.long - self.wide) / 2.0)
            .max(0.0)
            .hypot(beside)
            - self.wide / 2.0
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Room {
    pub piles: Vec<Area>,
    pub warnings: Vec<Area>,
    pub ring: Option<f64>,
    pub dragon: Option<Area>,
    pub is_hitting: bool,
}

impl Room {
    // Seen from anywhere else, a pile has another size.
    pub fn piles_from_above(&self) -> usize {
        let fits = |pile: &&Area| PILE_FROM_ABOVE.contains(&pile.long);
        self.piles.iter().filter(fits).count()
    }

    pub fn usual_pile(&self) -> f64 {
        let mut sizes: Vec<f64> = self.piles.iter().map(|pile| pile.long).collect();
        sizes.sort_by(f64::total_cmp);
        sizes.get(sizes.len() / 2).copied().unwrap_or(0.0)
    }

    pub fn nearest_pile(&self) -> Option<&Area> {
        let away = |pile: &Area| pile.middle_gap((0.0, 0.0));
        self.piles
            .iter()
            .min_by(|one, other| away(one).total_cmp(&away(other)))
    }
}

pub struct Eye {
    model: Model,
}

impl Eye {
    pub fn load() -> Result<Self> {
        Ok(Self {
            model: Model::load(MODEL, WIDTH, TALL)?,
        })
    }

    fn look(&self, frame: &Image) -> Result<Vec<(Kind, Area)>> {
        let picture = self.model.cut_out(frame, WHOLE_WINDOW)?;
        Ok(found_in(&self.model.run(&picture, 1.0)?))
    }

    pub fn room(&self, frame: &Image) -> Result<Room> {
        let mut room = room_with(self.look(frame)?);
        room.is_hitting = shows_hit(frame, &room);
        Ok(room)
    }

    pub fn chest(&self, frame: &Image) -> Result<Option<Area>> {
        let found = self.look(frame)?;
        Ok(found
            .iter()
            .find(|(kind, _)| *kind == Kind::Chest)
            .map(|&(_, area)| area))
    }
}

// The surest come first.
fn room_with(found: Vec<(Kind, Area)>) -> Room {
    let mut room = Room::default();
    for (kind, area) in found {
        match kind {
            Kind::Pile => room.piles.push(area),
            Kind::Circle | Kind::Lane => room.warnings.push(area),
            Kind::Ring => {
                let away = area.gap((0.0, 0.0)) + RING_PIECE_HALF;
                room.ring = Some(room.ring.map_or(away, |nearest| nearest.min(away)));
            }
            Kind::Dragon => {
                room.dragon.get_or_insert(Area {
                    long: area.long * DRAGON_BODY,
                    wide: area.wide * DRAGON_BODY,
                    ..area
                });
            }
            Kind::Chest => {}
        }
    }
    room
}

// Until the first hit of the round, all piles blink together, and the dragon doesn't attack. A hit makes
// only one pile flash.
fn shows_hit(frame: &Image, room: &Room) -> bool {
    let Some(nearest) = room.nearest_pile() else {
        return false;
    };
    let others = room.piles.iter().filter(|pile| *pile != nearest);
    is_flashing(frame, nearest) && others.filter(|pile| is_flashing(frame, pile)).count() < BLINKING
}

// Gold has hardly any blue in it. A pile turns almost white with every hit, and fades within 0.2 s.
fn is_flashing(frame: &Image, pile: &Area) -> bool {
    let height = f64::from(frame.height);
    let pixel = |along: f64, side: u32| {
        (f64::from(side) / 2.0 + along * height).clamp(0.0, f64::from(side)) as u32
    };
    let (sine, cosine) = pile.turn.sin_cos();
    let half =
        |along: f64, beside: f64| f64::midpoint(pile.long * along.abs(), pile.wide * beside.abs());
    let (across, down) = (half(cosine, sine), half(sine, cosine));
    let (x, y) = pile.middle;
    let columns = pixel(x - across, frame.width)..pixel(x + across, frame.width);
    let rows = pixel(y - down, frame.height)..pixel(y + down, frame.height);
    let (mut lit, mut total) = (0, 0);
    for row in rows.step_by(2) {
        for column in columns.clone().step_by(2) {
            total += 1;
            lit += u32::from(frame.pixel(column, row)[0] > FLASH_BLUE);
        }
    }
    lit * 2 > total
}

// Four rows place the boxes, one row for each kind says how likely it is, and the last one turns them.
fn found_in(answer: &[f32]) -> Vec<(Kind, Area)> {
    let boxes = answer.len() / (BOX_ROWS + KINDS + 1);
    let row = |number: usize, at: usize| answer[number * boxes + at];
    let mut found: Vec<(f32, Kind, Area)> = (0..boxes)
        .filter_map(|at| {
            let (number, share) = (0..KINDS)
                .map(|number| (number, row(BOX_ROWS + number, at)))
                .max_by(|one, other| one.1.total_cmp(&other.1))?;
            let kind = ORDER[number];
            let least = if kind == Kind::Ring {
                SURE_OF_RING
            } else {
                SURE
            };
            (share >= least).then(|| {
                let size = |number: usize| f64::from(row(number, at)) / WHOLE_WINDOW.window;
                let middle = (
                    size(0) - f64::from(WIDTH) / WHOLE_WINDOW.window / 2.0,
                    size(1) - f64::from(TALL) / WHOLE_WINDOW.window / 2.0,
                );
                let turn = f64::from(row(BOX_ROWS + KINDS, at));
                (share, kind, Area::new(middle, turn, size(2), size(3)))
            })
        })
        .collect();
    found.sort_by(|one, other| other.0.total_cmp(&one.0));
    let mut kept: Vec<(Kind, Area)> = Vec::new();
    for (_, kind, area) in found {
        let is_known = kept.iter().any(|(other, better)| {
            let (across, down) = (
                area.middle.0 - better.middle.0,
                area.middle.1 - better.middle.1,
            );
            *other == kind && across.hypot(down) < SAME * better.wide
        });
        if !is_known {
            kept.push((kind, area));
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_two_dragons_it_keeps_the_surer_one() {
        let dragon = |across: f64| (Kind::Dragon, Area::new((across, 0.0), 0.0, 0.2, 0.2));
        let room = room_with(vec![dragon(0.1), dragon(-0.4)]);
        assert_eq!(room.dragon.map(|one| one.middle), Some((0.1, 0.0)));
    }
}
