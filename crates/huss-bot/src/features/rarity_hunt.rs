use super::mystery_farm::farm;
use super::{Stats, Target, rare_spawns};
use crate::actions::hunt::{Hunter, Look, Wanted};
use crate::actions::{Entry, failed};
use crate::controller::{Context, Outcome};
use crate::scope::animals::{area, rank, rarity_name};
use huss_notifier::animals::{ANIMALS, Animal};
use huss_notifier::game::AREAS;

const ROUNDS: usize = 40;
const RARITY_CHOICES: [&str; RAREST_THAT_WALKS + 1] = [
    "Any",
    "Uncommon+",
    "Rare+",
    "Epic+",
    "Legendary+",
    "Mythic+",
    "Secret+",
    "Ancient+",
    "Divine+",
    "Ethereal+",
    "Cosmic+",
    "Eternal+",
];

// Only announced spawns are rarer, so waiting for one of those finds nothing.
const RAREST_THAT_WALKS: usize = 11;
const PICKY_ROUNDS: usize = 3;

fn best_in(zone: usize) -> usize {
    let animals = ANIMALS.iter().filter(|animal| area(animal) == zone);
    animals.map(rank).max().unwrap_or_default()
}

fn least_rank_in(round: usize, wanted: usize, best: usize) -> usize {
    if round < PICKY_ROUNDS {
        best.saturating_sub(1).max(wanted)
    } else {
        wanted
    }
}

fn worth(animal: &Animal, least: usize, zone: usize) -> Option<f64> {
    let rank = rank(animal);
    (rank >= least && area(animal) == zone).then(|| rank as f64 * 100.0 + animal.income.log10())
}

fn hunt(context: &Context, wanted: usize, zone: usize) -> Outcome<bool> {
    let best = best_in(zone).min(RAREST_THAT_WALKS);
    let doing = format!("Scanning {}", AREAS[zone]);
    let mut hunter = Hunter::new(context, doing.clone())?;
    for round in 0..ROUNDS {
        if context.has_spawn() {
            hunter.face_ahead()?;
            rare_spawns::catch_announced(context, Entry::ZoomingIn)?;
            context.zoom_to_area(zone)?;
            hunter = Hunter::new(context, doing.clone())?;
        }
        let least = least_rank_in(round, wanted, best);
        let wanted = Wanted {
            worth: &|animal| worth(animal, least, zone),
            zones: zone.saturating_sub(1)..=zone,
        };
        if hunter.look_around(&wanted)? == Look::Closed {
            return context.has_hit();
        }
    }
    Ok(false)
}

fn catch(context: &Context) -> Outcome<bool> {
    let wanted = context.choice();
    context.reconnect_when_due()?;
    context.equip_when_due()?;
    super::enter_range(context, Entry::ZoomingIn)?;
    let mut zone = context.range_end()?;
    if wanted > best_in(zone) {
        context.reaches(zone + 1)?;
        zone = context.range_end()?;
    }
    if wanted > best_in(zone) {
        let rarity = rarity_name(wanted);
        return failed(format!("{} has no {rarity} animals", AREAS[zone]));
    }
    context.zoom_to_area(zone)?;
    let has_hit = hunt(context, wanted, zone)?;
    if has_hit {
        context.record();
        context.caught();
    }
    context.respawn()?;
    Ok(true)
}

fn run(context: &Context) -> Outcome {
    context.detector()?;
    context.respawn()?;
    farm(context, || catch(context))
}

pub const TARGET: Target = Target {
    id: "rarity-hunt",
    name: "Rarity",
    goal: "Animals in your deepest zone",
    stats: Stats {
        label: "Animals",
        tries: None,
    },
    choice_name: "Minimum rarity",
    choices: &RARITY_CHOICES,
    run,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_does_not_wait_for_animals_that_only_come_announced() {
        assert_eq!(rarity_name(RAREST_THAT_WALKS), "Eternal");
        let any = 0;
        assert_eq!(
            rarity_name(least_rank_in(0, any, RAREST_THAT_WALKS)),
            "Cosmic"
        );
        assert_eq!(least_rank_in(PICKY_ROUNDS, any, RAREST_THAT_WALKS), any);
    }

    #[test]
    fn an_animal_of_the_zone_before_is_worth_nothing_whatever_its_rarity() {
        let subzero = AREAS.len() - 1;
        let before = ANIMALS.iter().filter(|animal| area(animal) == subzero - 1);
        for animal in before {
            assert_eq!(worth(animal, 0, subzero), None, "{}", animal.name);
        }
        let mut own = ANIMALS.iter().filter(|animal| area(animal) == subzero);
        assert!(own.all(|animal| worth(animal, 0, subzero).is_some()));
    }
}
