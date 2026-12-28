use crate::controller::{Context, Halt, Outcome};
use crate::text::{Ink, Region, WHITE_FLOOR, find_word};
use std::time::Duration;
use wda_core::{Error, Image};

const PLOT_TIMEOUT: Duration = Duration::from_secs(10);
const SIDE_MENU: Region = Region {
    left: 0.0,
    top: 0.36,
    width: 0.16,
    height: 0.28,
    ocr_heights: &[180.0, 360.0],
    ink: Ink::White(WHITE_FLOOR),
};

pub fn index_button(frame: &Image) -> wda_core::Result<Option<(i32, i32)>> {
    find_word(frame, &SIDE_MENU, "INDEX")
}

pub fn on_plot(frame: &Image) -> wda_core::Result<bool> {
    Ok(index_button(frame)?.is_some())
}

impl Context {
    pub fn go_to_plot(&self) -> Outcome {
        if on_plot(&*self.grab()?).map_err(Halt::Unreadable)? {
            return Ok(());
        }
        self.respawn()?;
        if self.wait_until(on_plot, PLOT_TIMEOUT)? {
            return Ok(());
        }
        Err(Error::new("Never saw the INDEX button").into())
    }
}
