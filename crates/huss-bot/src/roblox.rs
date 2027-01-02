use crate::integrity;
use std::time::Duration;
use wda_core::win::frames::FrameSource;
use wda_core::win::stream::StreamOptions;
use wda_core::win::{input, process, screen, window};
use wda_core::{Image, Rect, Result};

pub(crate) fn open_for(handle: isize) -> Option<Duration> {
    process::running_for(window::info(handle).ok()?.pid).ok()
}

pub struct Roblox {
    pub(crate) handle: isize,
}

impl Roblox {
    pub fn find() -> Result<Self> {
        Ok(Self {
            handle: huss_notifier::roblox::find()?,
        })
    }

    pub fn client(&self) -> Result<Rect> {
        Ok(window::info(self.handle)?.client)
    }

    pub fn grab(&self) -> Result<Image> {
        screen::capture_window(self.handle, true)
    }

    pub(crate) fn frames(&self) -> FrameSource {
        FrameSource::open(self.handle, StreamOptions::default())
    }

    pub(crate) fn integrity(&self) -> Option<u32> {
        integrity::level(window::info(self.handle).ok()?.pid)
    }

    pub fn is_focused(&self) -> bool {
        window::foreground() == Some(self.handle)
    }

    // The title bar belongs to the window too, and a click there could close it.
    pub fn is_under_pointer(&self) -> Result<bool> {
        let (x, y) = input::cursor_position()?;
        Ok(self.client()?.contains(x, y) && window::at_point(x, y) == Some(self.handle))
    }
}
