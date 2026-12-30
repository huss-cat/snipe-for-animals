mod outbox;

use crate::controller::{Saved, Snapshot};
use crate::integrity::Integrity;
use huss_input::Key;
use huss_notifier::{Details, Ending, Uploader, jpeg};
use outbox::Outbox;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{Cursor, Seek, Write};
use std::panic::{self, Location, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wda_core::win::hooks::InputEvent;
use wda_core::win::{ocr, screen, window};
use wda_core::{Image, Rect};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{PCWSTR, w};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const FRAME_WINDOW: Duration = Duration::from_secs(10);
const FRAME_BUDGET: usize = 8 * 1024 * 1024;
const EVENT_WINDOW: Duration = Duration::from_secs(60);
const EVENT_LIMIT: usize = 30_000;
const REPORTS_KEPT: usize = 5;

pub const FEATURE_THREAD: &str = "feature";
const NO_FEATURE: &str = "huss";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trigger {
    Failed { error: String },
    Crashed { error: String },
    TurnedOff,
    Retried { failure: String },
}

impl Trigger {
    fn name(&self) -> &'static str {
        match self {
            Self::Failed { .. } => "failed",
            Self::Crashed { .. } => "crashed",
            Self::TurnedOff => "turned-off",
            Self::Retried { .. } => "retried",
        }
    }

    fn message(self) -> String {
        match self {
            Self::Failed { error } | Self::Crashed { error } => error,
            Self::TurnedOff => "Turned off".to_owned(),
            Self::Retried { failure } => format!("Retried: {failure}"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Started {
        feature: &'static str,
    },
    Status {
        feature: &'static str,
        text: String,
    },
    Sent {
        file: &'static str,
        line: u32,
        allowed: bool,
    },
    FrameDropped,
    StreamFailed {
        error: String,
    },
    SpawnRead {
        rarity: String,
        animal: String,
        zone: String,
    },
    SpawnReported {
        animal: String,
        ending: Ending,
    },
    Key {
        vk: u32,
        down: bool,
        injected: bool,
    },
    Button {
        button: u32,
        down: bool,
        x: i32,
        y: i32,
        injected: bool,
    },
    Move {
        x: i32,
        y: i32,
        injected: bool,
    },
    Wheel {
        dx: f64,
        dy: f64,
        x: i32,
        y: i32,
        injected: bool,
    },
}

impl Event {
    fn from_input(event: InputEvent) -> Option<Self> {
        Some(match event {
            InputEvent::Key {
                down, vk, injected, ..
            } if Key::ALL.iter().any(|key| u32::from(key.vk()) == vk) => {
                Self::Key { vk, down, injected }
            }
            InputEvent::MouseButton {
                button,
                down,
                x,
                y,
                injected,
            } => Self::Button {
                button,
                down,
                x,
                y,
                injected,
            },
            InputEvent::MouseMove { x, y, injected } => Self::Move { x, y, injected },
            InputEvent::Wheel {
                dx,
                dy,
                x,
                y,
                injected,
            } => Self::Wheel {
                dx,
                dy,
                x,
                y,
                injected,
            },
            _ => return None,
        })
    }
}

pub struct Report {
    pub at: Instant,
    pub feature: &'static str,
    pub trigger: Trigger,
    pub card: Option<Snapshot>,
    pub settings: Saved,
    pub client: Option<Rect>,
    pub integrity: Integrity,
}

enum Job {
    Frame(Instant, Image),
    Save(Box<Report>),
}

type Events = Arc<Mutex<VecDeque<(Instant, Event)>>>;

pub struct Recorder {
    roblox: AtomicIsize,
    events: Events,
    jobs: SyncSender<Job>,
    version: String,
    outbox: Option<Arc<Outbox>>,
    crashed: AtomicBool,
}

impl Recorder {
    pub fn new(
        directory: PathBuf,
        version: String,
        uploader: Option<Uploader>,
    ) -> std::io::Result<Self> {
        std::fs::create_dir_all(&directory)?;
        let events = Events::default();
        let (jobs, received) = mpsc::sync_channel(2);
        let outbox = uploader.map(|uploader| Outbox::open(directory.clone(), uploader));
        let worker = Worker {
            directory,
            version: version.clone(),
            events: Arc::clone(&events),
            frames: Frames::default(),
            outbox: outbox.clone(),
        };
        thread::spawn(move || worker.run(&received));
        Ok(Self {
            roblox: AtomicIsize::new(0),
            events,
            jobs,
            version,
            outbox,
            crashed: AtomicBool::new(false),
        })
    }

    pub fn watch(&self, roblox: isize) {
        let is_roblox =
            window::info(roblox).is_ok_and(|info| huss_notifier::roblox::is_roblox(&info));
        self.roblox
            .store(if is_roblox { roblox } else { 0 }, Ordering::Relaxed);
    }

    pub fn input(&self, event: InputEvent) {
        let roblox = self.roblox.load(Ordering::Relaxed);
        if roblox != 0
            && window::foreground() == Some(roblox)
            && let Some(event) = Event::from_input(event)
        {
            self.event(event);
        }
    }

    pub fn event(&self, event: Event) {
        let now = Instant::now();
        let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        events.push_back((now, event));
        while events.len() > EVENT_LIMIT
            || events
                .front()
                .is_some_and(|(at, _)| now.duration_since(*at) > EVENT_WINDOW)
        {
            events.pop_front();
        }
    }

    pub fn sent(&self, location: &'static Location<'static>, allowed: bool) {
        self.event(Event::Sent {
            file: location.file(),
            line: location.line(),
            allowed,
        });
    }

    pub fn frame(&self, at: Instant, frame: &Image, must_keep: bool) {
        if self.roblox.load(Ordering::Relaxed) == 0 {
            return;
        }
        let job = Job::Frame(at, frame.clone());
        if must_keep {
            let _ = self.jobs.send(job);
        } else if let Err(TrySendError::Full(_)) = self.jobs.try_send(job) {
            self.event(Event::FrameDropped);
        }
    }

    pub fn save(&self, report: Report) {
        let jobs = self.jobs.clone();
        thread::spawn(move || jobs.send(Job::Save(Box::new(report))));
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn report_crashes(self: &Arc<Self>) {
        let recorder = Arc::clone(self);
        let print = panic::take_hook();
        panic::set_hook(Box::new(move |crash| {
            print(crash);
            if thread::current().name() != Some(FEATURE_THREAD) {
                recorder.crash(crash);
            }
        }));
    }

    fn crash(self: &Arc<Self>, crash: &PanicHookInfo) {
        if self.crashed.swap(true, Ordering::Relaxed) {
            return;
        }
        let Some(outbox) = self.outbox.clone() else {
            return;
        };
        let report = Report {
            at: Instant::now(),
            feature: NO_FEATURE,
            trigger: Trigger::Crashed {
                error: format!("Huss crashed: {crash}"),
            },
            card: None,
            settings: Saved::default(),
            client: None,
            integrity: Integrity::default(),
        };
        // The panicking thread may hold this lock.
        let events = self
            .events
            .try_lock()
            .map_or_else(|_| Vec::new(), |events| recent(&events, report.at));
        let version = self.version.clone();
        // A second panic inside a panic hook ends the process, so another thread does the work.
        let _ = thread::spawn(move || {
            if let Ok((name, zip)) = zip(&version, &report, &VecDeque::new(), &events) {
                outbox.error(&name, zip);
            }
        })
        .join();
    }
}

pub fn reports(directory: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "zip")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("huss-"))
        })
        .collect();
    found.sort();
    found
}

#[derive(Default)]
struct Frames {
    queue: VecDeque<(Instant, Vec<u8>)>,
    bytes: usize,
}

impl Frames {
    fn push(&mut self, at: Instant, jpeg: Vec<u8>) {
        self.bytes += jpeg.len();
        self.queue.push_back((at, jpeg));
        while let Some((oldest, jpeg)) = self.queue.front()
            && (self.bytes > FRAME_BUDGET || at.duration_since(*oldest) > FRAME_WINDOW)
        {
            self.bytes -= jpeg.len();
            self.queue.pop_front();
        }
    }
}

struct Worker {
    directory: PathBuf,
    version: String,
    events: Events,
    frames: Frames,
    outbox: Option<Arc<Outbox>>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Frame(at, frame) => {
                    if let Ok(jpeg) = jpeg(&frame) {
                        self.frames.push(at, jpeg);
                    }
                }
                Job::Save(report) => {
                    let _ = self.save(&report);
                }
            }
        }
    }

    fn save(&self, report: &Report) -> wda_core::Result<()> {
        match &self.outbox {
            None => {
                let (name, zip) = self.zip(report)?;
                store(&self.directory, &name, &zip)
            }
            Some(outbox) if matches!(report.trigger, Trigger::Failed { .. }) => {
                let (name, zip) = self.zip(report)?;
                outbox.error(&name, zip);
                Ok(())
            }
            Some(_) => Ok(()),
        }
    }

    fn zip(&self, report: &Report) -> wda_core::Result<(String, Vec<u8>)> {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        let events = recent(&events, report.at);
        zip(&self.version, report, &self.frames.queue, &events)
    }
}

fn recent(events: &VecDeque<(Instant, Event)>, end: Instant) -> Vec<(Instant, Event)> {
    events
        .iter()
        .filter(|(at, _)| *at <= end && end.duration_since(*at) <= EVENT_WINDOW)
        .cloned()
        .collect()
}

fn zip(
    version: &str,
    report: &Report,
    frames: &VecDeque<(Instant, Vec<u8>)>,
    events: &[(Instant, Event)],
) -> wda_core::Result<(String, Vec<u8>)> {
    let saved_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let name = format!(
        "huss-{saved_at}-{}-{}.zip",
        report.feature,
        report.trigger.name()
    );
    let about = About::gather(version, report, saved_at);
    let mut file = Cursor::new(Vec::new());
    write(&mut file, &about, frames, events, report.at)?;
    Ok((name, file.into_inner()))
}

pub fn store(directory: &Path, name: &str, zip: &[u8]) -> wda_core::Result<()> {
    let path = directory.join(name);
    let partial = path.with_extension("zip.part");
    let written = std::fs::write(&partial, zip).and_then(|()| std::fs::rename(&partial, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written?;
    for old in reports(directory).iter().rev().skip(REPORTS_KEPT) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

#[derive(Deserialize)]
struct Described {
    huss: String,
    windows: Windows,
    roblox_client: Option<(i32, i32)>,
    feature: String,
    trigger: Trigger,
}

pub fn describe(zip: &[u8]) -> Option<Details> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).ok()?;
    let about: Described = serde_json::from_reader(archive.by_name("report.json").ok()?).ok()?;
    Some(Details {
        message: about.trigger.message(),
        feature: Some(about.feature),
        huss: about.huss,
        windows: about.windows.name(),
        roblox: about
            .roblox_client
            .map(|(width, height)| format!("{width} × {height}")),
    })
}

#[derive(Serialize)]
struct About<'a> {
    huss: &'a str,
    windows: Windows,
    display_scale: Option<f64>,
    roblox_client: Option<(i32, i32)>,
    integrity: Integrity,
    ocr_languages: Vec<String>,
    feature: &'static str,
    trigger: &'a Trigger,
    saved_at_unix_ms: u128,
    card: &'a Option<Snapshot>,
    settings: &'a Saved,
}

impl<'a> About<'a> {
    fn gather(version: &'a str, report: &'a Report, saved_at: u128) -> Self {
        Self {
            huss: version,
            windows: Windows::read(),
            display_scale: report.client.and_then(display_scale),
            roblox_client: report.client.map(|client| (client.width, client.height)),
            integrity: report.integrity,
            ocr_languages: ocr::languages().unwrap_or_default(),
            feature: report.feature,
            trigger: &report.trigger,
            saved_at_unix_ms: saved_at,
            card: &report.card,
            settings: &report.settings,
        }
    }
}

fn display_scale(client: Rect) -> Option<f64> {
    let (x, y) = (client.x + client.width / 2, client.y + client.height / 2);
    screen::monitors()
        .ok()?
        .into_iter()
        .find(|monitor| {
            let bounds = monitor.bounds;
            x >= bounds.x
                && x < bounds.x + bounds.width
                && y >= bounds.y
                && y < bounds.y + bounds.height
        })
        .map(|monitor| monitor.scale_factor)
}

#[derive(Serialize, Deserialize)]
struct Windows {
    build: Option<String>,
    revision: Option<u32>,
    release: Option<String>,
}

const CURRENT_VERSION: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

impl Windows {
    fn read() -> Self {
        Self {
            build: registry_text(w!("CurrentBuild")),
            revision: registry_number(w!("UBR")),
            release: registry_text(w!("DisplayVersion")),
        }
    }

    fn name(&self) -> Option<String> {
        let release = self.release.as_deref().unwrap_or("Unknown release");
        Some(format!(
            "{release} ({}.{})",
            self.build.as_deref()?,
            self.revision?
        ))
    }
}

fn registry_text(name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 64];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: buffer and size are live locals, and size holds the buffer's length in bytes.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CURRENT_VERSION,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    }
    .ok()
    .ok()?;
    let length = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..length]))
}

fn registry_number(name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of_val(&value) as u32;
    // SAFETY: value and size are live locals, and size holds the value's length in bytes.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CURRENT_VERSION,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    }
    .ok()
    .ok()?;
    Some(value)
}

#[derive(Serialize)]
struct Line<'a> {
    before_ms: u128,
    #[serde(flatten)]
    event: &'a Event,
}

fn write(
    file: impl Write + Seek,
    about: &About,
    frames: &VecDeque<(Instant, Vec<u8>)>,
    events: &[(Instant, Event)],
    end: Instant,
) -> wda_core::Result<()> {
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let zipped = |error: zip::result::ZipError| wda_core::Error::new(error.to_string());
    zip.start_file("report.json", deflated).map_err(zipped)?;
    serde_json::to_writer_pretty(&mut zip, about)
        .map_err(|error| wda_core::Error::new(error.to_string()))?;
    zip.start_file("events.jsonl", deflated).map_err(zipped)?;
    for (at, event) in events {
        let line = Line {
            before_ms: end.saturating_duration_since(*at).as_millis(),
            event,
        };
        serde_json::to_writer(&mut zip, &line)
            .map_err(|error| wda_core::Error::new(error.to_string()))?;
        zip.write_all(b"\n")?;
    }
    let recent = |at: &Instant| *at <= end && end.duration_since(*at) <= FRAME_WINDOW;
    for (index, (at, jpeg)) in frames.iter().filter(|(at, _)| recent(at)).enumerate() {
        let before = end.saturating_duration_since(*at).as_millis();
        zip.start_file(format!("frames/{index:03}-{before:05}ms.jpg"), stored)
            .map_err(zipped)?;
        zip.write_all(jpeg)?;
    }
    zip.finish().map_err(zipped)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_of_the_busiest_frames_still_fits_a_discord_upload() {
        let mut seed = 0x2545_f491_u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let data = (0..2560 * 1440 * 4).map(|_| noise() as u8).collect();
        let frame = Image::new(2560, 1440, data).expect("a 2560x1440 frame");
        let jpeg = jpeg(&frame).expect("encodes");
        let start = Instant::now();
        let mut frames = Frames::default();
        for _ in 0..100 {
            frames.push(start, jpeg.clone());
        }
        let events: Vec<(Instant, Event)> = (0..EVENT_LIMIT)
            .map(|_| {
                let move_to = Event::Move {
                    x: (noise() % 2560) as i32,
                    y: (noise() % 1440) as i32,
                    injected: false,
                };
                (start, move_to)
            })
            .collect();
        let report = Report {
            at: start,
            feature: "mystery-farm",
            trigger: Trigger::TurnedOff,
            card: None,
            settings: Saved::default(),
            client: None,
            integrity: Integrity {
                huss: None,
                roblox: None,
            },
        };
        let about = About::gather("0.0.0", &report, 0);
        let mut zip = std::io::Cursor::new(Vec::new());
        write(&mut zip, &about, &frames.queue, &events, start).expect("writes");
        let size = zip.into_inner().len();
        assert!(size < 10_000_000, "{size} bytes");
    }

    #[test]
    fn keys_typed_outside_roblox_never_reach_a_report() {
        let recorder = Recorder::new(std::env::temp_dir(), String::new(), None).expect("recorder");
        recorder.watch(1);
        for injected in [false, true] {
            recorder.input(InputEvent::Key {
                down: true,
                vk: 0x41,
                scan_code: 0,
                extended: false,
                injected,
            });
        }
        assert!(recorder.events.lock().expect("events").is_empty());
    }

    #[test]
    fn a_report_shows_the_q_that_turns_a_lucky_snipe_on() {
        let event = Event::from_input(InputEvent::Key {
            down: true,
            vk: u32::from(Key::Q.vk()),
            scan_code: 0,
            extended: false,
            injected: true,
        });
        assert!(matches!(event, Some(Event::Key { .. })));
    }
}
