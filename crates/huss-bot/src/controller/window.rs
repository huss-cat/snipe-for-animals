use super::{Context, Outcome};
use crate::disconnect::{self, DisconnectReason};
use crate::roblox::{self, Roblox};
use crate::sight::Frames;
use std::time::Duration;
use wda_core::Rect;
use wda_core::win::session::{Input, InputError};

pub trait Window: Send {
    fn handle(&self) -> isize;
    fn client(&self) -> wda_core::Result<Rect>;
    fn frames(&self) -> Box<dyn Frames>;
    fn integrity(&self) -> Option<u32>;
    fn open_for(&self) -> Option<Duration>;
    fn is_focused(&self) -> bool;
    fn is_under_pointer(&self) -> wda_core::Result<bool>;
    fn click(&self, context: &Context, at: (i32, i32)) -> Outcome;
    fn send(
        &self,
        inputs: &[Input],
        send: Box<dyn FnOnce() -> Result<(), InputError> + '_>,
    ) -> Result<(), InputError>;
    fn disconnect_reason(&self) -> Option<DisconnectReason>;
}

impl Window for Roblox {
    fn handle(&self) -> isize {
        self.handle
    }

    fn client(&self) -> wda_core::Result<Rect> {
        Roblox::client(self)
    }

    fn frames(&self) -> Box<dyn Frames> {
        Box::new(Roblox::frames(self))
    }

    fn integrity(&self) -> Option<u32> {
        Roblox::integrity(self)
    }

    fn open_for(&self) -> Option<Duration> {
        roblox::open_for(self.handle)
    }

    fn is_focused(&self) -> bool {
        Roblox::is_focused(self)
    }

    fn is_under_pointer(&self) -> wda_core::Result<bool> {
        Roblox::is_under_pointer(self)
    }

    fn click(&self, context: &Context, at: (i32, i32)) -> Outcome {
        context.click_at(at)
    }

    fn send(
        &self,
        _: &[Input],
        send: Box<dyn FnOnce() -> Result<(), InputError> + '_>,
    ) -> Result<(), InputError> {
        if cfg!(test) {
            return Err(wda_core::Error::new("A test can't send real input").into());
        }
        send()
    }

    fn disconnect_reason(&self) -> Option<DisconnectReason> {
        disconnect::last_reason()
    }
}
