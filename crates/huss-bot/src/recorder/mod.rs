mod event;
mod outbox;
mod report;
mod windows_version;

pub use event::Event;
pub use report::{Report, Trigger};

use crate::controller::Saved;
use crate::integrity::Integrity;
use huss_notifier::{Uploader, jpeg};
use outbox::Outbox;
use report::{store, zip};
use std::collections::VecDeque;
use std::panic::{self, Location, PanicHookInfo};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use wda_core::Image;
use wda_core::win::hooks::InputEvent;
use wda_core::win::window;

const FRAME_WINDOW: Duration = Duration::from_secs(10);
const FRAME_BUDGET: usize = 8 * 1024 * 1024;
const EVENT_WINDOW: Duration = Duration::from_secs(60);
const EVENT_LIMIT: usize = 30_000;

pub const FEATURE_THREAD: &str = "feature";
const NO_FEATURE: &str = "huss";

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
            model: None,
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

#[cfg(test)]
mod tests {
    use super::report::{About, write};
    use super::*;
    use huss_input::Key;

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
            model: None,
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
                modifiers: wda_core::win::hotkey::Modifiers::NONE,
                repeated: false,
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
            modifiers: wda_core::win::hotkey::Modifiers::NONE,
            repeated: false,
        });
        assert!(matches!(event, Some(Event::Key { .. })));
    }
}
