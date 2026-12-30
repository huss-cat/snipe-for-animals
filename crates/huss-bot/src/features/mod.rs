use crate::actions::Entry;
use crate::controller::{Context, Outcome};
use crate::hotkey::Hotkey;
use serde::Serialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use wda_core::Image;

mod animal_farm;
mod auto_train;
pub(crate) mod chest_farm;
mod index_hunt;
// Only its tests run so far. Nothing plays it yet, see docs/mine-farm.md.
#[cfg(test)]
mod mine_farm;
mod mystery_farm;
pub(crate) mod rare_spawns;
mod rarity_hunt;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Unit {
    pub one: &'static str,
    pub other: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stats {
    pub label: &'static str,
    pub tries: Option<Unit>,
}

pub struct Feature {
    pub id: &'static str,
    pub name: &'static str,
    pub hotkey: Hotkey,
    // When the event it belongs to is over, counted from 1970 in UTC. It is gone from then on.
    pub ends: Option<Duration>,
    // It looks for what a resting feature waits for, and then ends its run by itself.
    pub hands_over: bool,
    pub targets: &'static [Target],
}

impl Feature {
    pub fn is_over(&self) -> bool {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        self.ends
            .is_some_and(|ends| now.is_ok_and(|now| now >= ends))
    }
}

pub struct Target {
    pub id: &'static str,
    pub name: &'static str,
    pub goal: &'static str,
    pub stats: Stats,
    pub choice_name: &'static str,
    pub choices: &'static [&'static str],
    pub run: fn(&Context) -> Outcome,
}

fn enter_range(context: &Context, entry: Entry) -> Outcome {
    enter_range_and(context, entry, |_| Ok(()))
}

fn enter_range_and(
    context: &Context,
    entry: Entry,
    watch: impl FnMut(&Image) -> wda_core::Result<()>,
) -> Outcome {
    context.enter_range_as(entry, watch)?;
    rare_spawns::catch_announced(context, entry)
}

pub const ALL: &[Feature] = &[
    auto_train::FEATURE,
    Feature {
        id: "auto-catch",
        name: "Auto catch",
        hotkey: Hotkey::F7,
        ends: None,
        hands_over: false,
        targets: &[
            mystery_farm::TARGET,
            rarity_hunt::TARGET,
            index_hunt::TARGET,
        ],
    },
    animal_farm::FEATURE,
    chest_farm::FEATURE,
];

pub const EQUIP_EVERY: [u32; 11] = [0, 1, 2, 3, 5, 10, 15, 20, 25, 50, 100];

pub const REJOIN_HOURS: [u32; 6] = [0, 1, 2, 3, 4, 6];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_default_hotkey_opens_something_in_roblox() {
        for feature in ALL {
            assert!(!feature.hotkey.is_roblox_shortcut(), "{}", feature.id);
        }
    }

    #[test]
    fn feature_ids_and_default_hotkeys_are_unique() {
        for (index, feature) in ALL.iter().enumerate() {
            for earlier in &ALL[..index] {
                assert_ne!(earlier.id, feature.id);
                assert_ne!(
                    earlier.hotkey, feature.hotkey,
                    "{} and {}",
                    earlier.id, feature.id
                );
            }
        }
    }
}
