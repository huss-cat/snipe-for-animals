use rand::RngExt;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};
use wda_core::win::input as native;
pub use wda_core::win::input::MouseButton;
use wda_core::win::pointer::press_over;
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

static HELD: Mutex<Vec<Press>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Key(Key),
    Button(MouseButton),
}

impl Press {
    fn down(self, window: isize) -> Result<()> {
        match self {
            // Roblox ignores a key-down for a key it still counts as held, and the last key-up
            // may have gone to another window if Roblox lost focus while the key was held.
            Self::Key(key) => {
                native::key(key.vk(), false, false)?;
                native::key(key.vk(), false, true)
            }
            Self::Button(button) => press_over(window, button),
        }
    }

    fn up(self) -> Result<()> {
        match self {
            Self::Key(key) => native::key(key.vk(), false, false),
            Self::Button(button) => native::button(button, false),
        }
    }
}

fn held() -> MutexGuard<'static, Vec<Press>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn release_all_but(wanted: &[Press]) -> Result<bool> {
    let mut held = held();
    let before = held.len();
    let mut released = Ok(());
    held.retain(|press| {
        wanted.contains(press) || press.up().map_err(|error| released = Err(error)).is_err()
    });
    released.map(|()| held.len() < before)
}

// What is held already stays down, and everything else goes up.
#[track_caller]
pub fn hold_only<G: Gate>(gate: &G, wanted: &[Press]) -> std::result::Result<(), G::Error> {
    if release_all_but(wanted)? {
        gate.released();
    }
    for &press in wanted {
        if !held().contains(&press) {
            if let Press::Button(_) = press {
                gate.point_at_window()?;
            }
            gate.send(|| {
                held().push(press);
                let pressed = press.down(gate.window());
                // A refused button never went down. Its release would reach whatever is under the pointer.
                if pressed.is_err() && matches!(press, Press::Button(_)) {
                    held().retain(|one| *one != press);
                }
                pressed
            })?;
        }
    }
    Ok(())
}

pub trait Gate {
    type Error: From<wda_core::Error>;
    #[track_caller]
    fn send(&self, input: impl FnOnce() -> Result<()>) -> std::result::Result<(), Self::Error>;
    fn released(&self);
    fn window(&self) -> isize;
    // Puts the pointer on the window if it is anywhere else, or fails.
    #[track_caller]
    fn point_at_window(&self) -> std::result::Result<(), Self::Error>;
}

#[track_caller]
pub fn tap<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    gate.send(|| native::tap(key.vk()))?;
    sleep(KEY_DELAY);
    Ok(())
}

#[track_caller]
pub fn tap_with_shift<G: Gate>(gate: &G, key: Key) -> std::result::Result<(), G::Error> {
    gate.send(|| {
        native::key(Key::Shift.vk(), false, true)?;
        let tapped = native::tap(key.vk());
        native::key(Key::Shift.vk(), false, false)?;
        tapped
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
    release_held()?;
    hold_only(gate, &[Press::Key(key)])?;
    sleep(KEY_DELAY);
    let result = body();
    let released = release_held();
    gate.released();
    let value = result?;
    released?;
    sleep(KEY_DELAY);
    Ok(value)
}

pub fn release_held() -> Result<()> {
    release_all_but(&[]).map(|_| ())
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
    gate.send(|| native::move_to(point.x.round() as i32, point.y.round() as i32))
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
    gate.point_at_window()?;
    gate.send(|| press_over(gate.window(), MouseButton::Left))?;
    sleep(CLICK_HOLD);
    let released = native::button(MouseButton::Left, false);
    gate.released();
    Ok(released?)
}

#[track_caller]
pub fn move_by<G: Gate>(gate: &G, dx: i32, dy: i32) -> std::result::Result<(), G::Error> {
    gate.send(|| native::move_by(dx, dy))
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
    gate.send(|| wheel(delta))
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

    const NO_WINDOW: isize = 0;

    struct Covered(RefCell<Vec<&'static str>>);

    // Neither step lets anything through, so the test presses nothing on this PC.
    impl Gate for Covered {
        type Error = Error;

        fn send(&self, _: impl FnOnce() -> Result<()>) -> Result<()> {
            self.0.borrow_mut().push("sent");
            Err(Error::new("nothing gets through"))
        }

        fn released(&self) {}

        fn window(&self) -> isize {
            NO_WINDOW
        }

        fn point_at_window(&self) -> Result<()> {
            self.0.borrow_mut().push("pointed");
            Err(Error::new("another window is in the way"))
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "this tests the click itself")]
    fn no_button_goes_down_on_another_window() {
        let gate = Covered(RefCell::default());
        for button in [MouseButton::Left, MouseButton::Right] {
            assert!(hold_only(&gate, &[Press::Button(button)]).is_err());
        }
        assert!(click(&gate).is_err());
        assert_eq!(gate.0.take(), ["pointed"; 3]);
    }

    // The pointer got away between the look and the press. Without a window, nothing is pressed.
    struct TooLate;

    impl Gate for TooLate {
        type Error = Error;

        fn send(&self, input: impl FnOnce() -> Result<()>) -> Result<()> {
            input()
        }

        fn released(&self) {}

        fn window(&self) -> isize {
            NO_WINDOW
        }

        fn point_at_window(&self) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_refused_button_does_not_count_as_held() {
        let button = Press::Button(MouseButton::Left);
        assert!(hold_only(&TooLate, &[button]).is_err());
        assert!(!held().contains(&button));
    }

    #[test]
    fn a_key_goes_down_wherever_the_pointer_is() {
        let gate = Covered(RefCell::default());
        assert!(hold_only(&gate, &[Press::Key(Key::W)]).is_err());
        assert_eq!(gate.0.take(), ["sent"]);
    }
}
