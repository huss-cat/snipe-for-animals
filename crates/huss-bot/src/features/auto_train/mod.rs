use super::{Feature, Stats, Target};
use crate::actions::{is_scope_open, shows_health_bar};
use crate::controller::{Context, Halt, Outcome};
use crate::hotkey::Hotkey;
use crate::text::{Ink, Region, WHITE_FLOOR, find_word};
use find_popup::find_popup;
use huss_input::{Key, hold, human_to, move_along};
use std::time::{Duration, Instant};
use wda_core::Image;

mod find_popup;

const ARRIVE_TIMEOUT: Duration = Duration::from_secs(5);
const POPUP_POLL: Duration = Duration::from_millis(100);
const CLEAR_POLL: Duration = Duration::from_millis(100);
const CLEAR_TIMEOUT: Duration = Duration::from_millis(1000);
const LEAVE_RECHECK: Duration = Duration::from_secs(2);
const AWAY_POLL: Duration = Duration::from_secs(2);
const LEAVE_MISSES: u32 = 3;
const TRAINING_TRIPS: u32 = 3;
const LEAVE_BUTTON: Region = Region {
    left: 0.25,
    top: 0.84,
    width: 0.5,
    height: 0.12,
    ocr_heights: &[84.0],
    ink: Ink::White(WHITE_FLOOR),
};

fn at_training(frame: &Image) -> wda_core::Result<bool> {
    Ok(find_word(frame, &LEAVE_BUTTON, "LEAVE")?.is_some())
}

fn reach_training(context: &Context) -> Outcome<Option<&'static str>> {
    let has_left_range = is_scope_open(&*context.grab()?) && context.leave_range()?;
    if !has_left_range {
        context.respawn()?;
        context.enter_range()?;
        if !context.leave_range()? {
            return Ok(Some("The range stayed open after pressing E"));
        }
    }
    context.status("Walking to training");
    let has_arrived = hold(context, Key::A, || {
        context.wait_until(at_training, ARRIVE_TIMEOUT)
    })?;
    Ok((!has_arrived).then_some("Never saw the training area"))
}

fn go_to_training(
    context: &Context,
    mut reach: impl FnMut() -> Outcome<Option<&'static str>>,
) -> Outcome {
    let mut trip = 1;
    loop {
        let failure = match reach() {
            Ok(None) => return Ok(()),
            Ok(Some(failure)) => wda_core::Error::new(failure),
            Err(Halt::Failed(error)) => error,
            Err(
                halt @ (Halt::Aborted
                | Halt::Disconnected
                | Halt::Unreadable(_)
                | Halt::Final(_)
                | Halt::Crashed(_)
                | Halt::Done(_)),
            ) => {
                return Err(halt);
            }
        };
        if trip == TRAINING_TRIPS || context.signal.is_aborted() {
            return Err(failure.into());
        }
        context.retry(&failure.to_string());
        trip += 1;
    }
}

fn popup_cleared(context: &Context) -> Outcome<bool> {
    let deadline = context.signal.now() + CLEAR_TIMEOUT;
    while !context.signal.is_aborted() && context.signal.now() < deadline {
        let roblox = context.roblox();
        let frame = context.grab()?;
        if find_popup(&frame, roblox.client()?).is_none() {
            return Ok(true);
        }
        let remaining = deadline.saturating_duration_since(context.signal.now());
        #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
        context.signal.sleep(CLEAR_POLL.min(remaining))?;
    }
    Ok(false)
}

fn run(context: &Context) -> Outcome {
    if context.confirm(|frame| Ok(!at_training(frame)?))? {
        go_to_training(context, || reach_training(context))?;
    }
    let mut training_seen: Option<Instant> = None;
    let mut leave_misses = 0;
    while !context.signal.is_aborted() {
        let roblox = context.roblox();
        let frame = context.grab()?;
        if training_seen.is_none_or(|seen| context.signal.since(seen) > LEAVE_RECHECK) {
            if !at_training(&frame).map_err(Halt::Unreadable)? {
                training_seen = None;
                leave_misses += 1;
                if leave_misses >= LEAVE_MISSES || shows_health_bar(&frame) {
                    leave_misses = 0;
                    go_to_training(context, || reach_training(context))?;
                    continue;
                }
                context.status("Waiting for the training area");
                #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
                context.signal.sleep(AWAY_POLL)?;
                continue;
            }
            leave_misses = 0;
            if training_seen.replace(context.signal.now()).is_none() {
                context.status("Watching for x2 popups");
            }
        }
        let popup = find_popup(&frame, roblox.client()?);
        let Some(popup) = popup else {
            #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
            context.signal.sleep(POPUP_POLL)?;
            continue;
        };
        move_along(context, &human_to(popup)?)?;
        context.click_here()?;
        if !popup_cleared(context)? {
            continue;
        }
        if context.signal.is_aborted() {
            return Ok(());
        }
        context.record();
    }
    Ok(())
}

pub const FEATURE: Feature = Feature {
    id: "auto-train",
    name: "Auto x2",
    hotkey: Hotkey::F6,
    targets: &[Target {
        id: "auto-train",
        name: "",
        goal: "",
        stats: Stats {
            label: "x2 clicked",
            tries: None,
        },
        choice_name: "",
        choices: &[],
        run,
    }],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::testing::{Cue, Offline, offline, playing};
    use crate::text::scripted::{FAILURE, Read, reads};
    use huss_fixtures::{at_sizes, load};

    #[test]
    fn the_leave_button_marks_the_training_area() {
        for name in [
            "training.jpg",
            "training-landscape.jpg",
            "training-maximized.jpg",
        ] {
            for frame in at_sizes(name) {
                assert!(at_training(&frame).expect("a clean read"), "{name}");
            }
        }
        for name in [
            "range.jpg",
            "moth-catch.jpg",
            "sell-prompt.jpg",
            "range-landscape.jpg",
            "catch-screen-landscape.jpg",
            "range-maximized.jpg",
        ] {
            for frame in at_sizes(name) {
                assert!(!at_training(&frame).expect("a clean read"), "{name}");
            }
        }
    }

    fn pressed(offline: &Offline) -> Vec<Key> {
        offline.keys().into_iter().map(|(key, _)| key).collect()
    }

    #[test]
    fn a_start_in_the_range_leaves_it_without_a_respawn() {
        let offline = playing(["range.jpg"; 8].map(Cue::Show), true);
        let _ = run(&offline.context);
        assert_eq!(pressed(&offline).first(), Some(&Key::E));
        assert!(!pressed(&offline).contains(&Key::Escape));
    }

    #[test]
    fn a_death_in_training_starts_the_walk_back_at_once() {
        let died = "respawn-plot.jpg";
        let frames = ["training.jpg", died, died, died, died, died, "plot.jpg"];
        let offline = playing(frames.map(Cue::Show), true);
        let _ = run(&offline.context);
        assert_eq!(pressed(&offline).first(), Some(&Key::S));
    }

    #[test]
    fn ocr_a_failed_leave_read_is_not_leaving_training() {
        reads(&[Read::Fail]);
        assert!(at_training(&load("training.jpg")).is_err());
    }

    #[test]
    fn ocr_a_failed_read_on_the_way_to_training_is_not_retried() {
        let unreadable = offline(&[]);
        let mut trips = 0;
        let outcome = go_to_training(&unreadable.context, || {
            trips += 1;
            Err(Halt::Unreadable(wda_core::Error::new(FAILURE)))
        });
        assert!(matches!(outcome, Err(Halt::Unreadable(_))));
        assert_eq!(trips, 1);
        let lost = offline(&[]);
        let mut trips = 0;
        let outcome = go_to_training(&lost.context, || {
            trips += 1;
            if trips == 1 {
                return Err(wda_core::Error::new("Never saw the range").into());
            }
            Ok(None)
        });
        assert!(outcome.is_ok());
        assert_eq!(trips, 2);
        assert!(lost.reports.wait_for(1)[0].ends_with("-farm-retried.zip"));
    }
}
