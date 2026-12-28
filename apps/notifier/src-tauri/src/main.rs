#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use huss_notifier::{Event, Status};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Wry, async_runtime};
use tauri_plugin_updater::UpdaterExt;

const QUIT: &str = "quit";
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_hours(1);
const UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const UPDATE_DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(10);

fn describe(status: Status) -> &'static str {
    match status {
        Status::Watching => "Watching Roblox",
        Status::RobloxClosed => "Roblox isn't open",
        Status::CantWatch => "Can't watch Roblox",
    }
}

struct Tray {
    icon: TrayIcon,
    menu: Menu<Wry>,
    status: MenuItem<Wry>,
    online: MenuItem<Wry>,
    shown: Mutex<(&'static str, Option<u32>)>,
}

impl Tray {
    fn show_status(&self, status: &'static str) -> tauri::Result<()> {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        shown.0 = status;
        self.status.set_text(status)?;
        self.show_tooltip(*shown)
    }

    fn show_online(&self, online: Option<u32>) -> tauri::Result<()> {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        match (shown.1, online) {
            (None, Some(_)) => self.menu.insert(&self.online, 1)?,
            (Some(_), None) => self.menu.remove(&self.online)?,
            _ => {}
        }
        if let Some(count) = online {
            self.online.set_text(format!("{count} online"))?;
        }
        shown.1 = online;
        self.show_tooltip(*shown)
    }

    fn show_tooltip(&self, (status, online): (&str, Option<u32>)) -> tauri::Result<()> {
        let tooltip = match online {
            Some(count) => format!("Huss Notifier\n{status}\n{count} online"),
            None => format!("Huss Notifier\n{status}"),
        };
        self.icon.set_tooltip(Some(tooltip))
    }
}

fn keep_updated(app: &AppHandle) -> ! {
    loop {
        let _ = async_runtime::block_on(update(app));
        thread::sleep(UPDATE_CHECK_INTERVAL);
    }
}

async fn update(app: &AppHandle) -> tauri_plugin_updater::Result<()> {
    let updater = app
        .updater_builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .build()?;
    let Some(mut update) = updater.check().await? else {
        return Ok(());
    };
    update.timeout = Some(UPDATE_DOWNLOAD_TIMEOUT);
    update.download_and_install(|_, _| {}, || {}).await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let status = MenuItem::new(app, "", false, None::<&str>)?;
            let online = MenuItem::new(app, "", false, None::<&str>)?;
            let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("tauri.conf.json has no icon")?;
            let menu = Menu::with_items(app, &[&status, &quit])?;
            let icon = TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .on_menu_event(|app, event| {
                    if event.id() == QUIT {
                        app.exit(0);
                    }
                })
                .build(app)?;
            let tray = Tray {
                icon,
                menu,
                status,
                online,
                shown: Mutex::new(("", None)),
            };
            if huss_notifier::can_report() {
                tray.show_status("Looking for Roblox")?;
                let version = &app.package_info().version;
                huss_notifier::start(format!("Notifier {version}"), move |event| {
                    let _ = match event {
                        Event::Status(status) => tray.show_status(describe(status)),
                        Event::Online(online) => tray.show_online(online),
                        Event::Read(_) | Event::Reported { .. } => Ok(()),
                    };
                });
            } else {
                tray.show_status("This build can't report spawns")?;
            }
            if !tauri::is_dev() {
                let handle = app.handle().clone();
                thread::spawn(move || keep_updated(&handle));
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Huss Notifier failed to start");
}
