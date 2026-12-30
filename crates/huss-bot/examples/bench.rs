use huss_bot::model::Device;
use huss_bot::scope::animals::Detector;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use wda_core::{Image, Result};

const USAGE: &str = "usage: bench <picture of the scope> [looks]
  Times every step of a look at the animals, on the graphics card and on the processor, with the
  picture at three window heights. Nothing else may run on the PC.";
const LOOKS: usize = 500;
const WARM_UP: usize = 30;
const HEIGHTS: [u32; 3] = [600, 885, 1900];
const STEPS: [&str; 5] = [
    "cut out",
    "fill the input",
    "run the model",
    "copy the answer",
    "find the boxes",
];

fn line(name: &str, mut times: Vec<Duration>) -> String {
    times.sort_unstable();
    let at = |share: usize| times[(times.len() - 1) * share / 100].as_secs_f64() * 1000.0;
    format!("  {name:16}{:>9.2}{:>9.2}{:>9.2}", at(50), at(95), at(100))
}

fn measure(detector: &Detector, frame: &Image, looks: usize) -> Result<()> {
    let expected = detector.look(frame)?.animals().len();
    for _ in 0..WARM_UP {
        detector.look_timed(frame)?;
    }
    let mut steps: [Vec<Duration>; 5] = Default::default();
    let mut whole = Vec::new();
    let mut different = 0;
    for _ in 0..looks {
        let started = Instant::now();
        let (found, times) = detector.look_timed(frame)?;
        whole.push(started.elapsed());
        different += usize::from(found.len() != expected);
        for (step, time) in steps.iter_mut().zip(times) {
            step.push(time);
        }
    }
    println!("  {expected} animals, {different} of {looks} looks found another number");
    println!("  {:16}{:>9}{:>9}{:>9}", "ms", "median", "95%", "longest");
    for (name, times) in STEPS.iter().zip(steps) {
        println!("{}", line(name, times));
    }
    println!("{}", line("whole look", whole));
    Ok(())
}

fn run(picture: &Path, looks: usize) -> Result<()> {
    let picture = Image::load(picture)?;
    for device in [Device::Graphics, Device::Processor] {
        let detector = match Detector::load_on(device) {
            Ok(detector) => detector,
            Err(error) => {
                println!("\n{device:?}: {error}");
                continue;
            }
        };
        for height in HEIGHTS {
            let width = picture.width * height / picture.height;
            println!("\n{device:?}, {height} pixels high");
            measure(&detector, &picture.resize(width, height)?, looks)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut given = std::env::args().skip(1);
    let picture = given.next();
    let looks = given.next().map_or(Ok(LOOKS), |looks| looks.parse());
    let (Some(picture), Ok(looks @ 1..)) = (picture, looks) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(Path::new(&picture), looks) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
