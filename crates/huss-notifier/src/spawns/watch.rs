use super::sentence::{Read, Sentence};
use super::shapes::Band;
use super::typos::typos;
use super::{Sighting, Spawn, names, rarity, read, vote};
use std::time::{Duration, Instant};
use wda_core::Image;

const SAME_POP_UP_WITHIN: Duration = Duration::from_secs(8);
const AGREE_FOR: Duration = Duration::from_millis(1500);
const LETTERS_PER_TYPO: usize = 2;
const READINGS_BESIDE_ANOTHER: usize = 3;

#[derive(Default)]
pub struct Watch {
    pop_ups: Vec<PopUp>,
}

struct PopUp {
    rarity: &'static str,
    first_seen: Instant,
    readings: Vec<Sentence>,
    picture: Option<Image>,
    reported: bool,
}

impl Watch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn see(&mut self, frame: &Image, at: Instant) -> Option<Sighting> {
        self.pop_ups
            .retain(|pop_up| at.saturating_duration_since(pop_up.first_seen) < SAME_POP_UP_WITHIN);
        if let Some(sentence) = read(frame)
            && let Some(rarity) = rarity::global(sentence.rarity)
        {
            let pop_up = self.pop_up_for(rarity, &sentence, at);
            pop_up.picture = Band::picture(frame);
            if let Some(spawn) = pop_up.add(sentence) {
                return Some(pop_up.sighting(spawn));
            }
        }
        self.report_agreed(at)
    }

    fn pop_up_for(&mut self, rarity: &'static str, sentence: &Sentence, at: Instant) -> &mut PopUp {
        let found = self
            .pop_ups
            .iter()
            .position(|pop_up| pop_up.rarity == rarity && pop_up.is_read_as(sentence));
        let index = found.unwrap_or_else(|| {
            self.pop_ups.push(PopUp {
                rarity,
                first_seen: at,
                readings: Vec::new(),
                picture: None,
                reported: false,
            });
            self.pop_ups.len() - 1
        });
        &mut self.pop_ups[index]
    }

    fn report_agreed(&mut self, at: Instant) -> Option<Sighting> {
        // The fading frames of a pop-up can read as a different one, so a pop-up read while
        // another of its rarity is on screen needs more readings before it counts.
        let index = self.pop_ups.iter().position(|pop_up| {
            !pop_up.reported
                && at.saturating_duration_since(pop_up.first_seen) >= AGREE_FOR
                && (pop_up.readings.len() >= READINGS_BESIDE_ANOTHER
                    || !self.shares_rarity_with_another(pop_up))
        })?;
        let pop_up = &mut self.pop_ups[index];
        pop_up.reported = true;
        let spawn = pop_up.agreed();
        Some(pop_up.sighting(spawn))
    }

    fn shares_rarity_with_another(&self, pop_up: &PopUp) -> bool {
        let same_rarity = self
            .pop_ups
            .iter()
            .filter(|other| other.rarity == pop_up.rarity);
        same_rarity.count() > 1
    }
}

impl PopUp {
    fn is_read_as(&self, sentence: &Sentence) -> bool {
        self.readings.iter().any(|reading| {
            close(&reading.animal, &sentence.animal) || close(&reading.zone, &sentence.zone)
        })
    }

    fn add(&mut self, sentence: Sentence) -> Option<Spawn> {
        let report_now = sentence.clear && !self.reported;
        self.readings.push(sentence);
        if !report_now {
            return None;
        }
        self.reported = true;
        let reading = self.readings.last()?;
        Some(spawn(
            self.rarity,
            &text(&reading.animal),
            &text(&reading.zone),
        ))
    }

    fn sighting(&mut self, spawn: Spawn) -> Sighting {
        Sighting {
            spawn,
            picture: self.picture.take(),
        }
    }

    fn agreed(&self) -> Spawn {
        let animals: Vec<&[Read]> = self
            .readings
            .iter()
            .map(|reading| reading.animal.as_slice())
            .collect();
        let zones: Vec<&[Read]> = self
            .readings
            .iter()
            .map(|reading| reading.zone.as_slice())
            .collect();
        spawn(self.rarity, &vote::agreed(&animals), &vote::agreed(&zones))
    }
}

fn text(reads: &[Read]) -> String {
    reads.iter().map(|read| read.character).collect()
}

fn close(one: &[Read], other: &[Read]) -> bool {
    let (one, other) = (text(one), text(other));
    typos(&one, &other) <= one.len().max(other.len()) / LETTERS_PER_TYPO
}

fn spawn(rarity: &str, animal: &str, zone: &str) -> Spawn {
    Spawn {
        rarity: rarity.to_owned(),
        animal: names::animal(rarity, animal),
        zone: names::zone(zone),
    }
}
