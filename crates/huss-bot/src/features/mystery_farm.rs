use super::index_hunt::mystery::Mysteries;
use super::{Stats, Target, Unit};
use crate::actions::{Banner, ZoneMap, done};
use crate::controller::{Context, Outcome};
use crate::recorder::Trigger;
use huss_notifier::animals::MYSTERIES;
use huss_notifier::game::AREAS;
use wda_core::Error;

const ATTEMPTS: u32 = 3;
const NO_CATCH: &str = "Never hit an animal";
const NOT_IN_INDEX: &str = "Not in index";
const CHOICES: [&str; AREAS.len() + 1] = {
    let mut choices = [NOT_IN_INDEX; AREAS.len() + 1];
    let mut zone = 0;
    while zone < AREAS.len() {
        choices[zone] = AREAS[zone];
        zone += 1;
    }
    choices
};
const CATCHES_BETWEEN_LOOKS: u32 = 10;

#[derive(Default)]
struct Memory {
    last: Option<Banner>,
    zones: Option<ZoneMap>,
    index: Option<Mysteries>,
    catches: u32,
}

fn missing_zone(index: &Mysteries, deepest: usize) -> Outcome<usize> {
    match index.missing.first() {
        None => done("Your Mystery index is finished"),
        Some(&zone) if zone <= deepest => Ok(zone),
        Some(_) => done(format!(
            "Every Mystery up to {} is in your index. Still missing beyond your range: {}",
            AREAS[deepest],
            beyond(index, deepest)
        )),
    }
}

fn beyond(index: &Mysteries, deepest: usize) -> String {
    let zones: Vec<&str> = index
        .missing
        .iter()
        .filter(|&&zone| zone > deepest)
        .map(|&zone| AREAS[zone])
        .collect();
    zones.join(", ")
}

fn snipe(context: &Context, memory: &mut Memory) -> Outcome<bool> {
    let is_filling = context.choice() == AREAS.len();
    context.reconnect_when_due()?;
    context.equip_when_due()?;
    if is_filling && (memory.index.is_none() || memory.catches >= CATCHES_BETWEEN_LOOKS) {
        memory.index = Some(Mysteries::read(context, memory.index.as_ref())?);
        memory.catches = 0;
    }
    let mut banner = memory.last.take().unwrap_or_default();
    let next = match &memory.index {
        Some(index) => index.missing.first().copied().unwrap_or_default(),
        None => context.choice(),
    };
    let entry = Context::entry_for(next, memory.zones.as_ref());
    super::enter_range_and(context, entry, |frame| banner.read(frame))?;
    if let Some(name) = banner.name().filter(|name| MYSTERIES.contains(name)) {
        context.record();
        if let Some(index) = &mut memory.index {
            index.caught(name);
        }
    }
    let zones = match &mut memory.zones {
        Some(zones) => zones,
        unknown => unknown.insert(context.map_zones()?),
    };
    let area = match &memory.index {
        Some(index) => missing_zone(index, zones.deepest())?,
        None => context.choice(),
    };
    context.zoom_to_area(area, zones)?;
    let doing = match &memory.index {
        Some(index) => {
            let sniping = format!(
                "Sniping in {} for the {} your index misses",
                AREAS[area], MYSTERIES[area]
            );
            match beyond(index, zones.deepest()) {
                beyond if beyond.is_empty() => sniping,
                beyond => format!("{sniping}. Beyond your range: {beyond}"),
            }
        }
        None => format!("Sniping in {}", AREAS[area]),
    };
    let has_hit = context.shoot_until_hit(area, false, doing)?.is_some();
    if has_hit {
        memory.catches += 1;
        context.record_try();
        context.caught();
    }
    context.respawn()?;
    if has_hit {
        memory.last = Some(context.read_banner()?);
    }
    Ok(has_hit)
}

pub(super) fn farm(context: &Context, mut snipe: impl FnMut() -> Outcome<bool>) -> Outcome {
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

fn run(context: &Context) -> Outcome {
    let mut memory = Memory::default();
    context.detector()?;
    context.respawn()?;
    farm(context, || snipe(context, &mut memory))
}

pub const TARGET: Target = Target {
    id: "mystery-farm",
    name: "Mystery",
    goal: "Mystery animals",
    stats: Stats {
        label: "Mysteries",
        tries: Some(Unit {
            one: "snipe",
            other: "snipes",
        }),
    },
    choice_name: "Zone",
    choices: &CHOICES,
    run,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::failed;
    use crate::controller::tests::{card_and_reports_after, offline};
    use crate::controller::{End, Halt};
    use crate::text::scripted::FAILURE;

    fn unreadable() -> Halt {
        Halt::Unreadable(wda_core::Error::new(FAILURE))
    }

    #[test]
    fn a_zone_saved_by_an_older_version_is_still_that_zone() {
        assert_eq!(CHOICES[..AREAS.len()], AREAS);
        assert_eq!(CHOICES[AREAS.len()], NOT_IN_INDEX);
    }

    #[test]
    fn the_first_mystery_missing_in_your_range_is_farmed() {
        let message = |outcome: Outcome<usize>| match outcome {
            Err(Halt::Done(message)) => message,
            _ => panic!("not done"),
        };
        let mut index = Mysteries {
            missing: vec![4, 15, 18],
            unlocked: Some((194, 175)),
        };
        assert_eq!(missing_zone(&index, 18).ok(), Some(4));
        index.caught("Genie");
        assert_eq!(missing_zone(&index, 16).ok(), Some(15));
        assert_eq!(beyond(&index, 16), "Subzero");
        assert_eq!(
            message(missing_zone(&index, 14)),
            "Every Mystery up to Robot City is in your index. Still missing beyond your range: \
             Kingdom, Subzero"
        );
        index.caught("Gargoyle");
        index.caught("Frost Giant King");
        assert_eq!(
            message(missing_zone(&index, 18)),
            "Your Mystery index is finished"
        );
    }

    #[test]
    fn a_finished_index_shows_on_the_card_without_a_report() {
        let (card, reports) = card_and_reports_after("finished", |_| {
            let index = Mysteries {
                missing: vec![],
                unlocked: None,
            };
            missing_zone(&index, 0).map(drop)
        });
        let card = card.expect("a message");
        assert_eq!(card.end, End::Done);
        assert_eq!(card.text, "Your Mystery index is finished");
        assert_eq!(reports, Vec::<String>::new());
    }

    #[test]
    fn a_feature_that_could_not_go_on_still_saves_a_report() {
        let (card, reports) = card_and_reports_after("broken", |_| failed("Never saw the range"));
        let card = card.expect("a message");
        assert_eq!(card.end, End::Failed);
        assert_eq!(card.text, "Never saw the range");
        assert_eq!(reports.len(), 1);
        assert!(reports[0].ends_with("-failed.zip"), "{reports:?}");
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
