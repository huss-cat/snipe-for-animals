use super::{Ending, RareSpawns};
use crate::features::Unit;
use serde::{Deserialize, Serialize};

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
    pub(super) id: &'static str,
    pub(super) name: &'static str,
    pub(super) goal: &'static str,
    pub(super) choice_name: &'static str,
    pub(super) choices: &'static [&'static str],
    pub(super) choice: usize,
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
    pub(super) open: Option<Menu>,
    pub(super) binding: Option<&'static str>,
    pub(super) size: Size,
    pub(super) equip: EverySnapshot,
    pub(super) rejoin: EverySnapshot,
    pub(super) rare_spawns: RareSpawns,
    pub(super) lucky_rarities: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EverySnapshot {
    pub(super) every: u32,
    pub(super) choice: usize,
    pub(super) choices: usize,
}

impl EverySnapshot {
    pub(super) fn new(options: &[u32], choice: usize) -> Self {
        Self {
            every: options[choice],
            choice,
            choices: options.len(),
        }
    }
}
