use super::{
    Ending, EverySnapshot, FeatureSnapshot, FeatureState, Menu, RareSpawns, RobloxState, Saved,
    SettingsSnapshot, Size, Snapshot, StatsSnapshot, Tally, TargetSnapshot, UpdateState, Watch,
};
use crate::actions::LUCKY_RARITIES;
use crate::features::rare_spawns::Announced;
use crate::features::{EQUIP_EVERY, Feature, REJOIN_HOURS, Stats};
use crate::hotkey::Hotkey;
use std::mem;
use std::time::{Duration, Instant};

fn saved_choice(options: &[u32], saved: u32) -> usize {
    options
        .iter()
        .position(|&option| option == saved)
        .unwrap_or(0)
}

#[derive(Default)]
pub(super) struct Stopwatch {
    pub(super) total: Duration,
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

pub(super) struct Slot {
    pub(super) enabled: bool,
    pub(super) status: String,
    pub(super) ending: Option<Ending>,
    pub(super) hotkey: Hotkey,
    pub(super) taken: bool,
    pub(super) target: usize,
    pub(super) targets: Vec<TargetSlot>,
}

pub(super) struct TargetSlot {
    pub(super) count: u32,
    pub(super) tries: u32,
    pub(super) run_time: Option<Stopwatch>,
    pub(super) choice: usize,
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
pub(super) struct Run {
    pub(super) feature: usize,
    pub(super) target: usize,
}

pub(super) struct State {
    pub(super) features: &'static [Feature],
    pub(super) slots: Vec<Slot>,
    pub(super) roblox: RobloxState,
    pub(super) running: Option<Run>,
    pub(super) menu: Option<Menu>,
    binding: Option<usize>,
    pub(super) size: Size,
    equip: usize,
    rejoin: usize,
    pub(super) rejoin_asked: bool,
    pub(super) since_equip: u32,
    pub(super) watch: Option<Watch>,
    pub(super) online: Option<u32>,
    pub(super) arriving: Option<isize>,
    pub(super) last_used: Option<Instant>,
    update: UpdateState,
    pub(super) install_asked: bool,
    are_hotkeys_reset: bool,
    pub(super) rare_spawns: RareSpawns,
    pub(super) announced: Vec<Announced>,
}

pub(super) const UNUSED_BEFORE_UPDATE: Duration = Duration::from_secs(60);

impl State {
    pub(super) fn new(features: &'static [Feature], saved: &Saved) -> Self {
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

    pub(super) fn saved(&self) -> Saved {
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

    pub(super) fn feature(&self, id: &str) -> Option<usize> {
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

    pub(super) fn press(&mut self, hotkey: Hotkey) {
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

    pub(super) fn bind(&mut self, id: &str) {
        if self.menu == Some(Menu::Settings) {
            self.binding = self.feature(id);
        }
    }

    pub(super) fn aim(&mut self, id: &str, target: usize) {
        if let Some(index) = self.feature(id)
            && target < self.features[index].targets.len()
            && target != self.slots[index].target
        {
            self.slots[index].target = target;
            self.slots[index].ending = None;
        }
    }

    pub(super) fn choose(&mut self, id: &str, choice: usize) {
        if let Some((feature, target)) = self.target(id)
            && choice < self.features[feature].targets[target].choices.len()
        {
            self.slots[feature].targets[target].choice = choice;
            self.menu.take_if(|menu| *menu != Menu::Settings);
        }
    }

    pub(super) fn choose_equip(&mut self, choice: usize) {
        if choice < EQUIP_EVERY.len() {
            self.equip = choice;
        }
    }

    pub(super) fn choose_rejoin(&mut self, choice: usize) {
        if choice < REJOIN_HOURS.len() {
            self.rejoin = choice;
        }
    }

    pub(super) fn is_rejoin_due(&self, open_for: Duration) -> bool {
        let hours = REJOIN_HOURS[self.rejoin];
        hours > 0 && open_for >= Duration::from_hours(hours.into())
    }

    pub(super) fn is_equip_due(&self) -> bool {
        let every = EQUIP_EVERY[self.equip];
        every > 0 && self.since_equip >= every
    }

    pub(super) fn take_equip_due(&mut self) -> bool {
        let is_due = self.is_equip_due();
        if is_due {
            self.since_equip = 0;
        }
        is_due
    }

    pub(super) fn show(&mut self, menu: Option<Menu>) {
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

    pub(super) fn toggle(&mut self, index: usize) {
        let slot = &mut self.slots[index];
        slot.enabled = !slot.enabled;
        slot.ending = None;
        if slot.enabled {
            for progress in &mut slot.targets {
                progress.start_over(Instant::now());
            }
        }
    }

    pub(super) fn finish(&mut self, run: Run, ending: Option<Ending>) {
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

    pub(super) fn see(&mut self, roblox: RobloxState, window: Option<isize>) {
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

    pub(super) fn pick(&self) -> Option<usize> {
        if !self.focused() || matches!(self.update, UpdateState::Installing { .. }) {
            return None;
        }
        (0..self.features.len())
            .rev()
            .find(|&index| self.slots[index].enabled && !self.is_held_by_menu(index))
    }

    pub(super) fn claim(&mut self) -> Option<Run> {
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

    pub(super) fn in_use(&self) -> bool {
        self.running.is_some()
            || self.menu.is_some()
            || self
                .slots
                .iter()
                .any(|slot| slot.enabled || slot.ending.is_some())
    }

    pub(super) fn can_install(&self) -> bool {
        self.menu.is_none() && self.running.is_none() && self.slots.iter().all(|slot| !slot.enabled)
    }

    pub(super) fn downloading(&mut self, percent: Option<u8>) {
        if matches!(
            self.update,
            UpdateState::None | UpdateState::Downloading { .. }
        ) {
            self.update = UpdateState::Downloading { percent };
        }
    }

    pub(super) fn update_ready(&mut self, version: String) {
        match &self.update {
            UpdateState::Installing { .. } => {}
            UpdateState::Failed {
                version: failed, ..
            } if *failed == version => {}
            _ => self.update = UpdateState::Ready { version },
        }
    }

    pub(super) fn no_download(&mut self) {
        if matches!(self.update, UpdateState::Downloading { .. }) {
            self.update = UpdateState::None;
        }
    }

    pub(super) fn ask_install(&mut self) {
        self.install_asked = matches!(
            self.update,
            UpdateState::Ready { .. } | UpdateState::Failed { .. }
        ) && self.can_install();
    }

    pub(super) fn begin_update(&mut self, now: Instant) -> bool {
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

    pub(super) fn is_unused_for(&self, time: Duration, now: Instant) -> bool {
        !self.in_use()
            && self
                .last_used
                .is_none_or(|last| now.duration_since(last) >= time)
    }

    pub(super) fn install_failed(&mut self, reason: String) {
        if let UpdateState::Installing { version } = &self.update {
            self.update = UpdateState::Failed {
                version: version.clone(),
                reason,
            };
        }
    }

    pub(super) fn should_stop(&self, pick: Option<usize>) -> bool {
        self.running.is_some_and(|run| {
            let slot = &self.slots[run.feature];
            !self.focused()
                || self.menu.is_some()
                || !slot.enabled
                || slot.target != run.target
                || pick.is_some_and(|pick| pick > run.feature)
        })
    }

    pub(super) fn feature_state(&self, index: usize) -> FeatureState {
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

    pub(super) fn snapshot(&self) -> Snapshot {
        self.snapshot_at(Instant::now())
    }

    pub(super) fn snapshot_at(&self, now: Instant) -> Snapshot {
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
