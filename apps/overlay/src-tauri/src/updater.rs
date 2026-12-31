use huss_bot::controller::Shared;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, async_runtime};
use tauri_plugin_updater::{Result, Update, UpdaterExt};

const CHECK_INTERVAL: Duration = Duration::from_hours(1);
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(10);
const UNUSED_POLL: Duration = Duration::from_secs(1);
const SHOW_INSTALLING: Duration = Duration::from_millis(1500);

pub fn keep_updated(app: &AppHandle, shared: &Shared) {
    let mut downloaded: Option<(Update, Vec<u8>)> = None;
    loop {
        let next_check = Instant::now() + CHECK_INTERVAL;
        let have = downloaded
            .as_ref()
            .map(|(update, _)| update.version.clone());
        match async_runtime::block_on(download(app, shared, have.as_deref())) {
            Ok(Some((update, installer))) => {
                shared.update_ready(update.version.clone());
                downloaded = Some((update, installer));
            }
            _ => shared.no_update_download(),
        }
        if let Some((update, installer)) = &downloaded {
            while Instant::now() < next_check {
                if shared.begin_update() {
                    thread::sleep(SHOW_INSTALLING);
                    // Exits the app when the installer starts, so it only returns on failure.
                    if let Err(error) = update.install(installer) {
                        shared.update_failed(without_path(&error.to_string()));
                    }
                }
                thread::sleep(UNUSED_POLL);
            }
        }
        thread::sleep(next_check.saturating_duration_since(Instant::now()));
    }
}

fn without_path(error: &str) -> String {
    // The temp folder path names the player's Windows account, and players post screenshots.
    error
        .split_once(" at path ")
        .map_or(error, |(reason, _)| reason)
        .to_owned()
}

async fn download(
    app: &AppHandle,
    shared: &Shared,
    have: Option<&str>,
) -> Result<Option<(Update, Vec<u8>)>> {
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        // Replaces Tauri's hook, which hides the overlay even if the installer then fails to start.
        .on_before_exit(|| {
            let _ = huss_input::release_held();
        })
        .build()?;
    let Some(mut update) = updater.check().await? else {
        return Ok(None);
    };
    if have == Some(update.version.as_str()) {
        return Ok(None);
    }
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    shared.update_downloading(None);
    let mut received = 0;
    let installer = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                shared.update_downloading(
                    total.map(|total| (received.saturating_mul(100) / total.max(1)).min(100) as u8),
                );
            },
            || {},
        )
        .await?;
    Ok(Some((update, installer)))
}
