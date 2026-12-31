use super::mine_farm::in_goblin_mine;
use super::{Feature, Stats, Target};
use crate::actions::aim::Facing;
use crate::actions::catch_screen::{Prompt, prompt};
use crate::actions::cutscene::shows_bars;
use crate::actions::plot::on_plot;
use crate::actions::walk::keys;
use crate::actions::{failed, is_scope_open};
use crate::controller::{Context, Halt, Outcome};
use crate::hotkey::Hotkey;
use crate::scope::label::find_label;
use crate::scope::view::HEIGHT;
use crate::sight::Seen;
use crate::text::{Ink, Region, find_word};
use countdown::{can_enter, next_chest};
use huss_input::{Hold, Key, MouseButton, Press, hold};
use room::Area;
pub use room::Eye;
use std::rc::Rc;
use std::time::{Duration, Instant};
use walk::{Step, Walker};
use wda_core::{Error, Image};

mod countdown;
mod room;
mod walk;

// 2027-01-02 14:00 in Berlin.
const EVENT_END: Duration = Duration::from_hours(499_693);
// Roblox takes a player out of the game after 20 minutes without any input.
const STAY_AWAKE: Duration = Duration::from_mins(10);
const LOOK_AGAIN: Duration = Duration::from_secs(20);
const AGREES: Duration = Duration::from_secs(2);
const TRIES: u32 = 3;
const AIM_TIMEOUT: Duration = Duration::from_secs(20);
const ON_TARGET: f64 = 0.02;
// The word over an animal shows only a moment after the crosshair gets there.
const CLEAR_LOOKS: u32 = 4;
const ROOM_TIMEOUT: Duration = Duration::from_secs(12);
const VIEW_TIMEOUT: Duration = Duration::from_secs(5);
// This one also waits for the cutscene of the chest, and a slow PC needs 3 s for the camera alone.
const FIRST_VIEW_TIMEOUT: Duration = Duration::from_secs(12);
// The blinking before the first hit makes the piles seem up to 12% larger or smaller.
const SAME_SIZE: f64 = 0.15;
const FADES_IN: Duration = Duration::from_secs(1);
const SCOPE_OPENS: Duration = Duration::from_secs(2);
const PILES_IN_VIEW: usize = 6;
const ROUND_TIMEOUT: Duration = Duration::from_secs(150);
const LOOKS_WITHOUT_ROOM: u32 = 20;
const BACK_TIMEOUT: Duration = Duration::from_secs(20);
const WAY_BACK_TIMEOUT: Duration = Duration::from_secs(10);
const HATCH_TRIES: u32 = 6;
const CLICK_AGAIN: Duration = Duration::from_millis(150);
const HATCH_STARTS: Duration = Duration::from_millis(1200);
const WALK_IN: Duration = Duration::from_millis(500);
const HATCH_TIMEOUT: Duration = Duration::from_secs(20);
const SEES_CORNER: Duration = Duration::from_secs(2);
const SCOPE_CLOSES: Duration = Duration::from_millis(600);
const NO_ROOM: &str = "The chest didn't open";
const IN_MINE: &str = "Leave the Goblin Mine first";

// The smaller the window, the lower the words are.
const BEST_EGG: Region = Region {
    left: 0.38,
    top: 0.02,
    width: 0.24,
    height: 0.24,
    ocr_heights: &[132.0, 192.0],
    ink: Ink::Bright(140),
};

fn in_room(frame: &Image) -> wda_core::Result<bool> {
    Ok(find_word(frame, &BEST_EGG, "BEST")?.is_some())
}

// A respawn in the Goblin Mine stays there. Its tunnel looks like the room, so rule out the room first.
fn without_plot(frame: &Image, error: Error) -> Halt {
    if in_goblin_mine(frame) {
        Halt::Done(IN_MINE.to_owned())
    } else {
        Halt::Failed(error)
    }
}

// In the room, a respawn leads back to its entrance. The piles show the room also where the words can't
// be read.
fn leaves_room(context: &Context, eye: &Eye) -> Outcome<bool> {
    match context.go_to_plot() {
        Err(Halt::Failed(error)) => {
            if in_room(&*context.grab()?).map_err(Halt::Unreadable)?
                || look_from_above(context, eye, VIEW_TIMEOUT)?
            {
                return Ok(false);
            }
            Err(without_plot(&*context.grab()?, error))
        }
        outcome => outcome.map(|()| true),
    }
}

#[derive(Clone, Copy)]
enum Chest {
    Here,
    Next(Duration),
}

// A single reading can be wrong by a digit.
fn look_for_chest(context: &Context) -> Outcome<Option<Chest>> {
    let mut last = None;
    context.wait_for(
        |frame| {
            let now = match next_chest(frame)? {
                Some(left) => Some(Chest::Next(left)),
                None => can_enter(frame)?.then_some(Chest::Here),
            };
            let agrees = match (last, now) {
                (Some(Chest::Here), Some(Chest::Here)) => true,
                (Some(Chest::Next(last)), Some(Chest::Next(now))) => now.abs_diff(last) <= AGREES,
                _ => false,
            };
            last = now.or(last);
            Ok(now.filter(|_| agrees))
        },
        LOOK_AGAIN,
    )
}

// While it waits, another feature can have the game.
fn wait_for_chest(context: &Context) -> Outcome<bool> {
    let mut awake = Instant::now();
    loop {
        context.status("Waiting for the next chest");
        match look_for_chest(context)? {
            Some(Chest::Here) => return Ok(true),
            Some(Chest::Next(left)) if context.rest(left) => return Ok(false),
            _ => {}
        }
        if awake.elapsed() > STAY_AWAKE {
            context.respawn()?;
            context.wait_for_spawn()?;
            context.go_to_plot()?;
            awake = Instant::now();
        }
    }
}

// While the scope still fades in, the model can't tell the chest.
fn sees_chest(context: &Context, eye: &Eye) -> Outcome<bool> {
    context.wait_until(|frame| Ok(eye.chest(frame)?.is_some()), FADES_IN)
}

// For a feature that is in the range anyway while this one rests.
pub fn shoot_if_due(context: &Context, latest: &mut Rc<Seen>) -> Outcome<bool> {
    if !context.is_due(FEATURE.id) {
        return Ok(false);
    }
    let eye = context.eye()?;
    if !sees_chest(context, eye)? {
        *latest = context.grab()?;
        return Ok(false);
    }
    context.wait_until(|frame| Ok(is_scope_open(frame)), SCOPE_OPENS)?;
    shoot(context, eye)
}

fn is_aimed(chest: &Area) -> bool {
    chest.middle.0.hypot(chest.middle.1) < ON_TARGET
}

// While the word of an animal shows, the game shoots the animal, also with the crosshair on the
// chest beside it. A shot at the chest never uses a Lucky Snipe.
fn shoot(context: &Context, eye: &Eye) -> Outcome<bool> {
    context.status("Shooting the chest");
    let mut facing = Facing::ahead();
    let mut looks_without_word = 0;
    let started = Instant::now();
    while started.elapsed() < AIM_TIMEOUT {
        let Some(frame) = context.open_scope()? else {
            return context.has_hit();
        };
        let Some(chest) = eye.chest(&frame).map_err(Halt::Unreadable)? else {
            looks_without_word = 0;
            context.next_grab()?;
            continue;
        };
        if !is_aimed(&chest) {
            looks_without_word = 0;
            let (x, y) = facing.place();
            let to = (x + chest.middle.0 * HEIGHT, y + chest.middle.1 * HEIGHT);
            facing.turn_to(context, to)?;
            context.next_grab()?;
            continue;
        }
        let has_word = find_label(&frame, |_| true)
            .map_err(Halt::Unreadable)?
            .is_some();
        looks_without_word = if has_word { 0 } else { looks_without_word + 1 };
        if looks_without_word >= CLEAR_LOOKS {
            context.click_here()?;
            // The black around the scope would pass for the bars of the cutscene.
            if context.wait_until(|frame| Ok(!is_scope_open(frame)), SCOPE_CLOSES)? {
                return context.has_hit();
            }
            looks_without_word = 0;
        } else {
            context.next_grab()?;
        }
    }
    Ok(false)
}

// The view is set while the picture still fades in. Only a cutscene of an animal can be skipped.
fn go_in(context: &Context, eye: &Eye) -> Outcome<bool> {
    context.status("Going in");
    let has_ended = context.wait_for(
        |frame| {
            if shows_bars(frame) {
                return Ok((prompt(frame)? == Some(Prompt::Skip)).then_some(false));
            }
            Ok(Some(!on_plot(frame)?))
        },
        ROOM_TIMEOUT,
    )?;
    if has_ended != Some(true) {
        return Ok(false);
    }
    Ok(look_from_above(context, eye, FIRST_VIEW_TIMEOUT)?
        || in_room(&*context.grab()?).map_err(Halt::Unreadable)?)
}

// The piles keep their size once the camera is as far away as it goes.
fn look_from_above(context: &Context, eye: &Eye, timeout: Duration) -> Outcome<bool> {
    let mut last = 0.0_f64;
    context.look_from_above(
        |frame| {
            let room = eye.room(frame)?;
            let size = room.usual_pile();
            let is_still = (size - last).abs() < SAME_SIZE * size;
            last = size;
            Ok(is_still && room.piles_from_above() >= PILES_IN_VIEW)
        },
        timeout,
    )
}

fn presses(step: Step) -> Vec<Press> {
    let mut held = vec![Press::Button(MouseButton::Left)];
    held.extend(keys(step.way));
    if step.jumps {
        held.push(Press::Key(Key::Space));
    }
    held
}

// The banner of another player's catch hides the words for 4 s. After a round, the way back to the plot
// takes 6 s.
fn has_ended(context: &Context) -> Outcome<bool> {
    let is_back = context.wait_for(
        |frame| {
            if in_room(frame)? {
                return Ok(Some(false));
            }
            Ok(on_plot(frame)?.then_some(true))
        },
        WAY_BACK_TIMEOUT,
    )?;
    Ok(is_back == Some(true))
}

fn play(context: &Context, eye: &Eye) -> Outcome {
    context.status("Breaking treasure");
    let started = Instant::now();
    let mut walker = Walker::default();
    let mut last = started;
    let mut looks_without_room = 0;
    let mut held = Hold::nothing(context)?;
    while started.elapsed() < ROUND_TIMEOUT {
        let frame = context.grab()?;
        let room = eye.room(&frame).map_err(Halt::Unreadable)?;
        if room.piles.is_empty() {
            looks_without_room += 1;
            if looks_without_room >= LOOKS_WITHOUT_ROOM
                && !in_room(&frame).map_err(Halt::Unreadable)?
            {
                held.change_to(&[])?;
                if has_ended(context)? {
                    break;
                }
                looks_without_room = 0;
                last = Instant::now();
                continue;
            }
        } else {
            looks_without_room = 0;
        }
        let seconds = frame.at().saturating_duration_since(last).as_secs_f64();
        last = frame.at();
        held.change_to(&presses(walker.next(&room, seconds)))?;
        // A character without health starts over at the entrance, with the camera behind it. If that isn't
        // it, a wall is still in the way.
        if walker.is_lost() {
            held.change_to(&[])?;
            if look_from_above(context, eye, VIEW_TIMEOUT)? {
                walker = Walker::default();
            } else {
                walker.walk_on();
            }
            context.status("Breaking treasure");
            last = Instant::now();
        }
    }
    held.release()
}

fn click_until_it_hatches(context: &Context) -> Outcome<bool> {
    let started = Instant::now();
    while started.elapsed() < HATCH_STARTS {
        context.click_here()?;
        if context.wait_until(|frame| Ok(shows_bars(frame)), CLICK_AGAIN)? {
            return Ok(true);
        }
    }
    Ok(false)
}

// The game puts the player in front of the pen with the egg in the hand. It goes where the pointer is,
// and through the eyes of the character that is right ahead, in the pen, without a step.
fn hatch(context: &Context) -> Outcome {
    context.status("Hatching the egg");
    let is_back = |frame: &Image| Ok(!shows_bars(frame) && on_plot(frame)?);
    if context.wait_until(is_back, BACK_TIMEOUT)? {
        context.zoom_into_own_eyes()?;
        for attempt in 0..HATCH_TRIES {
            if click_until_it_hatches(context)? {
                break;
            }
            if attempt == 0 {
                context.look_through_own_eyes()?;
                continue;
            }
            hold(context, Key::W, || {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "The next clicks show whether it was far enough"
                )]
                context.signal.sleep(WALK_IN)
            })?;
        }
        let deadline = Instant::now() + HATCH_TIMEOUT;
        while Instant::now() < deadline {
            let frame = context.next_grab()?;
            if prompt(&frame).map_err(Halt::Unreadable)?.is_some() {
                context.click_here()?;
            } else if is_back(&frame).map_err(Halt::Unreadable)? {
                break;
            }
        }
    }
    context.zoom_out_of_own_eyes()
}

fn enter(context: &Context, eye: &Eye) -> Outcome<bool> {
    for _ in 0..TRIES {
        context.respawn()?;
        context.enter_range()?;
        if shoot(context, eye)? && go_in(context, eye)? {
            return Ok(true);
        }
        context.retry(NO_ROOM);
        match leaves_room(context, eye) {
            Ok(true) => {}
            Ok(false) => return go_in(context, eye),
            Err(Halt::Failed(_)) => return failed(NO_ROOM),
            Err(halt) => return Err(halt),
        }
        if !context.wait_until(can_enter, SEES_CORNER)? {
            break;
        }
    }
    Ok(false)
}

fn is_inside(frame: &Image) -> wda_core::Result<bool> {
    Ok(shows_bars(frame) || in_room(frame)?)
}

// Another feature may have shot the chest already, or the run was interrupted inside.
fn run(context: &Context) -> Outcome {
    let eye = context.eye()?;
    let mut has_shot = is_inside(&*context.grab()?).map_err(Halt::Unreadable)?;
    loop {
        let is_in = if std::mem::take(&mut has_shot) || !leaves_room(context, eye)? {
            go_in(context, eye)?
        } else if wait_for_chest(context)? {
            enter(context, eye)?
        } else {
            return Ok(());
        };
        if is_in {
            play(context, eye)?;
            context.record();
            hatch(context)?;
        }
    }
}

pub const FEATURE: Feature = Feature {
    id: "chest-farm",
    name: "Chest farm",
    hotkey: Hotkey::F5,
    ends: Some(EVENT_END),
    hands_over: false,
    targets: &[Target {
        id: "chest-farm",
        name: "",
        goal: "",
        stats: Stats {
            label: "Chests",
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
    use crate::controller::tests::{Cue, offline, playing};
    use huss_fixtures::{at_sizes, load};

    #[test]
    fn only_the_room_shows_the_best_egg() {
        for (name, expected) in [
            ("chest-room-lane.jpg", true),
            ("chest-room-six.jpg", true),
            ("chest-room-ring.jpg", true),
            ("chest-scope.jpg", false),
            ("plot.jpg", false),
            ("range.jpg", false),
        ] {
            for frame in at_sizes(name) {
                let seen = in_room(&frame).expect("a clean read");
                assert_eq!(seen, expected, "{name} at {}px", frame.width);
            }
        }
    }

    #[test]
    fn the_best_egg_is_lower_in_a_small_window_and_higher_in_a_large_one() {
        for (name, expected) in [
            ("chest-room-small-window.jpg", true),
            ("chest-room-large-window.jpg", true),
            ("chest-egg-hatching.jpg", false),
        ] {
            let seen = in_room(&load(name)).expect("a clean read");
            assert_eq!(seen, expected, "{name}");
        }
    }

    #[test]
    fn only_the_plot_ends_a_round() {
        let banner = "chest-room-banner.jpg";
        let cutscene = "chest-way-back.jpg";
        for (frames, expected) in [
            ([banner, banner, "chest-room-lane.jpg"], false),
            ([cutscene, cutscene, "plot.jpg"], true),
        ] {
            let offline = offline(&frames);
            let has_ended = has_ended(&offline.context);
            assert!(
                matches!(has_ended, Ok(ended) if ended == expected),
                "{frames:?}"
            );
        }
    }

    #[test]
    fn a_respawn_in_the_room_does_not_leave_it() {
        let room = "chest-room-lane.jpg";
        let stays = [
            Cue::Show(room),
            Cue::Show("menu-respawn.jpg"),
            Cue::ShowUntil(Key::S, room),
        ];
        let offline = playing(stays, true);
        let eye = Eye::load().expect("a model Windows can run");
        assert!(matches!(leaves_room(&offline.context, &eye), Ok(false)));
    }

    #[test]
    fn a_start_in_the_goblin_mine_tells_the_player_to_leave_it() {
        for (name, is_in_mine) in [
            ("mine-gate.jpg", true),
            ("mine-tunnel.jpg", true),
            ("mine-above.jpg", true),
            ("range.jpg", false),
        ] {
            let halt = without_plot(&load(name), Error::new("Never saw the INDEX button"));
            let tells =
                matches!(halt, Halt::Done(message) if message == "Leave the Goblin Mine first");
            assert_eq!(tells, is_in_mine, "{name}");
        }
    }

    #[test]
    fn the_model_sees_the_piles_and_every_kind_of_attack() {
        let eye = Eye::load().expect("a model Windows can run");
        for (name, warnings, has_ring) in [
            ("chest-room-lane.jpg", 1, false),
            ("chest-room-six.jpg", 6, false),
            ("chest-room-ring.jpg", 0, true),
        ] {
            for frame in at_sizes(name) {
                let room = eye.room(&frame).expect("a model that runs");
                let width = frame.width;
                assert!(room.piles.len() >= 3, "{name} at {width}px");
                assert_eq!(room.warnings.len(), warnings, "{name} at {width}px");
                assert_eq!(room.ring.is_some(), has_ring, "{name} at {width}px");
            }
        }
    }

    #[test]
    fn it_sees_a_hit_on_a_pile_under_a_wing_of_the_dragon() {
        let eye = Eye::load().expect("a model Windows can run");
        for (name, expected) in [
            ("chest-room-wing-hit.jpg", true),
            ("chest-room-wing.jpg", false),
        ] {
            let room = eye.room(&load(name)).expect("a model that runs");
            assert_eq!(room.is_hitting, expected, "{name}");
        }
    }

    #[test]
    fn it_finds_a_chest_that_the_first_look_misses() {
        let eye = Eye::load().expect("a model Windows can run");
        let offline = offline(&["range.jpg", "chest-scope.jpg"]);
        assert!(matches!(sees_chest(&offline.context, &eye), Ok(true)));
    }

    #[test]
    fn the_model_sees_the_chest_in_the_scope() {
        let eye = Eye::load().expect("a model Windows can run");
        for frame in at_sizes("chest-scope.jpg") {
            let chest = eye.chest(&frame).expect("a model that runs");
            assert!(chest.is_some(), "{}px", frame.width);
        }
        for frame in at_sizes("range.jpg") {
            let chest = eye.chest(&frame).expect("a model that runs");
            assert!(chest.is_none(), "{}px", frame.width);
        }
    }
}
