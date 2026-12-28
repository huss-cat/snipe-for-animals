#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command state by value"
)]
mod commands;
mod updater;

use huss_bot::controller;
use huss_bot::features;
use huss_bot::recorder::Recorder;
use huss_notifier::Uploader;
use serde::Deserialize;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, WebviewWindow};

const WIDTH: f64 = 531.0;
const PADDING: f64 = 24.0;
const MARGIN: f64 = 16.0;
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
            commands::snapshot,
            commands::bind,
            commands::aim,
            commands::choose,
            commands::choose_equip,
            commands::choose_rejoin,
            commands::go_for_rare_spawns,
            commands::use_lucky_snipe,
            commands::show,
            commands::resize,
            commands::install_update,
            commands::clickable,
            commands::fit,
            commands::open_discord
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
