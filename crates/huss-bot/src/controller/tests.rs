use super::*;
use crate::actions::reconnect::WELCOME_LOOKS;
use crate::features::ALL;
use crate::text::scripted::{self, Read};
use huss_input::move_by;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use wda_core::win::hotkey::{self, Modifiers};

const CATCH: Target = Target {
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

const FARM: Feature = Feature {
    id: "farm",
    name: "Farm",
    hotkey: Hotkey::F10,
    targets: &[CATCH],
};

const FIRST: Run = Run {
    feature: 0,
    target: 0,
};

const FEATURES: &[Feature] = &[FARM];

const PANICS: &[Feature] = &[Feature {
    targets: &[Target {
        run: |_| panic!("the frame had no pixels"),
        ..CATCH
    }],
    ..FARM
}];

const FAILS: &[Feature] = &[Feature {
    targets: &[Target {
        run: |context| {
            let _ = context.grab();
            Err(Halt::Failed(wda_core::Error::new("capture failed")))
        },
        ..CATCH
    }],
    ..FARM
}];

fn done(text: &str) -> Ending {
    Ending {
        end: End::Done,
        text: text.to_owned(),
    }
}

fn failed(text: &str) -> Ending {
    Ending {
        end: End::Failed,
        text: text.to_owned(),
    }
}

fn shared(features: &'static [Feature]) -> Arc<Shared> {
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

fn context(handle: isize, signal: Signal) -> Context {
    Context::new(signal, Box::new(Roblox { handle }), shared(FEATURES), FIRST)
}

fn run_once(features: &'static [Feature]) -> FeatureState {
    let shared = run_to_end(features);
    shared.lock().state.feature_state(0)
}

fn run_to_end(features: &'static [Feature]) -> Arc<Shared> {
    let shared = shared(features);
    run_on(&shared, features);
    shared
}

fn run_on(shared: &Arc<Shared>, features: &'static [Feature]) {
    play(shared, features, &Script::new(1, [Cue::Show(RANGE)]));
}

fn play(shared: &Arc<Shared>, features: &'static [Feature], script: &Arc<Script>) {
    let claimed = shared.update(|state| {
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        state.claim()
    });
    assert_eq!(claimed, Some(FIRST));
    let window = Box::new(Arc::clone(script));
    let _run = spawn(shared, window, &features[0].targets[0], FIRST);
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.lock().state.running.is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
}

fn with_models(features: &'static [Feature]) -> Arc<Shared> {
    let shared = shared(features);
    shared.detector.get(Detector::load).expect("a model");
    shared
}

fn keeps_model(shared: &Shared) -> bool {
    hold(&shared.detector.0).is_some()
}

#[test]
fn a_new_run_uses_the_models_that_are_already_loaded() {
    let shared = with_models(FEATURES);
    let detector = hold(&shared.detector.0).clone().expect("a kept model");
    let window = Box::new(Roblox { handle: 0 });
    let context = Context::new(Signal::new(Cancel::default()), window, shared, FIRST);
    let used = context.detector().ok().expect("a model");
    assert!(std::ptr::eq(used, Arc::as_ptr(&detector)));
}

#[test]
fn the_models_stay_loaded_until_huss_is_unused_for_five_minutes() {
    let shared = with_models(FEATURES);
    let much_later = || Instant::now() + MODELS_KEPT;
    shared.toggle("farm");
    shared.forget_unused_models(much_later());
    assert!(keeps_model(&shared), "a feature is on");
    shared.toggle("farm");
    shared.forget_unused_models(Instant::now());
    assert!(keeps_model(&shared), "it was on a moment ago");
    shared.forget_unused_models(much_later());
    assert!(!keeps_model(&shared));
}

#[test]
fn a_failed_run_loads_the_models_again_next_time() {
    let shared = with_models(FAILS);
    run_on(&shared, FAILS);
    assert!(!keeps_model(&shared));
}

#[test]
fn the_card_never_shows_a_moment_without_a_running_feature_between_two_runs() {
    use FeatureState::{Off, Paused, Running};
    const TRAIN: Feature = Feature {
        id: "train",
        ..FARM
    };
    let mut state = State::new(&[FARM, TRAIN], &Saved::default());
    state.roblox = RobloxState::Focused;
    let shown = |state: &State| [state.feature_state(0), state.feature_state(1)];
    state.toggle(0);
    state.toggle(1);
    let train = state.claim().expect("a run");
    assert_eq!(shown(&state), [Paused, Running]);
    state.toggle(1);
    assert_eq!(shown(&state), [Running, Off], "while the other still ends");
    state.finish(train, None);
    assert_eq!(shown(&state), [Running, Off], "before the farm starts");
    assert_eq!(state.claim(), Some(FIRST));
    assert_eq!(shown(&state), [Running, Off]);
}

#[test]
fn nothing_runs_outside_snipe_for_animals_and_a_feature_waits_for_the_game_to_load() {
    let shared = shared(FEATURES);
    let see = |roblox| {
        shared.update(|state| {
            state.see(roblox, Some(7));
            (state.claim(), state.arriving)
        })
    };
    assert_eq!(see(RobloxState::Elsewhere), (None, None));
    shared.update(|state| state.toggle(0));
    assert_eq!(see(RobloxState::Elsewhere), (None, Some(7)));
    assert_eq!(see(RobloxState::Focused), (Some(FIRST), Some(7)));
    assert!(shared.update(|state| {
        state.see(RobloxState::Elsewhere, Some(7));
        state.should_stop(state.pick())
    }));
}

#[test]
fn every_start_lowers_the_graphics_before_the_feature_does_anything() {
    const TAPS: Target = Target {
        run: |context| context.tap_key(Key::E),
        ..CATCH
    };
    const FEATURES: &[Feature] = &[Feature {
        targets: &[TAPS],
        ..FARM
    }];
    let script = Script::new(1, [Cue::Show(RANGE)]);
    play(&shared(FEATURES), FEATURES, &script);
    let keys: Vec<Key> = script.keys().iter().map(|&(key, _)| key).collect();
    let lowered = [Key::Shift, Key::F10].repeat(10);
    assert_eq!(keys, [lowered, vec![Key::E]].concat());
}

#[test]
fn a_panicking_feature_frees_the_run_slot() {
    assert_ne!(run_once(PANICS), FeatureState::Running);
}

#[test]
fn a_feature_that_fails_while_roblox_is_not_in_front_stays_on() {
    let shared = shared(FAILS);
    let cues = [Cue::Show(RANGE), Cue::Blur, Cue::Show(RANGE)];
    let script = Script::new(1, cues);
    play(&shared, FAILS, &script);
    assert_eq!(script.cues_left(), 0, "the feature ran");
    assert_ne!(shared.lock().state.feature_state(0), FeatureState::Off);
}

#[test]
fn input_is_refused_while_roblox_is_not_the_foreground_window() {
    let context = context(0, Signal::new(Cancel::default()));
    assert!(matches!(move_by(&context, 0, 0), Err(Halt::Aborted)));
}

#[test]
fn a_test_never_sends_real_input() {
    let sent = Cell::new(false);
    let outcome = Roblox { handle: 0 }.send(
        &[],
        Box::new(|| {
            sent.set(true);
            Ok(())
        }),
    );
    assert!(!sent.get());
    assert!(outcome.is_err());
}

#[test]
fn a_stopped_feature_reads_no_more_frames() {
    let cancel = Cancel::default();
    cancel.cancel();
    let context = context(0, Signal::new(cancel));
    assert!(matches!(context.grab(), Err(Halt::Aborted)));
}

#[test]
fn a_shortcut_missing_a_modifier_field_keeps_every_other_setting() {
    let saved: Saved = serde_json::from_str(
        r#"{"hotkeys":{"farm":{"modifiers":{"ctrl":true},"key":77}},"choices":{"farm":"Jungle"}}"#,
    )
    .expect("parses");
    assert_eq!(
        saved.choices.get("farm").map(String::as_str),
        Some("Jungle")
    );
}

#[test]
fn best_animals_are_equipped_once_every_chosen_number_of_catches() {
    let saved: Saved = serde_json::from_str(r#"{"equip_every":3}"#).expect("parses");
    let mut state = State::new(FEATURES, &saved);
    let mut due = Vec::new();
    for catch in 1..=7 {
        state.since_equip += 1;
        if state.take_equip_due() {
            due.push(catch);
        }
    }
    assert_eq!(due, [3, 6]);
    assert_eq!(state.saved().equip_every, 3);
    state.choose_equip(0);
    state.since_equip = 100;
    assert!(!state.take_equip_due(), "off");
}

#[test]
fn a_rejoin_is_asked_for_only_once_roblox_has_been_open_that_long() {
    let saved: Saved = serde_json::from_str(r#"{"rejoin_hours":2}"#).expect("parses");
    let mut state = State::new(FEATURES, &saved);
    assert_eq!(state.saved().rejoin_hours, 2);
    assert!(!state.is_rejoin_due(Duration::from_mins(119)));
    assert!(state.is_rejoin_due(Duration::from_hours(2)));
    state.choose_rejoin(0);
    assert!(!state.is_rejoin_due(Duration::from_hours(100)), "off");
}

#[test]
fn settings_are_never_rewritten_in_place() {
    let directory = Reports::new("settings");
    std::fs::create_dir_all(&directory.0).expect("a directory");
    let (settings, before) = (
        directory.0.join("settings.json"),
        directory.0.join("before"),
    );
    let stored = |choice: &str| {
        let mut saved = Saved::default();
        saved.choices.insert("farm".to_owned(), choice.to_owned());
        saved.store(&settings).expect("stores");
    };
    stored("Jungle");
    std::fs::hard_link(&settings, &before).expect("a second name for the old file");
    stored("Desert");
    let area = |path| Saved::load(path).choices.remove("farm");
    assert_eq!(area(&settings).as_deref(), Some("Desert"));
    assert_eq!(area(&before).as_deref(), Some("Jungle"));
}

#[test]
fn a_settings_file_from_before_shortcuts_keeps_its_keys_and_area() {
    let saved: Saved =
        serde_json::from_str(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"}}"#)
            .expect("parses");
    assert_eq!(saved.hotkeys.get("farm"), Some(&Hotkey::F7));
    assert_eq!(
        saved.choices.get("farm").map(String::as_str),
        Some("Jungle")
    );
}

#[test]
fn picking_another_target_clears_the_last_ones_error() {
    const TWO_TARGETS: &[Feature] = &[Feature {
        targets: &[
            CATCH,
            Target {
                id: "second",
                ..CATCH
            },
        ],
        ..FARM
    }];
    let mut state = State::new(TWO_TARGETS, &Saved::default());
    state.finish(FIRST, Some(failed("nothing left to catch")));
    state.aim("farm", 0);
    assert!(state.snapshot().features[0].ending.is_some());
    state.aim("farm", 1);
    assert_eq!(state.snapshot().features[0].ending, None);
}

fn loaded(text: &str) -> State {
    const IN_AREAS: &[Feature] = &[Feature {
        targets: &[Target {
            choices: &["Desert", "Jungle"],
            ..CATCH
        }],
        ..FARM
    }];
    let saved: Saved = serde_json::from_str(text).expect("parses");
    State::new(IN_AREAS, &saved)
}

#[test]
fn a_settings_file_with_delays_keeps_its_keys_and_zone() {
    let state = loaded(
        r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"},"delays_ms":{"respawn":300}}"#,
    );
    assert_eq!(state.slots[0].hotkey, Hotkey::F7);
    assert_eq!(state.saved().choices["farm"], "Jungle");
}

#[test]
fn rare_spawns_are_left_alone_until_turned_on_and_the_choice_is_saved() {
    let state = loaded(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"}}"#);
    assert!(!state.saved().rare_spawns.hunt);
    let offline = offline(&[]);
    let shark = Spawn {
        rarity: "Ascended".to_owned(),
        animal: "Ice Shark".to_owned(),
        zone: "Subzero".to_owned(),
    };
    offline.context.shared.announce(&shark);
    assert!(!offline.context.has_spawn());
    assert_eq!(offline.context.next_spawn(), None);
    offline.context.shared.go_for_rare_spawns(true);
    assert!(offline.context.has_spawn());
    assert!(offline.context.next_spawn().is_some());
    assert!(!offline.context.has_spawn());
    offline.context.save_lucky_left_on(true);
    let saved = offline.context.shared.lock().state.saved();
    let reloaded = Saved::parse(&serde_json::to_string(&saved).expect("serializes"));
    let reloaded = State::new(FEATURES, &reloaded.expect("parses")).rare_spawns;
    assert!(reloaded.hunt && reloaded.left_on);
    assert!(
        !LUCKY_RARITIES
            .iter()
            .any(|rarity| reloaded.uses_lucky_on(rarity))
    );
}

#[test]
fn a_lucky_snipe_is_only_for_the_rarities_offered_and_an_older_file_has_none() {
    let older = loaded(r#"{"rare_spawns":{"hunt":true,"lucky":true}}"#).rare_spawns;
    assert!(older.hunt);
    assert!(
        !LUCKY_RARITIES
            .iter()
            .any(|rarity| older.uses_lucky_on(rarity))
    );
    let edited = loaded(r#"{"rare_spawns":{"luckyFor":["DIVINE","INFINITE"]}}"#).rare_spawns;
    assert!(!edited.uses_lucky_on("DIVINE") && edited.uses_lucky_on("INFINITE"));
    assert!(!edited.uses_lucky_on("ASCENDED"));
    let offline = offline(&[]);
    offline.context.shared.use_lucky_snipe("DIVINE", true);
    offline.context.shared.use_lucky_snipe("ASCENDED", true);
    assert!(!offline.context.rare_spawns().uses_lucky_on("DIVINE"));
    assert!(offline.context.rare_spawns().uses_lucky_on("ASCENDED"));
    offline.context.shared.use_lucky_snipe("ASCENDED", false);
    assert!(!offline.context.rare_spawns().uses_lucky_on("ASCENDED"));
}

fn ready_again(shared: &Shared, newer: &str) {
    shared.update_failed("");
    shared.update_ready(newer.to_owned());
}

fn update_state(shared: &Shared) -> UpdateState {
    shared.lock().state.snapshot().update
}

#[test]
fn an_unknown_overlay_size_falls_back_to_medium_and_keeps_every_other_setting() {
    let state = loaded(r#"{"hotkeys":{"farm":118},"choices":{"farm":"Jungle"},"size":"huge"}"#);
    assert_eq!(state.slots[0].hotkey, Hotkey::F7);
    assert_eq!(state.saved().choices["farm"], "Jungle");
    assert_eq!(state.size, Size::Medium);
}

#[test]
fn a_version_that_failed_to_install_waits_for_retry_until_a_newer_one_arrives() {
    let shared = shared(FEATURES);
    shared.update_ready("0.2.0".to_owned());
    assert!(shared.begin_update());
    shared.update_failed("Access is denied. (os error 5)");
    shared.update_ready("0.2.0".to_owned());
    let failed = UpdateState::Failed {
        version: "0.2.0".to_owned(),
        reason: "Windows or your antivirus blocked the update".to_owned(),
    };
    assert_eq!(
        update_state(&shared),
        failed,
        "the next check found it again"
    );
    assert!(!shared.begin_update(), "it never installs itself again");
    shared.update_ready("0.3.0".to_owned());
    assert_eq!(
        update_state(&shared),
        UpdateState::Ready {
            version: "0.3.0".to_owned()
        }
    );
    assert!(
        shared.begin_update(),
        "a newer version installs when unused"
    );
}

#[test]
fn an_update_never_starts_with_a_menu_open_and_nothing_opens_while_installing() {
    let shared = shared(FEATURES);
    shared.update_ready("0.2.0".to_owned());
    shared.show(Some(Menu::Targets));
    shared.install_update();
    assert!(!shared.begin_update(), "the zone grid is open");
    shared.show(None);
    assert!(
        !shared.begin_update(),
        "a press made with the grid open is dropped"
    );

    shared.install_update();
    shared.show(Some(Menu::Settings));
    shared.show(None);
    assert!(!shared.begin_update(), "settings opened after the press");

    shared.install_update();
    assert!(shared.begin_update());
    shared.show(Some(Menu::Settings));
    shared.show(Some(Menu::Targets));
    assert_eq!(shared.lock().state.menu, None);
}

#[test]
fn an_update_waits_until_huss_is_unused_for_a_minute() {
    let shared = shared(FEATURES);
    shared.update_ready("0.2.0".to_owned());
    assert!(shared.begin_update(), "nobody used Huss yet");
    ready_again(&shared, "0.3.0");

    shared.toggle("farm");
    assert!(!shared.begin_update(), "a feature is on");
    shared.toggle("farm");
    assert!(!shared.begin_update(), "a feature was on a moment ago");
    let later = Instant::now() + UNUSED_BEFORE_UPDATE;
    assert!(shared.update(|state| state.begin_update(later)));
    ready_again(&shared, "0.4.0");

    shared.show(Some(Menu::Settings));
    assert!(!shared.update(|state| state.begin_update(later)));
    shared.show(None);

    shared.update(|state| state.finish(FIRST, Some(failed("capture failed"))));
    let much_later = Instant::now() + UNUSED_BEFORE_UPDATE;
    assert!(
        !shared.update(|state| state.begin_update(much_later)),
        "the card shows an error"
    );
}

#[test]
fn no_feature_starts_while_an_update_installs() {
    let shared = shared(FEATURES);
    shared.update(|state| state.roblox = RobloxState::Focused);
    shared.update_ready("0.2.0".to_owned());
    assert!(shared.begin_update());
    shared.toggle("farm");
    assert_eq!(shared.update(State::claim), None);
    shared.update_failed("");
    assert_eq!(shared.update(State::claim), Some(FIRST));
}

#[test]
fn an_update_downloads_then_waits_ready_and_a_failed_install_waits_for_retry() {
    let shared = shared(FEATURES);
    assert_eq!(update_state(&shared), UpdateState::None);
    assert!(!shared.begin_update(), "nothing to install");
    shared.update_downloading(None);
    shared.update_downloading(Some(42));
    assert_eq!(
        update_state(&shared),
        UpdateState::Downloading { percent: Some(42) }
    );
    shared.no_update_download();
    assert_eq!(
        update_state(&shared),
        UpdateState::None,
        "offline is silent"
    );

    shared.update_ready("0.2.0".to_owned());
    shared.update_downloading(Some(10));
    let ready = UpdateState::Ready {
        version: "0.2.0".to_owned(),
    };
    assert_eq!(
        update_state(&shared),
        ready,
        "a later check keeps the ready update"
    );
    shared.no_update_download();
    assert_eq!(update_state(&shared), ready);

    assert!(shared.begin_update());
    assert_eq!(
        update_state(&shared),
        UpdateState::Installing {
            version: "0.2.0".to_owned()
        }
    );
    shared.update_failed("Access is denied. (os error 5)");
    assert_eq!(
        update_state(&shared),
        UpdateState::Failed {
            version: "0.2.0".to_owned(),
            reason: "Windows or your antivirus blocked the update".to_owned(),
        }
    );
    assert!(
        !shared.begin_update(),
        "a failed install never retries by itself"
    );
    shared.install_update();
    assert!(shared.begin_update(), "Retry update installs again");
    shared.update_failed(
            r#"Das System kann den angegebenen Pfad nicht finden. (os error 3) at path "C:\\Users\\Player""#,
        );
    assert_eq!(
        update_state(&shared),
        UpdateState::Failed {
            version: "0.2.0".to_owned(),
            reason: "Couldn't start the installer (error 3)".to_owned(),
        },
        "the card shows why the retry failed"
    );
}

#[test]
fn restart_to_update_skips_the_unused_minute_but_never_interrupts_a_feature() {
    let shared = shared(FEATURES);
    shared.update_ready("0.2.0".to_owned());
    shared.show(Some(Menu::Settings));
    shared.show(None);
    assert!(!shared.begin_update(), "Huss was used a moment ago");
    shared.install_update();
    assert!(shared.begin_update(), "the button skips the unused minute");

    let shared = self::shared(FEATURES);
    shared.update_ready("0.2.0".to_owned());
    shared.toggle("farm");
    shared.install_update();
    assert!(!shared.begin_update());
    shared.toggle("farm");
    assert!(
        !shared.begin_update(),
        "a press while a feature was on is forgotten"
    );
}

#[test]
fn a_feature_that_fails_after_being_picked_is_not_started() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.toggle(0);
    state.running = Some(FIRST);
    state.finish(FIRST, Some(failed("capture failed")));
    assert_eq!(state.claim(), None);
}

fn hotkeys_from(text: &str) -> Vec<Hotkey> {
    let saved = Saved::parse(text).expect("parses");
    let state = State::new(ALL, &saved);
    state.slots.iter().map(|slot| slot.hotkey).collect()
}

#[test]
fn a_settings_file_from_before_the_new_keys_gets_them_and_says_so_until_settings_close() {
    for text in [
        r#"{"hotkeys":{"auto-train":119,"mystery-farm":118}}"#,
        r#"{"hotkeys":{"auto-train":116,"auto-catch":120}}"#,
    ] {
        assert_eq!(hotkeys_from(text)[..2], [Hotkey::F6, Hotkey::F7], "{text}");
        let saved = Saved::parse(text).expect("parses");
        let mut state = State::new(ALL, &saved);
        assert!(state.snapshot().are_hotkeys_reset);
        let stored = serde_json::to_string(&state.saved()).expect("serializes");
        let again = State::new(ALL, &Saved::parse(&stored).expect("parses"));
        assert!(again.snapshot().are_hotkeys_reset);
        state.show(Some(Menu::Settings));
        assert!(state.snapshot().are_hotkeys_reset);
        state.show(None);
        assert!(!state.snapshot().are_hotkeys_reset);
    }
    for text in [
        "{}",
        r#"{"hotkeys":{"auto-train":116},"has_ordered_hotkeys":true}"#,
    ] {
        let saved = Saved::parse(text).expect("parses");
        assert!(!saved.are_hotkeys_reset, "{text}");
    }
}

#[test]
fn the_old_default_keys_stay_when_picked_after_the_move() {
    let mut state = State::new(ALL, &Saved::default());
    state.slots[0].hotkey = Hotkey::F8;
    state.slots[1].hotkey = Hotkey::F7;
    state.slots[2].hotkey = Hotkey::F6;
    let text = serde_json::to_string(&state.saved()).expect("serializes");
    assert_eq!(hotkeys_from(&text)[..2], [Hotkey::F8, Hotkey::F7]);
}

#[test]
fn a_settings_file_with_the_ended_event_features_keeps_every_other_choice() {
    let saved = Saved::parse(
            r#"{"hotkeys":{"auto-train":119,"auto-catch":{"modifiers":{"ctrl":true},"key":77},"present-farm":116,"chest-farm":115,"mine-farm":116},"has_ordered_hotkeys":true,"choices":{"mystery-farm":"Snow","mine-farm":"Chest farm"},"targets":{"auto-catch":"peppermint-farm"},"equip_every":10}"#,
        )
        .expect("parses");
    let state = State::new(ALL, &saved);
    let auto_catch = state.feature("auto-catch").expect("Auto catch");
    assert_eq!(state.slots[0].hotkey, Hotkey::F8);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let ctrl_m = Hotkey::from(hotkey::Hotkey::new(ctrl, 77));
    assert_eq!(state.slots[auto_catch].hotkey, ctrl_m);
    assert_eq!(state.slots[auto_catch].target, 0);
    let stored = state.saved();
    assert_eq!(stored.choices["mystery-farm"], "Snow");
    assert_eq!(stored.equip_every, 10);
    for ended in ["present-farm", "chest-farm", "mine-farm"] {
        assert!(!stored.hotkeys.contains_key(ended), "{ended}");
    }
    assert!(!stored.choices.contains_key("mine-farm"));
    assert_eq!(stored.targets["auto-catch"], "mystery-farm");
    assert!(!state.snapshot().are_hotkeys_reset);
}

#[test]
fn a_roblox_shortcut_on_a_hotkeys_key_does_not_toggle_the_feature() {
    let shortcut = |ctrl, shift, vk| {
        let modifiers = Modifiers {
            ctrl,
            shift,
            ..Modifiers::NONE
        };
        Hotkey::from(hotkey::Hotkey::new(modifiers, vk))
    };
    let mut state = State::new(FEATURES, &Saved::default());
    for (key, pressed, toggles) in [
        (Hotkey::F6, shortcut(true, false, 117), false),
        (Hotkey::F7, shortcut(true, true, 118), false),
        (Hotkey::F10, shortcut(false, true, 121), false),
        (Hotkey::F7, shortcut(false, true, 118), true),
    ] {
        state.slots[0].hotkey = key;
        state.slots[0].enabled = false;
        state.press(pressed);
        assert_eq!(state.slots[0].enabled, toggles, "{}", pressed.name());
    }
}

#[test]
fn picking_a_key_roblox_uses_is_flagged() {
    let mut state = State::new(FEATURES, &Saved::default());
    for key in [Hotkey::F9, Hotkey::F10] {
        state.show(Some(Menu::Settings));
        state.bind("farm");
        state.press(key);
        assert!(state.slots[0].taken, "{}", key.name());
    }
}

#[test]
fn a_key_pressed_while_binding_becomes_the_hotkey_and_escape_keeps_the_old_one() {
    let escape = Hotkey::from(hotkey::Hotkey::new(Modifiers::NONE, 0x1b));
    let mut state = State::new(FEATURES, &Saved::default());
    state.show(Some(Menu::Settings));
    state.bind("farm");
    state.press(Hotkey::F7);
    assert_eq!(state.slots[0].hotkey, Hotkey::F7);
    state.bind("farm");
    state.press(escape);
    assert_eq!(state.slots[0].hotkey, Hotkey::F7);
    assert!(!state.slots[0].enabled, "binding toggles nothing");
}

#[test]
fn a_running_feature_stops_when_turned_off_a_menu_opens_or_another_target_is_picked() {
    const TWO_TARGETS: &[Feature] = &[Feature {
        targets: &[CATCH, CATCH],
        ..FARM
    }];
    let stops: [fn(&mut State); 3] = [
        |state| state.toggle(0),
        |state| state.show(Some(Menu::Targets)),
        |state| state.aim("farm", 1),
    ];
    for (index, stop) in stops.into_iter().enumerate() {
        let mut state = State::new(TWO_TARGETS, &Saved::default());
        state.roblox = RobloxState::Focused;
        state.toggle(0);
        assert_eq!(state.claim(), Some(FIRST));
        assert!(!state.should_stop(state.pick()), "{index}");
        stop(&mut state);
        assert!(state.should_stop(state.pick()), "{index}");
    }
}

#[test]
fn a_zone_picked_on_the_card_reaches_only_the_run_of_its_feature() {
    const ZONES: Target = Target {
        id: "zones",
        choices: &["Farm", "Snow"],
        ..CATCH
    };
    const TWO: &[Feature] = &[
        FARM,
        Feature {
            id: "mystery",
            hotkey: Hotkey::F8,
            targets: &[ZONES],
            ..FARM
        },
    ];
    let shared = shared(TWO);
    shared.choose("zones", 1);
    let run = |feature| {
        let window = Box::new(Roblox { handle: 0 });
        let run = Run { feature, target: 0 };
        Context::new(
            Signal::new(Cancel::default()),
            window,
            Arc::clone(&shared),
            run,
        )
    };
    assert_eq!(run(1).choice(), 1);
    assert_eq!(run(0).choice(), 0);
}

#[test]
fn a_saved_hotkey_that_clashes_with_another_feature_is_flagged() {
    const TWO: &[Feature] = &[
        FARM,
        Feature {
            id: "train",
            hotkey: Hotkey::F8,
            ..FARM
        },
    ];
    let saved = Saved {
        hotkeys: BTreeMap::from([("farm".to_owned(), Hotkey::F8)]),
        ..Saved::default()
    };
    let snapshot = State::new(TWO, &saved).snapshot();
    assert!(snapshot.features.iter().all(|feature| feature.hotkey_taken));
}

fn stats_at(state: &State, now: Instant) -> Option<StatsSnapshot> {
    state.snapshot_at(now).features[0].stats.clone()
}

#[test]
fn a_feature_shows_no_stats_until_it_first_runs() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.toggle(0);
    assert_eq!(stats_at(&state, Instant::now()), None);
    state.claim();
    state.finish(FIRST, Some(failed("capture failed")));
    let shown = stats_at(&state, Instant::now()).expect("stats after a failed run");
    assert_eq!((shown.label, shown.count, shown.tries), ("Caught", 0, None));
}

#[test]
fn run_time_counts_only_while_the_feature_runs() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.toggle(0);
    state.claim();
    let started = Instant::now();
    let run_seconds = |state: &State, now| stats_at(state, now).map(|stats| stats.run_seconds);
    assert_eq!(
        run_seconds(&state, started + Duration::from_secs(90)),
        Some(90)
    );
    state.finish(FIRST, None);
    let stopped = run_seconds(&state, Instant::now()).expect("a run time");
    assert!(stopped < 5, "{stopped}s");
    assert_eq!(
        run_seconds(&state, Instant::now() + Duration::from_hours(2)),
        Some(stopped)
    );
    state.claim();
    assert!(
        run_seconds(&state, Instant::now() + Duration::from_secs(60))
            .is_some_and(|seconds| seconds >= stopped + 60)
    );
}

#[test]
fn turning_a_feature_on_again_starts_its_stats_at_zero_but_a_pause_keeps_them() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    let shown = |state: &State, now| {
        let card = stats_at(state, now).expect("stats");
        (card.count, card.run_seconds)
    };
    let later = |state: &mut State| {
        let run_time = state.slots[0].targets[0].run_time.as_mut();
        run_time.expect("a run time").total += Duration::from_secs(90);
    };
    state.toggle(0);
    state.claim();
    state.slots[0].targets[0].count = 7;
    state.slots[0].targets[0].tries = 9;
    later(&mut state);
    state.finish(FIRST, None);
    state.claim();
    assert_eq!(shown(&state, Instant::now()), (7, 90), "after a pause");

    state.toggle(0);
    state.finish(FIRST, None);
    assert_eq!(shown(&state, Instant::now()), (7, 90), "after turning off");

    state.toggle(0);
    assert_eq!(shown(&state, Instant::now()), (0, 0), "after turning on");
    assert_eq!(state.slots[0].targets[0].tries, 0);

    state.claim();
    later(&mut state);
    state.toggle(0);
    state.toggle(0);
    let now = Instant::now();
    assert_eq!(shown(&state, now), (0, 0), "while the last run still ends");
    assert_eq!(shown(&state, now + Duration::from_secs(5)), (0, 5));
}

#[test]
fn a_feature_counts_its_finds_and_tries() {
    const SNIPES: &[Feature] = &[Feature {
        targets: &[Target {
            stats: Stats {
                label: "Mysteries",
                tries: Some(Unit {
                    one: "snipe",
                    other: "snipes",
                }),
            },
            run: |context| {
                for _ in 0..3 {
                    context.record_try();
                }
                context.record();
                Ok(())
            },
            ..CATCH
        }],
        ..FARM
    }];
    let shared = run_to_end(SNIPES);
    let stats = shared.lock().state.snapshot().features[0]
        .stats
        .clone()
        .expect("stats after a run");
    assert_eq!((stats.label, stats.count), ("Mysteries", 1));
    assert_eq!(stats.tries.map(|tries| tries.count), Some(3));
}

#[test]
fn a_settings_file_from_before_overlay_sizes_keeps_its_keys_and_zone() {
    let saved: Saved = serde_json::from_str(
        r#"{"hotkeys":{"farm":{"modifiers":{"ctrl":true},"key":77}},"choices":{"farm":"Jungle"}}"#,
    )
    .expect("parses");
    assert_eq!(saved.size, Size::Medium);
    assert_eq!(
        saved.choices.get("farm").map(String::as_str),
        Some("Jungle")
    );
    assert_eq!(saved.hotkeys.len(), 1);
}

#[test]
fn the_overlay_size_is_saved_and_loaded() {
    let directory = Reports::new("size");
    let path = directory.0.join("settings.json");
    let mut shared = Arc::into_inner(shared(FEATURES)).expect("one owner");
    shared.settings_path = path.clone();
    shared.resize(Size::Large);
    let loaded = Saved::load(&path);
    assert_eq!(loaded.size, Size::Large);
    let state = State::new(FEATURES, &loaded);
    assert_eq!(state.snapshot().settings.size, Size::Large);
}

#[test]
fn the_watcher_status_reaches_the_card() {
    let shared = shared(FEATURES);
    assert_eq!(shared.lock().state.snapshot().watch, None);
    for (status, watch) in [
        (huss_notifier::Status::Watching, Watch::Watching),
        (huss_notifier::Status::RobloxClosed, Watch::RobloxClosed),
        (huss_notifier::Status::CantWatch, Watch::CantWatch),
    ] {
        shared.update(|state| state.watch = Some(status.into()));
        assert_eq!(
            shared.latest().and_then(|snapshot| snapshot.watch),
            Some(watch)
        );
    }
}

#[test]
fn the_online_count_reaches_the_card_and_clears_when_unknown() {
    let shared = shared(FEATURES);
    for online in [Some(128), None] {
        shared.update(|state| state.online = online);
        assert_eq!(
            shared.latest().map(|snapshot| snapshot.online),
            Some(online)
        );
    }
}

#[test]
fn a_feature_waits_while_its_own_zone_picker_is_open_and_picking_a_zone_closes_it() {
    const ZONED: &[Feature] = &[Feature {
        targets: &[
            Target {
                choices: &["Farm", "Snow"],
                ..CATCH
            },
            CATCH,
        ],
        ..FARM
    }];
    let mut state = State::new(ZONED, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.show(Some(Menu::Targets));
    state.toggle(0);
    assert_eq!(state.claim(), None);
    assert_eq!(state.feature_state(0), FeatureState::Paused);
    state.choose("farm", 1);
    assert_eq!(state.menu, None);
    assert_eq!(state.snapshot().features[0].targets[0].choice, 1);
    assert_eq!(state.claim(), Some(FIRST));
}

#[test]
fn the_list_of_one_feature_holds_no_other_feature_back() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.show(Some(Menu::Targets));
    state.toggle(0);
    assert_eq!(state.claim(), Some(FIRST));
    assert_eq!(state.menu, None);
    assert!(!state.should_stop(state.pick()));
}

#[test]
fn toggling_a_failed_feature_clears_its_error() {
    let mut state = State::new(FEATURES, &Saved::default());
    state.roblox = RobloxState::Focused;
    state.toggle(0);
    state.finish(FIRST, Some(failed("catch screen never appeared")));
    assert_eq!(
        state.snapshot().features[0].ending,
        Some(failed("catch screen never appeared"))
    );
    state.toggle(0);
    let feature = &state.snapshot().features[0];
    assert_eq!(feature.state, FeatureState::Running);
    assert_eq!(feature.ending, None);
}

const SHOT: Target = Target {
    run: |context| {
        context.grab()?;
        context.record();
        context.click((0, 0))
    },
    ..CATCH
};

const SHOOT: Feature = Feature {
    targets: &[SHOT],
    ..FARM
};

const SHOOTS: &[Feature] = &[SHOOT];

const SHOOTS_THEN_TRAINS: &[Feature] = &[
    SHOOT,
    Feature {
        id: "train",
        hotkey: Hotkey::F8,
        targets: &[Target {
            id: "train",
            ..SHOT
        }],
        ..SHOOT
    },
];

const DISCONNECTED: &str = "disconnected.png";
const LOADING: &str = "loading.png";
const WELCOME_BACK: &str = "welcome-back.png";
const RANGE: &str = "range.jpg";
const SERVER_LOST: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : Lost connection to the game server, please reconnect";
const JOINED_ELSEWHERE: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : This game has been disconnected because you have joined a game from another device";
const POSSIBLY_ELSEWHERE: &str = "2026-01-02T03:04:05.678Z,1.0,1,6 [FLog::Network] Lost connection with reason : Disconnected from game, possibly due to game joined from another device";
const ANOTHER_DEVICE: &str =
    "You joined from another device. Click Reconnect in Roblox to play here.";

pub(crate) enum Cue {
    Show(&'static str),
    ShowUntil(Key, &'static str),
    Read(&'static [Read]),
    Toggle(usize),
    Blur,
}

struct Script {
    handle: isize,
    integrity: Option<u32>,
    cues: Mutex<VecDeque<Cue>>,
    blurred: AtomicBool,
    toggles: Mutex<Vec<usize>>,
    shown: Mutex<&'static str>,
    sent: Mutex<Vec<(Input, &'static str)>>,
    log: Mutex<String>,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Script {
    fn new(handle: isize, cues: impl IntoIterator<Item = Cue>) -> Arc<Self> {
        Self::with_integrity(handle, None, cues)
    }

    fn with_integrity(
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

    fn keys(&self) -> Vec<(Key, &'static str)> {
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

    fn clicks(&self) -> Vec<&'static str> {
        hold(&self.sent)
            .iter()
            .filter(|(input, _)| matches!(input, Input::Press(Press::Button(_))))
            .map(|&(_, shown)| shown)
            .collect()
    }

    fn cues_left(&self) -> usize {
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

pub(crate) struct Reports(PathBuf);

impl Reports {
    fn new(test: &str) -> Self {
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

fn reconnecting(features: &'static [Feature], reports: &Reports, enabled: &[usize]) -> Arc<Shared> {
    let shared = shared_in(features, reports.0.clone());
    shared.update(|state| {
        state.roblox = RobloxState::Focused;
        for &index in enabled {
            state.toggle(index);
        }
    });
    shared
}

fn drive(shared: &Arc<Shared>, script: &Arc<Script>) {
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

fn counts(shared: &Shared) -> Vec<u32> {
    shared
        .lock()
        .state
        .slots
        .iter()
        .flat_map(|slot| &slot.targets)
        .map(|target| target.count)
        .collect()
}

fn endings(shared: &Shared) -> Vec<Option<Ending>> {
    shared
        .lock()
        .state
        .slots
        .iter()
        .map(|slot| slot.ending.clone())
        .collect()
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

#[test]
fn a_feature_sends_no_input_when_roblox_has_a_higher_integrity_level() {
    const BLOCKED: &str = "Windows is blocking Huss from controlling Roblox. Restart both.";
    let huss = integrity::level(std::process::id()).expect("this process's level");
    for (roblox, clicks, ending) in [
        (Some(huss + 1), vec![], Some(done(BLOCKED))),
        (Some(huss), vec![RANGE], None),
        (Some(huss - 1), vec![RANGE], None),
        (None, vec![RANGE], None),
    ] {
        let reports = Reports::new("integrity");
        let shared = reconnecting(SHOOTS, &reports, &[0]);
        let script = Script::with_integrity(1, roblox, [RANGE, RANGE].map(Cue::Show));
        drive(&shared, &script);
        assert_eq!(script.clicks(), clicks, "{roblox:?}");
        assert_eq!(endings(&shared), [ending], "{roblox:?}");
    }
}

fn is_reopening(shared: &Shared) -> bool {
    shared.lock().state.rejoin_asked
}

fn stop_when_reopening(shared: &Arc<Shared>, script: &Arc<Script>) {
    let (shared, script) = (Arc::clone(shared), Arc::clone(script));
    thread::spawn(move || {
        while !is_reopening(&shared) {
            thread::sleep(Duration::from_millis(5));
        }
        script.blurred.store(true, Ordering::SeqCst);
    });
}

#[test]
fn a_lost_game_is_opened_again_without_a_click() {
    for (log, reopens, ending) in [
        (SERVER_LOST, true, None),
        (JOINED_ELSEWHERE, false, Some(done(ANOTHER_DEVICE))),
        (POSSIBLY_ELSEWHERE, false, Some(done(ANOTHER_DEVICE))),
    ] {
        let reports = Reports::new("reconnect-lost");
        let shared = reconnecting(SHOOTS, &reports, &[0]);
        let script = Script::new(1, [Cue::Show(DISCONNECTED)]);
        log.clone_into(&mut hold(&script.log));
        if reopens {
            stop_when_reopening(&shared, &script);
        }
        drive(&shared, &script);
        assert_eq!(is_reopening(&shared), reopens, "{log}");
        assert_eq!(endings(&shared), [ending], "{log}");
        assert_eq!(script.clicks(), Vec::<&str>::new(), "{log}");
    }
}

#[test]
fn a_reopened_game_is_loaded_and_claimed_before_a_feature_shoots() {
    let reports = Reports::new("reconnect-claims");
    let shared = reconnecting(SHOOTS, &reports, &[0]);
    shared.lock().state.arriving = Some(1);
    let script = Script::new(
        1,
        [
            LOADING,
            LOADING,
            WELCOME_BACK,
            WELCOME_BACK,
            WELCOME_BACK,
            WELCOME_BACK,
            WELCOME_BACK,
            WELCOME_BACK,
            RANGE,
            RANGE,
        ]
        .map(Cue::Show),
    );
    drive(&shared, &script);
    assert_eq!(script.clicks(), [WELCOME_BACK, RANGE]);
    assert_eq!(counts(&shared), [1]);
    assert_eq!(shared.lock().state.arriving, None);
}

#[test]
fn a_reopened_game_without_earnings_needs_no_click() {
    let reports = Reports::new("reconnect-nothing");
    let shared = reconnecting(SHOOTS, &reports, &[0]);
    shared.lock().state.arriving = Some(1);
    let frames = std::iter::once(LOADING).chain([RANGE; WELCOME_LOOKS + 3]);
    let script = Script::new(1, frames.map(Cue::Show));
    drive(&shared, &script);
    assert_eq!(script.clicks(), [RANGE]);
}

#[test]
fn a_game_that_is_still_loading_is_waited_for_by_the_next_run() {
    let reports = Reports::new("reconnect-switch");
    let shared = reconnecting(SHOOTS_THEN_TRAINS, &reports, &[0]);
    shared.lock().state.arriving = Some(1);
    let script = Script::new(
        1,
        [
            Cue::Show(LOADING),
            Cue::Toggle(1),
            Cue::Show(LOADING),
            Cue::Show(LOADING),
        ]
        .into_iter()
        .chain([RANGE; WELCOME_LOOKS + 3].map(Cue::Show)),
    );
    drive(&shared, &script);
    assert_eq!(counts(&shared), [0, 1]);
}

#[test]
fn the_card_says_what_to_do_and_the_report_keeps_the_details() {
    let error = |text: &str| wda_core::Error::new(text);
    for (halt, shown, detail) in [
        (
            Halt::Final(error("Press Q in the scope")),
            failed("Press Q in the scope"),
            Some("Press Q in the scope"),
        ),
        (
            Halt::Failed(error("Never saw the range")),
            failed("Never saw the range"),
            Some("Never saw the range"),
        ),
        (
            Halt::Unreadable(error("the window is gone")),
            failed("Couldn't read the screen"),
            Some("Couldn't read the screen: the window is gone"),
        ),
        (
            Halt::Unreadable(error("no OCR language from the user profile is installed")),
            done("Install an English language pack in Windows Settings"),
            None,
        ),
        (
            Halt::Crashed("index out of bounds".to_owned()),
            failed("Huss hit a bug"),
            Some("Huss hit a bug: index out of bounds"),
        ),
    ] {
        let stop = halt.stop().expect("an ending");
        assert_eq!(stop.ending, shown);
        assert_eq!(stop.failure.as_deref(), detail);
    }
}

#[test]
fn ocr_a_failed_disconnect_check_stops_the_feature_without_input() {
    let reports = Reports::new("ocr-disconnect-check");
    let shared = reconnecting(SHOOTS, &reports, &[0]);
    let script = Script::new(1, [Cue::Read(&[Read::Fail]), Cue::Show(DISCONNECTED)]);
    drive(&shared, &script);
    assert_eq!(script.clicks(), Vec::<&str>::new());
    assert_eq!(counts(&shared), [0]);
    assert_eq!(endings(&shared), [Some(failed("Couldn't read the screen"))]);
    assert!(reports.wait_for(1)[0].ends_with("-farm-failed.zip"));
    assert_eq!(
        shared.update(|state| {
            state.toggle(0);
            state.claim()
        }),
        Some(FIRST)
    );
}

fn samples() -> Vec<Snapshot> {
    let version = || "1.2.3".to_owned();
    let updates = [
        UpdateState::None,
        UpdateState::Downloading { percent: None },
        UpdateState::Downloading { percent: Some(40) },
        UpdateState::Ready { version: version() },
        UpdateState::Installing { version: version() },
        UpdateState::Failed {
            version: version(),
            reason: "Windows or your antivirus blocked the update".to_owned(),
        },
    ];
    let roblox = [
        RobloxState::Missing,
        RobloxState::Reopening,
        RobloxState::Elsewhere,
        RobloxState::Unfocused,
        RobloxState::Focused,
    ];
    let states = [
        FeatureState::Off,
        FeatureState::On,
        FeatureState::Running,
        FeatureState::Paused,
    ];
    let ends = [None, Some(End::Failed), Some(End::Done)];
    let menus = [None, Some(Menu::Targets), Some(Menu::Settings)];
    let sizes = [Size::Small, Size::Medium, Size::Large];
    let watches = [
        None,
        Some(Watch::Watching),
        Some(Watch::RobloxClosed),
        Some(Watch::CantWatch),
    ];
    updates
        .into_iter()
        .enumerate()
        .map(|(index, update)| {
            let is_filled = index % 2 == 1;
            Snapshot {
                roblox: roblox[index % roblox.len()],
                features: vec![FeatureSnapshot {
                    id: "auto-catch",
                    name: "Auto catch",
                    hotkey: "F7".to_owned(),
                    state: states[index % states.len()],
                    stats: is_filled.then_some(StatsSnapshot {
                        label: "Mysteries",
                        count: 2,
                        tries: (index == 1).then_some(Tally {
                            count: 41,
                            unit: Unit {
                                one: "snipe",
                                other: "snipes",
                            },
                        }),
                        run_seconds: 4320,
                    }),
                    status: "Sniping in Snow".to_owned(),
                    ending: ends[index % ends.len()].map(|end| Ending {
                        end,
                        text: "Never hit an animal".to_owned(),
                    }),
                    hotkey_taken: is_filled,
                    target: 0,
                    targets: vec![TargetSnapshot {
                        id: "mystery-farm",
                        name: "Mystery",
                        goal: "Mystery animals",
                        choice_name: "Zone",
                        choices: &["Farm", "Forest"],
                        choice: 1,
                    }],
                }],
                settings: SettingsSnapshot {
                    open: menus[index % menus.len()],
                    binding: is_filled.then_some("auto-catch"),
                    size: sizes[index % sizes.len()],
                    equip: EverySnapshot::new(&EQUIP_EVERY, 1),
                    rejoin: EverySnapshot::new(&REJOIN_HOURS, 0),
                    rare_spawns: RareSpawns {
                        hunt: true,
                        lucky_for: vec!["ASCENDED".to_owned()],
                        left_on: is_filled,
                    },
                    lucky_rarities: &LUCKY_RARITIES,
                },
                watch: watches[index % watches.len()],
                online: is_filled.then_some(128),
                update,
                are_hotkeys_reset: is_filled,
            }
        })
        .collect()
}

#[test]
fn the_card_knows_every_field_the_snapshot_sends() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/overlay/src/snapshots.gen.ts"
    );
    let json = serde_json::to_string_pretty(&samples()).expect("serializes");
    let now = format!(
        "import type {{ Snapshot }} from \"./model\";\n\nexport const snapshots = {json} as const satisfies readonly Snapshot[];\n"
    );
    let before = std::fs::read_to_string(path).unwrap_or_default();
    if before.replace("\r\n", "\n") != now {
        std::fs::write(path, now).expect("writes the samples");
        panic!(
            "The snapshot changed. Update model.ts until `bun run typecheck` passes, then commit {path}"
        );
    }
}
