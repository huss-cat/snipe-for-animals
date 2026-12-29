use crate::integrity;
use crate::sight::{Camera, Stream};
use std::time::Duration;
use wda_core::win::stream::{StreamOptions, WindowStream};
use wda_core::win::{input, screen, window};
use wda_core::{Image, Rect, Result};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::Owned;

// FILETIME counts in steps of 100 ns.
fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub(crate) fn open_for(handle: isize) -> Option<Duration> {
    let pid = window::info(handle).ok()?.pid;
    let mut times = [FILETIME::default(); 4];
    let [started, ended, kernel, user] = &mut times;
    // SAFETY: the process handle is owned here and closed once, and every time outlives the call.
    let now = unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        GetProcessTimes(*process, started, ended, kernel, user).ok()?;
        GetSystemTimeAsFileTime()
    };
    let open = ticks(now).checked_sub(ticks(times[0]))?;
    Some(Duration::from_micros(open / 10))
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

    pub(crate) fn stream(&self) -> Result<Stream> {
        let stream = WindowStream::start(self.handle, StreamOptions::default())?;
        Ok(Box::new(move |seq, timeout, frame| {
            stream.next_into(seq, timeout, frame)
        }))
    }

    pub(crate) fn camera(&self) -> Camera {
        let mut capture = screen::WindowCapture::new(self.handle, true);
        Box::new(move |image| capture.capture_into(image))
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
        let client = self.client()?;
        let is_inside =
            (client.x..client.right()).contains(&x) && (client.y..client.bottom()).contains(&y);
        Ok(is_inside && window::at_point(x, y) == Some(self.handle))
    }
}
