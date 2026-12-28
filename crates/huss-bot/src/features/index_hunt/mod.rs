use super::mystery_farm::farm;
use super::{Stats, Target, rare_spawns};
use crate::actions::hunt::{Hunter, Look, Wanted};
use crate::actions::{Entry, ZoneMap, failed};
use crate::controller::{Context, Outcome};
use crate::scope::animals::{named, rank};
use huss_notifier::animals::ANIMALS;
use huss_notifier::game::AREAS;
use list::{Goal, Shown, is_announced};
use std::collections::BTreeSet;

mod list;
pub(super) mod mystery;
mod window;

const SHOTS_WITHOUT_NEW: u32 = 8;
const ROUNDS: usize = 150;
const ALMOST_NEVER: usize = 11;
const LONG_SEARCHES: usize = 4;

struct Memory {
    zones: Option<ZoneMap>,
    done: BTreeSet<usize>,
    goal: Option<Goal>,
    shown: Option<Shown>,
    shots: u32,
    is_forced: bool,
    rare_catches: u32,
}

impl Memory {
    fn has_missed_a_catch(&self, context: &Context) -> bool {
        context.rare_catches() != self.rare_catches
    }

    fn caught(&mut self, context: &Context, name: Option<&'static str>) {
        self.shots += 1;
        let Some(goal) = &mut self.goal else {
            return;
        };
        if let Some(name) = name
            && let Some(place) = goal.need.iter().position(|&needed| needed == name)
        {
            goal.need.remove(place);
            context.record();
            self.shots = 0;
        }
        if self.shots >= SHOTS_WITHOUT_NEW {
            self.shots = 0;
            self.is_forced = true;
        }
        if name.is_none() || !goal.can_be_found() || self.is_forced {
            self.goal = None;
        }
    }
}

// A word can go missing, and WAR BOAR of this zone is then read as BOAR of another one.
fn full_name(read: &'static str, zone: usize) -> &'static str {
    let is_near = |area: &str| AREAS.iter().skip(zone).take(2).any(|near| *near == area);
    let mut alike = ANIMALS
        .iter()
        .filter(|animal| is_near(animal.area) && animal.name.ends_with(read));
    match (alike.next(), alike.next()) {
        (Some(animal), None) => animal.name,
        _ => read,
    }
}

fn name_catch(context: &Context) -> Outcome<Option<&'static str>> {
    if context.skip_to_catch_screen()? {
        let name = context.catch_name()?;
        context.respawn()?;
        return Ok(name);
    }
    context.respawn()?;
    Ok(context.read_banner()?.name())
}

// An Eternal can take very long to show up. Announced animals don't count, as waiting never finds them.
fn rounds_for(need: &[&'static str]) -> usize {
    let mut walking = need.iter().filter(|name| !is_announced(name));
    let is_rare = |name: &str| named(name).is_some_and(|animal| rank(animal) >= ALMOST_NEVER);
    if walking.any(|name| is_rare(name)) {
        ROUNDS * LONG_SEARCHES
    } else {
        ROUNDS
    }
}

fn hunt(context: &Context, goal: &Goal, zones: &mut ZoneMap) -> Outcome<Look> {
    let doing = format!(
        "Looking for {} in {}",
        goal.need.join(", "),
        AREAS[goal.zone]
    );
    let mut hunter = Hunter::new(context, doing.clone())?;
    let wanted = Wanted {
        worth: &|animal| goal.need.contains(&animal.name).then_some(1.0),
        zones: goal.zone.saturating_sub(1)..=goal.zone + 1,
    };
    for _ in 0..rounds_for(&goal.need) {
        context.reconnect_when_due()?;
        if context.has_spawn() {
            hunter.face_ahead()?;
            let caught = context.rare_catches();
            rare_spawns::catch_announced(context, Entry::Still)?;
            if context.rare_catches() != caught {
                return Ok(Look::Nothing);
            }
            context.zoom_to_area(goal.zone, zones)?;
            hunter = Hunter::new(context, doing.clone())?;
        }
        if hunter.look_around(&wanted)? == Look::Closed {
            return Ok(Look::Closed);
        }
    }
    Ok(Look::Nothing)
}

fn catch(context: &Context, memory: &mut Memory) -> Outcome<bool> {
    context.reconnect_when_due()?;
    context.equip_when_due()?;
    if memory.goal.is_none() {
        let is_forced = std::mem::take(&mut memory.is_forced);
        memory.goal = Some(list::claim_and_find_goal(
            context,
            &mut memory.done,
            &mut memory.shown,
            is_forced,
        )?);
        memory.rare_catches = context.rare_catches();
    }
    let Some(goal) = &memory.goal else {
        return Ok(true);
    };
    let entry = Context::entry_for(goal.zone, memory.zones.as_ref());
    super::enter_range(context, entry)?;
    if memory.has_missed_a_catch(context) {
        memory.goal = None;
        context.respawn()?;
        return Ok(true);
    }
    let zones = match &mut memory.zones {
        Some(zones) => zones,
        unknown => unknown.insert(context.map_zones()?),
    };
    if goal.zone > zones.deepest() {
        let next = AREAS[goal.zone];
        return failed(format!(
            "Your index is finished up to your range. The next zone is {next}"
        ));
    }
    context.zoom_to_area(goal.zone, zones)?;
    if hunt(context, goal, zones)? == Look::Nothing {
        memory.goal = None;
        memory.is_forced = true;
        context.respawn()?;
        return Ok(true);
    }
    if !context.has_hit()? {
        context.respawn()?;
        return Ok(false);
    }
    context.status("Reading what you caught");
    let name = name_catch(context)?.map(|name| full_name(name, goal.zone));
    memory.caught(context, name);
    context.record_try();
    context.caught();
    Ok(true)
}

fn run(context: &Context) -> Outcome {
    let mut memory = Memory {
        zones: None,
        done: BTreeSet::new(),
        goal: None,
        shown: None,
        shots: 0,
        is_forced: false,
        rare_catches: 0,
    };
    context.detector()?;
    context.respawn()?;
    farm(context, || catch(context, &mut memory))
}

pub const TARGET: Target = Target {
    id: "index-hunt",
    name: "Missing",
    goal: "Animals missing from your index",
    stats: Stats {
        label: "New in index",
        tries: Some(super::Unit {
            one: "snipe",
            other: "snipes",
        }),
    },
    choice_name: "",
    choices: &[],
    run,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::tests::offline;

    #[test]
    fn missing_reads_the_index_again_after_the_spawn_hunt_caught_something() {
        let offline = offline(&[]);
        let context = &offline.context;
        let memory = hunting(&[]);
        assert!(!memory.has_missed_a_catch(context));
        context.caught_rare();
        assert!(memory.has_missed_a_catch(context));
    }

    #[test]
    fn a_name_with_a_missing_word_is_the_animal_of_this_zone() {
        let zone = |name: &str| AREAS.iter().position(|area| *area == name).expect(name);
        assert_eq!(full_name("Boar", zone("Kingdom")), "War Boar");
        assert_eq!(full_name("Gorilla", zone("Robot City")), "Mecha Gorilla");
        assert_eq!(full_name("Boar", zone("Forest")), "Boar");
        assert_eq!(full_name("Fenrir", zone("Kingdom")), "Fenrir");
    }

    #[test]
    fn only_a_rare_animal_that_can_show_up_makes_the_search_long() {
        assert!(rounds_for(&["Blizzard Dragon"]) > ROUNDS);
        for need in [
            &["Frost Sabertooth"][..],
            &["Frost Sabertooth", "Frost Hydra"],
            &["Ice Wyrm"],
        ] {
            assert_eq!(rounds_for(need), ROUNDS, "{need:?}");
        }
    }

    #[test]
    fn a_rejoin_that_is_due_ends_the_search_for_a_rare_animal() {
        let mut searching = offline(&[]);
        searching.rejoin_every_hour();
        searching.abort();
        let goal = Goal {
            zone: AREAS.len() - 1,
            need: vec!["Frost Hydra"],
        };
        assert!(
            hunt(
                &searching.context,
                &goal,
                &mut ZoneMap::new(AREAS.len() - 1)
            )
            .is_err()
        );
        assert!(searching.is_reopening());
    }

    fn hunting(need: &[&'static str]) -> Memory {
        Memory {
            zones: None,
            done: BTreeSet::new(),
            goal: Some(Goal {
                zone: AREAS.len() - 1,
                need: need.to_vec(),
            }),
            shown: None,
            shots: 0,
            is_forced: false,
            rare_catches: 0,
        }
    }

    #[test]
    fn many_shots_without_anything_new_read_every_zone_again() {
        let offline = crate::controller::tests::offline(&[]);
        let mut memory = hunting(&["Frost Sabertooth", "Frost Hydra"]);
        for _ in 1..SHOTS_WITHOUT_NEW {
            memory.caught(&offline.context, Some("Frost Wolf"));
        }
        assert!(memory.goal.is_some() && !memory.is_forced);
        memory.caught(&offline.context, Some("Frost Wolf"));
        assert!(memory.goal.is_none() && memory.is_forced);
    }

    #[test]
    fn something_new_starts_the_count_of_shots_again() {
        let offline = crate::controller::tests::offline(&[]);
        let mut memory = hunting(&["Frost Sabertooth", "Glacier Rhino"]);
        for _ in 1..SHOTS_WITHOUT_NEW {
            memory.caught(&offline.context, Some("Frost Wolf"));
        }
        memory.caught(&offline.context, Some("Glacier Rhino"));
        memory.caught(&offline.context, Some("Frost Wolf"));
        assert!(memory.goal.is_some() && !memory.is_forced);
    }

    #[test]
    fn only_announced_animals_left_or_an_unread_name_look_in_the_index_again() {
        let offline = crate::controller::tests::offline(&[]);
        let mut memory = hunting(&["Frost Sabertooth", "Frost Hydra"]);
        memory.caught(&offline.context, Some("Frost Sabertooth"));
        assert!(memory.goal.is_none() && !memory.is_forced);
        let mut memory = hunting(&["Frost Sabertooth"]);
        memory.caught(&offline.context, None);
        assert!(memory.goal.is_none() && !memory.is_forced);
    }
}
