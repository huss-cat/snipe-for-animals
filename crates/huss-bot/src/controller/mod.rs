use crate::actions::reconnect::is_disconnected;
use crate::actions::{LUCKY_RARITIES, Lucky, done};
use crate::disconnect::{self, DisconnectReason};
use crate::features::rare_spawns::{self, Announced};
use crate::features::{EQUIP_EVERY, Feature, REJOIN_HOURS, Stats, Target, Unit};
use crate::fullscreen;
use crate::graphics;
use crate::hotkey::Hotkey;
use crate::integrity::{self, Integrity};
use crate::recorder::{Event, FEATURE_THREAD, Recorder, Report, Trigger};
use crate::relaunch::{Desktop, Look, Relaunch, Work};
use crate::roblox::{self, Roblox};
use crate::scope::animals::Detector;
use crate::scope::place::Reach;
use crate::servers::Servers;
use crate::sight::{Eyes, FRAME_POLL, Frames, Seen, rest_after};
use crate::whereabouts::Whereabouts;
use huss_input::{Gate, Key};
use huss_notifier::spawns::Spawn;
use serde::{Deserialize, Deserializer, Serialize};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::mem;
use std::panic::{self, AssertUnwindSafe, Location};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use wda_core::Rect;
use wda_core::cancel::Cancel;
use wda_core::win::hooks;
use wda_core::win::input::Press;
use wda_core::win::session::{Input, InputError, InputSession};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FeatureState {
    Off,
    On,
    Running,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RobloxState {
    Missing,
    Reopening,
    Elsewhere,
    Unfocused,
    Focused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Menu {
    Targets,
    Settings,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Watch {
    Watching,
    RobloxClosed,
    CantWatch,
}

impl From<huss_notifier::Status> for Watch {
    fn from(status: huss_notifier::Status) -> Self {
        match status {
            huss_notifier::Status::Watching => Self::Watching,
            huss_notifier::Status::RobloxClosed => Self::RobloxClosed,
            huss_notifier::Status::CantWatch => Self::CantWatch,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum UpdateState {
    None,
    Downloading { percent: Option<u8> },
    Ready { version: String },
    Installing { version: String },
    Failed { version: String, reason: String },
}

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

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tally {
    pub count: u32,
    pub unit: Unit,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSnapshot {
    pub label: &'static str,
    pub count: u32,
    pub tries: Option<Tally>,
    pub run_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureSnapshot {
    pub id: &'static str,
    pub name: &'static str,
    pub hotkey: String,
    pub state: FeatureState,
    pub stats: Option<StatsSnapshot>,
    pub status: String,
    pub ending: Option<Ending>,
    pub hotkey_taken: bool,
    pub target: usize,
    pub targets: Vec<TargetSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSnapshot {
    id: &'static str,
    name: &'static str,
    goal: &'static str,
    choice_name: &'static str,
    choices: &'static [&'static str],
    choice: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub roblox: RobloxState,
    pub features: Vec<FeatureSnapshot>,
    pub settings: SettingsSnapshot,
    pub watch: Option<Watch>,
    pub online: Option<u32>,
    pub update: UpdateState,
    pub are_hotkeys_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    open: Option<Menu>,
    binding: Option<&'static str>,
    size: Size,
    equip: EverySnapshot,
    rejoin: EverySnapshot,
    rare_spawns: RareSpawns,
    lucky_rarities: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EverySnapshot {
    every: u32,
    choice: usize,
    choices: usize,
}

impl EverySnapshot {
    fn new(options: &[u32], choice: usize) -> Self {
        Self {
            every: options[choice],
            choice,
            choices: options.len(),
        }
    }
}

fn saved_choice(options: &[u32], saved: u32) -> usize {
    options
        .iter()
        .position(|&option| option == saved)
        .unwrap_or(0)
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RareSpawns {
    pub(crate) hunt: bool,
    lucky_for: Vec<String>,
    pub(crate) left_on: bool,
}

impl RareSpawns {
    pub(crate) fn uses_lucky_on(&self, rarity: &str) -> bool {
        LUCKY_RARITIES.contains(&rarity) && self.lucky_for.iter().any(|chosen| chosen == rarity)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    hotkeys: BTreeMap<String, Hotkey>,
    has_ordered_hotkeys: bool,
    are_hotkeys_reset: bool,
    choices: BTreeMap<String, String>,
    targets: BTreeMap<String, String>,
    #[serde(deserialize_with = "size_or_medium")]
    size: Size,
    equip_every: u32,
    rejoin_hours: u32,
    rare_spawns: RareSpawns,
}

fn size_or_medium<'de, D: Deserializer<'de>>(stored: D) -> Result<Size, D::Error> {
    let stored = serde_json::Value::deserialize(stored)?;
    Ok(Size::deserialize(stored).unwrap_or_default())
}

impl Saved {
    fn load(path: &PathBuf) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| Self::parse(&text).ok())
            .unwrap_or_default()
    }

    fn parse(text: &str) -> serde_json::Result<Self> {
        let mut saved: Self = serde_json::from_str(text)?;
        if !saved.has_ordered_hotkeys && !saved.hotkeys.is_empty() {
            saved.hotkeys.clear();
            saved.are_hotkeys_reset = true;
        }
        Ok(saved)
    }

    fn store(&self, path: &PathBuf) -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let partial = path.with_extension("json.part");
        std::fs::write(&partial, text)?;
        std::fs::rename(partial, path)
    }
}

#[derive(Default)]
struct Stopwatch {
    total: Duration,
    since: Option<Instant>,
}

impl Stopwatch {
    fn start(&mut self, now: Instant) {
        self.since.get_or_insert(now);
    }

    fn stop(&mut self, now: Instant) {
        if let Some(since) = self.since.take() {
            self.total += now.saturating_duration_since(since);
        }
    }

    // A run that is still ending when the player starts again goes on counting from now.
    fn restart(&mut self, now: Instant) {
        self.total = Duration::ZERO;
        self.since = self.since.map(|_| now);
    }

    fn elapsed(&self, now: Instant) -> Duration {
        self.total
            + self
                .since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }
}

struct Slot {
    enabled: bool,
    status: String,
    ending: Option<Ending>,
    hotkey: Hotkey,
    taken: bool,
    target: usize,
    targets: Vec<TargetSlot>,
}

struct TargetSlot {
    count: u32,
    tries: u32,
    run_time: Option<Stopwatch>,
    choice: usize,
}

impl TargetSlot {
    fn start_over(&mut self, now: Instant) {
        self.count = 0;
        self.tries = 0;
        if let Some(run_time) = &mut self.run_time {
            run_time.restart(now);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    feature: usize,
    target: usize,
}

struct State {
    features: &'static [Feature],
    slots: Vec<Slot>,
    roblox: RobloxState,
    running: Option<Run>,
    menu: Option<Menu>,
    binding: Option<usize>,
    size: Size,
    equip: usize,
    rejoin: usize,
    rejoin_asked: bool,
    since_equip: u32,
    watch: Option<Watch>,
    online: Option<u32>,
    arriving: Option<isize>,
    last_used: Option<Instant>,
    update: UpdateState,
    install_asked: bool,
    are_hotkeys_reset: bool,
    rare_spawns: RareSpawns,
    announced: Vec<Announced>,
}

const UNUSED_BEFORE_UPDATE: Duration = Duration::from_secs(60);
const MODELS_KEPT: Duration = Duration::from_mins(5);

impl State {
    fn new(features: &'static [Feature], saved: &Saved) -> Self {
        let mut state = Self {
            features,
            slots: features
                .iter()
                .map(|feature| Slot {
                    enabled: false,
                    status: String::new(),
                    ending: None,
                    hotkey: std::iter::once(feature.id)
                        .chain(feature.targets.iter().map(|target| target.id))
                        .find_map(|id| saved.hotkeys.get(id).copied())
                        .unwrap_or(feature.hotkey),
                    taken: false,
                    target: saved
                        .targets
                        .get(feature.id)
                        .and_then(|chosen| {
                            feature
                                .targets
                                .iter()
                                .position(|target| target.id == chosen)
                        })
                        .unwrap_or(0),
                    targets: feature
                        .targets
                        .iter()
                        .map(|target| TargetSlot {
                            count: 0,
                            tries: 0,
                            run_time: None,
                            choice: saved
                                .choices
                                .get(target.id)
                                .and_then(|choice| {
                                    target.choices.iter().position(|name| name == choice)
                                })
                                .unwrap_or(0),
                        })
                        .collect(),
                })
                .collect(),
            roblox: RobloxState::Missing,
            running: None,
            menu: None,
            binding: None,
            size: saved.size,
            equip: saved_choice(&EQUIP_EVERY, saved.equip_every),
            rejoin: saved_choice(&REJOIN_HOURS, saved.rejoin_hours),
            rejoin_asked: false,
            since_equip: 0,
            watch: None,
            online: None,
            arriving: None,
            last_used: None,
            update: UpdateState::None,
            install_asked: false,
            are_hotkeys_reset: saved.are_hotkeys_reset,
            rare_spawns: saved.rare_spawns.clone(),
            announced: Vec::new(),
        };
        state.refresh_taken();
        state
    }

    fn saved(&self) -> Saved {
        Saved {
            hotkeys: self
                .features
                .iter()
                .zip(&self.slots)
                .map(|(feature, slot)| (feature.id.to_owned(), slot.hotkey))
                .collect(),
            has_ordered_hotkeys: true,
            are_hotkeys_reset: self.are_hotkeys_reset,
            choices: self
                .features
                .iter()
                .zip(&self.slots)
                .flat_map(|(feature, slot)| feature.targets.iter().zip(&slot.targets))
                .filter_map(|(target, progress)| {
                    let choice = target.choices.get(progress.choice)?;
                    Some((target.id.to_owned(), (*choice).to_owned()))
                })
                .collect(),
            targets: self
                .features
                .iter()
                .zip(&self.slots)
                .filter(|(feature, _)| feature.targets.len() > 1)
                .map(|(feature, slot)| {
                    let target = feature.targets[slot.target].id;
                    (feature.id.to_owned(), target.to_owned())
                })
                .collect(),
            size: self.size,
            equip_every: EQUIP_EVERY[self.equip],
            rejoin_hours: REJOIN_HOURS[self.rejoin],
            rare_spawns: self.rare_spawns.clone(),
        }
    }

    fn feature(&self, id: &str) -> Option<usize> {
        self.features.iter().position(|feature| feature.id == id)
    }

    fn target(&self, id: &str) -> Option<(usize, usize)> {
        self.features
            .iter()
            .enumerate()
            .find_map(|(index, feature)| {
                let target = feature.targets.iter().position(|target| target.id == id)?;
                Some((index, target))
            })
    }

    fn bound_to(&self, hotkey: Hotkey) -> Option<usize> {
        (0..self.slots.len()).find(|&index| self.slots[index].hotkey == hotkey)
    }

    fn press(&mut self, hotkey: Hotkey) {
        if let Some(target) = self.binding {
            if hotkey.is_modifier() {
                return;
            }
            self.binding = None;
            if !hotkey.is_escape() {
                if let Some(other) = self.bound_to(hotkey) {
                    self.slots[other].hotkey = self.slots[target].hotkey;
                }
                self.slots[target].hotkey = hotkey;
                self.refresh_taken();
            }
            return;
        }
        let index = self.bound_to(hotkey).or_else(|| {
            // Players hold Shift while they play.
            let is_free = !hotkey.is_roblox_shortcut();
            is_free.then(|| self.bound_to(hotkey.without_shift()))?
        });
        if let Some(index) = index {
            self.toggle(index);
        }
    }

    fn bind(&mut self, id: &str) {
        if self.menu == Some(Menu::Settings) {
            self.binding = self.feature(id);
        }
    }

    fn aim(&mut self, id: &str, target: usize) {
        if let Some(index) = self.feature(id)
            && target < self.features[index].targets.len()
            && target != self.slots[index].target
        {
            self.slots[index].target = target;
            self.slots[index].ending = None;
        }
    }

    fn choose(&mut self, id: &str, choice: usize) {
        if let Some((feature, target)) = self.target(id)
            && choice < self.features[feature].targets[target].choices.len()
        {
            self.slots[feature].targets[target].choice = choice;
            self.menu.take_if(|menu| *menu != Menu::Settings);
        }
    }

    fn choose_equip(&mut self, choice: usize) {
        if choice < EQUIP_EVERY.len() {
            self.equip = choice;
        }
    }

    fn choose_rejoin(&mut self, choice: usize) {
        if choice < REJOIN_HOURS.len() {
            self.rejoin = choice;
        }
    }

    fn is_rejoin_due(&self, open_for: Duration) -> bool {
        let hours = REJOIN_HOURS[self.rejoin];
        hours > 0 && open_for >= Duration::from_hours(hours.into())
    }

    fn is_equip_due(&self) -> bool {
        let every = EQUIP_EVERY[self.equip];
        every > 0 && self.since_equip >= every
    }

    fn take_equip_due(&mut self) -> bool {
        let is_due = self.is_equip_due();
        if is_due {
            self.since_equip = 0;
        }
        is_due
    }

    fn show(&mut self, menu: Option<Menu>) {
        if menu.is_some() && matches!(self.update, UpdateState::Installing { .. }) {
            return;
        }
        if self.menu == Some(Menu::Settings) {
            self.are_hotkeys_reset = false;
        }
        self.menu = menu;
        self.binding = None;
        if menu == Some(Menu::Settings) {
            self.refresh_taken();
        }
    }

    fn refresh_taken(&mut self) {
        let hotkeys: Vec<Hotkey> = self.slots.iter().map(|slot| slot.hotkey).collect();
        for slot in &mut self.slots {
            let clashes = hotkeys
                .iter()
                .filter(|&&hotkey| hotkey == slot.hotkey)
                .count()
                > 1;
            slot.taken = clashes || slot.hotkey.is_taken();
        }
    }

    fn toggle(&mut self, index: usize) {
        let slot = &mut self.slots[index];
        slot.enabled = !slot.enabled;
        slot.ending = None;
        if slot.enabled {
            for progress in &mut slot.targets {
                progress.start_over(Instant::now());
            }
        }
    }

    fn finish(&mut self, run: Run, ending: Option<Ending>) {
        let slot = &mut self.slots[run.feature];
        slot.status.clear();
        if let Some(run_time) = &mut slot.targets[run.target].run_time {
            run_time.stop(Instant::now());
        }
        if ending.is_some() {
            slot.enabled = false;
            slot.ending = ending;
        }
        self.running = None;
    }

    fn see(&mut self, roblox: RobloxState, window: Option<isize>) {
        self.roblox = roblox;
        if roblox == RobloxState::Elsewhere {
            let is_wanted = self.slots.iter().any(|slot| slot.enabled);
            self.arriving = window.filter(|_| is_wanted);
        }
    }

    fn focused(&self) -> bool {
        self.roblox == RobloxState::Focused
    }

    fn is_held_by_menu(&self, index: usize) -> bool {
        let targets = self.features[index].targets;
        match self.menu {
            None => false,
            Some(Menu::Settings) => true,
            Some(Menu::Targets) => targets.len() > 1,
        }
    }

    fn pick(&self) -> Option<usize> {
        if !self.focused() || matches!(self.update, UpdateState::Installing { .. }) {
            return None;
        }
        (0..self.features.len())
            .rev()
            .find(|&index| self.slots[index].enabled && !self.is_held_by_menu(index))
    }

    fn claim(&mut self) -> Option<Run> {
        if self.running.is_some() {
            return None;
        }
        self.running = self.pick().map(|feature| Run {
            feature,
            target: self.slots[feature].target,
        });
        if let Some(run) = self.running {
            self.menu = None;
            self.slots[run.feature].targets[run.target]
                .run_time
                .get_or_insert_default()
                .start(Instant::now());
        }
        self.running
    }

    fn in_use(&self) -> bool {
        self.running.is_some()
            || self.menu.is_some()
            || self
                .slots
                .iter()
                .any(|slot| slot.enabled || slot.ending.is_some())
    }

    fn can_install(&self) -> bool {
        self.menu.is_none() && self.running.is_none() && self.slots.iter().all(|slot| !slot.enabled)
    }

    fn downloading(&mut self, percent: Option<u8>) {
        if matches!(
            self.update,
            UpdateState::None | UpdateState::Downloading { .. }
        ) {
            self.update = UpdateState::Downloading { percent };
        }
    }

    fn update_ready(&mut self, version: String) {
        match &self.update {
            UpdateState::Installing { .. } => {}
            UpdateState::Failed {
                version: failed, ..
            } if *failed == version => {}
            _ => self.update = UpdateState::Ready { version },
        }
    }

    fn no_download(&mut self) {
        if matches!(self.update, UpdateState::Downloading { .. }) {
            self.update = UpdateState::None;
        }
    }

    fn ask_install(&mut self) {
        self.install_asked = matches!(
            self.update,
            UpdateState::Ready { .. } | UpdateState::Failed { .. }
        ) && self.can_install();
    }

    fn begin_update(&mut self, now: Instant) -> bool {
        let asked = mem::take(&mut self.install_asked) && self.can_install();
        let unused = self.is_unused_for(UNUSED_BEFORE_UPDATE, now);
        let version = match &self.update {
            UpdateState::Ready { version } if asked || unused => version.clone(),
            UpdateState::Failed { version, .. } if asked => version.clone(),
            _ => return false,
        };
        self.update = UpdateState::Installing { version };
        true
    }

    fn is_unused_for(&self, time: Duration, now: Instant) -> bool {
        !self.in_use()
            && self
                .last_used
                .is_none_or(|last| now.duration_since(last) >= time)
    }

    fn install_failed(&mut self, reason: String) {
        if let UpdateState::Installing { version } = &self.update {
            self.update = UpdateState::Failed {
                version: version.clone(),
                reason,
            };
        }
    }

    fn should_stop(&self, pick: Option<usize>) -> bool {
        self.running.is_some_and(|run| {
            let slot = &self.slots[run.feature];
            !self.focused()
                || self.menu.is_some()
                || !slot.enabled
                || slot.target != run.target
                || pick.is_some_and(|pick| pick > run.feature)
        })
    }

    fn feature_state(&self, index: usize) -> FeatureState {
        if !self.slots[index].enabled {
            return FeatureState::Off;
        }
        // Nothing runs for a moment between two runs. The next feature shows as running then, so the card doesn't flicker.
        let shown = self
            .running
            .map(|run| run.feature)
            .filter(|&feature| self.slots[feature].enabled)
            .or_else(|| self.pick());
        if shown == Some(index) {
            return FeatureState::Running;
        }
        if !self.focused() || self.is_held_by_menu(index) || shown.is_some() {
            FeatureState::Paused
        } else {
            FeatureState::On
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.snapshot_at(Instant::now())
    }

    fn snapshot_at(&self, now: Instant) -> Snapshot {
        Snapshot {
            roblox: self.roblox,
            features: self
                .features
                .iter()
                .zip(&self.slots)
                .enumerate()
                .map(|(index, (feature, slot))| {
                    let progress = &slot.targets[slot.target];
                    FeatureSnapshot {
                        id: feature.id,
                        name: feature.name,
                        hotkey: slot.hotkey.name(),
                        state: self.feature_state(index),
                        stats: progress.run_time.as_ref().map(|run_time| {
                            let Stats { label, tries } = feature.targets[slot.target].stats;
                            StatsSnapshot {
                                label,
                                count: progress.count,
                                tries: tries.map(|unit| Tally {
                                    count: progress.tries,
                                    unit,
                                }),
                                run_seconds: run_time.elapsed(now).as_secs(),
                            }
                        }),
                        status: slot.status.clone(),
                        ending: slot.ending.clone(),
                        hotkey_taken: slot.taken,
                        target: slot.target,
                        targets: feature
                            .targets
                            .iter()
                            .zip(&slot.targets)
                            .map(|(target, progress)| TargetSnapshot {
                                id: target.id,
                                name: target.name,
                                goal: target.goal,
                                choice_name: target.choice_name,
                                choices: target.choices,
                                choice: progress.choice,
                            })
                            .collect(),
                    }
                })
                .collect(),
            settings: SettingsSnapshot {
                open: self.menu,
                binding: self.binding.map(|index| self.features[index].id),
                size: self.size,
                equip: EverySnapshot::new(&EQUIP_EVERY, self.equip),
                rejoin: EverySnapshot::new(&REJOIN_HOURS, self.rejoin),
                rare_spawns: self.rare_spawns.clone(),
                lucky_rarities: &LUCKY_RARITIES,
            },
            watch: self.watch,
            online: self.online,
            update: self.update.clone(),
            are_hotkeys_reset: self.are_hotkeys_reset,
        }
    }
}

type Publish = Box<dyn Fn(&Snapshot) + Send + Sync>;

struct Inner {
    state: State,
    published: Option<Snapshot>,
    saved: Saved,
}

struct Kept<T>(Mutex<Option<Arc<T>>>);

impl<T> Kept<T> {
    fn get(&self, load: impl FnOnce() -> wda_core::Result<T>) -> wda_core::Result<Arc<T>> {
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
    publish: Publish,
    settings_path: PathBuf,
    recorder: Arc<Recorder>,
    player_input: Mutex<Instant>,
    detector: Kept<Detector>,
    reach: Mutex<Reach>,
    inner: Mutex<Inner>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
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

    fn forget_models(&self) {
        self.detector.forget();
    }

    fn forget_unused_models(&self, now: Instant) {
        if self.lock().state.is_unused_for(MODELS_KEPT, now) {
            self.forget_models();
        }
    }

    fn player_acted(&self) {
        *self
            .player_input
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    fn look(&self, roblox: Option<isize>, focused: bool) -> Look {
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

pub trait Window: Send {
    fn handle(&self) -> isize;
    fn client(&self) -> wda_core::Result<Rect>;
    fn frames(&self) -> Box<dyn Frames>;
    fn integrity(&self) -> Option<u32>;
    fn open_for(&self) -> Option<Duration>;
    fn is_focused(&self) -> bool;
    fn is_under_pointer(&self) -> wda_core::Result<bool>;
    fn click(&self, context: &Context, at: (i32, i32)) -> Outcome;
    fn send(
        &self,
        inputs: &[Input],
        send: Box<dyn FnOnce() -> Result<(), InputError> + '_>,
    ) -> Result<(), InputError>;
    fn disconnect_reason(&self) -> Option<DisconnectReason>;
}

impl Window for Roblox {
    fn handle(&self) -> isize {
        self.handle
    }

    fn client(&self) -> wda_core::Result<Rect> {
        Roblox::client(self)
    }

    fn frames(&self) -> Box<dyn Frames> {
        Box::new(Roblox::frames(self))
    }

    fn integrity(&self) -> Option<u32> {
        Roblox::integrity(self)
    }

    fn open_for(&self) -> Option<Duration> {
        roblox::open_for(self.handle)
    }

    fn is_focused(&self) -> bool {
        Roblox::is_focused(self)
    }

    fn is_under_pointer(&self) -> wda_core::Result<bool> {
        Roblox::is_under_pointer(self)
    }

    fn click(&self, context: &Context, at: (i32, i32)) -> Outcome {
        context.click_at(at)
    }

    fn send(
        &self,
        _: &[Input],
        send: Box<dyn FnOnce() -> Result<(), InputError> + '_>,
    ) -> Result<(), InputError> {
        if cfg!(test) {
            return Err(wda_core::Error::new("A test can't send real input").into());
        }
        send()
    }

    fn disconnect_reason(&self) -> Option<DisconnectReason> {
        disconnect::last_reason()
    }
}

pub struct Context {
    pub signal: Signal,
    session: InputSession,
    window: Box<dyn Window>,
    shared: Arc<Shared>,
    run: Run,
    rare_catches: Cell<u32>,
    pub(crate) lucky: Cell<Lucky>,
    detector: OnceCell<Arc<Detector>>,
    pub(crate) aims_down: Cell<bool>,
    integrity: Integrity,
    eyes: RefCell<Option<Eyes>>,
    last_look: Cell<Instant>,
    // The session doesn't see what goes out without it, such as part of a wheel notch.
    last_sent: Cell<Option<Instant>>,
    last_stored: Cell<Option<Instant>>,
}

impl Context {
    fn new(signal: Signal, window: Box<dyn Window>, shared: Arc<Shared>, run: Run) -> Self {
        let integrity = Integrity {
            huss: integrity::level(std::process::id()),
            roblox: window.integrity(),
        };
        Self {
            session: InputSession::new(window.handle(), signal.cancel.clone()),
            signal,
            window,
            shared,
            run,
            rare_catches: Cell::new(0),
            lucky: Cell::new(Lucky::Unknown),
            detector: OnceCell::new(),
            aims_down: Cell::new(false),
            integrity,
            eyes: RefCell::new(None),
            last_look: Cell::new(Instant::now()),
            last_sent: Cell::new(None),
            last_stored: Cell::new(None),
        }
    }

    pub(crate) fn detector(&self) -> Outcome<&Detector> {
        if let Some(detector) = self.detector.get() {
            return Ok(detector);
        }
        let detector = self.shared.detector.get(Detector::load)?;
        Ok(self.detector.get_or_init(|| detector))
    }

    pub(crate) fn reach(&self) -> MutexGuard<'_, Reach> {
        self.shared
            .reach
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn roblox(&self) -> &dyn Window {
        self.window.as_ref()
    }

    pub(crate) fn click(&self, at: (i32, i32)) -> Outcome {
        self.window.click(self, at)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that clicks, for Context::click_here and Context::shoot"
    )]
    pub fn click_here(&self) -> Outcome {
        huss_input::click(self)
    }

    pub(crate) fn tap_key(&self, key: Key) -> Outcome {
        huss_input::tap(self, key)
    }

    pub(crate) fn tap_with_shift(&self, key: Key) -> Outcome {
        huss_input::tap_with_shift(self, key)
    }

    pub(crate) fn is_arriving(&self) -> bool {
        self.shared.lock().state.arriving == Some(self.window.handle())
    }

    pub(crate) fn arrived(&self) {
        self.shared.lock().state.arriving = None;
    }

    pub(crate) fn ask_reopen(&self) {
        self.shared.lock().state.rejoin_asked = true;
    }

    pub fn grab(&self) -> Outcome<Rc<Seen>> {
        Self::still_connected(self.capture()?)
    }

    pub fn next_grab(&self) -> Outcome<Rc<Seen>> {
        Self::still_connected(self.next_capture()?)
    }

    fn still_connected(frame: Rc<Seen>) -> Outcome<Rc<Seen>> {
        if is_disconnected(&frame).map_err(Halt::Unreadable)? {
            return Err(Halt::Disconnected);
        }
        Ok(frame)
    }

    pub(crate) fn capture(&self) -> Outcome<Rc<Seen>> {
        self.look()
    }

    pub(crate) fn next_capture(&self) -> Outcome<Rc<Seen>> {
        let gap = match self.eyes.borrow().as_ref() {
            None => Duration::ZERO,
            Some(eyes) if eyes.stream_failure().is_some() => FRAME_POLL,
            Some(_) => rest_after(self.last_look.get().elapsed()),
        };
        #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
        self.signal.sleep(gap)?;
        self.look()
    }

    fn look(&self) -> Outcome<Rc<Seen>> {
        let mut eyes = self.eyes.borrow_mut();
        if self.signal.is_aborted() {
            return Err(Halt::Aborted);
        }
        let eyes = eyes.get_or_insert_with(|| {
            let eyes = Eyes::new(self.window.frames());
            self.report_blind(None, eyes.stream_failure());
            eyes
        });
        let before = eyes.stream_failure();
        let looked = eyes.look(self.last_input(), &self.signal.cancel);
        self.report_blind(before.as_deref(), eyes.stream_failure());
        let seen = looked?.ok_or(Halt::Aborted)?;
        self.last_look.set(Instant::now());
        if self
            .last_stored
            .get()
            .is_none_or(|last| seen.at().duration_since(last) >= FRAME_POLL)
        {
            self.store(&seen, false);
        }
        Ok(seen)
    }

    fn report_blind(&self, before: Option<&str>, now: Option<String>) {
        if now.as_deref() != before
            && let Some(error) = now
        {
            self.shared.recorder.event(Event::StreamFailed { error });
        }
    }

    fn store(&self, seen: &Seen, must_keep: bool) {
        if seen.store_once() {
            self.shared.recorder.frame(seen.at(), seen, must_keep);
            self.last_stored.set(Some(seen.at()));
        }
    }

    fn keep_seen(&self) {
        let seen = self.eyes.borrow().as_ref().and_then(Eyes::seen);
        if let Some(seen) = seen {
            self.store(&seen, true);
        }
    }

    fn close_eyes(&self) {
        self.keep_seen();
        self.eyes.take();
    }

    pub fn status(&self, text: impl Into<String>) {
        let text = text.into();
        self.shared.recorder.event(Event::Status {
            feature: self.feature(),
            text: text.clone(),
        });
        self.shared
            .update(|state| state.slots[self.run.feature].status = text);
    }

    pub fn record(&self) {
        let run = self.run;
        self.shared
            .update(|state| state.slots[run.feature].targets[run.target].count += 1);
    }

    pub fn record_try(&self) {
        let run = self.run;
        self.shared
            .update(|state| state.slots[run.feature].targets[run.target].tries += 1);
    }

    pub fn caught(&self) {
        self.shared.update(|state| state.since_equip += 1);
    }

    pub(crate) fn caught_rare(&self) {
        self.rare_catches.set(self.rare_catches.get() + 1);
    }

    pub(crate) fn rare_catches(&self) -> u32 {
        self.rare_catches.get()
    }

    pub(crate) fn rare_spawns(&self) -> RareSpawns {
        self.shared.lock().state.rare_spawns.clone()
    }

    pub(crate) fn save_lucky_left_on(&self, on: bool) -> bool {
        self.shared.update(|state| state.rare_spawns.left_on = on);
        self.shared.lock().saved.rare_spawns.left_on == on
    }

    pub(crate) fn next_spawn(&self) -> Option<Announced> {
        let state = &mut self.shared.lock().state;
        if !state.rare_spawns.hunt {
            return None;
        }
        rare_spawns::next(&mut state.announced)
    }

    pub(crate) fn has_spawn(&self) -> bool {
        let state = &mut self.shared.lock().state;
        rare_spawns::keep_fresh(&mut state.announced);
        state.rare_spawns.hunt && !state.announced.is_empty()
    }

    pub(crate) fn is_rejoin_due(&self) -> bool {
        self.window
            .open_for()
            .is_some_and(|open_for| self.shared.lock().state.is_rejoin_due(open_for))
    }

    pub fn is_equip_due(&self) -> bool {
        self.shared.lock().state.is_equip_due()
    }

    pub fn take_equip_due(&self) -> bool {
        self.shared.update(State::take_equip_due)
    }

    pub fn choice(&self) -> usize {
        let run = self.run;
        self.shared.lock().state.slots[run.feature].targets[run.target].choice
    }

    pub fn save_report(&self, trigger: Trigger) {
        self.keep_seen();
        let (card, settings) = {
            let inner = self.shared.lock();
            (inner.published.clone(), inner.saved.clone())
        };
        self.shared.recorder.save(Report {
            at: Instant::now(),
            feature: self.feature(),
            trigger,
            card,
            settings,
            client: self.window.client().ok(),
            integrity: self.integrity,
        });
    }

    fn feature(&self) -> &'static str {
        let run = self.run;
        self.shared.lock().state.features[run.feature].targets[run.target].id
    }

    fn last_input(&self) -> Option<Instant> {
        self.last_sent.get().max(self.session.last_input())
    }

    #[track_caller]
    fn let_through(&self, input: impl FnOnce() -> Result<(), InputError>) -> Outcome {
        let caller = Location::caller();
        self.keep_seen();
        let inner = self.shared.lock();
        let allowed = !self.signal.is_aborted()
            && !inner.state.should_stop(inner.state.pick())
            && self.window.is_focused();
        if !allowed {
            self.shared.recorder.sent(caller, false);
            return Err(Halt::Aborted);
        }
        let sent = input();
        self.shared.recorder.sent(caller, true);
        drop(inner);
        self.last_sent.set(Some(Instant::now()));
        Ok(sent?)
    }
}

impl Gate for Context {
    type Error = Halt;

    fn send(
        &self,
        inputs: &[Input],
        send: impl FnOnce(&InputSession) -> Result<(), InputError>,
    ) -> Outcome {
        self.let_through(|| self.window.send(inputs, Box::new(|| send(&self.session))))
    }

    fn release(&self, press: Press, release: impl FnOnce() -> Result<(), InputError>) -> Outcome {
        Ok(self
            .window
            .send(&[Input::Release(press)], Box::new(release))?)
    }

    fn session(&self) -> &InputSession {
        &self.session
    }

    fn point_at_window(&self) -> Outcome {
        if self.window.is_under_pointer()? {
            return Ok(());
        }
        let client = self.window.client()?;
        self.hover((client.width / 2, client.height / 2))?;
        if self.window.is_under_pointer()? {
            return Ok(());
        }
        done("Another window covers the middle of Roblox")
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
