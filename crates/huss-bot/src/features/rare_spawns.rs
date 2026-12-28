use crate::actions::hunt::{Hunter, Look, Wanted};
use crate::actions::{Entry, failed, zoom_level};
use crate::controller::{Context, Halt, Outcome};
use crate::recorder::Trigger;
use crate::scope::animals::{rank, rarity_name};
use crate::scope::label::RANKS;
use huss_input::{Key, hold};
use huss_notifier::animals::ANIMALS;
use huss_notifier::game::{AREAS, RARITIES};
use huss_notifier::spawns::Spawn;
use std::time::{Duration, Instant};
use wda_core::Image;

const GO_WITHIN: Duration = Duration::from_secs(90);
const SEARCH_FOR: Duration = Duration::from_mins(1);
const ZOOMED_OUT: f64 = 0.1;
const OUT_TIMEOUT: Duration = Duration::from_secs(4);

// The rarities Settings offers a Lucky Snipe for. Each comes only when the game announces it, so
// the word over it in the announced zone says that it is the announced animal.
pub const LUCKY_RARITIES: [&str; 2] = ["ASCENDED", "INFINITE"];

#[derive(Debug, Clone, PartialEq)]
pub struct Announced {
    rank: usize,
    animal: Option<&'static str>,
    zone: usize,
    at: Instant,
}

impl Announced {
    pub fn new(spawn: &Spawn, at: Instant) -> Option<Self> {
        let rank = RARITIES[..RANKS]
            .iter()
            .position(|rarity| rarity.eq_ignore_ascii_case(&spawn.rarity))?;
        let zone = AREAS.iter().position(|area| *area == spawn.zone)?;
        let animal = ANIMALS
            .iter()
            .map(|animal| animal.name)
            .find(|name| *name == spawn.animal);
        Some(Self {
            rank,
            animal,
            zone,
            at,
        })
    }

    fn name(&self) -> String {
        format!(
            "{} {}",
            rarity_name(self.rank),
            self.animal.unwrap_or("animal")
        )
    }

    fn label(&self) -> String {
        let rarity = rarity_name(self.rank);
        let article = if rarity.starts_with(['A', 'E', 'I', 'O', 'U']) {
            "an"
        } else {
            "a"
        };
        format!("{article} {rarity}")
    }
}

pub fn keep_fresh(announced: &mut Vec<Announced>) {
    announced.retain(|spawn| spawn.at.elapsed() < GO_WITHIN);
}

pub fn next(announced: &mut Vec<Announced>) -> Option<Announced> {
    keep_fresh(announced);
    let best =
        (0..announced.len()).max_by_key(|&index| (announced[index].rank, announced[index].at))?;
    Some(announced.remove(best))
}

fn hunt(context: &Context, hunter: &mut Hunter, spawn: &Announced) -> Outcome<Look> {
    let zone = spawn.zone;
    let wanted = Wanted {
        worth: &|animal| (rank(animal) == spawn.rank).then_some(1.0),
        zones: zone..=zone,
    };
    let deadline = Instant::now() + SEARCH_FOR;
    while Instant::now() < deadline {
        hunter.is_lucky = context.rare_spawns().uses_lucky_on(RARITIES[spawn.rank]);
        if context.with_lucky(|| hunter.look_around(&wanted))? == Look::Closed {
            return Ok(Look::Closed);
        }
    }
    Ok(Look::Nothing)
}

// The game shows a zone's name only when the scope enters it, so the feature that goes on needs to
// zoom in again to read where it is.
fn zoom_out(context: &Context) -> Outcome {
    let is_out = |frame: &Image| Ok(zoom_level(frame).is_some_and(|level| level <= ZOOMED_OUT));
    if !hold(context, Key::S, || context.wait_until(is_out, OUT_TIMEOUT))? {
        return failed("The scope never zoomed out");
    }
    context.wait_for_zoom_to_rest()?;
    Ok(())
}

fn go_for(context: &Context, spawn: &Announced, entry: Entry) -> Outcome {
    let (name, zone) = (spawn.name(), AREAS[spawn.zone]);
    context.status(format!("Going for the {name} in {zone}"));
    let mut zones = context.map_zones()?;
    let deepest = zones.deepest();
    if spawn.zone > deepest {
        let last = AREAS[deepest];
        let skipping =
            format!("Your range ends in {last} and doesn't reach {zone}. Skipping the {name}");
        context.status(skipping);
        return zoom_out(context);
    }
    context.zoom_to_area(spawn.zone, &mut zones)?;
    let doing = format!("Looking for {} in {zone}", spawn.label());
    let mut hunter = Hunter::new(context, doing)?;
    if hunt(context, &mut hunter, spawn)? == Look::Nothing {
        let rarity = rarity_name(spawn.rank);
        context.status(format!(
            "Saw no {rarity} in {zone} within a minute. Going on"
        ));
        hunter.face_ahead()?;
        return zoom_out(context);
    }
    let has_hit = context.has_hit()?;
    if has_hit {
        context.status(format!("Hit {} in {zone}", spawn.label()));
        context.caught();
        context.caught_rare();
    }
    context.respawn()?;
    context.enter_range_as(entry, |_| Ok(()))
}

pub fn catch_announced(context: &Context, entry: Entry) -> Outcome {
    while let Some(spawn) = context.next_spawn() {
        let error = match go_for(context, &spawn, entry) {
            Err(Halt::Failed(error)) => error,
            outcome => {
                outcome?;
                continue;
            }
        };
        let failure = format!("{error}. Going on");
        context.status(failure.clone());
        context.save_report(Trigger::Retried { failure });
        context.respawn()?;
        context.enter_range_as(entry, |_| Ok(()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::tests::offline;

    fn spawn(rarity: &str, animal: &str, zone: &str) -> Spawn {
        Spawn {
            rarity: rarity.to_owned(),
            animal: animal.to_owned(),
            zone: zone.to_owned(),
        }
    }

    fn zone(name: &str) -> usize {
        AREAS.iter().position(|area| *area == name).expect(name)
    }

    #[test]
    fn an_announcement_is_kept_only_with_a_rarity_and_zone_of_the_game() {
        let now = Instant::now();
        let shark = Announced::new(&spawn("Ascended", "Ice Shark", "Subzero"), now);
        assert_eq!(
            shark,
            Some(Announced {
                rank: 12,
                animal: Some("Ice Shark"),
                zone: zone("Subzero"),
                at: now,
            })
        );
        let unread = Announced::new(&spawn("Infinite", "Mamoth Tita", "Subzero"), now);
        assert_eq!(
            unread.map(|spawn| spawn.name()),
            Some("Infinite animal".to_owned())
        );
        assert_eq!(
            Announced::new(&spawn("Ascended", "Ice Shark", "Subzer"), now),
            None
        );
        assert_eq!(
            Announced::new(&spawn("Mystery", "Ice Shark", "Subzero"), now),
            None
        );
    }

    #[test]
    fn the_rarest_announcement_goes_first_and_one_older_than_90_seconds_never() {
        let now = Instant::now();
        let long_ago = now.checked_sub(GO_WITHIN).expect("a time before now");
        let at =
            |rarity: &str, at| Announced::new(&spawn(rarity, "", "Subzero"), at).expect(rarity);
        let mut announced = vec![
            at("Ascended", now),
            at("Infinite", now),
            at("Infinite", long_ago),
        ];
        assert_eq!(next(&mut announced).map(|spawn| spawn.rank), Some(13));
        assert_eq!(next(&mut announced).map(|spawn| spawn.rank), Some(12));
        assert_eq!(next(&mut announced), None);
    }

    #[test]
    fn a_scope_that_closes_while_looking_ends_the_search() {
        let offline = offline(&["plot.jpg"; 8]);
        let divine =
            Announced::new(&spawn("Divine", "", "Subzero"), Instant::now()).expect("Divine");
        let mut hunter = Hunter::new(&offline.context, "")
            .ok()
            .expect("a model Windows can run");
        let look = hunt(&offline.context, &mut hunter, &divine);
        assert!(matches!(look, Ok(Look::Closed)));
    }

    #[test]
    fn zooming_out_goes_on_only_once_the_slider_left_the_end() {
        let mut frames = vec!["loading.png"];
        frames.extend(["zoom-full.jpg"; 8]);
        let offline = offline(&frames);
        assert!(zoom_out(&offline.context).is_err());
    }

    #[test]
    fn a_divine_never_gets_a_lucky_snipe() {
        let offline = offline(&[]);
        offline.use_lucky();
        let divine = Announced::new(&spawn("Divine", "Kirin", "Sakura"), Instant::now());
        let rank = divine.expect("Divine").rank;
        assert!(!offline.context.rare_spawns().uses_lucky_on(RARITIES[rank]));
        assert!(offline.context.rare_spawns().uses_lucky_on("ASCENDED"));
    }

    #[test]
    fn a_label_says_which_rarity_it_looks_for() {
        let now = Instant::now();
        let label = |rarity: &str| {
            Announced::new(&spawn(rarity, "", "Farm"), now).map(|spawn| spawn.label())
        };
        assert_eq!(label("Ascended").as_deref(), Some("an Ascended"));
        assert_eq!(label("Divine").as_deref(), Some("a Divine"));
    }
}
