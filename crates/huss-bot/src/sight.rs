use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wda_core::cancel::Cancel;
use wda_core::win::frames::{FrameSource, Picture};
use wda_core::{Image, Result};

pub const FRAME_POLL: Duration = Duration::from_millis(200);
const LOOK_GAP: Duration = Duration::from_millis(33);
const LOOK_SHARE: u32 = 4;

pub fn rest_after(reading: Duration) -> Duration {
    LOOK_GAP
        .max(reading * LOOK_SHARE)
        .min(FRAME_POLL)
        .saturating_sub(reading)
}

pub struct Seen {
    image: Image,
    at: Instant,
    stored: Cell<bool>,
}

impl Seen {
    pub fn new(image: Image, at: Instant) -> Self {
        Self {
            image,
            at,
            stored: Cell::new(false),
        }
    }

    pub fn at(&self) -> Instant {
        self.at
    }

    pub fn store_once(&self) -> bool {
        !self.stored.replace(true)
    }
}

impl Deref for Seen {
    type Target = Image;

    fn deref(&self) -> &Image {
        &self.image
    }
}

pub trait Frames {
    // The next picture composed after the last input. None once the run is cancelled.
    fn next(&mut self, last_input: Option<Instant>, cancel: &Cancel) -> Result<Option<Seen>>;
    // Why the last picture didn't come from the stream.
    fn stream_failure(&self) -> Option<String>;
}

impl Frames for FrameSource {
    fn next(&mut self, last_input: Option<Instant>, cancel: &Cancel) -> Result<Option<Seen>> {
        let mut picture = Picture::empty();
        let is_new = self.next_into(last_input, cancel, &mut picture)?;
        Ok(is_new.then(|| Seen::new(picture.image, picture.shown_at)))
    }

    fn stream_failure(&self) -> Option<String> {
        self.fallback_reason().map(ToString::to_string)
    }
}

pub struct Eyes {
    frames: Box<dyn Frames>,
    seen: Option<Rc<Seen>>,
}

impl Eyes {
    pub fn new(frames: Box<dyn Frames>) -> Self {
        Self { frames, seen: None }
    }

    pub fn seen(&self) -> Option<Rc<Seen>> {
        self.seen.clone()
    }

    pub fn stream_failure(&self) -> Option<String> {
        self.frames.stream_failure()
    }

    pub fn look(
        &mut self,
        last_input: Option<Instant>,
        cancel: &Cancel,
    ) -> Result<Option<Rc<Seen>>> {
        let seen = self.frames.next(last_input, cancel)?.map(Rc::new);
        if seen.is_some() {
            self.seen.clone_from(&seen);
        }
        Ok(seen)
    }
}
