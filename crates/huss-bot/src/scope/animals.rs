use super::view::HEIGHT;
use huss_notifier::animals::{ANIMALS, Animal};
use huss_notifier::game::{AREAS, RARITIES};
use std::ops::RangeInclusive;
use wda_core::{Error, Image, Rect, Result};
use windows::AI::MachineLearning::{
    LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
    LearningModelSession, TensorFloat,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HSTRING, Interface};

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
pub struct Part {
    window: f64,
    top: f64,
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
    session: LearningModelSession,
    animals: Vec<&'static Animal>,
}

fn open() -> windows::core::Result<(LearningModelSession, String)> {
    // SAFETY: initializes WinRT for this thread only, and fails harmlessly when it already is.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(MODEL)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let source = RandomAccessStreamReference::CreateFromStream(&stream)?;
    let model = LearningModel::LoadFromStream(&source)?;
    let names = model.Metadata()?.Lookup(&HSTRING::from("animals"))?;
    let on = |kind| {
        let device = LearningModelDevice::Create(kind)?;
        LearningModelSession::CreateFromModelOnDevice(&model, &device)
    };
    // The graphics card is several times faster, but not every one can run it, and some only fail
    // at the first picture.
    let blank = Image::filled(WIDTH, TALL, [0, 0, 0, 255]);
    let session = on(LearningModelDeviceKind::DirectXHighPerformance)
        .and_then(|session| run(&session, &blank, 1.0).map(|_| session))
        .or_else(|_| on(LearningModelDeviceKind::Cpu))?;
    Ok((session, names.to_string_lossy()))
}

fn run(
    session: &LearningModelSession,
    picture: &Image,
    light: f32,
) -> windows::core::Result<Vec<f32>> {
    let pixels = picture.data.as_chunks::<4>().0;
    let colors: Vec<f32> = [2, 1, 0]
        .into_iter()
        .flat_map(|color| {
            pixels
                .iter()
                .map(move |pixel| (f32::from(pixel[color]) * light / 255.0).min(1.0))
        })
        .collect();
    let shape = [1, 3, i64::from(TALL), i64::from(WIDTH)];
    let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&shape, &colors)?;
    let binding = LearningModelBinding::CreateFromSession(session)?;
    binding.Bind(&HSTRING::from("images"), &tensor)?;
    let result = session.Evaluate(&binding, &HSTRING::new())?;
    let found: TensorFloat = result
        .Outputs()?
        .Lookup(&HSTRING::from("output0"))?
        .cast()?;
    let view = found.GetAsVectorView()?;
    let mut read = vec![0.0; view.Size()? as usize];
    view.GetMany(0, &mut read)?;
    Ok(read)
}

fn failed(error: &windows::core::Error) -> Error {
    Error::new(format!("Windows can't run the animal model: {error}"))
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

fn cut_out(frame: &Image, part: Part) -> Result<Image> {
    let scale = f64::from(frame.height) / part.window;
    let (wide, tall) = (f64::from(WIDTH) * scale, f64::from(TALL) * scale);
    let area = Rect::new(
        (f64::from(frame.width) / 2.0 - wide / 2.0).round() as i32,
        (part.top * scale).round() as i32,
        wide.round() as i32,
        tall.round() as i32,
    );
    let seen = area.intersect(&Rect::new(0, 0, frame.width as i32, frame.height as i32));
    let crop = frame.crop(seen)?;
    if seen.width == area.width {
        return crop.resize(WIDTH, TALL);
    }
    let mut padded = Image::filled(area.width as u32, area.height as u32, [0, 0, 0, 255]);
    let row = crop.width as usize * 4;
    let inset = (seen.x - area.x) as usize * 4;
    let rows = padded.data.chunks_exact_mut(area.width as usize * 4);
    for (into, from) in rows.zip(crop.data.chunks_exact(row)) {
        into[inset..inset + row].copy_from_slice(from);
    }
    padded.resize(WIDTH, TALL)
}

impl Detector {
    pub fn load() -> Result<Self> {
        let (session, names) = open().map_err(|error| failed(&error))?;
        let animals = names
            .lines()
            .map(|name| {
                named(name).ok_or_else(|| Error::new(format!("The model knows a strange {name}")))
            })
            .collect::<Result<_>>()?;
        Ok(Self { session, animals })
    }

    pub fn knows(&self, animal: &Animal) -> bool {
        self.animals.iter().any(|known| known.name == animal.name)
    }

    pub fn look(&self, frame: &Image) -> Result<Scene> {
        self.look_at(&cut_out(frame, SCOPE)?, SCOPE, 1.0)
    }

    pub fn look_through_pistol(&self, frame: &Image) -> Result<Scene> {
        let picture = cut_out(frame, PISTOL)?;
        self.look_at(&picture, PISTOL, missing_light(&picture))
    }

    fn look_at(&self, picture: &Image, part: Part, light: f32) -> Result<Scene> {
        let shares = run(&self.session, picture, light).map_err(|error| failed(&error))?;
        Ok(Scene {
            part,
            animals: self.animals.clone(),
            boxes: shares.len() / (4 + self.animals.len()),
            shares,
        })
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
        let mut found: Vec<Spotted> = (0..self.boxes)
            .filter_map(|at| {
                let animals = self.animals.iter().enumerate();
                let (animal, share) = animals
                    .map(|(number, animal)| (*animal, self.row(4 + number)[at]))
                    .max_by(|(_, one), (_, other)| one.total_cmp(other))?;
                (share >= LEAST_SHARE).then(|| self.spotted(at, animal, share))
            })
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
