use super::view::HEIGHT;
use crate::model::{Device, Model, Part, Runner};
use huss_notifier::animals::{ANIMALS, Animal};
use huss_notifier::game::{AREAS, RARITIES};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};
use wda_core::{Error, Image, Result};

const MODEL: &[u8] = include_bytes!("../../model/animals.onnx");
const WIDTH: u32 = 736;
const TALL: u32 = 384;
const SCOPE: Part = Part {
    window: 864.0,
    top: 270.0,
};
// The Farm zone as the pistol shows it, where the animals look as large as in the scope.
pub const PISTOL: Part = Part {
    window: 648.0,
    top: 249.0,
};
const FADED_IN: f32 = 110.0;
const LEAST_SHARE: f32 = 0.2;
const SURE: f32 = 0.5;
const SAME: f64 = 0.6;
// The word is always right above its animal.
const BESIDE_WORD: f64 = 76.0;
const BELOW_WORD: RangeInclusive<f64> = -35.0..=98.0;
const TALLER_THAN_WORD: f64 = 19.0;

pub fn rank(animal: &Animal) -> usize {
    RARITIES
        .iter()
        .position(|&rarity| rarity == animal.rarity)
        .unwrap_or(0)
}

pub fn area(animal: &Animal) -> usize {
    AREAS
        .iter()
        .position(|&area| area == animal.area)
        .unwrap_or(0)
}

pub fn named(name: &str) -> Option<&'static Animal> {
    ANIMALS.iter().find(|animal| animal.name == name)
}

pub fn living(rank_wanted: usize, areas: &RangeInclusive<usize>) -> Vec<&'static Animal> {
    ANIMALS
        .iter()
        .filter(|animal| rank(animal) == rank_wanted && areas.contains(&area(animal)))
        .collect()
}

pub fn rarity_name(rank: usize) -> String {
    let (first, rest) = RARITIES[rank].split_at(1);
    first.to_owned() + &rest.to_lowercase()
}

#[derive(Clone, Copy)]
pub struct Spotted {
    pub animal: &'static Animal,
    pub share: f32,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub feet: f64,
}

impl Spotted {
    pub fn is_sure(&self) -> bool {
        self.share >= SURE
    }

    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.feet - self.top
    }

    pub fn is_whole(&self, part: Part) -> bool {
        let edge = (f64::from(WIDTH) / 2.0 - 1.0) * HEIGHT / part.window;
        self.left > -edge && self.right < edge
    }

    fn is_under(&self, (x, y): (f64, f64)) -> bool {
        (f64::midpoint(self.left, self.right) - x).abs() < BESIDE_WORD
            && BELOW_WORD.contains(&(self.top - y))
            && self.feet > y + TALLER_THAN_WORD
    }

    fn is_same(&self, other: &Self) -> bool {
        let across = self.right.min(other.right) - self.left.max(other.left);
        let down = self.feet.min(other.feet) - self.top.max(other.top);
        let shared = across.max(0.0) * down.max(0.0);
        let area = |one: &Self| one.width() * one.height();
        shared > SAME * (area(self) + area(other) - shared)
    }
}

pub struct Detector {
    model: Model,
    animals: Vec<&'static Animal>,
}

fn missing_light(picture: &Image) -> f32 {
    let pixels = picture.data.as_chunks::<4>().0;
    let sum: u32 = pixels
        .iter()
        .step_by(16)
        .flat_map(|[blue, green, red, _]| [blue, green, red])
        .map(|&color| u32::from(color))
        .sum();
    let average = sum as f32 / (pixels.len().div_ceil(16) * 3) as f32;
    (FADED_IN / average.max(1.0)).max(1.0)
}

impl Detector {
    pub fn load() -> Result<Self> {
        Self::load_file(MODEL)
    }

    pub fn load_file(file: &[u8]) -> Result<Self> {
        Self::with(Model::load(file, WIDTH, TALL)?)
    }

    pub fn load_on(device: Device) -> Result<Self> {
        Self::with(Model::load_on(device, MODEL, WIDTH, TALL)?)
    }

    fn with(model: Model) -> Result<Self> {
        let animals = model
            .about("animals")?
            .lines()
            .map(|name| {
                named(name).ok_or_else(|| Error::new(format!("The model knows a strange {name}")))
            })
            .collect::<Result<_>>()?;
        Ok(Self { model, animals })
    }

    pub fn runner(&self) -> &Runner {
        self.model.runner()
    }

    pub fn knows(&self, animal: &Animal) -> bool {
        self.animals.iter().any(|known| known.name == animal.name)
    }

    #[cfg(test)]
    #[must_use]
    pub fn forgetting(mut self, name: &str) -> Self {
        self.animals.retain(|animal| animal.name != name);
        self
    }

    pub fn look(&self, frame: &Image) -> Result<Scene> {
        self.look_at(&self.model.cut_out(frame, SCOPE)?, SCOPE, 1.0)
    }

    pub fn look_through_pistol(&self, frame: &Image) -> Result<Scene> {
        let picture = self.model.cut_out(frame, PISTOL)?;
        self.look_at(&picture, PISTOL, missing_light(&picture))
    }

    // The steps of `look`, each with the time it took.
    pub fn look_timed(&self, frame: &Image) -> Result<(Vec<Spotted>, [Duration; 5])> {
        let mut last = Instant::now();
        let mut lap = || {
            let now = Instant::now();
            now.duration_since(std::mem::replace(&mut last, now))
        };
        let picture = self.model.cut_out(frame, SCOPE)?;
        let cut = lap();
        self.model.fill(&picture, 1.0)?;
        let filled = lap();
        self.model.evaluate()?;
        let evaluated = lap();
        let shares = self.model.answer()?;
        let copied = lap();
        let found = self.scene(SCOPE, shares).animals();
        Ok((found, [cut, filled, evaluated, copied, lap()]))
    }

    fn look_at(&self, picture: &Image, part: Part, light: f32) -> Result<Scene> {
        Ok(self.scene(part, self.model.run(picture, light)?))
    }

    fn scene(&self, part: Part, shares: Vec<f32>) -> Scene {
        Scene {
            part,
            animals: self.animals.clone(),
            boxes: shares.len() / (4 + self.animals.len()),
            shares,
        }
    }
}

// What the model says about a picture: four rows place the boxes, and one row for each animal says
// how likely it is in each.
pub struct Scene {
    part: Part,
    animals: Vec<&'static Animal>,
    boxes: usize,
    shares: Vec<f32>,
}

impl Scene {
    fn row(&self, number: usize) -> &[f32] {
        &self.shares[number * self.boxes..][..self.boxes]
    }

    fn spotted(&self, at: usize, animal: &'static Animal, share: f32) -> Spotted {
        let [x, y, wide, tall] = [0, 1, 2, 3].map(|row| f64::from(self.row(row)[at]));
        let across = x - f64::from(WIDTH) / 2.0;
        let down = y + self.part.top - self.part.window / 2.0;
        let units = HEIGHT / self.part.window;
        Spotted {
            animal,
            share,
            left: (across - wide / 2.0) * units,
            right: (across + wide / 2.0) * units,
            top: (down - tall / 2.0) * units,
            feet: (down + tall / 2.0) * units,
        }
    }

    pub fn animals(&self) -> Vec<Spotted> {
        // Row by row, because the numbers of one box lie far apart.
        let mut best = vec![(0, f32::MIN); self.boxes];
        for number in 0..self.animals.len() {
            for (kept, &share) in best.iter_mut().zip(self.row(4 + number)) {
                if share >= kept.1 {
                    *kept = (number, share);
                }
            }
        }
        let mut found: Vec<Spotted> = best
            .into_iter()
            .enumerate()
            .filter(|(_, (_, share))| *share >= LEAST_SHARE)
            .map(|(at, (number, share))| self.spotted(at, self.animals[number], share))
            .collect();
        found.sort_by(|one, other| other.share.total_cmp(&one.share));
        let mut kept: Vec<Spotted> = Vec::new();
        for one in found {
            if !kept.iter().any(|better| better.is_same(&one)) {
                kept.push(one);
            }
        }
        kept
    }

    pub fn under(
        &self,
        word: (f64, f64),
        rank_shown: usize,
        zones: &RangeInclusive<usize>,
    ) -> Vec<(&'static Animal, f32)> {
        let places: Vec<usize> = (0..self.boxes)
            .filter(|&at| self.spotted(at, self.animals[0], 0.0).is_under(word))
            .collect();
        self.animals
            .iter()
            .enumerate()
            .filter(|(_, animal)| rank(animal) == rank_shown && zones.contains(&area(animal)))
            .map(|(number, animal)| {
                let row = self.row(4 + number);
                let shares = places.iter().map(|&at| row[at]);
                (*animal, shares.fold(0.0, f32::max))
            })
            .collect()
    }
}
