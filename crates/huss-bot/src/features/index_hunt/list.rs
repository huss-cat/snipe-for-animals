use super::window::{
    IndexWindow, ROW_PITCH, Reward, SHOWN, Tab, Unlocked, ZONE_PITCH, animals_of, find, is_full,
    needed, owned,
};
use crate::actions::{done, failed, index_button};
use crate::controller::{Context, Halt, Outcome};
use crate::sight::Seen;
use huss_input::scroll;
use huss_notifier::animals::ANIMALS;
use huss_notifier::game::AREAS;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wda_core::Image;

const OPEN_TIMEOUT: Duration = Duration::from_millis(2500);
const LIST_TIMEOUT: Duration = Duration::from_secs(4);
const UNLOCKED_TIMEOUT: Duration = Duration::from_secs(1);
const SCROLL_TRIES: u32 = 8;
const TOP: std::ops::RangeInclusive<f64> = 246.0..=385.0;
const AIMED_TOP: f64 = 316.0;
const END: f64 = ZONE_PITCH * 40.0;
const LAST_FIRST_ROW: f64 = 150.0;
const WHOLE_TOP: f64 = 385.0;
const LAST_ROWS_TOP: f64 = 125.0;
const CARD_TIMEOUT: Duration = Duration::from_millis(600);
const REWARD_TIMEOUT: Duration = Duration::from_millis(1200);
const UNREAD_ZONES: u32 = 3;
const ROW: usize = 4;
const STILL_FOR: Duration = Duration::from_millis(100);
const GONE: &str = "The Animal Index closed or moved";

#[derive(Clone)]
pub struct Goal {
    pub zone: usize,
    pub need: Vec<&'static str>,
}

pub struct Shown {
    unlocked: Unlocked,
    goal: Goal,
}

impl Goal {
    pub fn can_be_found(&self) -> bool {
        self.need.iter().any(|name| !is_announced(name))
    }
}

// Ascended and Infinite animals only come as spawns that the game announces to everyone.
pub fn is_announced(name: &str) -> bool {
    ANIMALS
        .iter()
        .any(|animal| animal.name == name && matches!(animal.rarity, "ASCENDED" | "INFINITE"))
}

// The window pops open, slowly at first. So it stands still only once it has been in the same
// place for a while, not when two frames in a row look the same.
struct Still<T> {
    since: Option<(T, Instant)>,
}

impl<T> Still<T> {
    fn new() -> Self {
        Self { since: None }
    }

    fn is_still(&mut self, now: T, at: Instant, is_same: impl Fn(&T, &T) -> bool) -> bool {
        match &self.since {
            Some((first, since)) if is_same(first, &now) => {
                at.saturating_duration_since(*since) >= STILL_FOR
            }
            _ => {
                self.since = Some((now, at));
                false
            }
        }
    }
}

fn settled(context: &Context, timeout: Duration) -> Outcome<Option<IndexWindow>> {
    let deadline = context.signal.now() + timeout;
    let mut still = Still::new();
    let mut frame = context.grab()?;
    loop {
        let now = find(&frame);
        if let Some(window) = now
            && still.is_still(window, frame.at(), IndexWindow::is_at)
        {
            return Ok(now);
        }
        if now.is_none() && context.signal.now() >= deadline {
            return Ok(None);
        }
        frame = context.next_grab()?;
    }
}

pub(super) fn open(context: &Context) -> Outcome<IndexWindow> {
    if let Some(window) = settled(context, Duration::ZERO)? {
        return Ok(window);
    }
    context.go_to_plot()?;
    if context.press(index_button, |frame| Ok(find(frame).is_some()))?
        && let Some(window) = settled(context, OPEN_TIMEOUT)?
    {
        return Ok(window);
    }
    failed("Couldn't open the Animal Index")
}

// The index opens on the tab it was left on.
pub(super) fn pick(context: &Context, window: IndexWindow, tab: Tab) -> Outcome<IndexWindow> {
    if window.shows(&*context.grab()?, tab) {
        return Ok(window);
    }
    let button = |frame: &Image| Ok(find(frame).map(|window| window.tab_button(frame, tab)));
    let shows = |frame: &Image| Ok(find(frame).is_some_and(|window| window.shows(frame, tab)));
    if context.press(button, shows)?
        && let Some(window) = settled(context, OPEN_TIMEOUT)?
    {
        return Ok(window);
    }
    failed(format!(
        "Couldn't open the {} tab of the Animal Index",
        tab.name()
    ))
}

pub(super) fn close(context: &Context) -> Outcome {
    let button = |frame: &Image| Ok(find(frame).map(|window| window.close_button(frame)));
    if context.press(button, |frame| Ok(find(frame).is_none()))? {
        return Ok(());
    }
    failed("Couldn't close the Animal Index")
}

struct Place {
    frame: Rc<Seen>,
    top: f64,
}

pub(super) struct List<'run> {
    pub(super) context: &'run Context,
    pub(super) window: IndexWindow,
}

impl List<'_> {
    fn place(&self) -> Outcome<Place> {
        let deadline = self.context.signal.now() + LIST_TIMEOUT;
        let mut last: Option<f64> = None;
        let mut frame = self.context.grab()?;
        loop {
            let now = self.window.list_top(&frame);
            if let Some((top, last)) = now.zip(last)
                && (top - last).abs() < 3.0
            {
                return Ok(Place { frame, top });
            }
            if self.context.signal.now() >= deadline {
                return failed("Couldn't read the list in the Animal Index");
            }
            last = now;
            frame = self.context.next_grab()?;
        }
    }

    pub(super) fn unlocked(&self) -> Outcome<Option<Unlocked>> {
        let mut last = None;
        self.context.wait_for(
            |frame| {
                let now = self.window.unlocked(frame)?;
                let same = now.filter(|_| now == last);
                last = now;
                Ok(same)
            },
            UNLOCKED_TIMEOUT,
        )
    }

    fn zone(&self, place: &Place, top: f64) -> Outcome<Option<usize>> {
        self.window
            .zone(&place.frame, top)
            .map_err(Halt::Unreadable)
    }

    fn here(&self) -> Outcome<Option<(Rc<Seen>, IndexWindow)>> {
        let frame = self.context.grab()?;
        let window = find(&frame).filter(|window| window.is_at(&self.window));
        Ok(window.map(|window| (frame, window)))
    }

    pub(super) fn scroll(&self, down: f64) -> Outcome {
        let Some((frame, window)) = self.here()? else {
            return failed(GONE);
        };
        self.context.hover(window.list(&frame))?;
        scroll(self.context, window.wheel(&frame, down))
    }

    fn go_to(&self, zone: usize) -> Outcome<Option<Place>> {
        for _ in 0..SCROLL_TRIES {
            let place = self.place()?;
            let here = self.zone(&place, place.top)?;
            if here == Some(zone) && TOP.contains(&place.top) {
                return Ok(Some(place));
            }
            // At the end of the list the name of the last zone is out of view.
            let far = here.map_or(-ZONE_PITCH / 2.0, |here| {
                (zone as f64 - here as f64) * ZONE_PITCH
            });
            self.scroll(far + place.top - AIMED_TOP)?;
        }
        Ok(None)
    }

    fn points(
        &self,
        frame: &Seen,
        top: f64,
        names: &[&'static str],
        first: usize,
    ) -> Outcome<Vec<f64>> {
        names
            .iter()
            .enumerate()
            .map(|(place, name)| {
                self.window
                    .missing_score(frame, top, place + first, name)
                    .map_err(Halt::Unreadable)
            })
            .collect()
    }

    fn missing(&self, zone: usize) -> Outcome<Option<(Place, Vec<&'static str>)>> {
        let names = animals_of(zone);
        if names.len() > SHOWN {
            return self.missing_in_tall(zone, &names);
        }
        let Some(place) = self.go_to(zone)? else {
            return Ok(None);
        };
        let fill = (place.top <= WHOLE_TOP).then(|| self.window.bar_fill(&place.frame, place.top));
        if fill.is_some_and(is_full) {
            return Ok(Some((place, Vec::new())));
        }
        let points = self.points(&place.frame, place.top, &names, 0)?;
        let need = needed(
            &names,
            &points,
            fill.and_then(|fill| owned(fill, names.len())),
        );
        Ok(Some((place, need)))
    }

    // The last zone has three rows, more than fits in the list. This looks at the lower rows and
    // the bar at the end of the list, and then a little higher at the first row.
    fn missing_in_tall(
        &self,
        zone: usize,
        names: &[&'static str],
    ) -> Outcome<Option<(Place, Vec<&'static str>)>> {
        if self.go_to(zone - 1)?.is_none() {
            return Ok(None);
        }
        self.scroll(END)?;
        let end = self.still()?;
        let lower = self.points(&end, LAST_ROWS_TOP, &names[ROW..], ROW)?;
        let fill = self.window.bar_fill(&end, LAST_ROWS_TOP + ROW_PITCH);
        self.scroll(-LAST_FIRST_ROW)?;
        self.still()?;
        let mut place = self.place()?;
        // The three rows look alike, so it may have taken the second one for the first.
        if place.top > 400.0 {
            place.top -= ROW_PITCH;
        }
        if self.zone(&place, place.top)? != Some(zone) {
            return Ok(None);
        }
        let mut points = self.points(&place.frame, place.top, &names[..ROW], 0)?;
        points.extend(lower);
        let owned = (fill > 0).then(|| owned(fill, names.len())).flatten();
        Ok(Some((place, needed(names, &points, owned))))
    }

    pub(super) fn still(&self) -> Outcome<Rc<Seen>> {
        let deadline = self.context.signal.now() + LIST_TIMEOUT;
        let mut last: Option<Rc<Seen>> = None;
        while self.context.signal.now() < deadline {
            let now = self.context.next_grab()?;
            if last.is_some_and(|last| self.window.shows_same_list(&last, &now)) {
                return Ok(now);
            }
            last = Some(now);
        }
        failed("The list in the Animal Index never stood still")
    }

    fn claim(&self, zone: usize, place: &Place) -> Outcome<bool> {
        let Some((frame, window)) = self.here()? else {
            return failed(GONE);
        };
        self.context.click(window.card(&frame, place.top))?;
        let has_changed = self.context.wait_until(
            |frame| Ok(!self.window.shows_same_reward(&place.frame, frame)),
            CARD_TIMEOUT,
        )?;
        if !has_changed && zone != 0 {
            return Ok(false);
        }
        let reward = self
            .context
            .wait_for(|frame| self.window.reward(frame), REWARD_TIMEOUT)?;
        if reward != Some(Reward::Claim) {
            return Ok(reward == Some(Reward::Claimed));
        }
        self.context
            .status(format!("Claiming the {} reward", AREAS[zone]));
        self.context.press(claim_button, |frame| {
            Ok(reward_in(frame)? == Some(Reward::Claimed))
        })
    }
}

fn reward_in(frame: &Image) -> wda_core::Result<Option<Reward>> {
    find(frame).map_or(Ok(None), |window| window.reward(frame))
}

fn claim_button(frame: &Image) -> wda_core::Result<Option<(i32, i32)>> {
    let Some(window) = find(frame) else {
        return Ok(None);
    };
    Ok((window.reward(frame)? == Some(Reward::Claim)).then(|| window.reward_button(frame)))
}

// A reward that Huss couldn't claim is a step that didn't work, so it is worth a report.
fn finished<T>(waiting: &[&str], unclaimed: &[&str]) -> Outcome<T> {
    let missing = match waiting {
        [] => None,
        [name] => Some(format!(
            "Only {name} is missing. It only comes as an announced spawn"
        )),
        names => Some(format!(
            "Only {} are missing. They only come as announced spawns",
            names.join(", ")
        )),
    };
    let zones = unclaimed.join(", ");
    match missing {
        None if zones.is_empty() => done("Your index is finished"),
        None => failed(format!(
            "Your index is finished, but claim the reward of {zones} yourself"
        )),
        Some(missing) if zones.is_empty() => done(missing),
        Some(missing) => failed(format!("{missing}. Claim the reward of {zones} yourself")),
    }
}

pub fn claim_and_find_goal(
    context: &Context,
    done: &mut BTreeSet<usize>,
    shown: &mut Option<Shown>,
    is_forced: bool,
) -> Outcome<Goal> {
    context.status("Reading your Animal Index");
    let mut list = List {
        context,
        window: pick(context, open(context)?, Tab::World)?,
    };
    let unlocked = list.unlocked()?;
    if let Some(before) = shown
        .as_ref()
        .filter(|before| !is_forced && unlocked == Some(before.unlocked))
    {
        close(context)?;
        context.status("Your index shows as many animals as before, so nothing changed");
        return Ok(before.goal.clone());
    }
    *shown = None;
    let (mut unread, mut unclaimed, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
    let mut goal = None;
    for (zone, &name) in AREAS.iter().enumerate() {
        if done.contains(&zone) {
            continue;
        }
        let Some((place, need)) = list.missing(zone)? else {
            unread.push(name);
            if unread.len() as u32 >= UNREAD_ZONES {
                break;
            }
            continue;
        };
        let found = Goal { zone, need };
        if found.can_be_found() {
            goal = Some(found);
            break;
        }
        if !found.need.is_empty() {
            waiting.extend(found.need);
            continue;
        }
        if list.claim(zone, &place)? {
            done.insert(zone);
        } else {
            unclaimed.push(name);
        }
        list.window = match settled(context, OPEN_TIMEOUT)? {
            Some(window) => window,
            None => pick(context, open(context)?, Tab::World)?,
        };
    }
    close(context)?;
    if let Some(goal) = goal {
        *shown = unlocked.map(|unlocked| Shown {
            unlocked,
            goal: goal.clone(),
        });
        return Ok(goal);
    }
    if unread.is_empty() {
        return finished(&waiting, &unclaimed);
    }
    failed(format!(
        "Couldn't read {} in the Animal Index",
        unread.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_opens_slowly_does_not_stand_still() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let is_same = |first: &f64, now: &f64| (first - now).abs() < 3.0;
        let mut still = Still::new();
        for (millis, size) in [(0, 0.0), (16, 2.0), (33, 4.0), (50, 9.0), (100, 60.0)] {
            assert!(!still.is_still(size, at(millis), is_same), "{millis}");
        }
        assert!(!still.is_still(61.0, at(180), is_same));
        assert!(still.is_still(60.0, at(200), is_same));
    }

    #[test]
    fn no_claim_button_is_clicked_without_the_window_and_its_claim() {
        for name in [
            "index-top.jpg",
            "index-end.jpg",
            "range.jpg",
            "catch-screen.png",
        ] {
            for frame in huss_fixtures::at_sizes(name) {
                assert_eq!(claim_button(&frame).expect("a clean read"), None, "{name}");
            }
        }
        for frame in huss_fixtures::at_sizes("index-mystery-top.png") {
            let window = find(&frame).expect("the index");
            let button = claim_button(&frame).expect("a clean read");
            assert_eq!(button, Some(window.reward_button(&frame)));
        }
    }

    #[test]
    fn the_end_names_what_only_comes_announced_and_what_to_claim() {
        let message =
            |waiting: &[&str], unclaimed: &[&str]| match finished::<()>(waiting, unclaimed) {
                Err(Halt::Done(message)) if unclaimed.is_empty() => message,
                Err(Halt::Failed(error)) if !unclaimed.is_empty() => error.to_string(),
                _ => panic!("only an unclaimed reward is a failure"),
            };
        assert_eq!(message(&[], &[]), "Your index is finished");
        assert_eq!(
            message(&["Frost Hydra"], &[]),
            "Only Frost Hydra is missing. It only comes as an announced spawn"
        );
        assert_eq!(
            message(&[], &["Farm"]),
            "Your index is finished, but claim the reward of Farm yourself"
        );
        assert_eq!(
            message(&["Ice Wyrm", "Frost Hydra"], &["Farm", "Snow"]),
            "Only Ice Wyrm, Frost Hydra are missing. They only come as announced spawns. Claim \
             the reward of Farm, Snow yourself"
        );
    }
}
