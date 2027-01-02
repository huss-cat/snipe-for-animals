use crate::actions::Entry;
use crate::controller::{Context, Outcome};
use crate::hotkey::Hotkey;
use crate::recorder::Trigger;
use serde::Serialize;
use wda_core::{Error, Image};

mod animal_farm;
mod auto_train;
mod index_hunt;
mod mystery_farm;
pub(crate) mod rare_spawns;
mod rarity_hunt;

const ATTEMPTS: u32 = 3;
const NO_CATCH: &str = "Never hit an animal";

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
    pub targets: &'static [Target],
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

fn farm(context: &Context, mut snipe: impl FnMut() -> Outcome<bool>) -> Outcome {
    let mut misses = 0;
    loop {
        if snipe()? {
            misses = 0;
            continue;
        }
        misses += 1;
        if misses == ATTEMPTS || context.signal.is_aborted() {
            return Err(Error::new(NO_CATCH).into());
        }
        context.status(format!("{NO_CATCH}. Trying again"));
        context.save_report(Trigger::Retried {
            failure: NO_CATCH.to_owned(),
        });
    }
}

pub const ALL: &[Feature] = &[
    auto_train::FEATURE,
    Feature {
        id: "auto-catch",
        name: "Auto catch",
        hotkey: Hotkey::F7,
        targets: &[
            mystery_farm::TARGET,
            rarity_hunt::TARGET,
            index_hunt::TARGET,
        ],
    },
    animal_farm::FEATURE,
];

pub const EQUIP_EVERY: [u32; 11] = [0, 1, 2, 3, 5, 10, 15, 20, 25, 50, 100];

pub const REJOIN_HOURS: [u32; 6] = [0, 1, 2, 3, 4, 6];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Halt;
    use crate::controller::tests::offline;
    use crate::text::scripted::FAILURE;

    fn unreadable() -> Halt {
        Halt::Unreadable(wda_core::Error::new(FAILURE))
    }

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

    #[test]
    fn farming_stops_after_three_snipes_in_a_row_without_a_catch() {
        let farming = offline(&[]);
        let mut snipes = 0;
        let outcome = farm(&farming.context, || {
            farming.reports.wait_for(snipes);
            snipes += 1;
            if snipes > 3 {
                return Err(unreadable());
            }
            Ok(false)
        });
        assert!(matches!(outcome, Err(Halt::Failed(_))));
        assert_eq!(snipes, 3);
        let reports = farming.reports.wait_for(2);
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().all(|name| name.ends_with("-retried.zip")));
    }

    #[test]
    fn farming_counts_missed_snipes_from_the_last_completed_catch() {
        let farming = offline(&[]);
        let mut snipes = [false, false, true, false, false, true].into_iter();
        let outcome = farm(&farming.context, || snipes.next().ok_or_else(unreadable));
        assert!(matches!(outcome, Err(Halt::Unreadable(_))));
    }

    #[test]
    fn farming_never_retries_an_error() {
        let halts: [fn() -> Halt; 4] = [
            unreadable,
            || wda_core::Error::new("The catch screen stayed open").into(),
            || Halt::Aborted,
            || Halt::Disconnected,
        ];
        for halt in halts {
            let farming = offline(&[]);
            let mut snipes = 0;
            let outcome = farm(&farming.context, || {
                snipes += 1;
                Err(halt())
            });
            assert!(outcome.is_err());
            assert_eq!(snipes, 1);
        }
    }
}
