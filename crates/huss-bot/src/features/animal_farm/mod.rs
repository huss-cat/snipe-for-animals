use super::{Feature, Stats, Target, chest_farm};
use crate::actions::aim::Turn;
use crate::actions::catch_screen::is_catch_screen;
use crate::actions::cutscene::{is_black, shows_bars};
use crate::actions::done;
use crate::actions::event_popup::shows_event_popup;
use crate::actions::plot::on_plot;
use crate::actions::shows_leave;
use crate::controller::{Context, Halt, Outcome};
use crate::hotkey::Hotkey;
use crate::sight::Seen;
use aim::at_animal;
use huss_input::{Key, hold, move_by};
use std::rc::Rc;
use std::time::{Duration, Instant};

mod aim;

const REACH_RANGE_TIMEOUT: Duration = Duration::from_secs(10);
const CUTSCENE: Duration = Duration::from_millis(1500);
const FIRST_AIM: Duration = Duration::from_millis(150);
const SHOT_GAP: Duration = Duration::from_millis(10);
const SHOTS_PER_LOOK: u32 = 2;
// After a miss the gun fires again 370 ms after the shot. Until then the aim can rest.
const RELOAD: Duration = Duration::from_millis(330);
const HIT_TIMEOUT: Duration = Duration::from_secs(10);
// A catch that can be skipped is dark long before this.
const SKIP_TIMEOUT: Duration = Duration::from_millis(650);
const ROLL_TIMEOUT: Duration = Duration::from_secs(40);
const LOOK_GAP: Duration = Duration::from_millis(2);
const FAILURES: u32 = 3;
const NEVER_IN_RANGE: &str =
    "Walking back never reached the range. Animal farm needs a plot where S leads straight into it";
const CATCH_NEVER_ENDED: &str = "The catch never ended";

const LUCKY_LEFT_ON: &str =
    "A Lucky Snipe is still on. Start Auto catch once, it turns it off before it shoots";

enum End {
    EquipDue,
    ChestHit,
    CantSkip,
    EventPopup,
    Failed(&'static str),
}

// The first picture after the gun animation is too dark to read, but good enough to aim. When the game
// froze through the animation, only the range itself tells.
fn reach_range(context: &Context) -> Outcome<Option<Rc<Seen>>> {
    let deadline = Instant::now() + REACH_RANGE_TIMEOUT;
    let mut cutscene: Option<Instant> = None;
    while Instant::now() < deadline {
        let frame = context.grab()?;
        if shows_bars(&frame) {
            cutscene.get_or_insert_with(Instant::now);
        } else if cutscene
            .take()
            .is_some_and(|start| start.elapsed() > CUTSCENE)
            || shows_leave(&frame).map_err(Halt::Unreadable)?
        {
            return Ok(Some(frame));
        }
        #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
        context.signal.sleep(LOOK_GAP)?;
    }
    Ok(None)
}

fn shoot(context: &Context, turn: Turn, first: Rc<Seen>) -> Outcome<Option<End>> {
    let opened = Instant::now();
    context.status("Shooting");
    let detector = context.detector()?;
    let mut aimed: Option<Instant> = None;
    let mut first = Some(first);
    while opened.elapsed() < HIT_TIMEOUT {
        let frame = first.take().map_or_else(|| context.grab(), Ok)?;
        if shows_bars(&frame) {
            return Ok(None);
        }
        if aimed.is_none_or(|at| at.elapsed() > RELOAD) {
            if shows_event_popup(&frame).map_err(Halt::Unreadable)? {
                return Ok(Some(End::EventPopup));
            }
            let turn =
                at_animal(detector, &frame, turn, aimed.is_some()).map_err(Halt::Unreadable)?;
            if turn.is_none() && aimed.is_none() && opened.elapsed() < FIRST_AIM {
                continue;
            }
            aimed.get_or_insert_with(Instant::now);
            if let Some((across, down)) = turn {
                move_by(context, across, down)?;
                // A click before the game has drawn the turn fires where it aimed before.
                context.grab()?;
            }
        }
        for _ in 0..SHOTS_PER_LOOK {
            context.click_here()?;
            #[expect(clippy::disallowed_methods, reason = "The time between two clicks")]
            context.signal.sleep(SHOT_GAP)?;
        }
    }
    Ok(Some(End::Failed("Never hit an animal in the range")))
}

fn has_ended(frame: &Seen) -> Outcome<bool> {
    Ok(!shows_bars(frame) && on_plot(frame).map_err(Halt::Unreadable)?)
}

fn skip_catch(context: &Context) -> Outcome<Option<End>> {
    let hit = Instant::now();
    let mut skipping = false;
    while hit.elapsed() < ROLL_TIMEOUT {
        context.click_here()?;
        let frame = context.grab()?;
        if has_ended(&frame)? {
            return Ok(None);
        }
        skipping |= is_black(&frame);
        if !skipping && hit.elapsed() > SKIP_TIMEOUT {
            return Ok(Some(End::CantSkip));
        }
    }
    Ok(Some(End::Failed(CATCH_NEVER_ENDED)))
}

// The dice roll plays on over a respawn, longer the more dice the gun has. A character that walks before
// it ends goes where the camera of the roll looks, so S has to be up until then.
fn leave_roll(context: &Context) -> Outcome<bool> {
    context.status("Can't skip this catch. Respawning");
    spawn(context)?;
    let stands = Instant::now();
    while stands.elapsed() < ROLL_TIMEOUT {
        let frame = context.next_grab()?;
        if is_black(&frame) || has_ended(&frame)? {
            return Ok(true);
        }
        if is_catch_screen(&frame).map_err(Halt::Unreadable)? {
            context.click_here()?;
        }
    }
    Ok(false)
}

fn farm(context: &Context, failures: &mut u32) -> Outcome<End> {
    loop {
        context.status("Walking into range");
        let turn = Turn::from_settings();
        let Some(mut first) = reach_range(context)? else {
            return Ok(End::Failed(NEVER_IN_RANGE));
        };
        if chest_farm::shoot_if_due(context, &mut first)? {
            return Ok(End::ChestHit);
        }
        if let Some(end) = shoot(context, turn, first)? {
            return Ok(end);
        }
        context.record();
        context.caught();
        *failures = 0;
        context.status("Skipping the catch");
        if let Some(end) = skip_catch(context)? {
            return Ok(end);
        }
        if context.is_equip_due() {
            return Ok(End::EquipDue);
        }
    }
}

fn spawn(context: &Context) -> Outcome {
    context.respawn()?;
    context.wait_for_spawn()
}

fn spawn_after_failure(context: &Context) -> Outcome {
    let spawned = spawn(context);
    unless_ended(context, spawned)
}

// A slow game can end the catch by itself during the respawn. The character is on the plot then all the same.
fn unless_ended(context: &Context, spawned: Outcome) -> Outcome {
    match spawned {
        Err(Halt::Failed(_)) if has_ended(&*context.grab()?)? => Ok(()),
        spawned => spawned,
    }
}

// The pistol's view doesn't show whether a Lucky Snipe is on.
fn run(context: &Context) -> Outcome {
    if context.rare_spawns().left_on {
        return done(LUCKY_LEFT_ON);
    }
    let mut failures = 0;
    context.detector()?;
    if context.is_on(chest_farm::FEATURE.id) {
        context.eye()?;
    }
    spawn(context)?;
    loop {
        context.equip_when_due()?;
        let end = hold(context, Key::S, || farm(context, &mut failures))?;
        let failure = match end {
            End::EquipDue => continue,
            End::ChestHit => return Ok(()),
            End::EventPopup => {
                context.close_event_popup()?;
                spawn(context)?;
                continue;
            }
            End::CantSkip if leave_roll(context)? => continue,
            End::CantSkip => CATCH_NEVER_ENDED,
            End::Failed(failure) => failure,
        };
        failures += 1;
        if failures == FAILURES {
            return Err(wda_core::Error::new(failure).into());
        }
        context.retry(failure);
        spawn_after_failure(context)?;
    }
}

pub const FEATURE: Feature = Feature {
    id: "animal-farm",
    name: "Animal farm",
    hotkey: Hotkey::F8,
    ends: None,
    hands_over: true,
    targets: &[Target {
        id: "animal-farm",
        name: "",
        goal: "",
        stats: Stats {
            label: "Animals",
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
    use crate::controller::tests::{Cue, playing};

    #[test]
    fn it_never_shoots_at_an_event_popup() {
        let offline = playing(["join-event.png"; 5].map(Cue::Show), true);
        let Ok(first) = offline.context.grab() else {
            panic!("no picture");
        };
        let shot = shoot(&offline.context, Turn::from_settings(), first);
        assert!(shot.is_ok());
        assert_eq!(offline.clicks().len(), 0);
    }

    #[test]
    fn it_never_shoots_with_a_lucky_snipe_that_was_left_on() {
        let offline = playing(Vec::new(), true);
        assert!(offline.context.save_lucky_left_on(true));
        let Err(Halt::Done(message)) = run(&offline.context) else {
            panic!("it started or failed");
        };
        assert_eq!(message, LUCKY_LEFT_ON);
        assert_eq!(offline.keys().len() + offline.clicks().len(), 0);
    }

    #[test]
    fn it_shoots_after_a_gun_animation_that_the_game_mostly_froze_through() {
        for name in ["pistol-treasure-chest.jpg", "lucky-on-bandit-six.jpg"] {
            let offline = playing(["moth-catch.jpg", name].map(Cue::Show), true);
            let reached = reach_range(&offline.context);
            assert!(matches!(reached, Ok(Some(_))), "{name}");
        }
    }

    #[test]
    fn a_catch_screen_after_the_roll_is_clicked_away() {
        let catch = "catch-screen.png";
        let asked = ["menu-main.jpg", "menu-respawn.jpg"];
        let dead = ["respawn-red.jpg"; 2];
        let after = asked
            .into_iter()
            .chain(dead)
            .chain([catch, catch, "plot.jpg"]);
        let roll = Cue::ShowUntil(Key::Escape, "luck-roll.png");
        let offline = playing([roll].into_iter().chain(after.map(Cue::Show)), true);
        assert!(matches!(leave_roll(&offline.context), Ok(true)));
        assert_eq!(offline.clicks(), [catch]);
    }

    #[test]
    fn a_respawn_that_failed_only_matters_while_the_catch_still_plays() {
        for (shown, goes_on) in [("plot.jpg", true), ("catch-screen.png", false)] {
            let offline = playing([Cue::Show(shown)], true);
            let failed = Err(wda_core::Error::new("The character didn't respawn").into());
            let outcome = unless_ended(&offline.context, failed);
            assert_eq!(outcome.is_ok(), goes_on, "{shown}");
        }
    }

    #[test]
    fn it_walks_back_only_once_the_roll_is_over() {
        for (last, is_over) in [
            ("roll-outlives-respawn.jpg", false),
            ("roll-ends-after-respawn.jpg", true),
            ("plot.jpg", true),
        ] {
            let asked = ["menu-main.jpg", "menu-respawn.jpg"];
            let dead = ["respawn-red.jpg"; 2];
            let rolling = ["roll-outlives-respawn.jpg"; 3];
            let after = asked
                .into_iter()
                .chain(dead)
                .chain(rolling)
                .chain([last; 3]);
            let roll = Cue::ShowUntil(Key::Escape, "luck-roll.png");
            let offline = playing([roll].into_iter().chain(after.map(Cue::Show)), true);
            let left = leave_roll(&offline.context);
            assert_eq!(matches!(left, Ok(true)), is_over, "{last}");
        }
    }
}
