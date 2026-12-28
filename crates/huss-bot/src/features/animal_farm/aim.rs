use crate::actions::aim::{Turn, focal};
use crate::scope::animals::{Detector, PISTOL, Spotted, area};
use crate::scope::view::HEIGHT;
use wda_core::{Image, Result};

const SURE: f32 = 0.7;
const FARM: usize = 0;

fn in_farm(detector: &Detector, frame: &Image) -> Result<Vec<Spotted>> {
    let mut animals = detector.look_through_pistol(frame)?.animals();
    animals.retain(|one| area(one.animal) == FARM && one.share >= SURE && one.is_whole(PISTOL));
    Ok(animals)
}

fn middle(animal: &Spotted) -> (f64, f64) {
    (
        f64::midpoint(animal.left, animal.right),
        f64::midpoint(animal.top, animal.feet),
    )
}

fn target(animals: &[Spotted], is_aiming: bool) -> Option<&Spotted> {
    let size = |one: &Spotted| one.width() * one.height();
    let from_middle = |one: &Spotted| middle(one).0.hypot(middle(one).1);
    if is_aiming {
        let nearer =
            |one: &&Spotted, other: &&Spotted| from_middle(one).total_cmp(&from_middle(other));
        return animals.iter().min_by(nearer);
    }
    animals
        .iter()
        .max_by(|one, other| size(one).total_cmp(&size(other)))
}

pub fn at_animal(
    detector: &Detector,
    frame: &Image,
    turn: Turn,
    is_aiming: bool,
) -> Result<Option<(i32, i32)>> {
    let units = |offset: f64| {
        let degrees = (offset / focal(HEIGHT as u32)).atan().to_degrees();
        turn.units(degrees)
    };
    let animals = in_farm(detector, frame)?;
    Ok(target(&animals, is_aiming).map(|animal| {
        let (across, down) = middle(animal);
        (units(across), units(down))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;

    fn aimed_at(name: &str) -> &'static str {
        let detector = Detector::load().expect("a model Windows can run");
        let animals = in_farm(&detector, &load(name)).expect("a model that runs");
        target(&animals, false).expect("an animal").animal.name
    }

    #[test]
    fn the_first_dark_picture_of_the_range_is_enough_to_aim() {
        assert_eq!(aimed_at("pistol-fading-in.jpg"), "Horse");
    }

    #[test]
    fn the_treasure_chest_is_left_alone() {
        assert_eq!(aimed_at("pistol-treasure-chest.jpg"), "Pig");
    }
}
