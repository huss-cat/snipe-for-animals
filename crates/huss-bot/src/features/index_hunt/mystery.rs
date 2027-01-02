use super::list::{List, close, open, pick};
use super::window::{ROW_PITCH, Tab, Unlocked};
use crate::actions::failed;
use crate::controller::{Context, Halt, Outcome};
use huss_notifier::animals::MYSTERIES;
use huss_notifier::game::AREAS;
use std::ops::RangeInclusive;
use std::time::Duration;

const TO_TOP: f64 = -3000.0;
const STEP: f64 = 150.0;
const FIRST_ROW: RangeInclusive<f64> = 246.0..=300.0;
const IN_VIEW: RangeInclusive<f64> = 250.0..=616.0;
const STOOD: f64 = 3.0;
const CARD_TIMEOUT: Duration = Duration::from_secs(1);
const ROW: usize = 4;
const UNREADABLE: &str = "Couldn't read the Mystery tab of the Animal Index";

#[derive(Clone)]
pub struct Mysteries {
    pub missing: Vec<usize>,
    pub unlocked: Option<Unlocked>,
}

impl Mysteries {
    pub fn read(context: &Context, before: Option<&Self>) -> Outcome<Self> {
        let mut list = List {
            context,
            window: open(context)?,
        };
        let unlocked = list.unlocked()?;
        if let Some(before) = before
            && unlocked.is_some()
            && unlocked == before.unlocked
        {
            close(context)?;
            return Ok(before.clone());
        }
        context.status("Reading the Mysteries in your index");
        list.window = pick(context, list.window, Tab::Mystery)?;
        let missing = cards(&list)?;
        close(context)?;
        Ok(Self { missing, unlocked })
    }

    pub fn caught(&mut self, name: &str) {
        self.missing.retain(|&zone| MYSTERIES[zone] != name);
    }
}

// The cards are four on a row in the order of the zones. Scrolling down less than a row at a time,
// the place of the rows tells how far the list went.
fn cards(list: &List) -> Outcome<Vec<usize>> {
    list.scroll(TO_TOP)?;
    let mut frame = list.still()?;
    let Some(mut phase) = list.window.rows_phase(&frame) else {
        return failed(UNREADABLE);
    };
    let mut first = phase;
    while first < *FIRST_ROW.start() {
        first += ROW_PITCH;
    }
    if !FIRST_ROW.contains(&first) {
        return failed(UNREADABLE);
    }
    let (mut missing, mut next) = (Vec::new(), 0);
    loop {
        let deadline = list.context.signal.now() + CARD_TIMEOUT;
        while next < MYSTERIES.len() && IN_VIEW.contains(&(first + (next / ROW) as f64 * ROW_PITCH))
        {
            let lacks = list
                .window
                .lacks(&frame, first, next, MYSTERIES[next])
                .map_err(Halt::Unreadable)?;
            match lacks {
                Some(lacks) => {
                    if lacks {
                        missing.push(next);
                    }
                    next += 1;
                }
                None if list.context.signal.now() < deadline => frame = list.context.next_grab()?,
                None => {
                    return failed(format!(
                        "Couldn't see the Mystery of {} in the index",
                        AREAS[next]
                    ));
                }
            }
        }
        if next == MYSTERIES.len() {
            return Ok(missing);
        }
        list.scroll(STEP)?;
        frame = list.still()?;
        let Some(now) = list.window.rows_phase(&frame) else {
            return failed(UNREADABLE);
        };
        let moved = (phase - now).rem_euclid(ROW_PITCH);
        if moved < STOOD || moved > ROW_PITCH - STOOD {
            return failed(UNREADABLE);
        }
        first -= moved;
        phase = now;
    }
}
