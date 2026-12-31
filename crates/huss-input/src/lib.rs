use rand::RngExt;
use std::fmt;
use std::thread::sleep;
use std::time::{Duration, Instant};
use wda_core::win::input as native;
pub use wda_core::win::input::{MouseButton, release_held};
use wda_core::win::session::{Held, InputError, InputSession};
use wda_core::{Error, Result};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
#[expect(
    clippy::min_ident_chars,
    reason = "letter keys are named by their letter"
)]
pub enum Key {
    A = 0x41,
    D = 0x44,
    E = 0x45,
    Q = 0x51,
    R = 0x52,
    S = 0x53,
    W = 0x57,
    One = 0x31,
    Enter = 0x0d,
    Escape = 0x1b,
    Space = 0x20,
    Shift = 0x10,
    F10 = 0x79,
    F11 = 0x7a,
}

impl Key {
    pub const ALL: [Self; 14] = [
        Self::A,
        Self::D,
        Self::E,
        Self::Q,
        Self::R,
        Self::S,
        Self::W,
        Self::One,
        Self::Enter,
        Self::Escape,
        Self::Space,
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
pub enum Press {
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

// Keys and buttons that are down until this is dropped.
pub struct Hold<'gate, G: Gate> {
    gate: &'gate G,
    held: Held<'gate>,
    down: Vec<Press>,
}

impl<'gate, G: Gate> Hold<'gate, G> {
    pub fn nothing(gate: &'gate G) -> std::result::Result<Self, G::Error> {
        Ok(Self {
            gate,
            held: gate.session().hold(&[])?,
            down: Vec::new(),
        })
    }

    #[track_caller]
    pub fn new(gate: &'gate G, wanted: &[Press]) -> std::result::Result<Self, G::Error> {
        let mut hold = Self::nothing(gate)?;
        hold.change_to(wanted)?;
        Ok(hold)
    }

    // What is held already stays down, and everything else goes up.
    #[track_caller]
    pub fn change_to(&mut self, wanted: &[Press]) -> std::result::Result<(), G::Error> {
        self.down.retain(|press| wanted.contains(press));
        self.held.change_to(&natives(&self.down))?;
        for &press in wanted {
            if self.down.contains(&press) {
                continue;
            }
            if let Press::Button(_) = press {
                self.gate.point_at_window()?;
            }
            let down = [&self.down[..], &[press]].concat();
            self.gate.send(|_| {
                // Roblox ignores a key-down for a key it still counts as held, and the last key-up
                // may have gone to another window if Roblox lost focus while the key was held.
                if let Press::Key(key) = press {
                    native::key(key.vk(), false, false)?;
                }
                self.held.change_to(&natives(&down))
            })?;
            self.down = down;
        }
        Ok(())
    }

    pub fn release(self) -> std::result::Result<(), G::Error> {
        Ok(self.held.release()?)
    }
}

fn natives(presses: &[Press]) -> Vec<native::Press> {
    presses.iter().map(|press| press.native()).collect()
}

pub trait Gate {
    type Error: From<wda_core::Error> + From<InputError>;
    #[track_caller]
    fn send(
        &self,
        input: impl FnOnce(&InputSession) -> std::result::Result<(), InputError>,
    ) -> std::result::Result<(), Self::Error>;
    fn session(&self) -> &InputSession;
    // Puts the pointer on the window if it is anywhere else, or fails.
    #[track_caller]
    fn point_at_window(&self) -> std::result::Result<(), Self::Error>;
}

#[track_caller]
pub fn tap<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    gate.send(|session| session.tap(key.vk(), false))?;
    sleep(KEY_DELAY);
    Ok(())
}

#[track_caller]
pub fn tap_with_shift<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    gate.send(|session| {
        let shift = session.hold(&[Press::Key(Key::Shift).native()])?;
        session.tap(key.vk(), false)?;
        shift.release()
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
    let hold = Hold::new(gate, &[Press::Key(key)])?;
    sleep(KEY_DELAY);
    let result = body();
    let released = hold.release();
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

fn line(from: Point, to: Point) -> Vec<Point> {
    let steps = (to.x - from.x).abs().max((to.y - from.y).abs());
    if steps == 0.0 {
        return vec![to];
    }
    (1..=steps as u32)
        .map(|index| {
            let progress = f64::from(index) / steps;
            Point::new(
                (from.x + (to.x - from.x) * progress).round(),
                (from.y + (to.y - from.y) * progress).round(),
            )
        })
        .collect()
}

pub fn human_to(to: Point) -> Result<Vec<Point>> {
    let from = Point::cursor()?;
    let distance = from.distance_to(to);
    if distance < 2.0 {
        return Ok(vec![to]);
    }
    let mut random = rand::rng();
    let mut jitter = || (random.random::<f64>() - 0.5) * 2.0 * distance * WOBBLE;
    let first = Point::new(
        from.x + (to.x - from.x) / 3.0 + jitter(),
        from.y + (to.y - from.y) / 3.0 + jitter(),
    );
    let second = Point::new(
        from.x + (to.x - from.x) * 2.0 / 3.0 + jitter(),
        from.y + (to.y - from.y) * 2.0 / 3.0 + jitter(),
    );
    let steps = distance.ceil();
    let bezier = |start: f64, control1: f64, control2: f64, end: f64, progress: f64| {
        let complement = 1.0 - progress;
        complement.powi(3) * start
            + 3.0 * complement * complement * progress * control1
            + 3.0 * complement * progress * progress * control2
            + progress.powi(3) * end
    };
    let mut path: Vec<Point> = (1..=steps as u32)
        .map(|index| {
            let progress = f64::from(index) / steps;
            Point::new(
                bezier(from.x, first.x, second.x, to.x, progress).round(),
                bezier(from.y, first.y, second.y, to.y, progress).round(),
            )
        })
        .collect();
    if let Some(last) = path.last_mut() {
        *last = to;
    }
    Ok(path)
}

#[track_caller]
fn jump<G: Gate>(gate: &G, point: Point) -> std::result::Result<(), G::Error> {
    gate.send(|session| session.move_to(point.x.round() as i32, point.y.round() as i32))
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
pub fn move_to<G: Gate>(gate: &G, target: Point) -> std::result::Result<(), G::Error> {
    move_along(gate, &line(Point::cursor()?, target))
}

// One step of at most so many pixels, for a pointer that follows something. Returns whether it got there.
#[track_caller]
pub fn move_toward<G: Gate>(
    gate: &G,
    target: Point,
    most: f64,
) -> std::result::Result<bool, G::Error> {
    let from = Point::cursor()?;
    let far = from.distance_to(target);
    if far <= most {
        jump(gate, target)?;
        return Ok(true);
    }
    let share = most / far;
    jump(
        gate,
        Point::new(
            from.x + (target.x - from.x) * share,
            from.y + (target.y - from.y) * share,
        ),
    )?;
    Ok(false)
}

#[track_caller]
pub fn click<G: Gate>(gate: &G) -> std::result::Result<(), G::Error> {
    let press = Hold::new(gate, &[Press::Button(MouseButton::Left)])?;
    sleep(CLICK_HOLD);
    press.release()
}

#[track_caller]
pub fn move_by<G: Gate>(gate: &G, dx: i32, dy: i32) -> std::result::Result<(), G::Error> {
    gate.send(|session| session.move_by(dx, dy))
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
        let eased = progress * progress * (3.0 - 2.0 * progress);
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

#[track_caller]
pub fn scroll<G: Gate>(gate: &G, delta: i32) -> std::result::Result<(), G::Error> {
    gate.send(|_| Ok(wheel(delta)?))
}

// 120 is one notch. Roblox also scrolls by less, which wda-core can't send.
fn wheel(delta: i32) -> Result<()> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: delta.cast_unsigned(),
                dwFlags: MOUSEEVENTF_WHEEL,
                ..Default::default()
            },
        },
    };
    // SAFETY: the size matches the one INPUT passed, which lives through the call.
    if unsafe { SendInput(&[input], size_of::<INPUT>() as i32) } == 1 {
        Ok(())
    } else {
        Err(Error::new("Windows refused the scroll"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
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
            _: impl FnOnce(&InputSession) -> std::result::Result<(), InputError>,
        ) -> Result<()> {
            self.steps.borrow_mut().push("sent");
            Err(Error::new("nothing gets through"))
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
            assert!(Hold::new(&gate, &[Press::Button(button)]).is_err());
        }
        assert!(click(&gate).is_err());
        assert_eq!(gate.steps.take(), ["pointed"; 3]);
    }

    #[test]
    fn a_key_goes_down_wherever_the_pointer_is() {
        let gate = Covered::new();
        assert!(Hold::new(&gate, &[Press::Key(Key::W)]).is_err());
        assert_eq!(gate.steps.take(), ["sent"]);
    }
}
