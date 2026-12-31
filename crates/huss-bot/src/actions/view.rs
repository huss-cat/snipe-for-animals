use super::aim::Turn;
use crate::controller::{Context, Halt, Outcome};
use huss_input::{Gate, Hold, MouseButton, Press, glide_by, scroll};
use std::time::{Duration, Instant};
use wda_core::win::pointer::hold_pointer;
use wda_core::{Image, Rect};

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

// From the middle, half the height would reach the edge. Many PCs move the pointer further than this,
// and there only the hold keeps it in the window. The game lifts a hold while the right button is down, so
// it has to be set right before the move.
fn inside_window(units: i32, height: u32) -> i32 {
    let most = height as i32 / 3;
    units.clamp(-most, most)
}

fn inner_half(client: Rect) -> Rect {
    Rect::new(
        client.x + client.width / 4,
        client.y + client.height / 4,
        client.width / 2,
        client.height / 2,
    )
}

// Nothing on the screen says how the camera stands. But its tilt and its distance both have an end, so
// every view goes all the way to one first, and is the same whatever the player had before.
impl Context {
    fn tilt_down(&self, degrees: f64) -> Outcome {
        let button = Hold::new(self, &[Press::Button(MouseButton::Right)])?;
        glide_by(
            self,
            0,
            Turn::from_settings().tilt_units(degrees),
            TILT_TIME,
        )?;
        button.release()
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

    // Turns the camera to the right by so many degrees. The pointer moves up or down a bit on its way there,
    // which tilts the camera too, so every step also tilts it back down to its end.
    pub fn turn_view(&self, degrees: f64) -> Outcome {
        let frame = self.grab()?;
        self.hover(middle(&frame))?;
        let turn = Turn::from_settings();
        let units = turn.turn_units(degrees);
        let tilt = inside_window(turn.tilt_units(WHOLE_TILT), frame.height);
        let button = Hold::new(self, &[Press::Button(MouseButton::Right)])?;
        let hold = hold_pointer(inner_half(self.roblox().client()?))?;
        let step = inside_window(units, frame.height);
        let mut left = units;
        while left != 0 {
            let now = if left.abs() < step.abs() { left } else { step };
            self.send(|_| Ok(hold.move_by(now, tilt)?))?;
            self.next_grab()?;
            left -= now;
        }
        button.release()
    }

    // Turns and zooms at the same time, and only until the caller sees what it needs. The game holds the
    // pointer only once it shows the character. Until then a turn really moves the pointer, so each one
    // starts in the middle again.
    pub fn look_from_above(
        &self,
        mut is_there: impl FnMut(&Image) -> wda_core::Result<bool>,
        timeout: Duration,
    ) -> Outcome<bool> {
        let tilt = Turn::from_settings().tilt_units(WHOLE_TILT);
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let frame = self.grab()?;
            self.hover(middle(&frame))?;
            let button = Hold::new(self, &[Press::Button(MouseButton::Right)])?;
            scroll(self, -NOTCH)?;
            self.grab()?;
            let hold = hold_pointer(inner_half(self.roblox().client()?))?;
            self.send(|_| Ok(hold.move_by(0, inside_window(tilt, frame.height))?))?;
            scroll(self, -NOTCH)?;
            let frame = self.grab()?;
            button.release()?;
            drop(hold);
            if is_there(&frame).map_err(Halt::Unreadable)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // All the way in has an end, so notches that the game merges don't matter.
    pub fn zoom_into_own_eyes(&self) -> Outcome {
        self.hover(middle(&*self.grab()?))?;
        for _ in 0..WHOLE_ZOOM {
            scroll(self, NOTCH)?;
            self.grab()?;
        }
        Ok(())
    }

    pub fn zoom_out_of_own_eyes(&self) -> Outcome {
        self.zoom_view(-USUAL_ZOOM)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_never_takes_the_pointer_out_of_the_window() {
        for height in [480, 786, 2000] {
            for units in [-1472, -90, 90, 1472] {
                let moved = inside_window(units, height);
                assert!(moved.unsigned_abs() < height / 2, "{units} at {height}px");
                assert_eq!(moved.signum(), units.signum());
            }
        }
    }
}
