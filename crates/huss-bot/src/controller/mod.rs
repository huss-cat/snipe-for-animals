use crate::actions::done;
use crate::features::{Feature, Target};
use crate::fullscreen;
use crate::graphics;
use crate::recorder::{Event, FEATURE_THREAD, Recorder, Trigger};
use crate::relaunch::{Desktop, Relaunch};
use crate::roblox::Roblox;
use crate::scope::place::Reach;
use crate::servers::Servers;
use crate::whereabouts::Whereabouts;
use serde::Serialize;
#[cfg(test)]
use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use wda_core::cancel::Cancel;
use wda_core::win::hooks;
use wda_core::win::session::InputError;

mod context;
mod saved;
mod shared;
mod snapshot;
mod state;
mod window;

pub use context::Context;
pub use saved::{RareSpawns, Saved};
pub use shared::Shared;
pub use snapshot::{
    EverySnapshot, FeatureSnapshot, FeatureState, Menu, RobloxState, SettingsSnapshot, Size,
    Snapshot, StatsSnapshot, Tally, TargetSnapshot, UpdateState, Watch,
};
pub use window::Window;

use shared::{Inner, Kept, Publish};
use state::{Run, State};

pub enum Halt {
    Aborted,
    Disconnected,
    Unreadable(wda_core::Error),
    Failed(wda_core::Error),
    Final(wda_core::Error),
    Crashed(String),
    Done(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ending {
    pub end: End,
    pub text: String,
}

struct Stop {
    ending: Ending,
    failure: Option<String>,
}

impl Halt {
    fn stop(self) -> Option<Stop> {
        let (text, failure) = match self {
            Self::Failed(error) | Self::Final(error) => {
                (error.to_string(), Some(error.to_string()))
            }
            Self::Unreadable(error) if error.to_string().contains("no OCR language") => (
                "Install an English language pack in Windows Settings".to_owned(),
                None,
            ),
            Self::Unreadable(error) => (
                "Couldn't read the screen".to_owned(),
                Some(format!("Couldn't read the screen: {error}")),
            ),
            Self::Crashed(message) => (
                "Huss hit a bug".to_owned(),
                Some(format!("Huss hit a bug: {message}")),
            ),
            Self::Done(message) => (message, None),
            Self::Aborted | Self::Disconnected => return None,
        };
        let end = if failure.is_some() {
            End::Failed
        } else {
            End::Done
        };
        Some(Stop {
            ending: Ending { end, text },
            failure,
        })
    }
}

impl From<wda_core::Error> for Halt {
    fn from(error: wda_core::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<InputError> for Halt {
    fn from(error: InputError) -> Self {
        match error {
            InputError::Failed(error) => Self::Failed(error),
            _ => Self::Aborted,
        }
    }
}

pub type Outcome<T = ()> = Result<T, Halt>;

pub struct Signal {
    cancel: Cancel,
    clock: Clock,
}

enum Clock {
    Real,
    // Moves forward by each wait at once, so that a test never waits.
    #[cfg(test)]
    Moved(Cell<Instant>),
}

impl Signal {
    fn new(cancel: Cancel) -> Self {
        Self {
            cancel,
            clock: Clock::Real,
        }
    }

    #[cfg(test)]
    pub(crate) fn moved(cancel: Cancel) -> Self {
        Self {
            cancel,
            clock: Clock::Moved(Cell::new(Instant::now())),
        }
    }

    pub fn sleep(&self, duration: Duration) -> Outcome {
        let is_cancelled = match &self.clock {
            Clock::Real => self.cancel.wait(duration),
            #[cfg(test)]
            Clock::Moved(now) => {
                now.set(now.get() + duration);
                self.cancel.is_cancelled()
            }
        };
        if is_cancelled {
            Err(Halt::Aborted)
        } else {
            Ok(())
        }
    }

    pub fn now(&self) -> Instant {
        match &self.clock {
            Clock::Real => Instant::now(),
            #[cfg(test)]
            Clock::Moved(now) => now.get(),
        }
    }

    pub fn since(&self, earlier: Instant) -> Duration {
        self.now().saturating_duration_since(earlier)
    }

    pub fn is_aborted(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

// Whoever holds this keeps the run going. The run also stops when its owner crashes.
pub(crate) struct Abort(Cancel);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

const TICK: Duration = Duration::from_millis(250);

pub fn start(
    features: &'static [Feature],
    settings_path: PathBuf,
    recorder: Recorder,
    publish: Publish,
) -> wda_core::Result<Arc<Shared>> {
    let saved = Saved::load(&settings_path);
    let shared = Arc::new(Shared {
        publish,
        settings_path,
        recorder: Arc::new(recorder),
        player_input: Mutex::new(Instant::now()),
        detector: Kept(Mutex::new(None)),
        reach: Mutex::new(Reach::default()),
        inner: Mutex::new(Inner {
            state: State::new(features, &saved),
            published: None,
            saved,
        }),
    });
    shared.recorder.report_crashes();
    let hotkeys = Arc::clone(&shared);
    hooks::start(Arc::new(move |event| {
        hotkeys.recorder.input(event);
        if !event.is_injected() {
            hotkeys.player_acted();
        }
        if let Some(hotkey) = event.hotkey() {
            hotkeys.update(|state| state.press(hotkey.into()));
        }
    }))?;
    let ticking = Arc::clone(&shared);
    thread::spawn(move || {
        let mut abort = None;
        let mut relaunch = Relaunch::default();
        let servers = Arc::default();
        let mut whereabouts = Whereabouts::default();
        loop {
            tick(
                &ticking,
                &mut abort,
                &mut relaunch,
                &servers,
                &mut whereabouts,
            );
            thread::sleep(TICK);
        }
    });
    let watcher = Arc::clone(&shared);
    huss_notifier::start(shared.recorder.version().to_owned(), move |event| {
        watcher.recorder.event(match event {
            huss_notifier::Event::Status(status) => {
                watcher.update(|state| state.watch = Some(status.into()));
                return;
            }
            huss_notifier::Event::Online(online) => {
                watcher.update(|state| state.online = online);
                return;
            }
            huss_notifier::Event::Read(spawn) => {
                watcher.announce(&spawn);
                Event::SpawnRead {
                    rarity: spawn.rarity,
                    animal: spawn.animal,
                    zone: spawn.zone,
                }
            }
            huss_notifier::Event::Reported { spawn, ending } => Event::SpawnReported {
                animal: spawn.animal,
                ending,
            },
        });
    });
    Ok(shared)
}

fn tick(
    shared: &Arc<Shared>,
    abort: &mut Option<Abort>,
    relaunch: &mut Relaunch,
    servers: &Arc<Mutex<Servers>>,
    whereabouts: &mut Whereabouts,
) {
    let roblox = Roblox::find().ok();
    let look = shared.look(
        roblox.as_ref().map(|found| found.handle),
        roblox.as_ref().is_some_and(Roblox::is_focused),
    );
    relaunch.follow(
        &look,
        &Desktop {
            recorder: Arc::clone(&shared.recorder),
            servers: Arc::clone(servers),
            join: |handle| shared.lock().state.arriving = Some(handle),
        },
    );
    let window = roblox.as_ref().map(|found| found.handle);
    let is_elsewhere = window.is_some_and(|window| whereabouts.is_elsewhere(window));
    let presence = match &roblox {
        found if relaunch.is_reopening() && (found.is_none() || is_elsewhere) => {
            RobloxState::Reopening
        }
        None => RobloxState::Missing,
        Some(_) if is_elsewhere => RobloxState::Elsewhere,
        Some(found) if found.is_focused() => RobloxState::Focused,
        Some(_) => RobloxState::Unfocused,
    };
    let stop = shared.update(|state| {
        state.see(presence, window);
        state.should_stop(state.pick())
    });
    if stop {
        *abort = None;
    }
    shared.forget_unused_models(Instant::now());
    shared.update(|state| {
        if let Some(roblox) = roblox
            && let Some(run) = state.claim()
        {
            *abort = Some(spawn(
                shared,
                Box::new(roblox),
                &state.features[run.feature].targets[run.target],
                run,
            ));
        }
    });
}

fn spawn(
    shared: &Arc<Shared>,
    window: Box<dyn Window>,
    target: &'static Target,
    run: Run,
) -> Abort {
    let cancel = Cancel::default();
    let abort = Abort(cancel.clone());
    let shared = Arc::clone(shared);
    let run = move || {
        let context = Context::new(Signal::new(cancel), window, shared, run);
        context.shared.recorder.watch(context.window.handle());
        context
            .shared
            .recorder
            .event(Event::Started { feature: target.id });
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            if context.integrity.blocks_input() {
                return done("Windows is blocking Huss from controlling Roblox. Restart both.");
            }
            fullscreen::leave(&context)?;
            let outcome = context
                .arrive()
                .and_then(|()| graphics::lower(&context))
                .and_then(|()| (target.run)(&context));
            match outcome {
                Err(Halt::Disconnected) => context.reconnect_after_losing_the_game(),
                outcome => outcome,
            }
        }))
        .unwrap_or_else(|payload| {
            let message = payload
                .downcast_ref::<&str>()
                .map(|message| (*message).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "the feature crashed".to_owned());
            Err(Halt::Crashed(message))
        });
        let _ = huss_input::release_held();
        context.close_eyes();
        context.shared.recorder.watch(0);
        let stop = outcome.err().and_then(Halt::stop);
        if stop.as_ref().is_some_and(|stop| stop.failure.is_some()) {
            context.shared.forget_models();
        }
        let stop = stop.filter(|_| !context.signal.is_aborted() && context.window.is_focused());
        let trigger = match &stop {
            Some(stop) => stop.failure.clone().map(|error| Trigger::Failed { error }),
            None if !context.shared.lock().state.slots[run.feature].enabled => {
                Some(Trigger::TurnedOff)
            }
            None => None,
        };
        context
            .shared
            .update(|state| state.finish(run, stop.map(|stop| stop.ending)));
        if let Some(trigger) = trigger {
            context.save_report(trigger);
        }
    };
    thread::Builder::new()
        .name(FEATURE_THREAD.to_owned())
        .spawn(run)
        .expect("a feature thread");
    abort
}

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
