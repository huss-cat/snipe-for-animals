use std::fmt;
use std::thread::sleep;
use std::time::{Duration, Instant};
use wda_core::win::input as native;
use wda_core::win::input::MouseButton;
pub use wda_core::win::input::release_held;
use wda_core::win::session::{Held, Input, InputError, InputSession};
use wda_core::{Result, path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
#[expect(
    clippy::min_ident_chars,
    reason = "letter keys are named by their letter"
)]
pub enum Key {
    A = 0x41,
    E = 0x45,
    Q = 0x51,
    R = 0x52,
    S = 0x53,
    W = 0x57,
    Enter = 0x0d,
    Escape = 0x1b,
    Shift = 0x10,
    F10 = 0x79,
    F11 = 0x7a,
}

impl Key {
    pub const ALL: [Self; 11] = [
        Self::A,
        Self::E,
        Self::Q,
        Self::R,
        Self::S,
        Self::W,
        Self::Enter,
        Self::Escape,
        Self::Shift,
        Self::F10,
        Self::F11,
    ];

    pub const fn vk(self) -> u16 {
        self as u16
    }
}

const KEY_DELAY: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Key(Key),
    Button(MouseButton),
}

impl Press {
    fn native(self) -> native::Press {
        match self {
            Self::Key(key) => native::Press::Key {
                vk: key.vk(),
                extended: false,
            },
            Self::Button(button) => native::Press::Button(button),
        }
    }
}

// The key or button is down until the result is dropped.
#[track_caller]
fn press<G: Gate>(gate: &G, press: Press) -> std::result::Result<Held<'_>, G::Error> {
    let mut held = gate.session().hold(&[])?;
    if let Press::Button(_) = press {
        gate.point_at_window()?;
    }
    gate.send(&[Input::Press(press.native())], |_| {
        // Roblox ignores a key-down for a key it still counts as held, and the last key-up
        // may have gone to another window if Roblox lost focus while the key was held.
        if let Press::Key(key) = press {
            native::key(key.vk(), false, false)?;
        }
        held.change_to(&[press.native()])
    })?;
    Ok(held)
}

pub trait Gate {
    type Error: From<wda_core::Error> + From<InputError>;
    #[track_caller]
    fn send(
        &self,
        inputs: &[Input],
        send: impl FnOnce(&InputSession) -> std::result::Result<(), InputError>,
    ) -> std::result::Result<(), Self::Error>;
    // Never refused, so that nothing stays held.
    fn release(
        &self,
        press: native::Press,
        release: impl FnOnce() -> std::result::Result<(), InputError>,
    ) -> std::result::Result<(), Self::Error>;
    fn session(&self) -> &InputSession;
    // Puts the pointer on the window if it is anywhere else, or fails.
    #[track_caller]
    fn point_at_window(&self) -> std::result::Result<(), Self::Error>;
}

#[track_caller]
pub fn tap<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    let tap = Input::Tap {
        vk: key.vk(),
        extended: false,
    };
    gate.send(&[tap], |session| session.tap(key.vk(), false))?;
    sleep(KEY_DELAY);
    Ok(())
}

#[track_caller]
pub fn tap_with_shift<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    let shift = Press::Key(Key::Shift).native();
    let tap = Input::Tap {
        vk: key.vk(),
        extended: false,
    };
    let inputs = [Input::Press(shift), tap, Input::Release(shift)];
    gate.send(&inputs, |session| {
        let held = session.hold(&[shift])?;
        session.tap(key.vk(), false)?;
        held.release()
    })?;
    sleep(KEY_DELAY);
    Ok(())
}

#[track_caller]
pub fn hold<G: Gate, T>(
    gate: &G,
    key: Key,
    body: impl FnOnce() -> std::result::Result<T, G::Error>,
) -> std::result::Result<T, G::Error> {
    let held = press(gate, Press::Key(key))?;
    sleep(KEY_DELAY);
    let result = body();
    let released = gate.release(Press::Key(key).native(), || held.release());
    let value = result?;
    released?;
    sleep(KEY_DELAY);
    Ok(value)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    fn distance_to(self, other: Self) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }

    fn cursor() -> Result<Self> {
        let (x, y) = native::cursor_position()?;
        Ok(Self::new(f64::from(x), f64::from(y)))
    }
}

impl fmt::Display for Point {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "({}, {})", self.x, self.y)
    }
}

const MOUSE_SPEED: f64 = 3000.0;
const FRAME: Duration = Duration::from_millis(8);
const CLICK_HOLD: Duration = Duration::from_millis(15);
const WOBBLE: f64 = 0.25;

pub fn human_to(to: Point) -> Result<Vec<Point>> {
    let from = Point::cursor()?;
    let path = path::human((from.x, from.y), (to.x, to.y), WOBBLE)?;
    Ok(path
        .into_iter()
        .map(|(x, y)| Point::new(x.into(), y.into()))
        .collect())
}

#[track_caller]
fn jump<G: Gate>(gate: &G, point: Point) -> std::result::Result<(), G::Error> {
    let (x, y) = (point.x.round() as i32, point.y.round() as i32);
    gate.send(&[Input::MoveTo { x, y }], |session| session.move_to(x, y))
}

#[track_caller]
pub fn move_along<G: Gate>(gate: &G, path: &[Point]) -> std::result::Result<(), G::Error> {
    let Some(&last) = path.last() else {
        return Ok(());
    };
    let mut previous = Point::cursor()?;
    let mut total = 0.0;
    let cumulative: Vec<f64> = path
        .iter()
        .map(|&point| {
            total += previous.distance_to(point);
            previous = point;
            total
        })
        .collect();
    if total > 0.0 {
        let duration = total / MOUSE_SPEED;
        let started = Instant::now();
        let mut index = 0;
        loop {
            let progress = (started.elapsed().as_secs_f64() / duration).min(1.0);
            let goal = progress * total;
            while index < path.len() - 1 && cumulative[index] < goal {
                index += 1;
            }
            jump(gate, path[index])?;
            if progress >= 1.0 {
                break;
            }
            sleep(FRAME);
        }
    }
    jump(gate, last)
}

#[track_caller]
pub fn click<G: Gate>(gate: &G) -> std::result::Result<(), G::Error> {
    let left = Press::Button(MouseButton::Left);
    let held = press(gate, left)?;
    sleep(CLICK_HOLD);
    gate.release(left.native(), || held.release())
}

#[track_caller]
pub fn move_by<G: Gate>(gate: &G, dx: i32, dy: i32) -> std::result::Result<(), G::Error> {
    gate.send(&[Input::MoveBy { dx, dy }], |session| {
        session.move_by(dx, dy)
    })
}

#[track_caller]
pub fn glide_by<G: Gate>(
    gate: &G,
    dx: i32,
    dy: i32,
    duration: Duration,
) -> std::result::Result<(), G::Error> {
    let started = Instant::now();
    let mut sent = (0, 0);
    loop {
        let progress = (started.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
        let eased = path::smooth(progress);
        let along = |distance: i32| (f64::from(distance) * eased).round() as i32;
        let goal = (along(dx), along(dy));
        if goal != sent {
            move_by(gate, goal.0 - sent.0, goal.1 - sent.1)?;
            sent = goal;
        }
        if progress >= 1.0 {
            return Ok(());
        }
        sleep(FRAME);
    }
}

// 120 is one notch.
#[track_caller]
pub fn scroll<G: Gate>(gate: &G, delta: i32) -> std::result::Result<(), G::Error> {
    gate.send(&[Input::Wheel { dx: 0, dy: delta }], |session| {
        session.wheel(0, delta)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use wda_core::Error;
    use wda_core::cancel::Cancel;

    struct Covered {
        steps: RefCell<Vec<&'static str>>,
        session: InputSession,
    }

    impl Covered {
        fn new() -> Self {
            Self {
                steps: RefCell::default(),
                session: InputSession::new(0, Cancel::default()),
            }
        }
    }

    // Neither step lets anything through, so the test presses nothing on this PC.
    impl Gate for Covered {
        type Error = Error;

        fn send(
            &self,
            _: &[Input],
            _: impl FnOnce(&InputSession) -> std::result::Result<(), InputError>,
        ) -> Result<()> {
            self.steps.borrow_mut().push("sent");
            Err(Error::new("nothing gets through"))
        }

        fn release(
            &self,
            _: native::Press,
            _: impl FnOnce() -> std::result::Result<(), InputError>,
        ) -> Result<()> {
            self.steps.borrow_mut().push("released");
            Ok(())
        }

        fn session(&self) -> &InputSession {
            &self.session
        }

        fn point_at_window(&self) -> Result<()> {
            self.steps.borrow_mut().push("pointed");
            Err(Error::new("another window is in the way"))
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "this tests the click itself")]
    fn no_button_goes_down_on_another_window() {
        let gate = Covered::new();
        for button in [MouseButton::Left, MouseButton::Right] {
            assert!(press(&gate, Press::Button(button)).is_err());
        }
        assert!(click(&gate).is_err());
        assert_eq!(gate.steps.take(), ["pointed"; 3]);
    }

    #[test]
    fn a_key_goes_down_wherever_the_pointer_is() {
        let gate = Covered::new();
        assert!(press(&gate, Press::Key(Key::W)).is_err());
        assert_eq!(gate.steps.take(), ["sent"]);
    }
}
