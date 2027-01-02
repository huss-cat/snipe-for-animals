use super::{Halt, Outcome, RareSpawns, Run, Shared, Signal, State, Window};
use crate::actions::reconnect::is_disconnected;
use crate::actions::{Lucky, done};
use crate::features::rare_spawns::{self, Announced};
use crate::integrity::{self, Integrity};
use crate::recorder::{Event, Report, Trigger};
use crate::scope::animals::Detector;
use crate::scope::place::Reach;
use crate::sight::{Eyes, FRAME_POLL, Seen, rest_after};
use huss_input::{Gate, Key};
use std::cell::{Cell, OnceCell, RefCell};
use std::panic::Location;
use std::rc::Rc;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wda_core::win::input::Press;
use wda_core::win::session::{Input, InputError, InputSession};

pub struct Context {
    pub signal: Signal,
    session: InputSession,
    pub(super) window: Box<dyn Window>,
    pub(super) shared: Arc<Shared>,
    run: Run,
    rare_catches: Cell<u32>,
    pub(crate) lucky: Cell<Lucky>,
    detector: OnceCell<Arc<Detector>>,
    pub(crate) aims_down: Cell<bool>,
    pub(super) integrity: Integrity,
    eyes: RefCell<Option<Eyes>>,
    last_look: Cell<Instant>,
    // The session doesn't see what goes out without it, such as part of a wheel notch.
    last_sent: Cell<Option<Instant>>,
    last_stored: Cell<Option<Instant>>,
}

impl Context {
    pub(super) fn new(
        signal: Signal,
        window: Box<dyn Window>,
        shared: Arc<Shared>,
        run: Run,
    ) -> Self {
        let integrity = Integrity {
            huss: integrity::level(std::process::id()),
            roblox: window.integrity(),
        };
        Self {
            session: InputSession::new(window.handle(), signal.cancel.clone()),
            signal,
            window,
            shared,
            run,
            rare_catches: Cell::new(0),
            lucky: Cell::new(Lucky::Unknown),
            detector: OnceCell::new(),
            aims_down: Cell::new(false),
            integrity,
            eyes: RefCell::new(None),
            last_look: Cell::new(Instant::now()),
            last_sent: Cell::new(None),
            last_stored: Cell::new(None),
        }
    }

    pub(crate) fn detector(&self) -> Outcome<&Detector> {
        if let Some(detector) = self.detector.get() {
            return Ok(detector);
        }
        let detector = self.shared.detector.get(Detector::load)?;
        let runner = detector.runner().clone();
        self.shared.recorder.event(Event::ModelLoaded {
            device: runner.device,
            refused: runner.refused,
        });
        Ok(self.detector.get_or_init(|| detector))
    }

    pub(crate) fn reach(&self) -> MutexGuard<'_, Reach> {
        self.shared
            .reach
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn roblox(&self) -> &dyn Window {
        self.window.as_ref()
    }

    pub(crate) fn click(&self, at: (i32, i32)) -> Outcome {
        self.window.click(self, at)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that clicks, for Context::click_here and Context::shoot"
    )]
    pub fn click_here(&self) -> Outcome {
        huss_input::click(self)
    }

    pub(crate) fn tap_key(&self, key: Key) -> Outcome {
        huss_input::tap(self, key)
    }

    pub(crate) fn tap_with_shift(&self, key: Key) -> Outcome {
        huss_input::tap_with_shift(self, key)
    }

    pub(crate) fn is_arriving(&self) -> bool {
        self.shared.lock().state.arriving == Some(self.window.handle())
    }

    pub(crate) fn arrived(&self) {
        self.shared.lock().state.arriving = None;
    }

    pub(crate) fn ask_reopen(&self) {
        self.shared.lock().state.rejoin_asked = true;
    }

    pub fn grab(&self) -> Outcome<Rc<Seen>> {
        Self::still_connected(self.capture()?)
    }

    pub fn next_grab(&self) -> Outcome<Rc<Seen>> {
        Self::still_connected(self.next_capture()?)
    }

    fn still_connected(frame: Rc<Seen>) -> Outcome<Rc<Seen>> {
        if is_disconnected(&frame).map_err(Halt::Unreadable)? {
            return Err(Halt::Disconnected);
        }
        Ok(frame)
    }

    pub(crate) fn capture(&self) -> Outcome<Rc<Seen>> {
        self.look()
    }

    pub(crate) fn next_capture(&self) -> Outcome<Rc<Seen>> {
        let gap = match self.eyes.borrow().as_ref() {
            None => Duration::ZERO,
            Some(eyes) if eyes.stream_failure().is_some() => FRAME_POLL,
            Some(_) => rest_after(self.last_look.get().elapsed()),
        };
        #[expect(clippy::disallowed_methods, reason = "The time between two looks")]
        self.signal.sleep(gap)?;
        self.look()
    }

    fn look(&self) -> Outcome<Rc<Seen>> {
        let mut eyes = self.eyes.borrow_mut();
        if self.signal.is_aborted() {
            return Err(Halt::Aborted);
        }
        let eyes = eyes.get_or_insert_with(|| {
            let eyes = Eyes::new(self.window.frames());
            self.report_blind(None, eyes.stream_failure());
            eyes
        });
        let before = eyes.stream_failure();
        let looked = eyes.look(self.last_input(), &self.signal.cancel);
        self.report_blind(before.as_deref(), eyes.stream_failure());
        let seen = looked?.ok_or(Halt::Aborted)?;
        self.last_look.set(Instant::now());
        if self
            .last_stored
            .get()
            .is_none_or(|last| seen.at().duration_since(last) >= FRAME_POLL)
        {
            self.store(&seen, false);
        }
        Ok(seen)
    }

    fn report_blind(&self, before: Option<&str>, now: Option<String>) {
        if now.as_deref() != before
            && let Some(error) = now
        {
            self.shared.recorder.event(Event::StreamFailed { error });
        }
    }

    fn store(&self, seen: &Seen, must_keep: bool) {
        if seen.store_once() {
            self.shared.recorder.frame(seen.at(), seen, must_keep);
            self.last_stored.set(Some(seen.at()));
        }
    }

    fn keep_seen(&self) {
        let seen = self.eyes.borrow().as_ref().and_then(Eyes::seen);
        if let Some(seen) = seen {
            self.store(&seen, true);
        }
    }

    pub(super) fn close_eyes(&self) {
        self.keep_seen();
        self.eyes.take();
    }

    pub fn status(&self, text: impl Into<String>) {
        let text = text.into();
        self.shared.recorder.event(Event::Status {
            feature: self.feature(),
            text: text.clone(),
        });
        self.shared
            .update(|state| state.slots[self.run.feature].status = text);
    }

    pub fn record(&self) {
        let run = self.run;
        self.shared
            .update(|state| state.slots[run.feature].targets[run.target].count += 1);
    }

    pub fn record_try(&self) {
        let run = self.run;
        self.shared
            .update(|state| state.slots[run.feature].targets[run.target].tries += 1);
    }

    pub fn caught(&self) {
        self.shared.update(|state| state.since_equip += 1);
    }

    pub(crate) fn caught_rare(&self) {
        self.rare_catches.set(self.rare_catches.get() + 1);
    }

    pub(crate) fn rare_catches(&self) -> u32 {
        self.rare_catches.get()
    }

    pub(crate) fn rare_spawns(&self) -> RareSpawns {
        self.shared.lock().state.rare_spawns.clone()
    }

    pub(crate) fn save_lucky_left_on(&self, on: bool) -> bool {
        self.shared.update(|state| state.rare_spawns.left_on = on);
        self.shared.lock().saved.rare_spawns.left_on == on
    }

    pub(crate) fn next_spawn(&self) -> Option<Announced> {
        let state = &mut self.shared.lock().state;
        if !state.rare_spawns.hunt {
            return None;
        }
        rare_spawns::next(&mut state.announced)
    }

    pub(crate) fn has_spawn(&self) -> bool {
        let state = &mut self.shared.lock().state;
        rare_spawns::keep_fresh(&mut state.announced);
        state.rare_spawns.hunt && !state.announced.is_empty()
    }

    pub(crate) fn is_rejoin_due(&self) -> bool {
        self.window
            .open_for()
            .is_some_and(|open_for| self.shared.lock().state.is_rejoin_due(open_for))
    }

    pub fn is_equip_due(&self) -> bool {
        self.shared.lock().state.is_equip_due()
    }

    pub fn take_equip_due(&self) -> bool {
        self.shared.update(State::take_equip_due)
    }

    pub fn choice(&self) -> usize {
        let run = self.run;
        self.shared.lock().state.slots[run.feature].targets[run.target].choice
    }

    pub fn save_report(&self, trigger: Trigger) {
        self.keep_seen();
        let (card, settings) = {
            let inner = self.shared.lock();
            (inner.published.clone(), inner.saved.clone())
        };
        self.shared.recorder.save(Report {
            at: Instant::now(),
            feature: self.feature(),
            trigger,
            card,
            settings,
            client: self.window.client().ok(),
            integrity: self.integrity,
            model: self
                .detector
                .get()
                .map(|detector| detector.runner().clone()),
        });
    }

    fn feature(&self) -> &'static str {
        let run = self.run;
        self.shared.lock().state.features[run.feature].targets[run.target].id
    }

    fn last_input(&self) -> Option<Instant> {
        self.last_sent.get().max(self.session.last_input())
    }

    #[track_caller]
    fn let_through(&self, input: impl FnOnce() -> Result<(), InputError>) -> Outcome {
        let caller = Location::caller();
        self.keep_seen();
        let inner = self.shared.lock();
        let allowed = !self.signal.is_aborted()
            && !inner.state.should_stop(inner.state.pick())
            && self.window.is_focused();
        if !allowed {
            self.shared.recorder.sent(caller, false);
            return Err(Halt::Aborted);
        }
        let sent = input();
        self.shared.recorder.sent(caller, true);
        drop(inner);
        self.last_sent.set(Some(Instant::now()));
        Ok(sent?)
    }
}

impl Gate for Context {
    type Error = Halt;

    fn send(
        &self,
        inputs: &[Input],
        send: impl FnOnce(&InputSession) -> Result<(), InputError>,
    ) -> Outcome {
        self.let_through(|| self.window.send(inputs, Box::new(|| send(&self.session))))
    }

    fn release(&self, press: Press, release: impl FnOnce() -> Result<(), InputError>) -> Outcome {
        Ok(self
            .window
            .send(&[Input::Release(press)], Box::new(release))?)
    }

    fn session(&self) -> &InputSession {
        &self.session
    }

    fn point_at_window(&self) -> Outcome {
        if self.window.is_under_pointer()? {
            return Ok(());
        }
        let client = self.window.client()?;
        self.hover((client.width / 2, client.height / 2))?;
        if self.window.is_under_pointer()? {
            return Ok(());
        }
        done("Another window covers the middle of Roblox")
    }
}
