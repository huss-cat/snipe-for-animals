use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wda_core::win::stream::Frame;
use wda_core::{Image, Result};

pub type Stream = Box<dyn FnMut(u64, Duration, &mut Frame) -> Result<bool>>;
pub type Camera = Box<dyn FnMut(&mut Image) -> Result<()>>;

pub const FRAME_POLL: Duration = Duration::from_millis(200);
const LOOK_GAP: Duration = Duration::from_millis(33);
const LOOK_SHARE: u32 = 4;
const ABORT_POLL: Duration = Duration::from_millis(10);
// A frame's time is when it is due on the monitor. Windows composed it up to one refresh
// earlier, 17 ms at 60 Hz, so a frame due sooner after an input can still predate it.
const COMPOSED_BEFORE_DUE: Duration = Duration::from_millis(17);

pub fn rest_after(reading: Duration) -> Duration {
    LOOK_GAP
        .max(reading * LOOK_SHARE)
        .min(FRAME_POLL)
        .saturating_sub(reading)
}

pub struct Seen {
    frame: Frame,
    at: Instant,
    stored: Cell<bool>,
}

impl Seen {
    pub fn at(&self) -> Instant {
        self.at
    }

    pub fn store_once(&self) -> bool {
        !self.stored.replace(true)
    }
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            frame: Frame::empty(),
            at: Instant::now(),
            stored: Cell::new(true),
        }
    }
}

impl Deref for Seen {
    type Target = Image;

    fn deref(&self) -> &Image {
        &self.frame.image
    }
}

#[derive(Debug, PartialEq)]
pub enum Streamed {
    Fresh,
    Quiet,
    Off,
}

fn unshared(seen: &mut Rc<Seen>) -> &mut Seen {
    if Rc::get_mut(seen).is_none() {
        *seen = Rc::default();
    }
    Rc::get_mut(seen).expect("a frame nobody else holds")
}

pub struct Eyes {
    stream: Option<Stream>,
    camera: Camera,
    newest: u64,
    seen: Rc<Seen>,
}

impl Eyes {
    pub fn new(stream: Option<Stream>, camera: Camera) -> Self {
        Self {
            stream,
            camera,
            newest: 0,
            seen: Rc::default(),
        }
    }

    pub fn seen(&self) -> Rc<Seen> {
        Rc::clone(&self.seen)
    }

    pub fn is_streaming(&self) -> bool {
        self.stream.is_some()
    }

    pub fn stream(
        &mut self,
        last_input: Option<Instant>,
        is_aborted: impl Fn() -> bool,
    ) -> Result<Streamed> {
        let Some(mut stream) = self.stream.take() else {
            return Ok(Streamed::Off);
        };
        let deadline = Instant::now() + FRAME_POLL;
        let mut newest = self.newest;
        let seen = unshared(&mut self.seen);
        let mut streamed = Streamed::Quiet;
        while Instant::now() < deadline && !is_aborted() {
            if !stream(newest, ABORT_POLL, &mut seen.frame)? {
                continue;
            }
            newest = seen.frame.seq;
            let now = Instant::now();
            let due = now.checked_sub(seen.frame.age()).unwrap_or(now);
            if last_input.is_none_or(|input| due >= input + COMPOSED_BEFORE_DUE) {
                seen.at = due;
                seen.stored = Cell::new(false);
                streamed = Streamed::Fresh;
                break;
            }
        }
        self.newest = newest;
        self.stream = Some(stream);
        Ok(streamed)
    }

    pub fn capture(&mut self) -> Result<()> {
        let seen = unshared(&mut self.seen);
        (self.camera)(&mut seen.frame.image)?;
        seen.at = Instant::now();
        seen.stored = Cell::new(false);
        Ok(())
    }
}
