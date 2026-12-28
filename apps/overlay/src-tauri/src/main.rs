#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updater;

use huss_bot::controller::{self, Menu, Shared, Size, Snapshot};
use huss_bot::features;
use huss_bot::recorder::Recorder;
use huss_notifier::Uploader;
use serde::Deserialize;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, WebviewWindow};

const WIDTH: f64 = 531.0;
const PADDING: f64 = 24.0;
const MARGIN: f64 = 16.0;
const DISCORD: &str = "https://discord.gg/was5BQcfN9";
const POINTER_POLL: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, Copy, Deserialize)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

// The page's scale includes Windows' text size, which the window's own scale factor leaves out.
#[derive(Debug, Clone, Default)]
struct Page {
    scale: f64,
    clickable: Vec<Area>,
}

type SharedPage = Mutex<Page>;

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn snapshot(shared: State<'_, Arc<Shared>>) -> Option<Snapshot> {
    shared.latest()
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn bind(shared: State<'_, Arc<Shared>>, id: &str) {
    shared.bind(id);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn aim(shared: State<'_, Arc<Shared>>, id: &str, target: usize) {
    shared.aim(id, target);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn choose(shared: State<'_, Arc<Shared>>, id: &str, choice: usize) {
    shared.choose(id, choice);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn choose_equip(shared: State<'_, Arc<Shared>>, choice: usize) {
    shared.choose_equip(choice);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn choose_rejoin(shared: State<'_, Arc<Shared>>, choice: usize) {
    shared.choose_rejoin(choice);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn go_for_rare_spawns(shared: State<'_, Arc<Shared>>, on: bool) {
    shared.go_for_rare_spawns(on);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn use_lucky_snipe(shared: State<'_, Arc<Shared>>, rarity: String, on: bool) {
    shared.use_lucky_snipe(&rarity, on);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn show(shared: State<'_, Arc<Shared>>, menu: Option<Menu>) {
    shared.show(menu);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn resize(shared: State<'_, Arc<Shared>>, size: Size) {
    shared.resize(size);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn install_update(shared: State<'_, Arc<Shared>>) {
    shared.install_update();
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn clickable(page: State<'_, Arc<SharedPage>>, areas: Vec<Area>) {
    page.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clickable = areas;
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
fn fit(overlay: WebviewWindow, page: State<'_, Arc<SharedPage>>, scale: f64) -> tauri::Result<()> {
    page.lock().unwrap_or_else(PoisonError::into_inner).scale = scale;
    place(&overlay, scale)
}

#[tauri::command]
fn open_discord() {
    let _ = Command::new("explorer").arg(DISCORD).spawn();
}

fn hovering(overlay: &WebviewWindow, page: &Page) -> tauri::Result<bool> {
    if page.clickable.is_empty() {
        return Ok(false);
    }
    let cursor = overlay.cursor_position()?;
    let origin = overlay.inner_position()?;
    let x = (cursor.x - f64::from(origin.x)) / page.scale;
    let y = (cursor.y - f64::from(origin.y)) / page.scale;
    Ok(page.clickable.iter().any(|area| {
        x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height
    }))
}

fn follow_pointer(overlay: &WebviewWindow, page: &SharedPage) {
    let mut interactive = false;
    loop {
        let current = page.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let wanted = hovering(overlay, &current).unwrap_or(false);
        if wanted != interactive && overlay.set_ignore_cursor_events(!wanted).is_ok() {
            interactive = wanted;
            let _ = overlay.emit("pointer", interactive);
        }
        thread::sleep(POINTER_POLL);
    }
}

fn place(overlay: &WebviewWindow, scale: f64) -> tauri::Result<()> {
    let Some(monitor) = overlay.primary_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    let inset = ((PADDING - MARGIN) * scale) as i32;
    let width = (WIDTH * scale).round() as u32;
    overlay.set_size(PhysicalSize::new(width, area.size.height + inset as u32))?;
    let width = width as i32;
    overlay.set_position(PhysicalPosition::new(
        area.position.x + area.size.width as i32 - width + inset,
        area.position.y - inset,
    ))
}

fn main() {
    let context = tauri::generate_context!();
    let app_id = windows::core::HSTRING::from(context.config().identifier.as_str());
    // SAFETY: app_id is a valid null-terminated wide string that outlives the call.
    unsafe { windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&app_id) }
        .expect("Windows rejected the app ID");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            bind,
            aim,
            choose,
            choose_equip,
            choose_rejoin,
            go_for_rare_spawns,
            use_lucky_snipe,
            show,
            resize,
            install_update,
            clickable,
            fit,
            open_discord
        ])
        .setup(|app| {
            let overlay = app
                .get_webview_window("overlay")
                .ok_or("tauri.conf.json has no overlay window")?;
            overlay.set_ignore_cursor_events(true)?;
            overlay.show()?;
            let page = Arc::new(SharedPage::default());
            let pointer = Arc::clone(&page);
            thread::spawn(move || follow_pointer(&overlay, &pointer));
            app.manage(page);
            let handle = app.handle().clone();
            let config = app.path().app_config_dir()?;
            let uploader = Uploader::new().filter(|_| !tauri::is_dev());
            let folder = if uploader.is_some() {
                "outbox"
            } else {
                "reports"
            };
            let recorder = Recorder::new(
                config.join(folder),
                app.package_info().version.to_string(),
                uploader,
            )?;
            let shared = controller::start(
                features::ALL,
                config.join("settings.json"),
                recorder,
                Box::new(move |snapshot| {
                    let _ = handle.emit("snapshot", snapshot);
                }),
            )?;
            if !tauri::is_dev() {
                let handle = app.handle().clone();
                let shared = Arc::clone(&shared);
                thread::spawn(move || updater::keep_updated(&handle, &shared));
            }
            app.manage(shared);
            Ok(())
        })
        .build(context)
        .expect("the overlay failed to start")
        .run(|_, event| {
            if let RunEvent::Exit = event {
                let _ = huss_input::release_held();
            }
        });
}
