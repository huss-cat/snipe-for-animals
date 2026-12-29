use super::aim::Turn;
use crate::controller::{Context, Outcome};
use huss_input::{MouseButton, Press, glide_by, hold_only, scroll};
use std::time::Duration;
use wda_core::Image;

const WHOLE_TILT: f64 = 170.0;
const USUAL_TILT: f64 = 62.0;
const TILT_TIME: Duration = Duration::from_millis(250);
const NOTCH: i32 = 120;
const WHOLE_ZOOM: i32 = 30;
const USUAL_ZOOM: i32 = 10;
const FRAMES_PER_NOTCH: u32 = 2;

// The game holds the pointer here in first person, where moving it would turn the camera.
fn middle(frame: &Image) -> (i32, i32) {
    (frame.width as i32 / 2, frame.height as i32 / 2)
}

// Nothing on the screen says how the camera stands. But its tilt and its distance both have an end, so
// every view goes all the way to one first, and is the same whatever the player had before.
impl Context {
    fn tilt_down(&self, degrees: f64) -> Outcome {
        hold_only(self, &[Press::Button(MouseButton::Right)])?;
        glide_by(
            self,
            0,
            Turn::from_settings().tilt_units(degrees),
            TILT_TIME,
        )?;
        hold_only(self, &[])
    }

    fn tilt_as_usual(&self) -> Outcome {
        self.tilt_down(WHOLE_TILT)?;
        self.tilt_down(-USUAL_TILT)
    }

    // The game moves the camera less for notches that arrive in one of its frames than for the same
    // notches one by one. The first picture can be of a frame that began before the notch did.
    fn zoom_view(&self, notches: i32) -> Outcome {
        self.hover(middle(&*self.grab()?))?;
        for _ in 0..notches.abs() {
            scroll(self, NOTCH * notches.signum())?;
            for _ in 0..FRAMES_PER_NOTCH {
                self.next_grab()?;
            }
        }
        Ok(())
    }

    pub fn look_from_above(&self) -> Outcome {
        self.zoom_view(-WHOLE_ZOOM)?;
        self.tilt_down(WHOLE_TILT)
    }

    pub fn look_through_own_eyes(&self) -> Outcome {
        self.zoom_view(WHOLE_ZOOM)?;
        self.tilt_as_usual()
    }

    pub fn look_as_usual(&self) -> Outcome {
        self.zoom_view(WHOLE_ZOOM)?;
        self.zoom_view(-USUAL_ZOOM)?;
        self.tilt_as_usual()
    }
}
