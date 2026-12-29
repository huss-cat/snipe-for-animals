use super::aim::Turn;
use super::empty_ground;
use crate::controller::{Context, Outcome};
use huss_input::{MouseButton, Press, glide_by, hold_only, scroll};
use std::time::Duration;

const WHOLE_TILT: f64 = 170.0;
const USUAL_TILT: f64 = 62.0;
const TILT_TIME: Duration = Duration::from_millis(250);
const NOTCH: i32 = 120;
const WHOLE_ZOOM: i32 = 30;
const USUAL_ZOOM: i32 = 8;

// Nothing on the screen says how the camera stands. But its tilt and its distance both have an end, so
// every view goes all the way to one first, and is the same whatever the player had before.
impl Context {
    fn tilt_down(&self, degrees: f64) -> Outcome {
        let frame = self.grab()?;
        self.hover(empty_ground(&frame))?;
        hold_only(self, &[Press::Button(MouseButton::Right)])?;
        glide_by(
            self,
            0,
            Turn::from_settings().tilt_units(degrees),
            TILT_TIME,
        )?;
        hold_only(self, &[])
    }

    fn zoom_view(&self, notches: i32) -> Outcome {
        for _ in 0..notches.abs() {
            scroll(self, NOTCH * notches.signum())?;
        }
        Ok(())
    }

    pub fn look_from_above(&self) -> Outcome {
        self.tilt_down(WHOLE_TILT)?;
        self.zoom_view(-WHOLE_ZOOM)
    }

    pub fn look_through_own_eyes(&self) -> Outcome {
        self.zoom_view(WHOLE_ZOOM)
    }

    pub fn look_as_usual(&self) -> Outcome {
        self.zoom_view(WHOLE_ZOOM)?;
        self.zoom_view(-USUAL_ZOOM)?;
        self.tilt_down(WHOLE_TILT)?;
        self.tilt_down(-USUAL_TILT)
    }
}
