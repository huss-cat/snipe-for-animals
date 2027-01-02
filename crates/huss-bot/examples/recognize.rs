use huss_bot::scope::animals::{Detector, area, living, named};
use huss_bot::scope::label::find_label;
use huss_bot::scope::place::{fit, place};
use huss_bot::scope::view::{MIDDLE, View};
use huss_notifier::animals::Animal;
use huss_notifier::game::AREAS;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use wda_core::{Error, Image, Result};

const INSIDE: f64 = 0.15;

const USAGE: &str = "usage: recognize <folder> [model=<file>]
  Names the animal under the rarity word in every picture that soak kept with samples=<folder>, and
  compares it with the catch. model= runs another ONNX file than the one built into Huss.";

struct Sample {
    path: PathBuf,
    animal: &'static Animal,
    zone: usize,
}

#[derive(Default)]
struct Score {
    right: usize,
    wrong: usize,
    unsure: usize,
    strays: usize,
    strays_seen: usize,
    refused: usize,
}

impl Score {
    fn add(&mut self, sample: &Sample, guess: Option<&Animal>) {
        let is_refused = guess.is_some_and(|guess| area(guess) != sample.zone);
        match guess {
            None => self.unsure += 1,
            Some(guess) if guess.name == sample.animal.name => self.right += 1,
            Some(_) => self.wrong += 1,
        }
        if area(sample.animal) == sample.zone {
            self.refused += usize::from(is_refused);
        } else {
            self.strays += 1;
            self.strays_seen += usize::from(is_refused);
        }
    }

    fn pictures(&self) -> usize {
        self.right + self.wrong + self.unsure
    }

    fn line(&self, zone: &str) -> String {
        format!(
            "{zone:14}{:>8}{:>8}{:>8}{:>8}{:>13}{:>14}",
            self.pictures(),
            self.right,
            self.wrong,
            self.unsure,
            format!("{} of {}", self.strays_seen, self.strays),
            format!("{} of {}", self.refused, self.pictures() - self.strays),
        )
    }
}

fn recognize(detector: &Detector, frame: &Image, zone: usize) -> Result<Option<&'static Animal>> {
    let Some(word) = find_label(frame, |rank| !living(rank, &(zone..=zone)).is_empty())? else {
        return Ok(None);
    };
    let (x, y) = View::new(frame).place(word.x, word.y);
    let (across, down) = (x - MIDDLE.0, y - MIDDLE.1);
    let zones = zone.saturating_sub(1)..=zone + 1;
    let under = detector
        .look(frame)?
        .under((across, down), word.rank, &zones);
    let best = under
        .into_iter()
        .max_by(|(_, one), (_, other)| one.total_cmp(other));
    Ok(best
        .filter(|(_, share)| *share > 0.0)
        .map(|(animal, _)| animal))
}

fn best(fits: &[f64]) -> usize {
    (0..fits.len()).fold(
        0,
        |best, zone| if fits[zone] > fits[best] { zone } else { best },
    )
}

fn sample(path: PathBuf) -> Result<Sample> {
    let unknown = || Error::new(format!("{} is no sample", path.display()));
    let animal = path
        .parent()
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
        .and_then(named);
    let zone = path
        .file_stem()
        .and_then(OsStr::to_str)
        .and_then(|stem| stem.rsplit_once('-'))
        .and_then(|(zone, _)| AREAS.iter().position(|area| *area == zone));
    let (animal, zone) = animal.zip(zone).ok_or_else(unknown)?;
    Ok(Sample { path, animal, zone })
}

fn samples(folder: &Path) -> Result<Vec<Sample>> {
    let mut found = Vec::new();
    for animal in fs::read_dir(folder)? {
        for picture in fs::read_dir(animal?.path())? {
            found.push(sample(picture?.path())?);
        }
    }
    found.sort_by(|one, other| one.path.cmp(&other.path));
    Ok(found)
}

fn run(folder: &Path, model: Option<&str>) -> Result<()> {
    let detector = match model {
        Some(file) => Detector::load_file(&fs::read(file)?)?,
        None => Detector::load()?,
    };
    let mut scores: Vec<Score> = AREAS.iter().map(|_| Score::default()).collect();
    let mut total = Score::default();
    let mut times: Vec<Duration> = Vec::new();
    let last = AREAS.len() - 1;
    let spots: [f64; AREAS.len()] = std::array::from_fn(|zone| {
        if zone == last {
            place(1.0, last)
        } else {
            zone as f64 + INSIDE
        }
    });
    let mut placed = 0;
    let mut zone_fits = [[0.0; AREAS.len()]; AREAS.len()];
    for sample in samples(folder)? {
        let frame = Image::load(&sample.path)?;
        let started = Instant::now();
        let guess = recognize(&detector, &frame, sample.zone)?;
        times.push(started.elapsed());
        scores[sample.zone].add(&sample, guess);
        total.add(&sample, guess);
        if guess.is_none_or(|guess| guess.name != sample.animal.name) {
            let guess = guess.map_or("unsure", |guess| guess.name);
            println!("{}: {guess}", sample.path.display());
        }
        let seen = detector.look(&frame)?.animals();
        let fits = spots.map(|spot| fit(&seen, spot));
        placed += usize::from(best(&fits) == sample.zone);
        for (sum, one) in zone_fits[sample.zone].iter_mut().zip(fits) {
            *sum += one;
        }
    }
    println!(
        "\n{:14}{:>8}{:>8}{:>8}{:>8}{:>13}{:>14}",
        "zone", "pictures", "right", "wrong", "unsure", "strays seen", "own refused"
    );
    for (zone, score) in AREAS.iter().zip(&scores) {
        if score.pictures() > 0 {
            println!("{}", score.line(zone));
        }
    }
    println!("{}", total.line("all"));
    times.sort_unstable();
    if let Some(median) = times.get(times.len() / 2) {
        println!("median {:.1} ms a picture", median.as_secs_f64() * 1000.0);
    }
    println!(
        "zone from the animals: {placed} of {} pictures",
        total.pictures()
    );
    let zones: Vec<usize> = (0..AREAS.len())
        .filter(|&zone| scores[zone].pictures() > 0)
        .collect();
    let right = zones
        .iter()
        .filter(|&&zone| best(&zone_fits[zone]) == zone)
        .count();
    println!(
        "zone from the animals of all its pictures: {right} of {} zones",
        zones.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let model = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("model="));
    let Some(folder) = arguments.iter().find(|argument| !argument.contains('=')) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(Path::new(folder), model) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
