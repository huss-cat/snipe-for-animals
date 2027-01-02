use super::index_hunt::mystery::Mysteries;
use super::{Stats, Target, Unit};
use crate::actions::{Banner, done};
use crate::controller::{Context, Outcome};
use huss_notifier::animals::MYSTERIES;
use huss_notifier::game::AREAS;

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
    let entry = context.entry_for(next);
    super::enter_range_and(context, entry, |frame| banner.read(frame))?;
    if let Some(name) = banner.name().filter(|name| MYSTERIES.contains(name)) {
        context.record();
        if let Some(index) = &mut memory.index {
            index.caught(name);
        }
    }
    if let Some(&zone) = memory
        .index
        .as_ref()
        .and_then(|index| index.missing.first())
    {
        context.reaches(zone)?;
    }
    let end = context.range_end()?;
    let area = match &memory.index {
        Some(index) => missing_zone(index, end)?,
        None => context.choice(),
    };
    context.zoom_to_area(area)?;
    let doing = match &memory.index {
        Some(index) => {
            let sniping = format!(
                "Sniping in {} for the {} your index misses",
                AREAS[area], MYSTERIES[area]
            );
            match beyond(index, end) {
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

fn run(context: &Context) -> Outcome {
    let mut memory = Memory::default();
    context.detector()?;
    context.respawn()?;
    super::farm(context, || snipe(context, &mut memory))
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
    use crate::controller::testing::card_and_reports_after;
    use crate::controller::{End, Halt};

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
}
