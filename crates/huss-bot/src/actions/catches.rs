use super::banner::caught;
use super::catch_screen::{Prompt, prompt};
use super::cutscene::shows_bars;
use super::health::shows_health_bar;
use super::hunt::{Hunter, Look, Wanted};
use super::range::{Scope, is_scope_open};
use crate::controller::{Context, Halt, Outcome};
use crate::scope::animals::area;
use crate::sight::{FRAME_POLL, Seen};
use huss_notifier::animals::MYSTERIES;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wda_core::Image;

const HIT_TIMEOUT: Duration = Duration::from_secs(30);
const HIT_SHOWN_TIMEOUT: Duration = Duration::from_secs(1);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(1);
const CATCH_TIMEOUT: Duration = Duration::from_secs(45);
const LOOKS_AT_A_PART: usize = 5;
const SPAWN_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Hit {
    pub only_shot: Option<Rc<Seen>>,
}

impl Context {
    pub fn open_scope(&self) -> Outcome<Option<Rc<Seen>>> {
        let frame = self.grab()?;
        if is_scope_open(&frame) {
            return Ok(Some(frame));
        }
        if self.scope()? == Scope::Gone {
            return Ok(None);
        }
        Ok(Some(self.grab()?))
    }

    pub fn shoot_until_hit(
        &self,
        zone: usize,
        takes_any: bool,
        doing: String,
    ) -> Outcome<Option<Hit>> {
        let mut hunter = Hunter::new(self, doing)?;
        let wanted = Wanted {
            worth: &|animal| (takes_any || area(animal) == zone).then_some(1.0),
            zones: zone.saturating_sub(1)..=zone + 1,
        };
        let started = self.signal.now();
        while self.signal.since(started) < HIT_TIMEOUT {
            if hunter.look_around(&wanted)? == Look::Closed {
                let only_shot = hunter.only_shot.take();
                return Ok(self.has_hit()?.then_some(Hit { only_shot }));
            }
        }
        Ok(None)
    }

    // Only a hit starts a cutscene. The scope also closes when the game takes the character away.
    pub fn has_hit(&self) -> Outcome<bool> {
        self.wait_until(|frame| Ok(shows_bars(frame)), HIT_SHOWN_TIMEOUT)
    }

    pub fn skip_to_catch_screen(&self) -> Outcome<bool> {
        if !self.can_skip()? {
            return Ok(false);
        }
        let deadline = self.signal.now() + CATCH_TIMEOUT;
        let mut clicked: Option<Instant> = None;
        let mut new_frame = self.new_frames();
        while self.signal.now() < deadline {
            match prompt(&*new_frame()?).map_err(Halt::Unreadable)? {
                Some(Prompt::Continue) => return Ok(true),
                Some(Prompt::Skip)
                    if clicked.is_none_or(|at| self.signal.since(at) >= FRAME_POLL) =>
                {
                    self.click_here()?;
                    clicked = Some(self.signal.now());
                }
                Some(Prompt::Skip) | None => {}
            }
        }
        Ok(false)
    }

    fn can_skip(&self) -> Outcome<bool> {
        self.wait_until(|frame| Ok(prompt(frame)?.is_some()), PROMPT_TIMEOUT)
    }

    // The banner comes while the character is still dead or a moment after it is back.
    pub fn read_banner(&self) -> Outcome<Banner> {
        let mut banner = Banner::default();
        self.wait_until(
            |frame| {
                banner.read(frame)?;
                Ok(banner.is_read() || !shows_health_bar(frame))
            },
            SPAWN_TIMEOUT,
        )?;
        Ok(banner)
    }
}

#[derive(Default)]
pub struct Banner(Vec<&'static str>);

impl Banner {
    pub fn read(&mut self, frame: &Image) -> wda_core::Result<()> {
        if !self.is_read() {
            self.0.extend(caught(frame)?);
        }
        Ok(())
    }

    fn is_read(&self) -> bool {
        is_whole_name(&self.0)
    }

    pub fn name(&self) -> Option<&'static str> {
        longest(&self.0)
    }
}

fn longest(seen: &[&'static str]) -> Option<&'static str> {
    seen.iter().copied().max_by_key(|name| name.len())
}

// A sheen runs over the name on the banner and can hide the ZOMBIE of a ZOMBIE COW for a moment.
fn is_whole_name(seen: &[&'static str]) -> bool {
    longest(seen).is_some_and(|name| {
        let could_be_longer = |mystery: &str| mystery != name && mystery.ends_with(name);
        seen.len() == LOOKS_AT_A_PART || !MYSTERIES.into_iter().any(could_be_longer)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::testing::offline;
    use crate::text::scripted::{Read, reads};

    #[test]
    fn a_name_that_could_be_the_end_of_a_mystery_is_read_again() {
        assert!(!is_whole_name(&[]));
        assert!(is_whole_name(&["Sheep"]));
        assert!(!is_whole_name(&["Cow"]));
        assert!(is_whole_name(&["Cow", "Zombie Cow"]));
        assert_eq!(longest(&["Cow", "Zombie Cow", "Cow"]), Some("Zombie Cow"));
        assert!(is_whole_name(&["Cow"; LOOKS_AT_A_PART]));
        assert_eq!(longest(&["Cow"; LOOKS_AT_A_PART]), Some("Cow"));
    }

    #[test]
    fn a_catch_without_a_prompt_cannot_be_skipped() {
        let skippable = offline(&["luck-roll.png"; 2]);
        assert!(matches!(skippable.context.can_skip(), Ok(true)));
        let unskippable = offline(&["moth-catch.jpg"; 30]);
        assert!(matches!(unskippable.context.can_skip(), Ok(false)));
    }

    #[test]
    fn a_catch_that_cannot_be_skipped_is_never_waited_out() {
        let unskippable = offline(&["moth-catch.jpg"; 60]);
        let signal = &unskippable.context.signal;
        let started = signal.now();
        assert!(matches!(
            unskippable.context.skip_to_catch_screen(),
            Ok(false)
        ));
        assert!(signal.since(started) < CATCH_TIMEOUT / 4);
    }

    #[test]
    fn ocr_a_failed_prompt_read_skips_no_animation() {
        let unreadable = offline(&["luck-roll.png"]);
        reads(&[Read::Fail]);
        assert!(matches!(
            unreadable.context.skip_to_catch_screen(),
            Err(Halt::Unreadable(_))
        ));
    }
}
