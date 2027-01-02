use super::{Menu, Saved, Size, Snapshot, State};
use crate::actions::LUCKY_RARITIES;
use crate::features::rare_spawns::{self, Announced};
use crate::recorder::Recorder;
use crate::relaunch::{Look, Work};
use crate::scope::animals::Detector;
use crate::scope::place::Reach;
use huss_notifier::spawns::Spawn;
use std::mem;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

fn install_failure(error: &str) -> String {
    let code = error
        .split_once("(os error ")
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(code, _)| code);
    match code {
        Some("5" | "225") => "Windows or your antivirus blocked the update".to_owned(),
        Some("112") => "Your disk is full. Free some space, then retry".to_owned(),
        Some(code) => format!("Couldn't start the installer (error {code})"),
        None => "Couldn't start the installer".to_owned(),
    }
}

pub(super) const MODELS_KEPT: Duration = Duration::from_mins(5);

pub(super) type Publish = Box<dyn Fn(&Snapshot) + Send + Sync>;

pub(super) struct Inner {
    pub(super) state: State,
    pub(super) published: Option<Snapshot>,
    pub(super) saved: Saved,
}

pub(super) struct Kept<T>(pub(super) Mutex<Option<Arc<T>>>);

impl<T> Kept<T> {
    pub(super) fn get(
        &self,
        load: impl FnOnce() -> wda_core::Result<T>,
    ) -> wda_core::Result<Arc<T>> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(model) = &*kept {
            return Ok(Arc::clone(model));
        }
        let model = Arc::new(load()?);
        *kept = Some(Arc::clone(&model));
        Ok(model)
    }

    // A run may be loading it right now, and nothing waits for that.
    fn forget(&self) {
        if let Ok(mut kept) = self.0.try_lock() {
            *kept = None;
        }
    }
}

pub struct Shared {
    pub(super) publish: Publish,
    pub(super) settings_path: PathBuf,
    pub(super) recorder: Arc<Recorder>,
    pub(super) player_input: Mutex<Instant>,
    pub(super) detector: Kept<Detector>,
    pub(super) reach: Mutex<Reach>,
    pub(super) inner: Mutex<Inner>,
}

impl Shared {
    pub(super) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut inner = self.lock();
        let result = change(&mut inner.state);
        if !inner.state.can_install() {
            inner.state.install_asked = false;
        }
        if inner.state.in_use() {
            inner.state.last_used = Some(Instant::now());
        }
        let snapshot = inner.state.snapshot();
        if inner.published.as_ref() != Some(&snapshot) {
            (self.publish)(&snapshot);
            inner.published = Some(snapshot);
        }
        let saved = inner.state.saved();
        if saved != inner.saved && saved.store(&self.settings_path).is_ok() {
            inner.saved = saved;
        }
        result
    }

    pub(super) fn forget_models(&self) {
        self.detector.forget();
    }

    pub(super) fn forget_unused_models(&self, now: Instant) {
        if self.lock().state.is_unused_for(MODELS_KEPT, now) {
            self.forget_models();
        }
    }

    pub(super) fn player_acted(&self) {
        *self
            .player_input
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub(super) fn look(&self, roblox: Option<isize>, focused: bool) -> Look {
        let player_input = *self
            .player_input
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let state = &mut self.lock().state;
        Look {
            now: Instant::now(),
            roblox,
            focused,
            work: if state.running.is_some() {
                Work::Running
            } else if state.slots.iter().any(|slot| slot.enabled) {
                Work::On
            } else {
                Work::Off
            },
            joining: roblox.is_some() && state.arriving == roblox,
            rejoin: mem::take(&mut state.rejoin_asked),
            caught: state
                .slots
                .iter()
                .flat_map(|slot| &slot.targets)
                .map(|target| target.count + target.tries)
                .sum(),
            player_idle: player_input.elapsed(),
        }
    }

    pub fn latest(&self) -> Option<Snapshot> {
        self.lock().published.clone()
    }

    pub fn bind(&self, id: &str) {
        self.update(|state| state.bind(id));
    }

    pub fn toggle(&self, id: &str) {
        self.update(|state| {
            if let Some(index) = state.feature(id) {
                state.toggle(index);
            }
        });
    }

    pub fn aim(&self, id: &str, target: usize) {
        self.update(|state| state.aim(id, target));
    }

    pub fn choose(&self, id: &str, choice: usize) {
        self.update(|state| state.choose(id, choice));
    }

    pub fn choose_equip(&self, choice: usize) {
        self.update(|state| state.choose_equip(choice));
    }

    pub fn choose_rejoin(&self, choice: usize) {
        self.update(|state| state.choose_rejoin(choice));
    }

    pub fn show(&self, menu: Option<Menu>) {
        self.update(|state| state.show(menu));
    }

    pub fn resize(&self, size: Size) {
        self.update(|state| state.size = size);
    }

    pub fn go_for_rare_spawns(&self, on: bool) {
        self.update(|state| state.rare_spawns.hunt = on);
    }

    pub fn use_lucky_snipe(&self, rarity: &str, on: bool) {
        if !LUCKY_RARITIES.contains(&rarity) {
            return;
        }
        self.update(|state| {
            let chosen = &mut state.rare_spawns.lucky_for;
            chosen.retain(|other| other != rarity);
            if on {
                chosen.push(rarity.to_owned());
            }
        });
    }

    pub fn announce(&self, spawn: &Spawn) {
        if let Some(announced) = Announced::new(spawn, Instant::now()) {
            let state = &mut self.lock().state;
            rare_spawns::keep_fresh(&mut state.announced);
            state.announced.push(announced);
        }
    }

    pub fn update_downloading(&self, percent: Option<u8>) {
        self.update(|state| state.downloading(percent));
    }

    pub fn update_ready(&self, version: String) {
        self.update(|state| state.update_ready(version));
    }

    pub fn no_update_download(&self) {
        self.update(State::no_download);
    }

    pub fn install_update(&self) {
        self.update(State::ask_install);
    }

    pub fn begin_update(&self) -> bool {
        self.update(|state| state.begin_update(Instant::now()))
    }

    pub fn update_failed(&self, error: &str) {
        self.update(|state| state.install_failed(install_failure(error)));
    }
}
