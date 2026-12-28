use super::aim::{Facing, Place};
use super::range::is_scope_open;
use crate::controller::{Context, Halt, Outcome};
use crate::scope::animals::{Detector, Scene, Spotted, living};
use crate::scope::label::{Label, RANKS, find_label};
use crate::scope::view::{MIDDLE, View};
use crate::sight::Seen;
use huss_notifier::animals::Animal;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wda_core::Image;

const LOOK_AROUND: [f64; 3] = [0.0, 330.0, -330.0];
const EMPTY_LOOKS: u32 = 6;
const TRIES: u32 = 6;
const LOOKS: u32 = 60;
const LOOKS_WITHOUT_PROOF: u32 = 10;
const LOST_LOOKS: u32 = 4;
const SAME_PLACE: f64 = 110.0;
const FASTEST: f64 = 0.6;
const CLICK_DELAY: f64 = 45.0;
const STEP_TIME: f64 = 100.0;
const BODY: f64 = 0.45;
const LEAST_PROOF: f32 = 0.02;
const PROOF: f32 = 0.6;
// The picture runs behind a turn. All animals then seem to have moved together by more than this.
const BEHIND: f64 = 30.0;
const FEWEST_TO_TELL: usize = 3;
const LOOKS_BEHIND: u32 = 6;
const HIT_TIMEOUT: Duration = Duration::from_millis(1500);

pub struct Wanted<'run> {
    pub worth: &'run dyn Fn(&Animal) -> Option<f64>,
    pub zones: RangeInclusive<usize>,
}

impl Wanted<'_> {
    fn is_proven_by(&self, rank: usize) -> bool {
        let possible = living(rank, &self.zones);
        !possible.is_empty() && possible.iter().all(|animal| (self.worth)(animal).is_some())
    }

    fn worth_of(&self, spotted: &Spotted, detector: &Detector) -> Option<f64> {
        let worth = (self.worth)(spotted.animal);
        if spotted.is_sure() && worth.is_some() {
            return worth;
        }
        let could_be = |rank| {
            let possible = living(rank, &self.zones);
            let is_unknown = possible.iter().any(|animal| !detector.knows(animal));
            self.is_proven_by(rank) && (is_unknown || !spotted.is_sure())
        };
        (0..RANKS).any(could_be).then_some(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Nothing,
    Closed,
}

enum Followed {
    Nothing,
    Left,
    Fired,
    Closed,
}

struct Target {
    animal: &'static Animal,
    place: Place,
    at: Instant,
    speed: f64,
    looks: u32,
}

pub struct Hunter<'run> {
    context: &'run Context,
    detector: &'run Detector,
    doing: String,
    said: String,
    facing: Facing,
    left: Vec<Place>,
    shots: u32,
    pub only_shot: Option<Rc<Seen>>,
    pub is_lucky: bool,
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn gap(one: Place, other: Place) -> f64 {
    (one.0 - other.0).hypot(one.1 - other.1)
}

fn body(spotted: &Spotted) -> Place {
    (
        f64::midpoint(spotted.left, spotted.right),
        spotted.top + spotted.height() * BODY,
    )
}

fn is_aimed_at(spotted: &Spotted, (across, down): Place) -> bool {
    across.abs() <= (spotted.width() * 0.2).clamp(9.0, 40.0)
        && down.abs() <= (spotted.height() * 0.25).max(12.0)
}

// The game shoots the animal its word is over, whatever else stands there. The word tells the rarity
// and the model which animal of that rarity it is.
fn is_proven(wanted: &Wanted, scene: &Scene, word: &Label, place: Place) -> bool {
    if wanted.is_proven_by(word.rank) {
        return true;
    }
    let (mut right, mut all) = (0.0, 0.0);
    for (animal, share) in scene.under(place, word.rank, &wanted.zones) {
        all += share;
        if (wanted.worth)(animal).is_some() {
            right += share;
        }
    }
    all >= LEAST_PROOF && right > all * PROOF
}

fn moved_together(
    before: &[(&'static str, Place)],
    now: &[(&'static str, Place)],
) -> Option<Place> {
    let moves: Vec<Place> = now
        .iter()
        .filter_map(|&(name, place)| {
            let same = before.iter().filter(|(other, _)| *other == name);
            same.map(|(_, from)| (place.0 - from.0, place.1 - from.1))
                .min_by(|one, other| one.0.hypot(one.1).total_cmp(&other.0.hypot(other.1)))
        })
        .collect();
    if moves.len() < FEWEST_TO_TELL {
        return None;
    }
    let middle = |pick: fn(&Place) -> f64| {
        let mut along: Vec<f64> = moves.iter().map(pick).collect();
        along.sort_by(f64::total_cmp);
        along[along.len() / 2]
    };
    Some((middle(|one| one.0), middle(|one| one.1)))
}

fn place_of_word(frame: &Image, word: &Label) -> Place {
    let (x, y) = View::new(frame).place(word.x, word.y);
    (x - MIDDLE.0, y - MIDDLE.1)
}

impl<'run> Hunter<'run> {
    pub fn new(context: &'run Context, doing: impl Into<String>) -> Outcome<Self> {
        Ok(Self {
            context,
            detector: context.detector()?,
            doing: doing.into(),
            said: String::new(),
            facing: Facing::ahead(),
            left: Vec::new(),
            shots: 0,
            only_shot: None,
            is_lucky: false,
        })
    }

    fn say(&mut self, text: String) {
        if self.said != text {
            self.context.status(text.clone());
            self.said = text;
        }
    }

    pub fn face_ahead(&mut self) -> Outcome {
        self.facing.turn_to(self.context, (0.0, 0.0))
    }

    pub fn look_around(&mut self, wanted: &Wanted) -> Outcome<Look> {
        self.left.clear();
        self.say(self.doing.clone());
        for across in LOOK_AROUND {
            self.facing.turn_to(self.context, (across, 0.0))?;
            for _ in 0..TRIES {
                match self.follow(wanted)? {
                    Followed::Nothing => break,
                    Followed::Left => {}
                    Followed::Closed => return Ok(Look::Closed),
                    Followed::Fired if self.has_closed()? => return Ok(Look::Closed),
                    Followed::Fired => self.say("Missed. Trying again".to_owned()),
                }
            }
        }
        Ok(Look::Nothing)
    }

    fn has_closed(&self) -> Outcome<bool> {
        self.context
            .wait_until(|frame| Ok(!is_scope_open(frame)), HIT_TIMEOUT)
    }

    fn place_of(&self, spotted: &Spotted) -> Place {
        let (facing, body) = (self.facing.place(), body(spotted));
        (facing.0 + body.0, facing.1 + body.1)
    }

    fn best<'seen>(&self, wanted: &Wanted, seen: &'seen [Spotted]) -> Option<&'seen Spotted> {
        let is_left = |one: &Spotted| {
            let place = self.place_of(one);
            self.left.iter().any(|&left| gap(left, place) < SAME_PLACE)
        };
        seen.iter()
            .filter(|one| !is_left(one))
            .filter_map(|one| Some((wanted.worth_of(one, self.detector)?, one)))
            .max_by(|(worth, one), (more, other)| {
                let near = |one: &Spotted| gap(body(one), (0.0, 0.0));
                worth
                    .total_cmp(more)
                    .then(near(other).total_cmp(&near(one)))
            })
            .map(|(_, one)| one)
    }

    fn again<'seen>(&self, target: &Target, seen: &'seen [Spotted]) -> Option<&'seen Spotted> {
        let walked = target.speed * millis(target.at.elapsed());
        let place = (target.place.0 + walked, target.place.1);
        let away = |one: &Spotted| {
            let is_other = one.animal.name != target.animal.name;
            gap(self.place_of(one), place) + if is_other { SAME_PLACE / 2.0 } else { 0.0 }
        };
        seen.iter()
            .filter(|one| away(one) < SAME_PLACE)
            .min_by(|one, other| away(one).total_cmp(&away(other)))
    }

    fn follow(&mut self, wanted: &Wanted) -> Outcome<Followed> {
        let mut target: Option<Target> = None;
        let (mut empty, mut unproven, mut behind) = (0, 0, 0);
        let mut before: Vec<(&'static str, Place)> = Vec::new();
        for _ in 0..LOOKS {
            self.context.see_lucky_off()?;
            let Some(frame) = self.context.open_scope()? else {
                return Ok(Followed::Closed);
            };
            let scene = self.detector.look(&frame).map_err(Halt::Unreadable)?;
            let seen = scene.animals();
            let places: Vec<(&'static str, Place)> = seen
                .iter()
                .filter(|one| one.is_sure())
                .map(|one| (one.animal.name, self.place_of(one)))
                .collect();
            let moved = moved_together(&before, &places);
            if behind < LOOKS_BEHIND && moved.is_some_and(|by| gap(by, (0.0, 0.0)) > BEHIND) {
                behind += 1;
                continue;
            }
            behind = 0;
            before = places;
            let spotted = match &target {
                None => self.best(wanted, &seen),
                Some(target) => self
                    .again(target, &seen)
                    .filter(|one| wanted.worth_of(one, self.detector).is_some()),
            };
            let Some(spotted) = spotted else {
                empty += 1;
                match &target {
                    None if empty >= EMPTY_LOOKS => return Ok(Followed::Nothing),
                    Some(target) if empty >= LOST_LOOKS => {
                        self.left.push(target.place);
                        return Ok(Followed::Left);
                    }
                    _ => continue,
                }
            };
            empty = 0;
            if target.is_none() && spotted.is_sure() {
                self.say(format!("Going for the {}", spotted.animal.name));
            }
            let place = self.place_of(spotted);
            let (speed, looks) = target.as_ref().map_or((0.0, 1), |last| {
                let passed = millis(frame.at().saturating_duration_since(last.at)).max(30.0);
                let now = ((place.0 - last.place.0) / passed).clamp(-FASTEST, FASTEST);
                let speed = if last.looks == 1 {
                    now
                } else {
                    last.speed * 0.4 + now * 0.6
                };
                (speed, last.looks + 1)
            });
            target = Some(Target {
                animal: spotted.animal,
                place,
                at: frame.at(),
                speed,
                looks,
            });
            let (across, down) = body(spotted);
            let age = millis(frame.at().elapsed());
            if looks > 1 && is_aimed_at(spotted, (across + speed * (age + CLICK_DELAY), down)) {
                let word = find_label(&frame, |_| true).map_err(Halt::Unreadable)?;
                let is_proven = word.is_some_and(|word| {
                    is_proven(wanted, &scene, &word, place_of_word(&frame, &word))
                });
                if is_proven {
                    if self.is_lucky {
                        self.is_lucky = false;
                        self.context.lucky_on()?;
                        continue;
                    }
                    if self.context.shoot(&frame)? {
                        self.shots += 1;
                        self.only_shot = (self.shots == 1).then_some(frame);
                        self.left.push(place);
                        return Ok(Followed::Fired);
                    }
                    continue;
                }
                unproven += 1;
                if unproven == LOOKS_WITHOUT_PROOF {
                    self.left.push(place);
                    return Ok(Followed::Left);
                }
            }
            let ahead = speed * (age + STEP_TIME);
            self.facing
                .turn_to(self.context, (place.0 + ahead, place.1))?;
        }
        if let Some(target) = target {
            self.left.push(target.place);
        }
        Ok(Followed::Left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::animals::area;
    use huss_fixtures::load;
    use huss_notifier::game::AREAS;

    fn shoots(detector: &Detector, picture: &str, wanted: &Wanted) -> bool {
        let frame = load(picture);
        let scene = detector.look(&frame).expect("a model that runs");
        let word = find_label(&frame, |_| true).expect("a clean read");
        let word = word.expect("a word");
        is_proven(wanted, &scene, &word, place_of_word(&frame, &word))
    }

    #[test]
    fn it_shoots_an_animal_only_in_the_zone_it_belongs_to() {
        let detector = Detector::load().expect("a model Windows can run");
        for (zone, is_home) in [("Kingdom", true), ("Myth", false)] {
            let zone = AREAS.iter().position(|area| *area == zone).expect("a zone");
            let wanted = Wanted {
                worth: &|animal| (area(animal) == zone).then_some(1.0),
                zones: zone - 1..=zone + 1,
            };
            let has_shot = shoots(&detector, "scope-myth-unicorn.jpg", &wanted);
            assert_eq!(has_shot, is_home, "{}", AREAS[zone]);
        }
    }

    #[test]
    fn a_word_that_moves_to_another_animal_of_the_same_rarity_is_not_shot() {
        let detector = Detector::load().expect("a model Windows can run");
        let wanted = Wanted {
            worth: &|animal| (animal.name == "Frost Sabertooth").then_some(1.0),
            zones: 17..=18,
        };
        for (picture, is_free) in [
            ("aim-sabertooth.jpg", true),
            ("aim-rhino-behind-sabertooth.jpg", false),
            ("aim-dragon-over-sabertooth.jpg", false),
        ] {
            assert_eq!(shoots(&detector, picture, &wanted), is_free, "{picture}");
        }
    }

    #[test]
    fn an_animal_the_model_never_saw_gets_a_look_when_its_word_can_prove_it() {
        let detector = Detector::load().expect("a model Windows can run");
        let named = |name| Spotted {
            animal: crate::scope::animals::named(name).expect("an animal"),
            share: 0.9,
            left: 0.0,
            right: 9.0,
            top: 0.0,
            feet: 9.0,
        };
        let stranger = huss_notifier::animals::ANIMALS
            .iter()
            .find(|animal| !detector.knows(animal));
        let bat = named("Frost Bat");
        if let Some(stranger) = stranger {
            let wanted = Wanted {
                worth: &|animal| (animal.rarity == stranger.rarity).then_some(1.0),
                zones: area(stranger)..=area(stranger),
            };
            assert_eq!(wanted.worth_of(&bat, &detector), Some(0.0));
        }
        let wanted = Wanted {
            worth: &|animal| (animal.name == "Frost Wolf").then_some(1.0),
            zones: 17..=18,
        };
        assert_eq!(wanted.worth_of(&bat, &detector), None);
        assert_eq!(wanted.worth_of(&named("Frost Wolf"), &detector), Some(1.0));
    }

    #[test]
    fn a_picture_from_before_a_turn_is_told_by_all_animals_moving_together() {
        let before = [
            ("Fox", (0.0, 0.0)),
            ("Owl", (200.0, 9.0)),
            ("Deer", (-150.0, 0.0)),
        ];
        let shifted = before.map(|(name, (x, y))| (name, (x + 120.0, y)));
        assert_eq!(moved_together(&before, &shifted), Some((120.0, 0.0)));
        let mut walking = before;
        walking[0].1.0 += 90.0;
        assert_eq!(moved_together(&before, &walking), Some((0.0, 0.0)));
        assert_eq!(moved_together(&before[..2], &shifted), None);
    }

    #[test]
    fn the_word_alone_is_enough_only_where_every_animal_it_can_belong_to_is_wanted() {
        let eternal = rank_of("ETERNAL");
        let wanted = |least| Wanted {
            worth: if least == eternal {
                &|animal| (animal.rarity == "ETERNAL").then_some(1.0)
            } else {
                &|animal| (animal.name == "Frost Bat").then_some(1.0)
            },
            zones: 17..=18,
        };
        assert!(wanted(eternal).is_proven_by(eternal));
        assert!(!wanted(eternal).is_proven_by(rank_of("COSMIC")));
        assert!(!wanted(0).is_proven_by(rank_of("DIVINE")));
        assert!(!wanted(0).is_proven_by(rank_of("COMMON")));
    }

    fn rank_of(rarity: &str) -> usize {
        let mut rarities = huss_notifier::game::RARITIES.iter();
        rarities.position(|one| *one == rarity).expect("a rarity")
    }
}
