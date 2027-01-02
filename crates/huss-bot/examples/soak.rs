use huss_bot::controller::{self, Context, Outcome, Shared, Snapshot};
use huss_bot::features::{self, Feature, Stats, Target};
use huss_bot::hotkey::Hotkey;
use huss_bot::recorder::Recorder;
use huss_bot::scope::animals::{living, named, rank};
use huss_bot::scope::label::find_label;
use huss_bot::scope::{is_scope_open, zoom_level};
use huss_notifier::animals::{ANIMALS, MYSTERIES};
use huss_notifier::game::{AREAS, RARITIES};
use huss_notifier::spawns::Spawn;
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, sleep};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wda_core::win::hooks::{self, InputEvent};
use wda_core::win::stream::{Frame, StreamOptions, WindowStream};
use wda_core::win::{
    record::{RecordOptions, Recording, Source},
    window,
};
use wda_core::{Error, Image, Rect, Result};

const USAGE: &str =
    "usage: soak <mystery-farm|rarity-hunt|index-hunt|auto-train|animal-farm|chest-farm|mine-farm|zones>
  minutes=60    how long to run (zones runs until every zone is done)
  zone=Subzero  the zone, lowest rarity or next feature to pick
  with=animal-farm  another feature to turn on as well
  equip=0       step of Equip best every
  rejoin=0      step of Rejoin every
  spawn=Divine:Subzero  go for rare spawns, and announce one of this rarity and zone
                at the start and every 3 minutes
  size=WxH      resize Roblox for the run
  catches=10    catches per zone, for zones. 0 only takes pictures of each
  pictures=1    how many pictures with catches=0, half a second apart, for zones
  first=0       first zone, for zones
  samples=DIR   keep a picture of every animal shot in a folder with its name, for zones
  out=target/soak  folder for the log, a video of the run and the frames around a problem.
                A file named stop in it ends the run";
const KEPT: Duration = Duration::from_secs(40);
const FRAME_GAP: Duration = Duration::from_millis(150);
const STUCK: Duration = Duration::from_secs(120);
const WRONG_ZONE: &str = "Wrong catch";
const FRAME_WIDTH: u32 = 960;
const VIDEO_FPS: u32 = 10;
const PICTURE_GAP: Duration = Duration::from_millis(500);
const ANNOUNCE_EVERY: Duration = Duration::from_mins(3);
const TURN: f64 = 0.03;
/// Further than the slider gets between two frames, so one of them misread it.
const FLASH: f64 = 0.15;

static CAUGHT: Mutex<Vec<(usize, Option<&'static str>)>> = Mutex::new(Vec::new());
static FOLDER: Mutex<PathBuf> = Mutex::new(PathBuf::new());
static SAMPLES: Mutex<Option<PathBuf>> = Mutex::new(None);
static CATCHES: AtomicUsize = AtomicUsize::new(10);
static PICTURES: AtomicUsize = AtomicUsize::new(1);
static FIRST: AtomicUsize = AtomicUsize::new(0);
static ZONES_DONE: AtomicBool = AtomicBool::new(false);
static PLAYER: AtomicBool = AtomicBool::new(false);

const ZONES: &[Feature] = &[Feature {
    id: "zones",
    name: "Zone check",
    hotkey: Hotkey::F7,
    ends: None,
    hands_over: false,
    targets: &[Target {
        id: "zones",
        name: "",
        goal: "",
        stats: Stats {
            label: "Catches",
            tries: None,
        },
        choice_name: "",
        choices: &[],
        run: check_zones,
    }],
}];

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn home_of(name: &str) -> &'static str {
    ANIMALS
        .iter()
        .map(|animal| (animal.name, animal.area))
        .chain(MYSTERIES.into_iter().zip(AREAS))
        .find(|(animal, _)| *animal == name)
        .map_or("no zone", |(_, area)| area)
}

fn keep(name: &str, image: &Image) {
    let folder = lock(&FOLDER).join("zones");
    let _ = fs::create_dir_all(&folder);
    if let Ok(jpeg) = huss_notifier::jpeg(image) {
        let _ = fs::write(folder.join(format!("{name}.jpg")), jpeg);
    }
}

// The name can be of a Mystery, which the game rolls after the hit, or of an animal behind the one
// under the crosshair. Such a name often doesn't fit the word that was over the animal.
fn keep_sample(folder: &Path, area: usize, name: &str, shot: &Image) -> Result<()> {
    let label = find_label(shot, |rank| !living(rank, &(area..=area)).is_empty())?;
    let is_shown = named(name)
        .zip(label)
        .is_some_and(|(animal, label)| rank(animal) == label.rank);
    if !is_shown {
        return Ok(());
    }
    let folder = folder.join(name);
    fs::create_dir_all(&folder)?;
    let taken = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    scope_in(shot)?.save(folder.join(format!("{}-{taken}.png", AREAS[area])))
}

fn scope_in(frame: &Image) -> Result<Image> {
    let (width, height) = (frame.width as i32, frame.height as i32);
    let side = height + (width - height).rem_euclid(2);
    frame.crop(Rect::new((width - side) / 2, 0, side, height))
}

// The scope holds still, so whatever changes from picture to picture is an animal.
fn watch(context: &Context, zone: &str) -> Outcome {
    let folder = lock(&FOLDER).join("zones").join(zone);
    fs::create_dir_all(&folder).map_err(Error::from)?;
    for number in 0..PICTURES.load(Ordering::Relaxed) {
        let Some(frame) = context.open_scope()? else {
            return Ok(());
        };
        scope_in(&frame)?.save(folder.join(format!("{number:04}.png")))?;
        #[expect(
            clippy::disallowed_methods,
            reason = "Pictures taken right after each other show the same thing"
        )]
        context.signal.sleep(PICTURE_GAP)?;
    }
    Ok(())
}

fn check_zones(context: &Context) -> Outcome {
    context.respawn()?;
    context.enter_range()?;
    for (area, zone) in AREAS.iter().enumerate().skip(FIRST.load(Ordering::Relaxed)) {
        let done = || lock(&CAUGHT).iter().filter(|(at, _)| *at == area).count();
        let catches = CATCHES.load(Ordering::Relaxed);
        if catches == 0 {
            if context.open_scope()?.is_none() {
                context.enter_range()?;
            }
            context.zoom_to_area(area)?;
            watch(context, zone)?;
            context.respawn()?;
        }
        while done() < catches {
            if context.open_scope()?.is_none() {
                context.enter_range()?;
            }
            context.zoom_to_area(area)?;
            keep(&format!("{zone}-{}", done()), &*context.grab()?);
            let takes_any = lock(&SAMPLES).is_some();
            let Some(hit) =
                context.shoot_until_hit(area, takes_any, format!("Sniping in {zone}"))?
            else {
                return Err(Error::new(format!("No catch in {zone}")).into());
            };
            let shown = if context.skip_to_catch_screen()? {
                context.catch_name()?
            } else {
                None
            };
            context.respawn()?;
            let mut card = context.read_banner()?;
            if card.name().is_none() {
                context.enter_range_and(|frame| card.read(frame))?;
            }
            let banner = card.name();
            let name = shown.or(banner);
            if let (Some(folder), Some(name), Some(shot)) = (&*lock(&SAMPLES), name, &hit.only_shot)
            {
                keep_sample(folder, area, name, shot)?;
            }
            lock(&CAUGHT).push((area, name));
            context.record();
            if name.is_none() {
                keep(&format!("{zone}-unread-{}", done()), &*context.grab()?);
            }
            let animal = name.unwrap_or("an unread name");
            let home = name.map_or("?", home_of);
            let is_wrong = name.is_some() && home != *zone;
            let sign = if is_wrong { WRONG_ZONE } else { "Caught" };
            context.status(format!("{sign} in {zone}: {animal} of {home}"));
            let is_mystery = name.is_some_and(|name| MYSTERIES.contains(&name));
            if is_mystery && banner != name {
                context.status(format!("Couldn't read the banner of {animal}: {banner:?}"));
            }
        }
    }
    ZONES_DONE.store(true, Ordering::Relaxed);
    Ok(())
}

struct Args {
    target: String,
    options: Vec<(String, String)>,
}

impl Args {
    fn read() -> Option<Self> {
        let mut args = std::env::args().skip(1);
        let target = args.next()?;
        let options = args
            .map(|arg| {
                arg.split_once('=')
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
            })
            .collect::<Option<_>>()?;
        Some(Self { target, options })
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
    }

    fn number(&self, name: &str, default: usize) -> Result<usize> {
        self.text(name).map_or(Ok(default), |value| {
            value
                .parse()
                .map_err(|_| Error::new(format!("{name}={value} is not a number")))
        })
    }
}

struct Restore {
    handle: isize,
    bounds: Option<wda_core::Rect>,
}

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = huss_input::release_held();
        if let Some(old) = self.bounds {
            let _ = window::set_bounds(
                self.handle,
                Some(old.x),
                Some(old.y),
                Some(old.width),
                Some(old.height),
            );
        }
    }
}

#[derive(Default)]
struct Travel {
    is_open: bool,
    last: f64,
    direction: f64,
    farthest: f64,
    turns: Vec<u32>,
}

impl Travel {
    fn follow(&mut self, frame: &Image) {
        let Some(level) = zoom_level(frame) else {
            self.is_open = false;
            return;
        };
        if !self.is_open {
            if !is_scope_open(frame) {
                return;
            }
            self.is_open = true;
            self.last = level;
            self.direction = 0.0;
            self.farthest = level;
            self.turns.push(0);
            return;
        }
        let jump = (level - self.last).abs();
        self.last = level;
        if jump > FLASH {
            if self.direction == 0.0 {
                self.farthest = level;
            }
            return;
        }
        let moved = level - self.farthest;
        if moved * self.direction > 0.0 {
            self.farthest = level;
        } else if moved.abs() > TURN {
            if self.direction != 0.0
                && let Some(turns) = self.turns.last_mut()
            {
                *turns += 1;
            }
            self.direction = moved.signum();
            self.farthest = level;
        }
    }

    fn line(&self) -> String {
        format!(
            "Scope: {} visits, {} turns, most in one visit {}, in the first {}",
            self.turns.len(),
            self.turns.iter().sum::<u32>(),
            self.turns.iter().max().copied().unwrap_or_default(),
            self.turns.first().copied().unwrap_or_default()
        )
    }
}

struct Log {
    started: Instant,
    folder: PathBuf,
    lines: Vec<String>,
    last: String,
    feature: &'static str,
    also: Vec<String>,
    tally: u64,
    counted: u64,
    tallied: Instant,
    rounds: Vec<f64>,
    problems: Vec<String>,
    has_ended: bool,
    frames: VecDeque<(Instant, Vec<u8>)>,
    travel: Travel,
    video: Option<Recording>,
}

impl Log {
    fn say(&mut self, text: &str) {
        let line = format!("{:8.1} {text}", self.started.elapsed().as_secs_f64());
        println!("{line}");
        self.lines.push(line);
        let _ = fs::write(self.folder.join("log.txt"), self.lines.join("\n"));
    }

    fn problem(&mut self, text: &str) {
        self.problems.push(text.to_owned());
        let folder = self.folder.join(format!("problem-{}", self.problems.len()));
        self.say(&format!("PROBLEM {text}, see {}", folder.display()));
        let _ = fs::create_dir_all(&folder);
        for (at, jpeg) in &self.frames {
            let millis = at.saturating_duration_since(self.started).as_millis();
            let _ = fs::write(folder.join(format!("{millis:08}.jpg")), jpeg);
        }
    }

    fn follow(&mut self, snapshot: &Value) {
        let features = snapshot["features"].as_array().into_iter().flatten();
        let (mut followed, others): (Vec<&Value>, Vec<&Value>) =
            features.partition(|one| one["id"] == self.feature);
        let Some(feature) = followed.pop() else {
            return;
        };
        let also: Vec<String> = others
            .into_iter()
            .filter(|one| one["state"] == "running")
            .map(|one| format!("    {}: {}", one["name"], one["status"]))
            .collect();
        if also != self.also {
            for line in &also {
                self.say(line);
            }
            self.also = also;
        }
        let count = |value: &Value| value.as_u64().unwrap_or(0);
        let counted = &feature["stats"];
        let tally = count(&counted["count"]).max(count(&counted["tries"]["count"]));
        let total = count(&counted["count"]);
        if total > self.counted {
            self.counted = total;
            self.say(&format!("Counted {total}"));
        }
        if tally > self.tally {
            self.rounds.push(self.tallied.elapsed().as_secs_f64());
            self.tally = tally;
            self.tallied = Instant::now();
        }
        let status = feature["status"].as_str().unwrap_or_default();
        let error = feature["error"].as_str();
        let line = format!("{} {status} #{tally}", snapshot["roblox"]);
        if line == self.last {
            return;
        }
        self.last = line;
        self.say(&format!("#{tally} {status}"));
        let went_wrong = [". Respawning", ". Trying again", "Couldn't", WRONG_ZONE]
            .iter()
            .any(|sign| status.contains(sign) && !status.starts_with("Missed"));
        self.has_ended |= error.is_some();
        if let Some(text) = error.or(went_wrong.then_some(status)) {
            self.problem(text);
        }
    }

    fn summary(&mut self) {
        let mut rounds = self.rounds.get(1..).unwrap_or_default().to_vec();
        rounds.sort_by(f64::total_cmp);
        if let (Some(longest), Some(median)) = (rounds.last(), rounds.get(rounds.len() / 2)) {
            let mean = rounds.iter().sum::<f64>() / rounds.len() as f64;
            let text = format!(
                "{} rounds, mean {mean:.1} s, median {median:.1} s, longest {longest:.1} s, {:.0} per hour",
                rounds.len(),
                3600.0 / mean
            );
            self.say(&text);
        }
        for (area, zone) in AREAS.iter().enumerate() {
            let caught = lock(&CAUGHT).clone();
            let homes: Vec<&str> = caught
                .iter()
                .filter(|(at, _)| *at == area)
                .map(|(_, name)| name.map_or("unread", home_of))
                .collect();
            if homes.is_empty() {
                continue;
            }
            let right = homes.iter().filter(|home| *home == zone).count();
            let mut others: Vec<&str> =
                homes.iter().filter(|home| *home != zone).copied().collect();
            others.sort_unstable();
            let others = others.join(", ");
            self.say(&format!(
                "{zone}: {right} of {} right. {others}",
                homes.len()
            ));
        }
        self.say(&self.travel.line());
        if let Some(Err(error)) = self.video.take().map(|video| video.stop()) {
            self.say(&format!("The video ended early: {error}"));
        }
        self.say(&format!("{} problems", self.problems.len()));
    }
}

fn record_frames(log: &Arc<Mutex<Log>>) {
    let log = Arc::clone(log);
    thread::spawn(move || {
        loop {
            let _ = follow_window(&log);
            sleep(Duration::from_secs(1));
        }
    });
}

// A recording ends with its window, so each Roblox gets its own, named after the time in the log.
fn film(log: &Mutex<Log>, handle: isize) {
    let (started, folder) = {
        let log = lock(log);
        (log.started, log.folder.clone())
    };
    let millis = started.elapsed().as_millis();
    let source = Source::Window {
        handle,
        region: None,
    };
    let options = RecordOptions {
        fps: VIDEO_FPS,
        overwrite: true,
        ..RecordOptions::default()
    };
    let video = Recording::start(folder.join(format!("{millis:08}.mp4")), source, options);
    let mut log = lock(log);
    match video {
        Ok(video) => log.video = Some(video),
        Err(error) => log.say(&format!("No video: {error}")),
    }
}

fn follow_window(log: &Mutex<Log>) -> Result<()> {
    let handle = huss_notifier::roblox::find()?;
    film(log, handle);
    let stream = WindowStream::start(handle, StreamOptions::default())?;
    let mut frame = Frame::empty();
    while window::exists(handle) {
        if stream.next_into(frame.seq, Duration::from_millis(200), &mut frame)? {
            let image = &frame.image;
            lock(log).travel.follow(image);
            let width = FRAME_WIDTH.min(image.width);
            let small = image.resize(width, width * image.height / image.width.max(1))?;
            let jpeg = huss_notifier::jpeg(&small)?;
            let mut log = lock(log);
            log.frames.push_back((Instant::now(), jpeg));
            while log
                .frames
                .front()
                .is_some_and(|(at, _)| at.elapsed() > KEPT)
            {
                log.frames.pop_front();
            }
        }
        sleep(FRAME_GAP);
    }
    Ok(())
}

fn watch_player() -> Result<()> {
    hooks::start(Arc::new(|event| {
        let (InputEvent::Key { injected, .. }
        | InputEvent::MouseMove { injected, .. }
        | InputEvent::MouseButton { injected, .. }
        | InputEvent::Wheel { injected, .. }) = event
        else {
            return;
        };
        if !injected {
            PLAYER.store(true, Ordering::Relaxed);
        }
    }))
}

fn place(handle: isize, size: Option<&str>) -> Result<Restore> {
    let Some(size) = size else {
        return Ok(Restore {
            handle,
            bounds: None,
        });
    };
    let sides = size.split_once('x').and_then(|(width, height)| {
        Some((width.parse::<i32>().ok()?, height.parse::<i32>().ok()?))
    });
    let (width, height) = sides.ok_or_else(|| Error::new("size needs to look like 1300x900"))?;
    let restore = Restore {
        handle,
        bounds: Some(window::info(handle)?.bounds),
    };
    window::set_bounds(handle, Some(0), Some(0), Some(width), Some(height))?;
    sleep(Duration::from_secs(1));
    Ok(restore)
}

fn start(args: &Args, folder: &Path, log: &Arc<Mutex<Log>>) -> Result<Arc<Shared>> {
    let all = if args.target == "zones" {
        ZONES
    } else {
        features::ALL
    };
    let (feature, target) = all
        .iter()
        .find_map(|feature| {
            let target = feature
                .targets
                .iter()
                .position(|one| one.id == args.target)?;
            Some((feature, target))
        })
        .ok_or_else(|| Error::new(USAGE))?;
    lock(log).feature = feature.id;
    let choices = feature.targets[target].choices;
    let choice = args.text("zone").map_or(Ok(None), |zone| {
        let found = choices.iter().position(|one| *one == zone).map(Some);
        found.ok_or_else(|| Error::new(format!("{zone} is none of {}", choices.join(", "))))
    })?;
    let sink = Arc::clone(log);
    let publish = move |snapshot: &Snapshot| {
        if let Ok(value) = serde_json::to_value(snapshot) {
            lock(&sink).follow(&value);
        }
    };
    let shared = controller::start(
        all,
        folder.join("settings.json"),
        Recorder::new(folder.join("reports"), "soak".to_owned(), None)?,
        Box::new(publish),
    )?;
    watch_player()?;
    sleep(Duration::from_secs(1));
    shared.aim(feature.id, target);
    if let Some(choice) = choice {
        shared.choose(&args.target, choice);
    }
    shared.choose_equip(args.number("equip", 0)?);
    shared.choose_rejoin(args.number("rejoin", 0)?);
    if let Some(spawn) = args.text("spawn") {
        announce(&shared, spawn)?;
    }
    if let Some(other) = args.text("with") {
        shared.toggle(other);
    }
    shared.toggle(feature.id);
    Ok(shared)
}

// Not only the feature of the run: Mine farm turns itself off and another one on.
fn turned_on(shared: &Shared) -> Vec<String> {
    let snapshot = shared
        .latest()
        .and_then(|snapshot| serde_json::to_value(snapshot).ok())
        .unwrap_or_default();
    let features = snapshot["features"].as_array().into_iter().flatten();
    features
        .filter(|feature| feature["state"] != "off")
        .filter_map(|feature| Some(feature["id"].as_str()?.to_owned()))
        .collect()
}

fn announce(shared: &Arc<Shared>, spawn: &str) -> Result<()> {
    let (rarity, zone) = spawn
        .split_once(':')
        .ok_or_else(|| Error::new("spawn needs to look like Divine:Subzero"))?;
    let is_known = RARITIES.contains(&rarity.to_uppercase().as_str()) && AREAS.contains(&zone);
    if !is_known {
        return Err(Error::new(format!(
            "{spawn} is no rarity and zone of the game"
        )));
    }
    let spawn = Spawn {
        rarity: rarity.to_owned(),
        animal: String::new(),
        zone: zone.to_owned(),
    };
    shared.go_for_rare_spawns(true);
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        loop {
            shared.announce(&spawn);
            sleep(ANNOUNCE_EVERY);
        }
    });
    Ok(())
}

fn run(args: &Args) -> Result<bool> {
    let only = fs::File::create(std::env::temp_dir().join("huss-soak.lock"))
        .map_err(|error| Error::new(error.to_string()))?;
    only.try_lock()
        .map_err(|_| Error::new("Another soak is using the mouse"))?;
    let minutes = args.number("minutes", 60)?;
    CATCHES.store(args.number("catches", 10)?, Ordering::Relaxed);
    PICTURES.store(args.number("pictures", 1)?, Ordering::Relaxed);
    FIRST.store(args.number("first", 0)?, Ordering::Relaxed);
    let folder = PathBuf::from(args.text("out").unwrap_or("target/soak"));
    fs::create_dir_all(&folder).map_err(|error| Error::new(error.to_string()))?;
    folder.clone_into(&mut lock(&FOLDER));
    *lock(&SAMPLES) = args.text("samples").map(PathBuf::from);
    let handle = huss_notifier::roblox::find()?;
    let _restore = place(handle, args.text("size"))?;
    window::focus(handle)?;
    let started = Instant::now();
    let log = Arc::new(Mutex::new(Log {
        started,
        folder: folder.clone(),
        lines: Vec::new(),
        last: String::new(),
        feature: "",
        also: Vec::new(),
        tally: 0,
        counted: 0,
        tallied: started,
        rounds: Vec::new(),
        problems: Vec::new(),
        has_ended: false,
        frames: VecDeque::new(),
        travel: Travel::default(),
        video: None,
    }));
    record_frames(&log);
    let shared = start(args, &folder, &log)?;
    let is_open_ended = ["index-hunt", "chest-farm", "mine-farm"].contains(&args.target.as_str());
    let is_watching = args.target == "zones" && CATCHES.load(Ordering::Relaxed) == 0;
    let length = Duration::from_mins(minutes as u64);
    let mut reported = None;
    while !ZONES_DONE.load(Ordering::Relaxed)
        && (args.target == "zones" || started.elapsed() < length)
    {
        sleep(Duration::from_millis(200));
        // Before the log is locked, because the controller locks the log while it holds its own state.
        let is_off = turned_on(&shared).is_empty();
        let mut log = lock(&log);
        if log.has_ended {
            log.say("Stopped: the feature turned itself off");
            break;
        }
        if is_off {
            log.say("Stopped: nothing is on");
            break;
        }
        if folder.join("stop").exists() {
            log.say("Stopped: found a file named stop");
            break;
        }
        if PLAYER.load(Ordering::Relaxed) {
            log.say("Stopped: someone used the mouse or keyboard");
            break;
        }
        if args.target != "zones" && log.problems.len() >= 20 {
            log.say("Stopped: too many problems");
            break;
        }
        if !is_open_ended
            && !is_watching
            && log.tallied.elapsed() > STUCK
            && reported != Some(log.tally)
        {
            reported = Some(log.tally);
            log.problem("Nothing caught for two minutes");
        }
    }
    for feature in turned_on(&shared) {
        shared.toggle(&feature);
    }
    sleep(Duration::from_secs(1));
    let mut log = lock(&log);
    log.summary();
    Ok(log.problems.is_empty())
}

fn main() -> ExitCode {
    let Some(args) = Args::read() else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
