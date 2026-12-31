use crate::actions::reconnect::is_disconnected;
use crate::actions::{Lucky, done};
use crate::disconnect::{self, DisconnectReason};
use crate::features::chest_farm::Eye;
use crate::features::mine_farm;
use crate::features::rare_spawns::{self, Announced, LUCKY_RARITIES};
use crate::features::{EQUIP_EVERY, Feature, REJOIN_HOURS, Stats, Target, Unit};
use crate::fullscreen;
use crate::graphics;
use crate::hotkey::{HeldKeys, Hotkey};
use crate::integrity::{self, Integrity};
use crate::recorder::{Event, FEATURE_THREAD, Recorder, Report, Trigger};
use crate::relaunch::{Desktop, Look, Relaunch, Work};
use crate::roblox::{self, Roblox};
use crate::scope::animals::Detector;
use crate::scope::place::Reach;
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
use wda_core::win::hooks::{self, InputEvent};
use wda_core::win::session::{InputError, InputSession};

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
    pub(crate) end: End,
    pub(crate) text: String,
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

pub struct Signal(Cancel);

impl Signal {
    pub fn sleep(&self, duration: Duration) -> Outcome {
        if self.0.wait(duration) {
            Err(Halt::Aborted)
        } else {
            Ok(())
        }
    }

    pub fn is_aborted(&self) -> bool {
        self.0.is_cancelled()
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
    // What starts when a feature is finished.
    Next,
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
    count: u32,
    unit: Unit,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSnapshot {
    label: &'static str,
    count: u32,
    tries: Option<Tally>,
    run_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureSnapshot {
    id: &'static str,
    name: &'static str,
    hotkey: String,
    state: FeatureState,
    stats: Option<StatsSnapshot>,
    status: String,
    ending: Option<Ending>,
    hotkey_taken: bool,
    target: usize,
    targets: Vec<TargetSnapshot>,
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
    roblox: RobloxState,
    features: Vec<FeatureSnapshot>,
    settings: SettingsSnapshot,
    watch: Option<Watch>,
    online: Option<u32>,
    update: UpdateState,
    are_hotkeys_reset: bool,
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
    // Until then it has nothing to do, and leaves the game to another feature that is on.
    rests_until: Option<Instant>,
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

const HAND_OVER_TIMEOUT: Duration = Duration::from_secs(90);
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
                    rests_until: None,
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
        (0..self.slots.len())
            .find(|&index| self.slots[index].hotkey == hotkey && !self.features[index].is_over())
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
        let hotkeys: Vec<Hotkey> = self
            .features
            .iter()
            .zip(&self.slots)
            .filter(|(feature, _)| !feature.is_over())
            .map(|(_, slot)| slot.hotkey)
            .collect();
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
        slot.rests_until = None;
        slot.ending = None;
        if slot.enabled {
            for progress in &mut slot.targets {
                progress.start_over(Instant::now());
            }
        }
    }

    fn hand_on(&mut self, feature: usize, next: Option<&str>) {
        self.slots[feature].enabled = false;
        if let Some(next) = next.and_then(|id| self.feature(id))
            && !self.slots[next].enabled
            && !self.features[next].is_over()
        {
            self.toggle(next);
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
            Some(Menu::Next) => targets.len() == 1 && !targets[0].choices.is_empty(),
        }
    }

    fn pick(&self) -> Option<usize> {
        if !self.focused() || matches!(self.update, UpdateState::Installing { .. }) {
            return None;
        }
        let is_on = |index: &usize| {
            self.slots[*index].enabled
                && !self.features[*index].is_over()
                && !self.is_held_by_menu(*index)
        };
        let is_awake = |index: &usize| {
            self.slots[*index]
                .rests_until
                .is_none_or(|until| Instant::now() >= until)
        };
        let mut on = (0..self.features.len()).rev().filter(is_on);
        on.clone().find(is_awake).or_else(|| on.next())
    }

    fn rest(&mut self, feature: usize, until: Instant) -> bool {
        let has_other = (0..self.slots.len()).any(|index| {
            index != feature && self.slots[index].enabled && !self.features[index].is_over()
        });
        if has_other {
            self.slots[feature].rests_until = Some(until);
        }
        has_other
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
                || pick
                    .is_some_and(|pick| pick > run.feature && !self.waits_for_hand_over(run, pick))
        })
    }

    fn due_for(&self, feature: usize) -> Option<Duration> {
        let slot = &self.slots[feature];
        let is_on = slot.enabled && !self.features[feature].is_over();
        let until = slot.rests_until.filter(|_| is_on)?;
        Instant::now().checked_duration_since(until)
    }

    fn waits_for_hand_over(&self, run: Run, rested: usize) -> bool {
        self.features[run.feature].hands_over
            && self
                .due_for(rested)
                .is_some_and(|late| late < HAND_OVER_TIMEOUT)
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
                .filter(|(_, (feature, _))| !feature.is_over())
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
    eye: Kept<Eye>,
    mine_eye: Kept<mine_farm::Eye>,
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
        self.eye.forget();
        self.mine_eye.forget();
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
    fn click_here(&self, context: &Context) -> Outcome;
    fn tap(&self, context: &Context, key: Key) -> Outcome;
    fn tap_with_shift(&self, context: &Context, key: Key) -> Outcome;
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

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that clicks, for Context::click_here and Context::shoot"
    )]
    fn click_here(&self, context: &Context) -> Outcome {
        huss_input::click(context)
    }

    fn tap(&self, context: &Context, key: Key) -> Outcome {
        huss_input::tap(context, key)
    }

    fn tap_with_shift(&self, context: &Context, key: Key) -> Outcome {
        huss_input::tap_with_shift(context, key)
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
    eye: OnceCell<Arc<Eye>>,
    mine_eye: OnceCell<Arc<mine_farm::Eye>>,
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
            session: InputSession::new(window.handle(), signal.0.clone()),
            signal,
            window,
            shared,
            run,
            rare_catches: Cell::new(0),
            lucky: Cell::new(Lucky::Unknown),
            detector: OnceCell::new(),
            mine_eye: OnceCell::new(),
            eye: OnceCell::new(),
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

    pub(crate) fn eye(&self) -> Outcome<&Eye> {
        if let Some(eye) = self.eye.get() {
            return Ok(eye);
        }
        let eye = self.shared.eye.get(Eye::load)?;
        Ok(self.eye.get_or_init(|| eye))
    }

    pub(crate) fn mine_eye(&self) -> Outcome<&mine_farm::Eye> {
        if let Some(eye) = self.mine_eye.get() {
            return Ok(eye);
        }
        let eye = self.shared.mine_eye.get(mine_farm::Eye::load)?;
        Ok(self.mine_eye.get_or_init(|| eye))
    }

    pub(crate) fn reach(&self) -> MutexGuard<'_, Reach> {
        self.shared
            .reach
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn is_on(&self, id: &str) -> bool {
        let state = &self.shared.lock().state;
        state
            .feature(id)
            .is_some_and(|index| state.slots[index].enabled && !state.features[index].is_over())
    }

    // Whether what a resting feature waits for should be there by now.
    pub(crate) fn is_due(&self, id: &str) -> bool {
        let state = &self.shared.lock().state;
        state
            .feature(id)
            .is_some_and(|index| state.due_for(index).is_some())
    }

    pub fn roblox(&self) -> &dyn Window {
        self.window.as_ref()
    }

    pub(crate) fn click(&self, at: (i32, i32)) -> Outcome {
        self.window.click(self, at)
    }

    pub fn click_here(&self) -> Outcome {
        self.window.click_here(self)
    }

    pub(crate) fn tap_key(&self, key: Key) -> Outcome {
        self.window.tap(self, key)
    }

    pub(crate) fn tap_with_shift(&self, key: Key) -> Outcome {
        self.window.tap_with_shift(self, key)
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
        let looked = eyes.look(self.last_input(), &self.signal.0);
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

    // Whether another feature is on that can use the time. If so, end the run. It starts again then.
    pub fn rest(&self, duration: Duration) -> bool {
        let until = Instant::now() + duration;
        self.shared
            .update(|state| state.rest(self.run.feature, until))
    }

    // Turns this feature off, because it is finished, and another one on. The run has to end after this.
    pub fn hand_on(&self, next: Option<&str>) {
        self.shared
            .update(|state| state.hand_on(self.run.feature, next));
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

    fn send(&self, input: impl FnOnce(&InputSession) -> Result<(), InputError>) -> Outcome {
        self.let_through(|| {
            if cfg!(test) {
                return Err(wda_core::Error::new("A test can't send real input").into());
            }
            input(&self.session)
        })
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

fn is_injected(event: InputEvent) -> bool {
    match event {
        InputEvent::Key { injected, .. }
        | InputEvent::MouseMove { injected, .. }
        | InputEvent::MouseButton { injected, .. }
        | InputEvent::Wheel { injected, .. } => injected,
        _ => true,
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
        eye: Kept(Mutex::new(None)),
        mine_eye: Kept(Mutex::new(None)),
        reach: Mutex::new(Reach::default()),
        inner: Mutex::new(Inner {
            state: State::new(features, &saved),
            published: None,
            saved,
        }),
    });
    shared.recorder.report_crashes();
    let held = Mutex::new(HeldKeys::default());
    let hotkeys = Arc::clone(&shared);
    hooks::start(Arc::new(move |event| {
        hotkeys.recorder.input(event);
        if !is_injected(event) {
            hotkeys.player_acted();
        }
        let InputEvent::Key {
            down, vk, injected, ..
        } = event
        else {
            return;
        };
        let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
        let pressed = held.follow(vk, down, injected);
        if !down {
            held.forget_released_modifiers();
        }
        drop(held);
        if let Some(hotkey) = pressed {
            hotkeys.update(|state| state.press(hotkey));
        }
    }))?;
    let ticking = Arc::clone(&shared);
    thread::spawn(move || {
        let mut abort = None;
        let mut relaunch = Relaunch::default();
        let mut whereabouts = Whereabouts::default();
        loop {
            tick(&ticking, &mut abort, &mut relaunch, &mut whereabouts);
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
    whereabouts: &mut Whereabouts,
) {
    let roblox = Roblox::find().ok();
    let look = shared.look(
        roblox.as_ref().map(|found| found.handle),
        roblox.as_ref().is_some_and(Roblox::is_focused),
    );
    relaunch.follow(
        &look,
        &Desktop(|handle| shared.lock().state.arriving = Some(handle)),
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
        let context = Context::new(Signal(cancel), window, shared, run);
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
pub(crate) mod tests {
    use super::*;
    use crate::actions::reconnect::WELCOME_LOOKS;
    use crate::features::ALL;
    use crate::hotkey::Modifiers;
    use crate::text::scripted::{self, Read};
    use huss_input::move_by;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const CATCH: Target = Target {
        id: "farm",
        name: "",
        goal: "",
        stats: Stats {
            label: "Caught",
            tries: None,
        },
        choice_name: "",
        choices: &[],
        run: |_| Ok(()),
    };

    const FARM: Feature = Feature {
        id: "farm",
        name: "Farm",
        hotkey: Hotkey::F10,
        ends: None,
        hands_over: false,
        targets: &[CATCH],
    };

    const FIRST: Run = Run {
        feature: 0,
        target: 0,
    };

    const FEATURES: &[Feature] = &[FARM];

    const PANICS: &[Feature] = &[Feature {
        targets: &[Target {
            run: |_| panic!("the frame had no pixels"),
            ..CATCH
        }],
        ..FARM
    }];

    const FAILS: &[Feature] = &[Feature {
        targets: &[Target {
            run: |context| {
                let _ = context.grab();
                Err(Halt::Failed(wda_core::Error::new("capture failed")))
            },
            ..CATCH
        }],
        ..FARM
    }];

    fn done(text: &str) -> Ending {
        Ending {
            end: End::Done,
            text: text.to_owned(),
        }
    }

    fn failed(text: &str) -> Ending {
        Ending {
            end: End::Failed,
            text: text.to_owned(),
        }
    }

    fn shared(features: &'static [Feature]) -> Arc<Shared> {
        shared_in(features, std::env::temp_dir())
    }

    fn shared_in(features: &'static [Feature], reports: PathBuf) -> Arc<Shared> {
        Arc::new(Shared {
            publish: Box::new(|_| {}),
            settings_path: PathBuf::new(),
            recorder: Arc::new(Recorder::new(reports, String::new(), None).expect("a recorder")),
            player_input: Mutex::new(Instant::now()),
            detector: Kept(Mutex::new(None)),
            eye: Kept(Mutex::new(None)),
            mine_eye: Kept(Mutex::new(None)),
            reach: Mutex::new(Reach::default()),
            inner: Mutex::new(Inner {
                state: State::new(features, &Saved::default()),
                published: None,
                saved: Saved::default(),
            }),
        })
    }

    fn context(handle: isize, signal: Signal) -> Context {
        Context::new(signal, Box::new(Roblox { handle }), shared(FEATURES), FIRST)
    }

    fn run_once(features: &'static [Feature]) -> FeatureState {
        let shared = run_to_end(features);
        shared.lock().state.feature_state(0)
    }

    fn run_to_end(features: &'static [Feature]) -> Arc<Shared> {
        let shared = shared(features);
        run_on(&shared, features);
        shared
    }

    fn run_on(shared: &Arc<Shared>, features: &'static [Feature]) {
        play(shared, features, &Script::new(1, [Cue::Show(RANGE)]));
    }

    fn play(shared: &Arc<Shared>, features: &'static [Feature], script: &Arc<Script>) {
        let claimed = shared.update(|state| {
            state.roblox = RobloxState::Focused;
            state.toggle(0);
            state.claim()
        });
        assert_eq!(claimed, Some(FIRST));
        let window = Box::new(Arc::clone(script));
        let _run = spawn(shared, window, &features[0].targets[0], FIRST);
        let deadline = Instant::now() + Duration::from_secs(5);
        while shared.lock().state.running.is_some() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn with_models(features: &'static [Feature]) -> Arc<Shared> {
        let shared = shared(features);
        shared.detector.get(Detector::load).expect("a model");
        shared.eye.get(Eye::load).expect("a model");
        shared
    }

    fn kept_models(shared: &Shared) -> [bool; 2] {
        [
            hold(&shared.detector.0).is_some(),
            hold(&shared.eye.0).is_some(),
        ]
    }

    #[test]
    fn a_new_run_uses_the_models_that_are_already_loaded() {
        let shared = with_models(FEATURES);
        let detector = hold(&shared.detector.0).clone().expect("a kept model");
        let eye = hold(&shared.eye.0).clone().expect("a kept model");
        let window = Box::new(Roblox { handle: 0 });
        let context = Context::new(Signal(Cancel::default()), window, shared, FIRST);
        let used = context.detector().ok().expect("a model");
        assert!(std::ptr::eq(used, Arc::as_ptr(&detector)));
        let used = context.eye().ok().expect("a model");
        assert!(std::ptr::eq(used, Arc::as_ptr(&eye)));
    }

    #[test]
    fn the_models_stay_loaded_until_huss_is_unused_for_five_minutes() {
        let shared = with_models(FEATURES);
        let much_later = || Instant::now() + MODELS_KEPT;
        shared.toggle("farm");
        shared.forget_unused_models(much_later());
        assert_eq!(kept_models(&shared), [true; 2], "a feature is on");
        shared.toggle("farm");
        shared.forget_unused_models(Instant::now());
        assert_eq!(kept_models(&shared), [true; 2], "it was on a moment ago");
        shared.forget_unused_models(much_later());
        assert_eq!(kept_models(&shared), [false; 2]);
    }

    #[test]
    fn a_failed_run_loads_the_models_again_next_time() {
        let shared = with_models(FAILS);
        run_on(&shared, FAILS);
        assert_eq!(kept_models(&shared), [false; 2]);
    }

    #[test]
    fn the_card_never_shows_a_moment_without_a_running_feature_between_two_runs() {
        use FeatureState::{Off, Paused, Running};
        let mut state = State::new(
            &[
                FARM,
                Feature {
                    id: "chests",
                    ..FARM
                },
            ],
            &Saved::default(),
        );
        state.roblox = RobloxState::Focused;
        let shown = |state: &State| [state.feature_state(0), state.feature_state(1)];
        state.toggle(0);
        state.toggle(1);
        let chests = state.claim().expect("a run");
        assert_eq!(shown(&state), [Paused, Running]);
        state.rest(1, Instant::now() + Duration::from_mins(20));
        state.finish(chests, None);
        assert_eq!(shown(&state), [Running, Paused], "before the farm starts");
        let farm = state.claim().expect("a run");
        assert_eq!(shown(&state), [Running, Paused]);
        state.toggle(0);
        assert_eq!(shown(&state), [Off, Running], "while the farm still ends");
        state.finish(farm, None);
        assert_eq!(shown(&state), [Off, Running]);
    }

    #[test]
    fn a_resting_feature_leaves_the_game_to_another_one_until_it_is_time() {
        const CHESTS: Feature = Feature {
            id: "chests",
            hotkey: Hotkey::F8,
            ..FARM
        };
        const HANDS_OVER: Feature = Feature {
            hands_over: true,
            ..FARM
        };
        let mut state = State::new(&[FARM, CHESTS], &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(1);
        let chests = state.claim().expect("a run");
        let later = Instant::now() + Duration::from_mins(20);
        assert!(!state.rest(1, later), "nobody else is on");
        state.toggle(0);
        assert!(state.rest(1, later));
        state.finish(chests, None);
        let farm = state.claim().expect("a run");
        assert_eq!(farm.feature, 0);
        assert!(!state.should_stop(state.pick()));
        state.slots[1].rests_until = Some(Instant::now());
        assert!(state.should_stop(state.pick()), "it is time");
        state.features = &[HANDS_OVER, CHESTS];
        assert!(!state.should_stop(state.pick()), "it ends by itself");
        state.slots[1].rests_until = Instant::now().checked_sub(HAND_OVER_TIMEOUT);
        assert!(state.should_stop(state.pick()), "it never did");
        state.finish(farm, None);
        assert_eq!(state.claim().expect("a run").feature, 1);
    }

    #[test]
    fn nothing_runs_outside_snipe_for_animals_and_a_feature_waits_for_the_game_to_load() {
        let shared = shared(FEATURES);
        let see = |roblox| {
            shared.update(|state| {
                state.see(roblox, Some(7));
                (state.claim(), state.arriving)
            })
        };
        assert_eq!(see(RobloxState::Elsewhere), (None, None));
        shared.update(|state| state.toggle(0));
        assert_eq!(see(RobloxState::Elsewhere), (None, Some(7)));
        assert_eq!(see(RobloxState::Focused), (Some(FIRST), Some(7)));
        assert!(shared.update(|state| {
            state.see(RobloxState::Elsewhere, Some(7));
            state.should_stop(state.pick())
        }));
    }

    #[test]
    fn a_feature_whose_event_is_over_is_gone() {
        const OVER: Feature = Feature {
            id: "over",
            hotkey: Hotkey::F8,
            ends: Some(Duration::ZERO),
            ..FARM
        };
        let mut state = State::new(&[FARM, OVER], &Saved::default());
        state.roblox = RobloxState::Focused;
        state.press(Hotkey::F8);
        state.slots[1].enabled = true;
        assert_eq!(state.claim(), None);
        let rows = state.snapshot().features;
        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), ["farm"]);
        state.slots[0].hotkey = Hotkey::F8;
        state.refresh_taken();
        assert!(!state.slots[0].taken);
        state.press(Hotkey::F8);
        assert_eq!(state.claim().expect("a run").feature, 0);
    }

    #[test]
    fn every_start_lowers_the_graphics_before_the_feature_does_anything() {
        const TAPS: Target = Target {
            run: |context| context.tap_key(Key::E),
            ..CATCH
        };
        const FEATURES: &[Feature] = &[Feature {
            targets: &[TAPS],
            ..FARM
        }];
        let script = Script::new(1, [Cue::Show(RANGE)]);
        play(&shared(FEATURES), FEATURES, &script);
        let keys: Vec<Key> = hold(&script.keys).iter().map(|&(key, _)| key).collect();
        let lowered = [Key::Shift, Key::F10].repeat(10);
        assert_eq!(keys, [lowered, vec![Key::E]].concat());
    }

    #[test]
    fn a_panicking_feature_frees_the_run_slot() {
        assert_ne!(run_once(PANICS), FeatureState::Running);
    }

    #[test]
    fn a_feature_that_fails_while_roblox_is_not_in_front_stays_on() {
        let shared = shared(FAILS);
        let cues = [Cue::Show(RANGE), Cue::Blur, Cue::Show(RANGE)];
        let script = Script::new(1, cues);
        play(&shared, FAILS, &script);
        assert_eq!(script.cues_left(), 0, "the feature ran");
        assert_ne!(shared.lock().state.feature_state(0), FeatureState::Off);
    }

    #[test]
    fn input_is_refused_while_roblox_is_not_the_foreground_window() {
        let context = context(0, Signal(Cancel::default()));
        assert!(matches!(move_by(&context, 0, 0), Err(Halt::Aborted)));
    }

    #[test]
    fn a_test_never_sends_real_input() {
        let offline = playing(Vec::new(), true);
        let sent = Cell::new(false);
        let outcome = offline.context.send(|_| {
            sent.set(true);
            Ok(())
        });
        assert!(!sent.get());
        assert!(matches!(outcome, Err(Halt::Failed(_))));
    }

    #[test]
    fn a_stopped_feature_reads_no_more_frames() {
        let cancel = Cancel::default();
        cancel.cancel();
        let context = context(0, Signal(cancel));
        assert!(matches!(context.grab(), Err(Halt::Aborted)));
    }

    #[test]
    fn a_shortcut_missing_a_modifier_field_keeps_every_other_setting() {
        let saved: Saved = serde_json::from_str(
            r#"{"hotkeys":{"farm":{"modifiers":{"ctrl":true},"key":77}},"choices":{"farm":"Jungle"}}"#,
        )
        .expect("parses");
        assert_eq!(
            saved.choices.get("farm").map(String::as_str),
            Some("Jungle")
        );
    }

    #[test]
    fn best_animals_are_equipped_once_every_chosen_number_of_catches() {
        let saved: Saved = serde_json::from_str(r#"{"equip_every":3}"#).expect("parses");
        let mut state = State::new(FEATURES, &saved);
        let mut due = Vec::new();
        for catch in 1..=7 {
            state.since_equip += 1;
            if state.take_equip_due() {
                due.push(catch);
            }
        }
        assert_eq!(due, [3, 6]);
        assert_eq!(state.saved().equip_every, 3);
        state.choose_equip(0);
        state.since_equip = 100;
        assert!(!state.take_equip_due(), "off");
    }

    #[test]
    fn a_rejoin_is_asked_for_only_once_roblox_has_been_open_that_long() {
        let saved: Saved = serde_json::from_str(r#"{"rejoin_hours":2}"#).expect("parses");
        let mut state = State::new(FEATURES, &saved);
        assert_eq!(state.saved().rejoin_hours, 2);
        assert!(!state.is_rejoin_due(Duration::from_mins(119)));
        assert!(state.is_rejoin_due(Duration::from_hours(2)));
        state.choose_rejoin(0);
        assert!(!state.is_rejoin_due(Duration::from_hours(100)), "off");
    }

    #[test]
    fn settings_are_never_rewritten_in_place() {
        let directory = Reports::new("settings");
        std::fs::create_dir_all(&directory.0).expect("a directory");
        let (settings, before) = (
            directory.0.join("settings.json"),
            directory.0.join("before"),
        );
        let stored = |choice: &str| {
            let mut saved = Saved::default();
            saved.choices.insert("farm".to_owned(), choice.to_owned());
            saved.store(&settings).expect("stores");
        };
        stored("Jungle");
        std::fs::hard_link(&settings, &before).expect("a second name for the old file");
        stored("Desert");
        let area = |path| Saved::load(path).choices.remove("farm");
        assert_eq!(area(&settings).as_deref(), Some("Desert"));
        assert_eq!(area(&before).as_deref(), Some("Jungle"));
    }

    #[test]
    fn a_settings_file_from_before_shortcuts_keeps_its_keys_and_area() {
        let saved: Saved =
            serde_json::from_str(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"}}"#)
                .expect("parses");
        assert_eq!(saved.hotkeys.get("farm"), Some(&Hotkey::F7));
        assert_eq!(
            saved.choices.get("farm").map(String::as_str),
            Some("Jungle")
        );
    }

    #[test]
    fn picking_another_target_clears_the_last_ones_error() {
        const TWO_TARGETS: &[Feature] = &[Feature {
            targets: &[
                CATCH,
                Target {
                    id: "second",
                    ..CATCH
                },
            ],
            ..FARM
        }];
        let mut state = State::new(TWO_TARGETS, &Saved::default());
        state.finish(FIRST, Some(failed("nothing left to catch")));
        state.aim("farm", 0);
        assert!(state.snapshot().features[0].ending.is_some());
        state.aim("farm", 1);
        assert_eq!(state.snapshot().features[0].ending, None);
    }

    fn loaded(text: &str) -> State {
        const IN_AREAS: &[Feature] = &[Feature {
            targets: &[Target {
                choices: &["Desert", "Jungle"],
                ..CATCH
            }],
            ..FARM
        }];
        let saved: Saved = serde_json::from_str(text).expect("parses");
        State::new(IN_AREAS, &saved)
    }

    #[test]
    fn a_settings_file_with_delays_keeps_its_keys_and_zone() {
        let state = loaded(
            r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"},"delays_ms":{"respawn":300}}"#,
        );
        assert_eq!(state.slots[0].hotkey, Hotkey::F7);
        assert_eq!(state.saved().choices["farm"], "Jungle");
    }

    #[test]
    fn rare_spawns_are_left_alone_until_turned_on_and_the_choice_is_saved() {
        let state = loaded(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"}}"#);
        assert!(!state.saved().rare_spawns.hunt);
        let offline = offline(&[]);
        let shark = Spawn {
            rarity: "Ascended".to_owned(),
            animal: "Ice Shark".to_owned(),
            zone: "Subzero".to_owned(),
        };
        offline.context.shared.announce(&shark);
        assert!(!offline.context.has_spawn());
        assert_eq!(offline.context.next_spawn(), None);
        offline.context.shared.go_for_rare_spawns(true);
        assert!(offline.context.has_spawn());
        assert!(offline.context.next_spawn().is_some());
        assert!(!offline.context.has_spawn());
        offline.context.save_lucky_left_on(true);
        let saved = offline.context.shared.lock().state.saved();
        let reloaded = Saved::parse(&serde_json::to_string(&saved).expect("serializes"));
        let reloaded = State::new(FEATURES, &reloaded.expect("parses")).rare_spawns;
        assert!(reloaded.hunt && reloaded.left_on);
        assert!(
            !LUCKY_RARITIES
                .iter()
                .any(|rarity| reloaded.uses_lucky_on(rarity))
        );
    }

    #[test]
    fn a_lucky_snipe_is_only_for_the_rarities_offered_and_an_older_file_has_none() {
        let older = loaded(r#"{"rare_spawns":{"hunt":true,"lucky":true}}"#).rare_spawns;
        assert!(older.hunt);
        assert!(
            !LUCKY_RARITIES
                .iter()
                .any(|rarity| older.uses_lucky_on(rarity))
        );
        let edited = loaded(r#"{"rare_spawns":{"luckyFor":["DIVINE","INFINITE"]}}"#).rare_spawns;
        assert!(!edited.uses_lucky_on("DIVINE") && edited.uses_lucky_on("INFINITE"));
        assert!(!edited.uses_lucky_on("ASCENDED"));
        let offline = offline(&[]);
        offline.context.shared.use_lucky_snipe("DIVINE", true);
        offline.context.shared.use_lucky_snipe("ASCENDED", true);
        assert!(!offline.context.rare_spawns().uses_lucky_on("DIVINE"));
        assert!(offline.context.rare_spawns().uses_lucky_on("ASCENDED"));
        offline.context.shared.use_lucky_snipe("ASCENDED", false);
        assert!(!offline.context.rare_spawns().uses_lucky_on("ASCENDED"));
    }

    fn ready_again(shared: &Shared, newer: &str) {
        shared.update_failed("");
        shared.update_ready(newer.to_owned());
    }

    fn update_state(shared: &Shared) -> UpdateState {
        shared.lock().state.snapshot().update
    }

    #[test]
    fn an_unknown_overlay_size_falls_back_to_medium_and_keeps_every_other_setting() {
        let state = loaded(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"},"size":"huge"}"#);
        assert_eq!(state.slots[0].hotkey, Hotkey::F7);
        assert_eq!(state.saved().choices["farm"], "Jungle");
        assert_eq!(state.size, Size::Medium);
    }

    #[test]
    fn a_version_that_failed_to_install_waits_for_retry_until_a_newer_one_arrives() {
        let shared = shared(FEATURES);
        shared.update_ready("0.2.0".to_owned());
        assert!(shared.begin_update());
        shared.update_failed("Access is denied. (os error 5)");
        shared.update_ready("0.2.0".to_owned());
        let failed = UpdateState::Failed {
            version: "0.2.0".to_owned(),
            reason: "Windows or your antivirus blocked the update".to_owned(),
        };
        assert_eq!(
            update_state(&shared),
            failed,
            "the next check found it again"
        );
        assert!(!shared.begin_update(), "it never installs itself again");
        shared.update_ready("0.3.0".to_owned());
        assert_eq!(
            update_state(&shared),
            UpdateState::Ready {
                version: "0.3.0".to_owned()
            }
        );
        assert!(
            shared.begin_update(),
            "a newer version installs when unused"
        );
    }

    #[test]
    fn an_update_never_starts_with_a_menu_open_and_nothing_opens_while_installing() {
        let shared = shared(FEATURES);
        shared.update_ready("0.2.0".to_owned());
        shared.show(Some(Menu::Targets));
        shared.install_update();
        assert!(!shared.begin_update(), "the zone grid is open");
        shared.show(None);
        assert!(
            !shared.begin_update(),
            "a press made with the grid open is dropped"
        );

        shared.install_update();
        shared.show(Some(Menu::Settings));
        shared.show(None);
        assert!(!shared.begin_update(), "settings opened after the press");

        shared.install_update();
        assert!(shared.begin_update());
        shared.show(Some(Menu::Settings));
        shared.show(Some(Menu::Targets));
        assert_eq!(shared.lock().state.menu, None);
    }

    #[test]
    fn an_update_waits_until_huss_is_unused_for_a_minute() {
        let shared = shared(FEATURES);
        shared.update_ready("0.2.0".to_owned());
        assert!(shared.begin_update(), "nobody used Huss yet");
        ready_again(&shared, "0.3.0");

        shared.toggle("farm");
        assert!(!shared.begin_update(), "a feature is on");
        shared.toggle("farm");
        assert!(!shared.begin_update(), "a feature was on a moment ago");
        let later = Instant::now() + UNUSED_BEFORE_UPDATE;
        assert!(shared.update(|state| state.begin_update(later)));
        ready_again(&shared, "0.4.0");

        shared.show(Some(Menu::Settings));
        assert!(!shared.update(|state| state.begin_update(later)));
        shared.show(None);

        shared.update(|state| state.finish(FIRST, Some(failed("capture failed"))));
        let much_later = Instant::now() + UNUSED_BEFORE_UPDATE;
        assert!(
            !shared.update(|state| state.begin_update(much_later)),
            "the card shows an error"
        );
    }

    #[test]
    fn no_feature_starts_while_an_update_installs() {
        let shared = shared(FEATURES);
        shared.update(|state| state.roblox = RobloxState::Focused);
        shared.update_ready("0.2.0".to_owned());
        assert!(shared.begin_update());
        shared.toggle("farm");
        assert_eq!(shared.update(State::claim), None);
        shared.update_failed("");
        assert_eq!(shared.update(State::claim), Some(FIRST));
    }

    #[test]
    fn an_update_downloads_then_waits_ready_and_a_failed_install_waits_for_retry() {
        let shared = shared(FEATURES);
        assert_eq!(update_state(&shared), UpdateState::None);
        assert!(!shared.begin_update(), "nothing to install");
        shared.update_downloading(None);
        shared.update_downloading(Some(42));
        assert_eq!(
            update_state(&shared),
            UpdateState::Downloading { percent: Some(42) }
        );
        shared.no_update_download();
        assert_eq!(
            update_state(&shared),
            UpdateState::None,
            "offline is silent"
        );

        shared.update_ready("0.2.0".to_owned());
        shared.update_downloading(Some(10));
        let ready = UpdateState::Ready {
            version: "0.2.0".to_owned(),
        };
        assert_eq!(
            update_state(&shared),
            ready,
            "a later check keeps the ready update"
        );
        shared.no_update_download();
        assert_eq!(update_state(&shared), ready);

        assert!(shared.begin_update());
        assert_eq!(
            update_state(&shared),
            UpdateState::Installing {
                version: "0.2.0".to_owned()
            }
        );
        shared.update_failed("Access is denied. (os error 5)");
        assert_eq!(
            update_state(&shared),
            UpdateState::Failed {
                version: "0.2.0".to_owned(),
                reason: "Windows or your antivirus blocked the update".to_owned(),
            }
        );
        assert!(
            !shared.begin_update(),
            "a failed install never retries by itself"
        );
        shared.install_update();
        assert!(shared.begin_update(), "Retry update installs again");
        shared.update_failed(
            r#"Das System kann den angegebenen Pfad nicht finden. (os error 3) at path "C:\\Users\\Player""#,
        );
        assert_eq!(
            update_state(&shared),
            UpdateState::Failed {
                version: "0.2.0".to_owned(),
                reason: "Couldn't start the installer (error 3)".to_owned(),
            },
            "the card shows why the retry failed"
        );
    }

    #[test]
    fn restart_to_update_skips_the_unused_minute_but_never_interrupts_a_feature() {
        let shared = shared(FEATURES);
        shared.update_ready("0.2.0".to_owned());
        shared.show(Some(Menu::Settings));
        shared.show(None);
        assert!(!shared.begin_update(), "Huss was used a moment ago");
        shared.install_update();
        assert!(shared.begin_update(), "the button skips the unused minute");

        let shared = self::shared(FEATURES);
        shared.update_ready("0.2.0".to_owned());
        shared.toggle("farm");
        shared.install_update();
        assert!(!shared.begin_update());
        shared.toggle("farm");
        assert!(
            !shared.begin_update(),
            "a press while a feature was on is forgotten"
        );
    }

    #[test]
    fn a_feature_that_fails_after_being_picked_is_not_started() {
        let mut state = State::new(FEATURES, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        state.running = Some(FIRST);
        state.finish(FIRST, Some(failed("capture failed")));
        assert_eq!(state.claim(), None);
    }

    fn hotkeys_from(text: &str) -> Vec<Hotkey> {
        let saved = Saved::parse(text).expect("parses");
        let state = State::new(ALL, &saved);
        state.slots.iter().map(|slot| slot.hotkey).collect()
    }

    #[test]
    fn a_settings_file_from_before_the_new_keys_gets_them_and_says_so_until_settings_close() {
        for text in [
            r#"{"hotkeys":{"auto-train":119,"mystery-farm":118}}"#,
            r#"{"hotkeys":{"auto-train":116,"auto-catch":120}}"#,
        ] {
            assert_eq!(hotkeys_from(text)[..2], [Hotkey::F6, Hotkey::F7], "{text}");
            let saved = Saved::parse(text).expect("parses");
            let mut state = State::new(ALL, &saved);
            assert!(state.snapshot().are_hotkeys_reset);
            let stored = serde_json::to_string(&state.saved()).expect("serializes");
            let again = State::new(ALL, &Saved::parse(&stored).expect("parses"));
            assert!(again.snapshot().are_hotkeys_reset);
            state.show(Some(Menu::Settings));
            assert!(state.snapshot().are_hotkeys_reset);
            state.show(None);
            assert!(!state.snapshot().are_hotkeys_reset);
        }
        for text in [
            "{}",
            r#"{"hotkeys":{"auto-train":116},"has_ordered_hotkeys":true}"#,
        ] {
            let saved = Saved::parse(text).expect("parses");
            assert!(!saved.are_hotkeys_reset, "{text}");
        }
    }

    #[test]
    fn the_old_default_keys_stay_when_picked_after_the_move() {
        let mut state = State::new(ALL, &Saved::default());
        state.slots[0].hotkey = Hotkey::F8;
        state.slots[1].hotkey = Hotkey::F7;
        state.slots[2].hotkey = Hotkey::F6;
        let text = serde_json::to_string(&state.saved()).expect("serializes");
        assert_eq!(hotkeys_from(&text)[..2], [Hotkey::F8, Hotkey::F7]);
    }

    #[test]
    fn a_settings_file_with_the_ended_event_features_keeps_every_other_choice() {
        let saved = Saved::parse(
            r#"{"hotkeys":{"auto-train":119,"auto-catch":{"modifiers":{"ctrl":true},"key":77},"present-farm":116},"has_ordered_hotkeys":true,"choices":{"mystery-farm":"Snow"},"targets":{"auto-catch":"peppermint-farm"},"equip_every":10}"#,
        )
        .expect("parses");
        let state = State::new(ALL, &saved);
        let auto_catch = state.feature("auto-catch").expect("Auto catch");
        assert_eq!(state.slots[0].hotkey, Hotkey::F8);
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let ctrl_m = Hotkey::new(ctrl, 77).expect("a hotkey");
        assert_eq!(state.slots[auto_catch].hotkey, ctrl_m);
        assert_eq!(state.slots[auto_catch].target, 0);
        let stored = state.saved();
        assert_eq!(stored.choices["mystery-farm"], "Snow");
        assert_eq!(stored.equip_every, 10);
        assert!(!stored.hotkeys.contains_key("present-farm"));
        assert_eq!(stored.targets["auto-catch"], "mystery-farm");
        assert!(!state.snapshot().are_hotkeys_reset);
    }

    #[test]
    fn a_roblox_shortcut_on_a_hotkeys_key_does_not_toggle_the_feature() {
        let shortcut = |ctrl, shift, vk| {
            let modifiers = Modifiers {
                ctrl,
                shift,
                ..Modifiers::NONE
            };
            Hotkey::new(modifiers, vk).expect("a hotkey")
        };
        let mut state = State::new(FEATURES, &Saved::default());
        for (key, pressed, toggles) in [
            (Hotkey::F6, shortcut(true, false, 117), false),
            (Hotkey::F7, shortcut(true, true, 118), false),
            (Hotkey::F10, shortcut(false, true, 121), false),
            (Hotkey::F7, shortcut(false, true, 118), true),
        ] {
            state.slots[0].hotkey = key;
            state.slots[0].enabled = false;
            state.press(pressed);
            assert_eq!(state.slots[0].enabled, toggles, "{}", pressed.name());
        }
    }

    #[test]
    fn picking_a_key_roblox_uses_is_flagged() {
        let mut state = State::new(FEATURES, &Saved::default());
        for key in [Hotkey::F9, Hotkey::F10] {
            state.show(Some(Menu::Settings));
            state.bind("farm");
            state.press(key);
            assert!(state.slots[0].taken, "{}", key.name());
        }
    }

    #[test]
    fn a_saved_hotkey_that_clashes_with_another_feature_is_flagged() {
        const TWO: &[Feature] = &[
            FARM,
            Feature {
                id: "train",
                hotkey: Hotkey::F8,
                ..FARM
            },
        ];
        let saved = Saved {
            hotkeys: BTreeMap::from([("farm".to_owned(), Hotkey::F8)]),
            ..Saved::default()
        };
        let snapshot = State::new(TWO, &saved).snapshot();
        assert!(snapshot.features.iter().all(|feature| feature.hotkey_taken));
    }

    fn stats_at(state: &State, now: Instant) -> Option<StatsSnapshot> {
        state.snapshot_at(now).features[0].stats.clone()
    }

    #[test]
    fn a_feature_shows_no_stats_until_it_first_runs() {
        let mut state = State::new(FEATURES, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        assert_eq!(stats_at(&state, Instant::now()), None);
        state.claim();
        state.finish(FIRST, Some(failed("capture failed")));
        let shown = stats_at(&state, Instant::now()).expect("stats after a failed run");
        assert_eq!((shown.label, shown.count, shown.tries), ("Caught", 0, None));
    }

    #[test]
    fn run_time_counts_only_while_the_feature_runs() {
        let mut state = State::new(FEATURES, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        state.claim();
        let started = Instant::now();
        let run_seconds = |state: &State, now| stats_at(state, now).map(|stats| stats.run_seconds);
        assert_eq!(
            run_seconds(&state, started + Duration::from_secs(90)),
            Some(90)
        );
        state.finish(FIRST, None);
        let stopped = run_seconds(&state, Instant::now()).expect("a run time");
        assert!(stopped < 5, "{stopped}s");
        assert_eq!(
            run_seconds(&state, Instant::now() + Duration::from_hours(2)),
            Some(stopped)
        );
        state.claim();
        assert!(
            run_seconds(&state, Instant::now() + Duration::from_secs(60))
                .is_some_and(|seconds| seconds >= stopped + 60)
        );
    }

    #[test]
    fn turning_a_feature_on_again_starts_its_stats_at_zero_but_a_pause_keeps_them() {
        let mut state = State::new(FEATURES, &Saved::default());
        state.roblox = RobloxState::Focused;
        let shown = |state: &State, now| {
            let card = stats_at(state, now).expect("stats");
            (card.count, card.run_seconds)
        };
        let later = |state: &mut State| {
            let run_time = state.slots[0].targets[0].run_time.as_mut();
            run_time.expect("a run time").total += Duration::from_secs(90);
        };
        state.toggle(0);
        state.claim();
        state.slots[0].targets[0].count = 7;
        state.slots[0].targets[0].tries = 9;
        later(&mut state);
        state.finish(FIRST, None);
        state.claim();
        assert_eq!(shown(&state, Instant::now()), (7, 90), "after a pause");

        state.toggle(0);
        state.finish(FIRST, None);
        assert_eq!(shown(&state, Instant::now()), (7, 90), "after turning off");

        state.toggle(0);
        assert_eq!(shown(&state, Instant::now()), (0, 0), "after turning on");
        assert_eq!(state.slots[0].targets[0].tries, 0);

        state.claim();
        later(&mut state);
        state.toggle(0);
        state.toggle(0);
        let now = Instant::now();
        assert_eq!(shown(&state, now), (0, 0), "while the last run still ends");
        assert_eq!(shown(&state, now + Duration::from_secs(5)), (0, 5));
    }

    #[test]
    fn a_feature_counts_its_finds_and_tries() {
        const SNIPES: &[Feature] = &[Feature {
            targets: &[Target {
                stats: Stats {
                    label: "Mysteries",
                    tries: Some(Unit {
                        one: "snipe",
                        other: "snipes",
                    }),
                },
                run: |context| {
                    for _ in 0..3 {
                        context.record_try();
                    }
                    context.record();
                    Ok(())
                },
                ..CATCH
            }],
            ..FARM
        }];
        let shared = run_to_end(SNIPES);
        let stats = shared.lock().state.snapshot().features[0]
            .stats
            .clone()
            .expect("stats after a run");
        assert_eq!((stats.label, stats.count), ("Mysteries", 1));
        assert_eq!(stats.tries.map(|tries| tries.count), Some(3));
    }

    #[test]
    fn a_settings_file_from_before_overlay_sizes_keeps_its_keys_and_zone() {
        let saved: Saved = serde_json::from_str(
            r#"{"hotkeys":{"farm":{"modifiers":{"ctrl":true},"key":77}},"choices":{"farm":"Jungle"}}"#,
        )
        .expect("parses");
        assert_eq!(saved.size, Size::Medium);
        assert_eq!(
            saved.choices.get("farm").map(String::as_str),
            Some("Jungle")
        );
        assert_eq!(saved.hotkeys.len(), 1);
    }

    #[test]
    fn the_overlay_size_is_saved_and_loaded() {
        let directory = Reports::new("size");
        let path = directory.0.join("settings.json");
        let mut shared = Arc::into_inner(shared(FEATURES)).expect("one owner");
        shared.settings_path = path.clone();
        shared.resize(Size::Large);
        let loaded = Saved::load(&path);
        assert_eq!(loaded.size, Size::Large);
        let state = State::new(FEATURES, &loaded);
        assert_eq!(state.snapshot().settings.size, Size::Large);
    }

    #[test]
    fn the_watcher_status_reaches_the_card() {
        let shared = shared(FEATURES);
        assert_eq!(shared.lock().state.snapshot().watch, None);
        for (status, watch) in [
            (huss_notifier::Status::Watching, Watch::Watching),
            (huss_notifier::Status::RobloxClosed, Watch::RobloxClosed),
            (huss_notifier::Status::CantWatch, Watch::CantWatch),
        ] {
            shared.update(|state| state.watch = Some(status.into()));
            assert_eq!(
                shared.latest().and_then(|snapshot| snapshot.watch),
                Some(watch)
            );
        }
    }

    #[test]
    fn the_online_count_reaches_the_card_and_clears_when_unknown() {
        let shared = shared(FEATURES);
        for online in [Some(128), None] {
            shared.update(|state| state.online = online);
            assert_eq!(
                shared.latest().map(|snapshot| snapshot.online),
                Some(online)
            );
        }
    }

    #[test]
    fn a_feature_waits_while_its_own_zone_picker_is_open_and_picking_a_zone_closes_it() {
        const ZONED: &[Feature] = &[Feature {
            targets: &[
                Target {
                    choices: &["Farm", "Snow"],
                    ..CATCH
                },
                CATCH,
            ],
            ..FARM
        }];
        let mut state = State::new(ZONED, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.show(Some(Menu::Targets));
        state.toggle(0);
        assert_eq!(state.claim(), None);
        assert_eq!(state.feature_state(0), FeatureState::Paused);
        state.choose("farm", 1);
        assert_eq!(state.menu, None);
        assert_eq!(state.snapshot().features[0].targets[0].choice, 1);
        assert_eq!(state.claim(), Some(FIRST));
    }

    #[test]
    fn the_list_of_one_feature_holds_no_other_feature_back() {
        for menu in [Menu::Targets, Menu::Next] {
            let mut state = State::new(FEATURES, &Saved::default());
            state.roblox = RobloxState::Focused;
            state.show(Some(menu));
            state.toggle(0);
            assert_eq!(state.claim(), Some(FIRST));
            assert_eq!(state.menu, None);
            assert!(!state.should_stop(state.pick()));
        }
    }

    #[test]
    fn a_finished_feature_turns_itself_off_and_the_next_one_on() {
        const NEXT: Feature = Feature {
            id: "next",
            hotkey: Hotkey::F8,
            ..FARM
        };
        const NEXT_RUN: Run = Run {
            feature: 1,
            target: 0,
        };
        let on = |state: &State| [state.slots[0].enabled, state.slots[1].enabled];
        let mut state = State::new(&[FARM, NEXT], &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        assert_eq!(state.claim(), Some(FIRST));
        state.hand_on(0, Some("next"));
        state.finish(FIRST, None);
        assert_eq!(on(&state), [false, true]);
        assert_eq!(state.slots[0].ending, None);
        assert_eq!(state.claim(), Some(NEXT_RUN));
        // One that is on already stays on.
        state.toggle(0);
        state.hand_on(0, Some("next"));
        assert_eq!(on(&state), [false, true]);
        state.hand_on(1, None);
        assert_eq!(on(&state), [false, false]);
    }

    #[test]
    fn toggling_a_failed_feature_clears_its_error() {
        let mut state = State::new(FEATURES, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        state.finish(FIRST, Some(failed("catch screen never appeared")));
        assert_eq!(
            state.snapshot().features[0].ending,
            Some(failed("catch screen never appeared"))
        );
        state.toggle(0);
        let feature = &state.snapshot().features[0];
        assert_eq!(feature.state, FeatureState::Running);
        assert_eq!(feature.ending, None);
    }

    const SHOT: Target = Target {
        run: |context| {
            context.grab()?;
            context.record();
            context.click((0, 0))
        },
        ..CATCH
    };

    const SHOOT: Feature = Feature {
        targets: &[SHOT],
        ..FARM
    };

    const SHOOTS: &[Feature] = &[SHOOT];

    const SHOOTS_THEN_TRAINS: &[Feature] = &[
        SHOOT,
        Feature {
            id: "train",
            hotkey: Hotkey::F8,
            targets: &[Target {
                id: "train",
                ..SHOT
            }],
            ..SHOOT
        },
    ];

    const DISCONNECTED: &str = "disconnected.png";
    const LOADING: &str = "loading.png";
    const WELCOME_BACK: &str = "welcome-back.png";
    const RANGE: &str = "range.jpg";
    const SERVER_LOST: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : Lost connection to the game server, please reconnect";
    const JOINED_ELSEWHERE: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : This game has been disconnected because you have joined a game from another device";
    const POSSIBLY_ELSEWHERE: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : Disconnected from game, possibly due to game joined from another device";
    const ANOTHER_DEVICE: &str =
        "You joined from another device. Click Reconnect in Roblox to play here.";

    pub(crate) enum Cue {
        Show(&'static str),
        ShowUntil(Key, &'static str),
        Read(&'static [Read]),
        Toggle(usize),
        Blur,
    }

    struct Script {
        handle: isize,
        integrity: Option<u32>,
        cues: Mutex<VecDeque<Cue>>,
        blurred: AtomicBool,
        toggles: Mutex<Vec<usize>>,
        shown: Mutex<&'static str>,
        clicks: Mutex<Vec<&'static str>>,
        keys: Mutex<Vec<(Key, &'static str)>>,
        log: Mutex<String>,
    }

    fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl Script {
        fn new(handle: isize, cues: impl IntoIterator<Item = Cue>) -> Arc<Self> {
            Self::with_integrity(handle, None, cues)
        }

        fn with_integrity(
            handle: isize,
            integrity: Option<u32>,
            cues: impl IntoIterator<Item = Cue>,
        ) -> Arc<Self> {
            Arc::new(Self {
                handle,
                integrity,
                cues: Mutex::new(cues.into_iter().collect()),
                blurred: AtomicBool::new(false),
                toggles: Mutex::new(Vec::new()),
                shown: Mutex::new(""),
                clicks: Mutex::new(Vec::new()),
                keys: Mutex::new(Vec::new()),
                log: Mutex::new(SERVER_LOST.to_owned()),
            })
        }

        fn follow_cues(&self) {
            loop {
                let cue = {
                    let mut cues = hold(&self.cues);
                    match cues.front() {
                        None | Some(Cue::Show(_)) => return,
                        Some(&Cue::ShowUntil(key, _)) if !self.has_pressed(key) => return,
                        _ => cues.pop_front(),
                    }
                };
                match cue {
                    Some(Cue::Read(reads)) => scripted::reads(reads),
                    Some(Cue::Toggle(index)) => hold(&self.toggles).push(index),
                    Some(Cue::Blur) => self.blurred.store(true, Ordering::SeqCst),
                    Some(Cue::Show(_) | Cue::ShowUntil(..)) | None => {}
                }
            }
        }

        fn has_pressed(&self, key: Key) -> bool {
            hold(&self.keys).iter().any(|&(pressed, _)| pressed == key)
        }

        fn next_frame(&self) -> Option<&'static str> {
            self.follow_cues();
            let mut cues = hold(&self.cues);
            if let Some(&Cue::ShowUntil(_, name)) = cues.front() {
                return Some(name);
            }
            match cues.pop_front() {
                Some(Cue::Show(name)) => Some(name),
                _ => None,
            }
        }

        fn clicks(&self) -> Vec<&'static str> {
            hold(&self.clicks).clone()
        }

        fn cues_left(&self) -> usize {
            hold(&self.cues).len()
        }
    }

    impl Window for Arc<Script> {
        fn handle(&self) -> isize {
            self.handle
        }

        fn client(&self) -> wda_core::Result<Rect> {
            Err(wda_core::Error::new("a script has no client area"))
        }

        fn frames(&self) -> Box<dyn Frames> {
            Box::new(Arc::clone(self))
        }

        fn integrity(&self) -> Option<u32> {
            self.integrity
        }

        fn open_for(&self) -> Option<Duration> {
            Some(Duration::from_hours(1))
        }

        fn is_focused(&self) -> bool {
            !self.blurred.load(Ordering::SeqCst)
        }

        fn is_under_pointer(&self) -> wda_core::Result<bool> {
            Ok(true)
        }

        fn click_here(&self, context: &Context) -> Outcome {
            context.let_through(|| {
                hold(&self.clicks).push(*hold(&self.shown));
                Ok(())
            })
        }

        fn tap(&self, context: &Context, key: Key) -> Outcome {
            context.let_through(|| {
                hold(&self.keys).push((key, *hold(&self.shown)));
                Ok(())
            })
        }

        fn tap_with_shift(&self, context: &Context, key: Key) -> Outcome {
            self.tap(context, Key::Shift)?;
            self.tap(context, key)
        }

        fn click(&self, context: &Context, _: (i32, i32)) -> Outcome {
            context.let_through(|| {
                hold(&self.clicks).push(*hold(&self.shown));
                Ok(())
            })?;
            self.follow_cues();
            Ok(())
        }

        fn disconnect_reason(&self) -> Option<DisconnectReason> {
            disconnect::parse(&hold(&self.log))
        }
    }

    impl Frames for Arc<Script> {
        fn next(&mut self, _: Option<Instant>, _: &Cancel) -> wda_core::Result<Option<Seen>> {
            let Some(name) = self.next_frame() else {
                return Err(wda_core::Error::new("the script ran out of frames"));
            };
            *hold(&self.shown) = name;
            Ok(Some(Seen::new(huss_fixtures::load(name), Instant::now())))
        }

        fn stream_failure(&self) -> Option<String> {
            Some("a script has no stream".to_owned())
        }
    }

    pub(crate) struct Reports(PathBuf);

    impl Reports {
        fn new(test: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("huss-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&directory);
            Self(directory)
        }

        fn names(&self) -> Vec<String> {
            std::fs::read_dir(&self.0)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
                .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
                .collect()
        }

        pub(crate) fn wait_for(&self, count: usize) -> Vec<String> {
            let deadline = Instant::now() + Duration::from_secs(10);
            while self.names().len() < count && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            self.names()
        }
    }

    impl Drop for Reports {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) struct Offline {
        pub(crate) context: Context,
        script: Arc<Script>,
        pub(crate) reports: Reports,
    }

    impl Offline {
        pub(crate) fn status(&self) -> String {
            let inner = self.context.shared.lock();
            inner.state.slots[FIRST.feature].status.clone()
        }

        pub(crate) fn go_for_rare_spawns(&self, on: bool) {
            self.context.shared.go_for_rare_spawns(on);
        }

        pub(crate) fn clicks(&self) -> Vec<&'static str> {
            self.script.clicks()
        }

        pub(crate) fn keys(&self) -> Vec<(Key, &'static str)> {
            hold(&self.script.keys).clone()
        }

        pub(crate) fn use_lucky(&self) {
            self.context.shared.go_for_rare_spawns(true);
            self.context.shared.use_lucky_snipe("ASCENDED", true);
        }

        pub(crate) fn block_settings(&self) {
            std::fs::create_dir_all(&self.reports.0).expect("a folder");
            std::fs::write(self.reports.0.join("settings"), "").expect("a file in the way");
        }

        pub(crate) fn rejoin_every_hour(&self) {
            self.context.shared.choose_rejoin(1);
        }

        pub(crate) fn abort(&self) {
            self.context.signal.0.cancel();
        }

        pub(crate) fn is_reopening(&self) -> bool {
            is_reopening(&self.context.shared)
        }
    }

    pub(crate) fn offline(frames: &[&'static str]) -> Offline {
        playing(frames.iter().map(|&frame| Cue::Show(frame)), false)
    }

    pub(crate) fn playing(cues: impl IntoIterator<Item = Cue>, takes_input: bool) -> Offline {
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        let reports = Reports::new(&format!(
            "offline-{}",
            OPENED.fetch_add(1, Ordering::SeqCst)
        ));
        let script = Script::new(1, cues);
        script.blurred.store(!takes_input, Ordering::SeqCst);
        let shared = Shared {
            settings_path: reports.0.join("settings").join("settings.json"),
            ..Arc::into_inner(shared_in(FEATURES, reports.0.clone())).expect("one owner")
        };
        Offline {
            context: Context::new(
                Signal(Cancel::default()),
                Box::new(Arc::clone(&script)),
                Arc::new(shared),
                FIRST,
            ),
            script,
            reports,
        }
    }

    fn reconnecting(
        features: &'static [Feature],
        reports: &Reports,
        enabled: &[usize],
    ) -> Arc<Shared> {
        let shared = shared_in(features, reports.0.clone());
        shared.update(|state| {
            state.roblox = RobloxState::Focused;
            for &index in enabled {
                state.toggle(index);
            }
        });
        shared
    }

    fn drive(shared: &Arc<Shared>, script: &Arc<Script>) {
        for _ in 0..20 {
            if script.cues_left() == 0 {
                return;
            }
            script.blurred.store(false, Ordering::SeqCst);
            let Some(run) = shared.update(|state| {
                state.roblox = RobloxState::Focused;
                state.claim()
            }) else {
                return;
            };
            let features = shared.lock().state.features;
            let mut abort = Some(spawn(
                shared,
                Box::new(Arc::clone(script)),
                &features[run.feature].targets[run.target],
                run,
            ));
            let deadline = Instant::now() + Duration::from_secs(10);
            while shared.lock().state.running.is_some() {
                assert!(Instant::now() < deadline, "a worker never finished");
                let toggles = std::mem::take(&mut *hold(&script.toggles));
                let presence = if script.is_focused() {
                    RobloxState::Focused
                } else {
                    RobloxState::Unfocused
                };
                let stop = shared.update(|state| {
                    for index in toggles {
                        state.toggle(index);
                    }
                    state.roblox = presence;
                    state.should_stop(state.pick())
                });
                if stop {
                    drop(abort.take());
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
        panic!("the workers never ran out of cues");
    }

    fn counts(shared: &Shared) -> Vec<u32> {
        shared
            .lock()
            .state
            .slots
            .iter()
            .flat_map(|slot| &slot.targets)
            .map(|target| target.count)
            .collect()
    }

    fn endings(shared: &Shared) -> Vec<Option<Ending>> {
        shared
            .lock()
            .state
            .slots
            .iter()
            .map(|slot| slot.ending.clone())
            .collect()
    }

    pub(crate) fn card_and_reports_after(
        test: &str,
        run: fn(&Context) -> Outcome,
    ) -> (Option<Ending>, Vec<String>) {
        let reports = Reports::new(test);
        let targets = Box::leak(Box::new([Target { run, ..CATCH }]));
        let features = Box::leak(Box::new([Feature { targets, ..FARM }]));
        let shared = reconnecting(features, &reports, &[0]);
        let script = Script::new(1, [Cue::Show(RANGE)]);
        drive(&shared, &script);
        // The run saves its report after the card shows that it ended.
        while Arc::strong_count(&shared) > 1 {
            thread::sleep(Duration::from_millis(5));
        }
        let after = Context::new(
            Signal(Cancel::default()),
            Box::new(script),
            Arc::clone(&shared),
            FIRST,
        );
        after.save_report(Trigger::TurnedOff);
        let is_last = |name: &String| name.ends_with("-turned-off.zip");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !reports.names().iter().any(is_last) {
            assert!(Instant::now() < deadline, "the last report was never saved");
            thread::sleep(Duration::from_millis(20));
        }
        let mut saved = reports.names();
        saved.retain(|name| !is_last(name));
        (shared.lock().state.slots[0].ending.clone(), saved)
    }

    #[test]
    fn a_feature_sends_no_input_when_roblox_has_a_higher_integrity_level() {
        const BLOCKED: &str = "Windows is blocking Huss from controlling Roblox. Restart both.";
        let huss = integrity::level(std::process::id()).expect("this process's level");
        for (roblox, clicks, ending) in [
            (Some(huss + 1), vec![], Some(done(BLOCKED))),
            (Some(huss), vec![RANGE], None),
            (Some(huss - 1), vec![RANGE], None),
            (None, vec![RANGE], None),
        ] {
            let reports = Reports::new("integrity");
            let shared = reconnecting(SHOOTS, &reports, &[0]);
            let script = Script::with_integrity(1, roblox, [RANGE, RANGE].map(Cue::Show));
            drive(&shared, &script);
            assert_eq!(script.clicks(), clicks, "{roblox:?}");
            assert_eq!(endings(&shared), [ending], "{roblox:?}");
        }
    }

    fn is_reopening(shared: &Shared) -> bool {
        shared.lock().state.rejoin_asked
    }

    fn stop_when_reopening(shared: &Arc<Shared>, script: &Arc<Script>) {
        let (shared, script) = (Arc::clone(shared), Arc::clone(script));
        thread::spawn(move || {
            while !is_reopening(&shared) {
                thread::sleep(Duration::from_millis(5));
            }
            script.blurred.store(true, Ordering::SeqCst);
        });
    }

    #[test]
    fn a_lost_game_is_opened_again_without_a_click() {
        for (log, reopens, ending) in [
            (SERVER_LOST, true, None),
            (JOINED_ELSEWHERE, false, Some(done(ANOTHER_DEVICE))),
            (POSSIBLY_ELSEWHERE, false, Some(done(ANOTHER_DEVICE))),
        ] {
            let reports = Reports::new("reconnect-lost");
            let shared = reconnecting(SHOOTS, &reports, &[0]);
            let script = Script::new(1, [Cue::Show(DISCONNECTED)]);
            log.clone_into(&mut hold(&script.log));
            if reopens {
                stop_when_reopening(&shared, &script);
            }
            drive(&shared, &script);
            assert_eq!(is_reopening(&shared), reopens, "{log}");
            assert_eq!(endings(&shared), [ending], "{log}");
            assert_eq!(script.clicks(), Vec::<&str>::new(), "{log}");
        }
    }

    #[test]
    fn a_reopened_game_is_loaded_and_claimed_before_a_feature_shoots() {
        let reports = Reports::new("reconnect-claims");
        let shared = reconnecting(SHOOTS, &reports, &[0]);
        shared.lock().state.arriving = Some(1);
        let script = Script::new(
            1,
            [
                LOADING,
                LOADING,
                WELCOME_BACK,
                WELCOME_BACK,
                WELCOME_BACK,
                WELCOME_BACK,
                WELCOME_BACK,
                WELCOME_BACK,
                RANGE,
                RANGE,
            ]
            .map(Cue::Show),
        );
        drive(&shared, &script);
        assert_eq!(script.clicks(), [WELCOME_BACK, RANGE]);
        assert_eq!(counts(&shared), [1]);
        assert_eq!(shared.lock().state.arriving, None);
    }

    #[test]
    fn a_reopened_game_without_earnings_needs_no_click() {
        let reports = Reports::new("reconnect-nothing");
        let shared = reconnecting(SHOOTS, &reports, &[0]);
        shared.lock().state.arriving = Some(1);
        let frames = std::iter::once(LOADING).chain([RANGE; WELCOME_LOOKS + 3]);
        let script = Script::new(1, frames.map(Cue::Show));
        drive(&shared, &script);
        assert_eq!(script.clicks(), [RANGE]);
    }

    #[test]
    fn a_game_that_is_still_loading_is_waited_for_by_the_next_run() {
        let reports = Reports::new("reconnect-switch");
        let shared = reconnecting(SHOOTS_THEN_TRAINS, &reports, &[0]);
        shared.lock().state.arriving = Some(1);
        let script = Script::new(
            1,
            [
                Cue::Show(LOADING),
                Cue::Toggle(1),
                Cue::Show(LOADING),
                Cue::Show(LOADING),
            ]
            .into_iter()
            .chain([RANGE; WELCOME_LOOKS + 3].map(Cue::Show)),
        );
        drive(&shared, &script);
        assert_eq!(counts(&shared), [0, 1]);
    }

    #[test]
    fn the_card_says_what_to_do_and_the_report_keeps_the_details() {
        let error = |text: &str| wda_core::Error::new(text);
        for (halt, shown, detail) in [
            (
                Halt::Final(error("Press Q in the scope")),
                failed("Press Q in the scope"),
                Some("Press Q in the scope"),
            ),
            (
                Halt::Failed(error("Never saw the range")),
                failed("Never saw the range"),
                Some("Never saw the range"),
            ),
            (
                Halt::Unreadable(error("the window is gone")),
                failed("Couldn't read the screen"),
                Some("Couldn't read the screen: the window is gone"),
            ),
            (
                Halt::Unreadable(error("no OCR language from the user profile is installed")),
                done("Install an English language pack in Windows Settings"),
                None,
            ),
            (
                Halt::Crashed("index out of bounds".to_owned()),
                failed("Huss hit a bug"),
                Some("Huss hit a bug: index out of bounds"),
            ),
        ] {
            let stop = halt.stop().expect("an ending");
            assert_eq!(stop.ending, shown);
            assert_eq!(stop.failure.as_deref(), detail);
        }
    }

    #[test]
    fn ocr_a_failed_disconnect_check_stops_the_feature_without_input() {
        let reports = Reports::new("ocr-disconnect-check");
        let shared = reconnecting(SHOOTS, &reports, &[0]);
        let script = Script::new(1, [Cue::Read(&[Read::Fail]), Cue::Show(DISCONNECTED)]);
        drive(&shared, &script);
        assert_eq!(script.clicks(), Vec::<&str>::new());
        assert_eq!(counts(&shared), [0]);
        assert_eq!(endings(&shared), [Some(failed("Couldn't read the screen"))]);
        assert!(reports.wait_for(1)[0].ends_with("-farm-failed.zip"));
        assert_eq!(
            shared.update(|state| {
                state.toggle(0);
                state.claim()
            }),
            Some(FIRST)
        );
    }

    fn samples() -> Vec<Snapshot> {
        let version = || "1.2.3".to_owned();
        let updates = [
            UpdateState::None,
            UpdateState::Downloading { percent: None },
            UpdateState::Downloading { percent: Some(40) },
            UpdateState::Ready { version: version() },
            UpdateState::Installing { version: version() },
            UpdateState::Failed {
                version: version(),
                reason: "Windows or your antivirus blocked the update".to_owned(),
            },
        ];
        let roblox = [
            RobloxState::Missing,
            RobloxState::Reopening,
            RobloxState::Elsewhere,
            RobloxState::Unfocused,
            RobloxState::Focused,
        ];
        let states = [
            FeatureState::Off,
            FeatureState::On,
            FeatureState::Running,
            FeatureState::Paused,
        ];
        let ends = [None, Some(End::Failed), Some(End::Done)];
        let menus = [None, Some(Menu::Targets), Some(Menu::Settings)];
        let sizes = [Size::Small, Size::Medium, Size::Large];
        let watches = [
            None,
            Some(Watch::Watching),
            Some(Watch::RobloxClosed),
            Some(Watch::CantWatch),
        ];
        updates
            .into_iter()
            .enumerate()
            .map(|(index, update)| {
                let is_filled = index % 2 == 1;
                Snapshot {
                    roblox: roblox[index % roblox.len()],
                    features: vec![FeatureSnapshot {
                        id: "auto-catch",
                        name: "Auto catch",
                        hotkey: "F7".to_owned(),
                        state: states[index % states.len()],
                        stats: is_filled.then_some(StatsSnapshot {
                            label: "Mysteries",
                            count: 2,
                            tries: (index == 1).then_some(Tally {
                                count: 41,
                                unit: Unit {
                                    one: "snipe",
                                    other: "snipes",
                                },
                            }),
                            run_seconds: 4320,
                        }),
                        status: "Sniping in Snow".to_owned(),
                        ending: ends[index % ends.len()].map(|end| Ending {
                            end,
                            text: "Never hit an animal".to_owned(),
                        }),
                        hotkey_taken: is_filled,
                        target: 0,
                        targets: vec![TargetSnapshot {
                            id: "mystery-farm",
                            name: "Mystery",
                            goal: "Mystery animals",
                            choice_name: "Zone",
                            choices: &["Farm", "Forest"],
                            choice: 1,
                        }],
                    }],
                    settings: SettingsSnapshot {
                        open: menus[index % menus.len()],
                        binding: is_filled.then_some("auto-catch"),
                        size: sizes[index % sizes.len()],
                        equip: EverySnapshot::new(&EQUIP_EVERY, 1),
                        rejoin: EverySnapshot::new(&REJOIN_HOURS, 0),
                        rare_spawns: RareSpawns {
                            hunt: true,
                            lucky_for: vec!["ASCENDED".to_owned()],
                            left_on: is_filled,
                        },
                        lucky_rarities: &LUCKY_RARITIES,
                    },
                    watch: watches[index % watches.len()],
                    online: is_filled.then_some(128),
                    update,
                    are_hotkeys_reset: is_filled,
                }
            })
            .collect()
    }

    #[test]
    fn the_card_knows_every_field_the_snapshot_sends() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/overlay/src/snapshots.gen.ts"
        );
        let json = serde_json::to_string_pretty(&samples()).expect("serializes");
        let now = format!(
            "import type {{ Snapshot }} from \"./model\";\n\nexport const snapshots = {json} as const satisfies readonly Snapshot[];\n"
        );
        let before = std::fs::read_to_string(path).unwrap_or_default();
        if before.replace("\r\n", "\n") != now {
            std::fs::write(path, now).expect("writes the samples");
            panic!(
                "The snapshot changed. Update model.ts until `bun run typecheck` passes, then commit {path}"
            );
        }
    }
}
