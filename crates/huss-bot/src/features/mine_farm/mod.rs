use super::{Feature, Stats, Target};
use crate::actions::walk::{Place, keys};
use crate::actions::{done, failed};
use crate::controller::{Context, Halt, Outcome};
use crate::hotkey::Hotkey;
pub use eye::Eye;
use huss_input::{Hold, Key, MouseButton, Point, Press, hold, move_toward, tap};
use miner::{Act, Look, Miner};
use std::time::{Duration, Instant};

mod eye;
mod lamp;
mod map;
mod miner;
mod place;
mod screen;
mod tracker;

// 2027-01-02 14:00 in Berlin.
const EVENT_END: Duration = Duration::from_hours(499_693);
// In small windows, Roblox's messages about the lower graphics cover the tank for some seconds.
const FINDS_TANK: Duration = Duration::from_secs(10);
const VIEW_TIMEOUT: Duration = Duration::from_secs(8);
const THINGS_IN_VIEW: usize = 3;
const SAME_SIZE: f64 = 0.1;
// In window heights a second.
const POINTER_SPEED: f64 = 3.0;
const POINTER_IS_NEAR: f64 = 0.1;
const PRESS_STARTS: Duration = Duration::from_millis(1500);
// The tank is gone for a moment in the scene of the press on some PCs, and for good when the mine closes.
const TANK_COMES_BACK: Duration = Duration::from_secs(8);
const TAKES_IN_HAND: Duration = Duration::from_secs(1);
// After two times it is again as it was, in case only the frame around it is hidden.
const TAKES: u32 = 2;
const WALKS_IN: Duration = Duration::from_secs(20);
const READS_TIME_EVERY: Duration = Duration::from_secs(1);
// The walk to the press takes up to 15 seconds, and its scene 6.
const LAST_PRESS: u64 = 35;
const NOT_IN_MINE: &str = "Walk into the Goblin Mine first";
const NOTHING: &str = "Nothing";
// What can start when the mine closes, each with its name on the card.
const NEXT: [(&str, &str); 4] = [
    ("auto-train", "Auto x2"),
    ("auto-catch", "Auto catch"),
    ("animal-farm", "Animal farm"),
    ("chest-farm", "Chest farm"),
];
const CHOICES: [&str; NEXT.len() + 1] = {
    let mut choices = [NOTHING; NEXT.len() + 1];
    let mut next = 0;
    while next < NEXT.len() {
        choices[next + 1] = NEXT[next].1;
        next += 1;
    }
    choices
};

fn look_down(context: &Context, eye: &Eye) -> Outcome<bool> {
    let mut last = 0.0_f64;
    context.look_from_above(
        |frame| {
            let view = eye.look(frame)?;
            let size = view.usual_size();
            let is_still = (size - last).abs() < SAME_SIZE * size;
            last = size;
            Ok(is_still && view.count() >= THINGS_IN_VIEW)
        },
        VIEW_TIMEOUT,
    )
}

// A single reading can be wrong by a digit.
#[derive(Default)]
struct Closing {
    read_at: Option<Instant>,
    is_soon: [bool; 2],
}

impl Closing {
    fn is_near(&mut self, frame: &wda_core::Image) -> wda_core::Result<bool> {
        if self
            .read_at
            .is_none_or(|at| at.elapsed() >= READS_TIME_EVERY)
        {
            self.read_at = Some(Instant::now());
            let is_soon = screen::closes_in(frame)?.is_some_and(|left| left <= LAST_PRESS);
            self.is_soon = [self.is_soon[1], is_soon];
        }
        Ok(self.is_soon == [true, true])
    }
}

fn point_at(context: &Context, place: Place, seconds: f64) -> Outcome<bool> {
    let client = context.roblox().client()?;
    let height = f64::from(client.height);
    let target = Point::new(
        f64::from(client.x) + f64::from(client.width) / 2.0 + place.0 * height,
        f64::from(client.y) + (0.5 + place.1) * height,
    );
    let step = (POINTER_SPEED * seconds).max(POINTER_IS_NEAR) * height;
    move_toward(context, target, step)
}

fn act_on(
    context: &Context,
    held: &mut Hold<Context>,
    act: Act,
    seconds: f64,
    is_burning: &mut bool,
) -> Outcome {
    let mut wanted: Vec<Press> = keys(act.way).collect();
    if act.jumps {
        wanted.push(Press::Key(Key::Space));
    }
    *is_burning = match act.burns {
        Some(place) => point_at(context, place, seconds)? || *is_burning,
        None => false,
    };
    if *is_burning {
        wanted.push(Press::Button(MouseButton::Left));
    }
    held.change_to(&wanted)
}

// The game has the flamethrower in the first slot, and usually in the hand of whoever comes in.
fn take_flamethrower(context: &Context) -> Outcome {
    tap(context, Key::One)?;
    context.wait_until(|frame| Ok(screen::has_item_in_hand(frame)), TAKES_IN_HAND)?;
    Ok(())
}

fn collect(context: &Context) -> Outcome {
    context.status("Pressing the gold into coins");
    let has_started = hold(context, Key::E, || {
        context.wait_until(|frame| Ok(!screen::can_collect(frame)?), PRESS_STARTS)
    })?;
    context.status(if has_started {
        "Pressing the gold into coins"
    } else {
        "The press didn't start. Trying again"
    });
    Ok(())
}

pub fn in_goblin_mine(frame: &wda_core::Image) -> bool {
    screen::in_mine(frame) || screen::in_tunnel(frame)
}

fn walk_in(context: &Context) -> Outcome {
    context.status("Walking into the mine");
    let has_left = hold(context, Key::W, || {
        context.wait_until(|frame| Ok(!screen::in_tunnel(frame)), WALKS_IN)
    })?;
    if !has_left {
        return failed("Couldn't walk into the mine");
    }
    context.status("Melting crystals");
    Ok(())
}

// Ends when the tank is gone for good, because the game brings the player home.
fn play(context: &Context, eye: &Eye) -> Outcome {
    let mut miner = Miner::new();
    let mut closing = Closing::default();
    let mut last = Instant::now();
    let mut pressed: Option<f64> = None;
    let mut is_burning = false;
    let mut takes = 0;
    let mut held = Hold::nothing(context)?;
    context.status("Melting crystals");
    loop {
        let frame = context.grab()?;
        let Some(tank) = screen::tank(&frame).map_err(Halt::Unreadable)? else {
            held.change_to(&[])?;
            is_burning = false;
            if screen::in_tunnel(&frame) {
                walk_in(context)?;
                miner.came_in();
            } else if !context.wait_until(|frame| Ok(in_goblin_mine(frame)), TANK_COMES_BACK)? {
                return Ok(());
            }
            last = Instant::now();
            continue;
        };
        if pressed.is_some_and(|before| tank < before / 2.0) {
            pressed = None;
            context.record();
            context.status("Melting crystals");
        }
        if screen::has_item_in_hand(&frame) {
            takes = 0;
        } else if pressed.is_none() && takes < TAKES {
            is_burning = false;
            takes += 1;
            held.change_to(&[])?;
            take_flamethrower(context)?;
            continue;
        }
        miner.sees_through(screen::free(&frame));
        let view = eye.look(&frame).map_err(Halt::Unreadable)?;
        let look = Look {
            crystals: view.crystals,
            lights: view.lights,
            press: view.press,
            tank,
            can_collect: miner.is_at_press()
                && screen::can_collect(&frame).map_err(Halt::Unreadable)?,
            is_closing: closing.is_near(&frame).map_err(Halt::Unreadable)?,
        };
        let seconds = frame.at().saturating_duration_since(last).as_secs_f64();
        last = frame.at();
        let act = miner.next(&look, seconds);
        if act.collects {
            is_burning = false;
            held.change_to(&[])?;
            collect(context)?;
            pressed = Some(tank);
        } else if let Some(degrees) = act.turns {
            is_burning = false;
            held.change_to(&[])?;
            context.turn_view(degrees)?;
        } else {
            act_on(context, &mut held, act, seconds, &mut is_burning)?;
        }
    }
}

fn find_mine(context: &Context, timeout: Duration) -> Outcome {
    if !context.wait_until(|frame| Ok(screen::in_mine(frame)), timeout)? {
        return done(NOT_IN_MINE);
    }
    Ok(())
}

fn run(context: &Context) -> Outcome {
    find_mine(context, FINDS_TANK)?;
    let eye = context.mine_eye()?;
    context.status("Looking around the mine");
    look_down(context, eye)?;
    play(context, eye)?;
    let next = context.choice().checked_sub(1).map(|next| NEXT[next].0);
    context.hand_on(next);
    Ok(())
}

pub const FEATURE: Feature = Feature {
    id: "mine-farm",
    name: "Mine farm",
    hotkey: Hotkey::F4,
    ends: Some(EVENT_END),
    hands_over: false,
    targets: &[Target {
        id: "mine-farm",
        name: "",
        goal: "Start in the mine",
        stats: Stats {
            label: "Tanks",
            tries: None,
        },
        choice_name: "When finished",
        choices: &CHOICES,
        run,
    }],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::End;
    use crate::controller::tests::card_and_reports_after;
    use crate::features::ALL;

    #[test]
    fn a_start_outside_the_mine_tells_the_player_without_a_report() {
        let (card, reports) = card_and_reports_after("outside-the-mine", |context| {
            find_mine(context, Duration::ZERO)
        });
        let card = card.expect("a message");
        assert_eq!(card.text, "Walk into the Goblin Mine first");
        assert_eq!(reports, Vec::<String>::new());
        assert_eq!(card.end, End::Done);
    }

    #[test]
    fn every_other_feature_can_start_when_the_mine_closes() {
        let others: Vec<(&str, &str)> = ALL
            .iter()
            .filter(|feature| feature.id != FEATURE.id)
            .map(|feature| (feature.id, feature.name))
            .collect();
        assert_eq!(others, NEXT);
    }
}
