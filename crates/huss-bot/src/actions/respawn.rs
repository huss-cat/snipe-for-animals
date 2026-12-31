use super::catch_screen::{Prompt, prompt};
use super::cutscene::{is_black, shows_bars};
use super::health::shows_health_bar;
use super::menu::{Menu, menu};
use super::range::is_scope_open;
use crate::controller::{Context, Halt, Outcome};
use huss_input::Key;
use std::time::{Duration, Instant};
use wda_core::{Error, Image};

const ATTEMPTS: u32 = 4;
const PATIENCE: Duration = Duration::from_millis(500);
const SPAWN_TIMEOUT: Duration = Duration::from_secs(15);

fn can_skip(frame: &Image) -> wda_core::Result<bool> {
    Ok(prompt(frame)? == Some(Prompt::Skip))
}

impl Context {
    pub fn respawn(&self) -> Outcome {
        self.status("Respawning");
        self.die()?;
        self.click_catch_away()
    }

    // The keys are pressed also when the menu can't be read, because Roblox has more than one menu.
    // Seeing the menu only makes it faster. A PC that is too slow for one attempt gets longer in the
    // next one.
    fn die(&self) -> Outcome {
        for attempt in 1..=ATTEMPTS {
            let frame = self.grab()?;
            let shown = menu(&frame);
            if shown.is_none() && shows_health_bar(&frame) {
                return Ok(());
            }
            let patience = PATIENCE * attempt;
            if shown.is_none() {
                self.tap_key(Key::Escape)?;
                self.wait_until(|frame| Ok(menu(frame) == Some(Menu::Main)), patience)?;
            }
            let was_asked = shown == Some(Menu::Respawn) || {
                self.tap_key(Key::R)?;
                self.wait_until(|frame| Ok(menu(frame) == Some(Menu::Respawn)), patience)?
            };
            self.tap_key(Key::Enter)?;
            // An invite or a bright sky can hide the health bar, but Enter always answers the question.
            if self.wait_until(|frame| Ok(shows_health_bar(frame)), patience)? || was_asked {
                return Ok(());
            }
        }
        Err(Error::new("The character didn't respawn").into())
    }

    // The catch can play on over the new character, so a click ends it.
    fn click_catch_away(&self) -> Outcome {
        let deadline = Instant::now() + SPAWN_TIMEOUT;
        let mut new_frame = self.new_frames();
        let mut was_dead = false;
        while Instant::now() < deadline {
            let frame = new_frame()?;
            let is_dead = shows_health_bar(&frame);
            if is_black(&frame) || is_scope_open(&frame) || (was_dead && !is_dead) {
                break;
            }
            was_dead = is_dead;
            if can_skip(&frame).map_err(Halt::Unreadable)? {
                self.click_here()?;
            } else if !shows_bars(&frame) {
                break;
            }
        }
        Ok(())
    }

    pub fn wait_for_spawn(&self) -> Outcome {
        if self.wait_until(|frame| Ok(!shows_health_bar(frame)), SPAWN_TIMEOUT)? {
            return Ok(());
        }
        Err(Error::new("The character never came back after respawning").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::tests::{Cue, Offline, playing};
    use huss_fixtures::load;

    fn dying(frames: &[&'static str], last: &'static str) -> (Offline, Outcome) {
        let frames = frames.iter().copied().chain([last; 60]);
        let offline = playing(frames.map(Cue::Show), true);
        let outcome = offline.context.die();
        (offline, outcome)
    }

    fn pressed(offline: &Offline) -> Vec<Key> {
        offline.keys().into_iter().map(|(key, _)| key).collect()
    }

    #[test]
    fn a_misread_frame_never_presses_a_second_escape() {
        let frames = [
            "luck-roll.png",
            "menu-main.jpg",
            "luck-roll.png",
            "menu-respawn.jpg",
            "respawn-red.jpg",
        ];
        let (offline, outcome) = dying(&frames, "plot.jpg");
        assert!(outcome.is_ok());
        assert_eq!(pressed(&offline), [Key::Escape, Key::R, Key::Enter]);
    }

    #[test]
    fn a_respawn_counts_with_an_invite_over_the_health_bar() {
        let frames = ["luck-roll.png", "menu-main.jpg", "menu-respawn.jpg"];
        let (offline, outcome) = dying(&frames, "respawn-under-invite.jpg");
        assert!(outcome.is_ok());
        assert_eq!(pressed(&offline), [Key::Escape, Key::R, Key::Enter]);
    }

    #[test]
    fn a_catch_is_clicked_away_with_an_invite_over_the_health_bar() {
        let hidden = "respawn-under-invite.jpg";
        let offline = playing([hidden, hidden, "plot.jpg"].map(Cue::Show), true);
        assert!(offline.context.click_catch_away().is_ok());
        assert_eq!(offline.clicks(), [hidden, hidden]);
    }

    #[test]
    fn a_catch_screen_that_opens_after_the_respawn_is_clicked_away() {
        let catch = "catch-screen.png";
        let offline = playing([catch, catch, "plot.jpg"].map(Cue::Show), true);
        assert!(offline.context.click_catch_away().is_ok());
        assert_eq!(offline.clicks(), [catch, catch]);
    }

    #[test]
    fn a_menu_that_can_not_be_read_still_gets_r_and_enter() {
        let (offline, _) = dying(&["luck-roll.png"], "menu-side-panel.jpg");
        assert_eq!(pressed(&offline)[..3], [Key::Escape, Key::R, Key::Enter]);
    }

    #[test]
    fn only_a_catch_that_still_plays_is_clicked_away() {
        for (name, expected) in [
            ("luck-roll.png", true),
            ("catch-red-flash.jpg", true),
            ("plot.jpg", false),
            ("range.jpg", false),
        ] {
            let is_clicked = can_skip(&load(name)).expect("a clean read");
            assert_eq!(is_clicked, expected, "{name}");
        }
    }

    #[test]
    fn each_step_of_a_respawn_is_read_from_the_screen() {
        for (name, shown, is_dead) in [
            ("plot.jpg", None, false),
            ("range.jpg", None, false),
            ("catch-rare.jpg", None, false),
            ("catch-white-flash.jpg", None, false),
            ("menu-main.jpg", Some(Menu::Main), false),
            ("menu-respawn.jpg", Some(Menu::Respawn), false),
            ("menu-respawn-small-window.jpg", Some(Menu::Respawn), false),
            ("respawn-plot.jpg", None, true),
            ("respawn-red.jpg", None, true),
        ] {
            let frame = load(name);
            let seen = (menu(&frame), shows_health_bar(&frame));
            assert_eq!(seen, (shown, is_dead), "{name}");
        }
    }
}
