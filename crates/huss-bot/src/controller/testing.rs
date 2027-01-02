use super::*;
use crate::disconnect::{self, DisconnectReason};
use crate::features::Stats;
use crate::hotkey::Hotkey;
use crate::sight::{Frames, Seen};
use crate::text::scripted::{self, Read};
use huss_input::Key;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{MutexGuard, PoisonError};
use wda_core::Rect;
use wda_core::win::input::Press;
use wda_core::win::session::Input;

pub(super) const CATCH: Target = Target {
    id: "farm",
    name: "",
    goal: "",
    stats: Stats {
        label: "Caught",
        tries: None,
    },
    choice_name: "",
    choices: &[],
    run: |_| Ok(()),
};

pub(super) const FARM: Feature = Feature {
    id: "farm",
    name: "Farm",
    hotkey: Hotkey::F10,
    targets: &[CATCH],
};

pub(super) const FIRST: Run = Run {
    feature: 0,
    target: 0,
};

pub(super) const FEATURES: &[Feature] = &[FARM];

pub(super) fn shared(features: &'static [Feature]) -> Arc<Shared> {
    shared_in(features, std::env::temp_dir())
}

fn shared_in(features: &'static [Feature], reports: PathBuf) -> Arc<Shared> {
    Arc::new(Shared {
        publish: Box::new(|_| {}),
        settings_path: PathBuf::new(),
        recorder: Arc::new(Recorder::new(reports, String::new(), None).expect("a recorder")),
        player_input: Mutex::new(Instant::now()),
        detector: Kept(Mutex::new(None)),
        reach: Mutex::new(Reach::default()),
        inner: Mutex::new(Inner {
            state: State::new(features, &Saved::default()),
            published: None,
            saved: Saved::default(),
        }),
    })
}

pub(super) const RANGE: &str = "range.jpg";

pub(super) const SERVER_LOST: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : Lost connection to the game server, please reconnect";

pub(crate) enum Cue {
    Show(&'static str),
    ShowUntil(Key, &'static str),
    Read(&'static [Read]),
    Toggle(usize),
    Blur,
}

pub(super) struct Script {
    handle: isize,
    integrity: Option<u32>,
    cues: Mutex<VecDeque<Cue>>,
    pub(super) blurred: AtomicBool,
    toggles: Mutex<Vec<usize>>,
    shown: Mutex<&'static str>,
    sent: Mutex<Vec<(Input, &'static str)>>,
    pub(super) log: Mutex<String>,
}

pub(super) fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Script {
    pub(super) fn new(handle: isize, cues: impl IntoIterator<Item = Cue>) -> Arc<Self> {
        Self::with_integrity(handle, None, cues)
    }

    pub(super) fn with_integrity(
        handle: isize,
        integrity: Option<u32>,
        cues: impl IntoIterator<Item = Cue>,
    ) -> Arc<Self> {
        Arc::new(Self {
            handle,
            integrity,
            cues: Mutex::new(cues.into_iter().collect()),
            blurred: AtomicBool::new(false),
            toggles: Mutex::new(Vec::new()),
            shown: Mutex::new(""),
            sent: Mutex::new(Vec::new()),
            log: Mutex::new(SERVER_LOST.to_owned()),
        })
    }

    fn follow_cues(&self) {
        loop {
            let cue = {
                let mut cues = hold(&self.cues);
                match cues.front() {
                    None | Some(Cue::Show(_)) => return,
                    Some(&Cue::ShowUntil(key, _)) if !self.has_pressed(key) => return,
                    _ => cues.pop_front(),
                }
            };
            match cue {
                Some(Cue::Read(reads)) => scripted::reads(reads),
                Some(Cue::Toggle(index)) => hold(&self.toggles).push(index),
                Some(Cue::Blur) => self.blurred.store(true, Ordering::SeqCst),
                Some(Cue::Show(_) | Cue::ShowUntil(..)) | None => {}
            }
        }
    }

    fn has_pressed(&self, key: Key) -> bool {
        self.keys().iter().any(|&(pressed, _)| pressed == key)
    }

    pub(super) fn keys(&self) -> Vec<(Key, &'static str)> {
        let key = |vk| Key::ALL.into_iter().find(|key| key.vk() == vk);
        hold(&self.sent)
            .iter()
            .filter_map(|&(input, shown)| match input {
                Input::Tap { vk, .. } | Input::Press(Press::Key { vk, .. }) => {
                    Some((key(vk)?, shown))
                }
                _ => None,
            })
            .collect()
    }

    fn next_frame(&self) -> Option<&'static str> {
        self.follow_cues();
        let mut cues = hold(&self.cues);
        if let Some(&Cue::ShowUntil(_, name)) = cues.front() {
            return Some(name);
        }
        match cues.pop_front() {
            Some(Cue::Show(name)) => Some(name),
            _ => None,
        }
    }

    pub(super) fn clicks(&self) -> Vec<&'static str> {
        hold(&self.sent)
            .iter()
            .filter(|(input, _)| matches!(input, Input::Press(Press::Button(_))))
            .map(|&(_, shown)| shown)
            .collect()
    }

    pub(super) fn cues_left(&self) -> usize {
        hold(&self.cues).len()
    }
}

impl Window for Arc<Script> {
    fn handle(&self) -> isize {
        self.handle
    }

    fn client(&self) -> wda_core::Result<Rect> {
        Err(wda_core::Error::new("a script has no client area"))
    }

    fn frames(&self) -> Box<dyn Frames> {
        Box::new(Arc::clone(self))
    }

    fn integrity(&self) -> Option<u32> {
        self.integrity
    }

    fn open_for(&self) -> Option<Duration> {
        Some(Duration::from_hours(1))
    }

    fn is_focused(&self) -> bool {
        !self.blurred.load(Ordering::SeqCst)
    }

    fn is_under_pointer(&self) -> wda_core::Result<bool> {
        Ok(true)
    }

    fn send(
        &self,
        inputs: &[Input],
        _: Box<dyn FnOnce() -> Result<(), InputError> + '_>,
    ) -> Result<(), InputError> {
        let shown = *hold(&self.shown);
        hold(&self.sent).extend(inputs.iter().map(|&input| (input, shown)));
        Ok(())
    }

    fn click(&self, context: &Context, _: (i32, i32)) -> Outcome {
        context.click_here()?;
        self.follow_cues();
        Ok(())
    }

    fn disconnect_reason(&self) -> Option<DisconnectReason> {
        disconnect::parse(&hold(&self.log))
    }
}

impl Frames for Arc<Script> {
    fn next(&mut self, _: Option<Instant>, _: &Cancel) -> wda_core::Result<Option<Seen>> {
        let Some(name) = self.next_frame() else {
            return Err(wda_core::Error::new("the script ran out of frames"));
        };
        *hold(&self.shown) = name;
        Ok(Some(Seen::new(huss_fixtures::load(name), Instant::now())))
    }

    fn stream_failure(&self) -> Option<String> {
        Some("a script has no stream".to_owned())
    }
}

pub(crate) struct Reports(pub(super) PathBuf);

impl Reports {
    pub(super) fn new(test: &str) -> Self {
        let directory = std::env::temp_dir().join(format!("huss-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        Self(directory)
    }

    fn names(&self) -> Vec<String> {
        std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
            .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
            .collect()
    }

    pub(crate) fn wait_for(&self, count: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.names().len() < count && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        self.names()
    }
}

impl Drop for Reports {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) struct Offline {
    pub(crate) context: Context,
    script: Arc<Script>,
    pub(crate) reports: Reports,
}

impl Offline {
    pub(crate) fn status(&self) -> String {
        let inner = self.context.shared.lock();
        inner.state.slots[FIRST.feature].status.clone()
    }

    pub(crate) fn go_for_rare_spawns(&self, on: bool) {
        self.context.shared.go_for_rare_spawns(on);
    }

    pub(crate) fn clicks(&self) -> Vec<&'static str> {
        self.script.clicks()
    }

    pub(crate) fn keys(&self) -> Vec<(Key, &'static str)> {
        self.script.keys()
    }

    pub(crate) fn sent(&self) -> Vec<Input> {
        hold(&self.script.sent)
            .iter()
            .map(|&(input, _)| input)
            .collect()
    }

    pub(crate) fn use_lucky(&self) {
        self.context.shared.go_for_rare_spawns(true);
        self.context.shared.use_lucky_snipe("ASCENDED", true);
    }

    pub(crate) fn block_settings(&self) {
        std::fs::create_dir_all(&self.reports.0).expect("a folder");
        std::fs::write(self.reports.0.join("settings"), "").expect("a file in the way");
    }

    pub(crate) fn rejoin_every_hour(&self) {
        self.context.shared.choose_rejoin(1);
    }

    pub(crate) fn abort(&self) {
        self.context.signal.cancel.cancel();
    }

    pub(crate) fn is_reopening(&self) -> bool {
        is_reopening(&self.context.shared)
    }
}

pub(crate) fn offline(frames: &[&'static str]) -> Offline {
    playing(frames.iter().map(|&frame| Cue::Show(frame)), false)
}

pub(crate) fn playing(cues: impl IntoIterator<Item = Cue>, takes_input: bool) -> Offline {
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    let reports = Reports::new(&format!(
        "offline-{}",
        OPENED.fetch_add(1, Ordering::SeqCst)
    ));
    let script = Script::new(1, cues);
    script.blurred.store(!takes_input, Ordering::SeqCst);
    let shared = Shared {
        settings_path: reports.0.join("settings").join("settings.json"),
        ..Arc::into_inner(shared_in(FEATURES, reports.0.clone())).expect("one owner")
    };
    Offline {
        context: Context::new(
            Signal::moved(Cancel::default()),
            Box::new(Arc::clone(&script)),
            Arc::new(shared),
            FIRST,
        ),
        script,
        reports,
    }
}

pub(super) fn reconnecting(
    features: &'static [Feature],
    reports: &Reports,
    enabled: &[usize],
) -> Arc<Shared> {
    let shared = shared_in(features, reports.0.clone());
    shared.update(|state| {
        state.roblox = RobloxState::Focused;
        for &index in enabled {
            state.toggle(index);
        }
    });
    shared
}

pub(super) fn drive(shared: &Arc<Shared>, script: &Arc<Script>) {
    for _ in 0..20 {
        if script.cues_left() == 0 {
            return;
        }
        script.blurred.store(false, Ordering::SeqCst);
        let Some(run) = shared.update(|state| {
            state.roblox = RobloxState::Focused;
            state.claim()
        }) else {
            return;
        };
        let features = shared.lock().state.features;
        let mut abort = Some(spawn(
            shared,
            Box::new(Arc::clone(script)),
            &features[run.feature].targets[run.target],
            run,
        ));
        let deadline = Instant::now() + Duration::from_secs(10);
        while shared.lock().state.running.is_some() {
            assert!(Instant::now() < deadline, "a worker never finished");
            let toggles = std::mem::take(&mut *hold(&script.toggles));
            let presence = if script.is_focused() {
                RobloxState::Focused
            } else {
                RobloxState::Unfocused
            };
            let stop = shared.update(|state| {
                for index in toggles {
                    state.toggle(index);
                }
                state.roblox = presence;
                state.should_stop(state.pick())
            });
            if stop {
                drop(abort.take());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    panic!("the workers never ran out of cues");
}

pub(crate) fn card_and_reports_after(
    test: &str,
    run: fn(&Context) -> Outcome,
) -> (Option<Ending>, Vec<String>) {
    let reports = Reports::new(test);
    let targets = Box::leak(Box::new([Target { run, ..CATCH }]));
    let features = Box::leak(Box::new([Feature { targets, ..FARM }]));
    let shared = reconnecting(features, &reports, &[0]);
    let script = Script::new(1, [Cue::Show(RANGE)]);
    drive(&shared, &script);
    // The run saves its report after the card shows that it ended.
    while Arc::strong_count(&shared) > 1 {
        thread::sleep(Duration::from_millis(5));
    }
    let after = Context::new(
        Signal::new(Cancel::default()),
        Box::new(script),
        Arc::clone(&shared),
        FIRST,
    );
    after.save_report(Trigger::TurnedOff);
    let is_last = |name: &String| name.ends_with("-turned-off.zip");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !reports.names().iter().any(is_last) {
        assert!(Instant::now() < deadline, "the last report was never saved");
        thread::sleep(Duration::from_millis(20));
    }
    let mut saved = reports.names();
    saved.retain(|name| !is_last(name));
    (shared.lock().state.slots[0].ending.clone(), saved)
}

pub(super) fn is_reopening(shared: &Shared) -> bool {
    shared.lock().state.rejoin_asked
}
