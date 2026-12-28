use crate::disconnect;
use std::time::{Duration, Instant};
use wda_core::win::window;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

const GAME: PCWSTR = w!("roblox://experiences/start?placeId=134649509355224");
const WAITS: [Duration; 10] = [
    Duration::ZERO,
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_mins(1),
    Duration::from_mins(2),
    Duration::from_mins(5),
    Duration::from_mins(10),
    Duration::from_mins(10),
    Duration::from_mins(15),
    Duration::from_mins(15),
];
const LOG_WRITTEN: Duration = Duration::from_millis(2500);
const LOAD_TIMEOUT: Duration = Duration::from_secs(150);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(8);
const PLAYER_AWAY: Duration = Duration::from_secs(20);
const PLAYER_BUSY: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Work {
    Off,
    On,
    Running,
}

pub struct Look {
    pub now: Instant,
    pub roblox: Option<isize>,
    pub focused: bool,
    pub work: Work,
    pub joining: bool,
    pub rejoin: bool,
    pub caught: u32,
    pub player_idle: Duration,
}

pub trait Launcher {
    fn player_left(&self) -> bool;
    fn open(&self);
    fn join(&self, handle: isize);
    fn focus(&self, handle: isize);
    fn close(&self, handle: isize);
    fn kill(&self, handle: isize);
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Idle,
    Played,
    Closed {
        since: Instant,
    },
    Waiting {
        until: Instant,
    },
    Loading {
        until: Instant,
        joined: Option<isize>,
    },
    Closing {
        handle: isize,
        since: Instant,
    },
}

pub struct Relaunch {
    step: Step,
    tries: usize,
    caught: u32,
}

impl Default for Relaunch {
    fn default() -> Self {
        Self {
            step: Step::Idle,
            tries: 0,
            caught: 0,
        }
    }
}

impl Relaunch {
    pub fn is_reopening(&self) -> bool {
        !matches!(self.step, Step::Idle | Step::Played)
    }

    pub fn follow(&mut self, look: &Look, launcher: &impl Launcher) {
        if look.caught != self.caught {
            self.caught = look.caught;
            self.tries = 0;
        }
        self.step = if look.work == Work::Off {
            Step::Idle
        } else {
            self.next(look, launcher)
        };
    }

    fn next(&mut self, look: &Look, launcher: &impl Launcher) -> Step {
        let now = look.now;
        match (self.step, look.roblox) {
            (Step::Idle | Step::Played | Step::Loading { .. }, Some(handle)) if look.rejoin => {
                launcher.close(handle);
                Step::Closing { handle, since: now }
            }
            (Step::Idle | Step::Played, Some(_)) if look.work == Work::Running => Step::Played,
            (Step::Played, None) => Step::Closed { since: now },
            (Step::Closed { .. } | Step::Waiting { .. }, Some(_)) => Step::Idle,
            (Step::Closed { since }, None) if now >= since + LOG_WRITTEN => {
                if launcher.player_left() && look.player_idle < PLAYER_AWAY {
                    Step::Idle
                } else {
                    self.wait(now)
                }
            }
            (Step::Waiting { until }, None) if now >= until => {
                launcher.open();
                Step::Loading {
                    until: now + LOAD_TIMEOUT,
                    joined: None,
                }
            }
            (Step::Loading { until, .. }, None) if now >= until => self.wait(now),
            (Step::Loading { until, joined }, Some(handle)) => {
                if joined != Some(handle) {
                    launcher.join(handle);
                } else if !look.joining {
                    return Step::Played;
                }
                if now >= until {
                    if !look.focused && look.player_idle < PLAYER_AWAY {
                        return Step::Idle;
                    }
                    launcher.close(handle);
                    return Step::Closing { handle, since: now };
                }
                if !look.focused && look.player_idle >= PLAYER_BUSY {
                    launcher.focus(handle);
                }
                Step::Loading {
                    until,
                    joined: Some(handle),
                }
            }
            (Step::Closing { .. }, None) => self.wait(now),
            (Step::Closing { handle, since }, Some(_)) if now >= since + CLOSE_TIMEOUT => {
                launcher.kill(handle);
                Step::Closing { handle, since: now }
            }
            (step, _) => step,
        }
    }

    fn wait(&mut self, now: Instant) -> Step {
        let Some(&wait) = WAITS.get(self.tries) else {
            self.tries = 0;
            return Step::Idle;
        };
        self.tries += 1;
        Step::Waiting { until: now + wait }
    }
}

pub struct Desktop<Join: Fn(isize)>(pub Join);

impl<Join: Fn(isize)> Launcher for Desktop<Join> {
    fn player_left(&self) -> bool {
        disconnect::player_left()
    }

    fn open(&self) {
        // SAFETY: every string is a null-terminated literal.
        unsafe { ShellExecuteW(None, w!("open"), GAME, None, None, SW_SHOWNORMAL) };
    }

    fn join(&self, handle: isize) {
        (self.0)(handle);
    }

    fn focus(&self, handle: isize) {
        let _ = window::focus(handle);
    }

    fn close(&self, handle: isize) {
        let _ = window::close(handle);
    }

    fn kill(&self, handle: isize) {
        let Ok(info) = window::info(handle) else {
            return;
        };
        // SAFETY: the process handle is checked before use and closed exactly once.
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, info.pid) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Script {
        left: Cell<bool>,
        done: RefCell<Vec<&'static str>>,
    }

    impl Launcher for Script {
        fn player_left(&self) -> bool {
            self.left.get()
        }
        fn open(&self) {
            self.done.borrow_mut().push("open");
        }
        fn join(&self, _: isize) {
            self.done.borrow_mut().push("join");
        }
        fn focus(&self, _: isize) {
            self.done.borrow_mut().push("focus");
        }
        fn close(&self, _: isize) {
            self.done.borrow_mut().push("close");
        }
        fn kill(&self, _: isize) {
            self.done.borrow_mut().push("kill");
        }
    }

    const NOTHING: [&str; 0] = [];

    struct Session {
        relaunch: Relaunch,
        script: Script,
        look: Look,
    }

    impl Session {
        fn crashed() -> Self {
            let mut session = Self {
                relaunch: Relaunch::default(),
                script: Script::default(),
                look: Look {
                    now: Instant::now(),
                    roblox: Some(1),
                    focused: true,
                    work: Work::Running,
                    joining: false,
                    rejoin: false,
                    caught: 0,
                    player_idle: Duration::from_hours(1),
                },
            };
            session.after(0);
            session.look.work = Work::On;
            session.look.focused = false;
            session.look.roblox = None;
            session
        }

        fn after(&mut self, seconds: u64) -> Vec<&'static str> {
            self.look.now += Duration::from_secs(seconds);
            self.relaunch.follow(&self.look, &self.script);
            self.script.done.take()
        }

        fn reopened() -> Self {
            let mut session = Self::crashed();
            session.after(0);
            session.after(3);
            assert_eq!(session.after(5), ["open"]);
            session.look.joining = true;
            session.look.roblox = Some(2);
            session
        }
    }

    #[test]
    fn a_crash_reopens_the_game_and_ends_once_it_has_loaded() {
        let mut session = Session::reopened();
        assert_eq!(session.after(4), ["join", "focus"]);
        session.look.focused = true;
        assert_eq!(session.after(20), NOTHING);
        assert!(session.relaunch.is_reopening());
        session.look.joining = false;
        session.after(1);
        assert!(!session.relaunch.is_reopening());
    }

    #[test]
    fn a_rejoin_closes_the_game_and_opens_it_again_while_the_player_is_active() {
        let mut session = Session::crashed();
        session.script.left.set(true);
        session.look.player_idle = Duration::ZERO;
        session.look.roblox = Some(1);
        session.look.work = Work::Running;
        session.look.rejoin = true;
        assert_eq!(session.after(1), ["close"]);
        session.look.rejoin = false;
        assert_eq!(session.after(2), NOTHING);
        session.look.roblox = None;
        assert_eq!(session.after(1), NOTHING);
        assert_eq!(session.after(5), ["open"]);
    }

    #[test]
    fn roblox_closed_by_the_player_stays_closed() {
        let mut session = Session::crashed();
        session.script.left.set(true);
        session.look.player_idle = Duration::from_secs(1);
        for _ in 0..100 {
            assert_eq!(session.after(3), NOTHING);
        }
    }

    #[test]
    fn roblox_that_closes_with_every_feature_off_stays_closed() {
        let mut session = Session::crashed();
        session.look.work = Work::Off;
        for _ in 0..100 {
            assert_eq!(session.after(3), NOTHING);
        }
    }

    #[test]
    fn a_game_that_never_loads_is_closed_and_opened_again() {
        let mut session = Session::reopened();
        session.after(1);
        session.look.focused = true;
        assert_eq!(session.after(150), ["close"]);
        assert_eq!(session.after(8), ["kill"]);
        session.look.roblox = None;
        assert_eq!(session.after(1), NOTHING);
        assert_eq!(session.after(14), NOTHING, "waits longer each time");
        assert_eq!(session.after(1), ["open"]);
    }

    #[test]
    fn reopening_stops_after_the_last_try() {
        let mut session = Session::crashed();
        let opened: usize = (0..5000).map(|_| session.after(3).len()).sum();
        assert_eq!(opened, WAITS.len());
        assert!(!session.relaunch.is_reopening());
    }
}
