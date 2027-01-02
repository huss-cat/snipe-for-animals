use super::windows_version::Windows;
use super::{Event, FRAME_WINDOW};
use crate::controller::{Saved, Snapshot};
use crate::integrity::Integrity;
use crate::model::Runner;
use huss_notifier::Details;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{Cursor, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use wda_core::Rect;
use wda_core::win::{ocr, screen};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const REPORTS_KEPT: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trigger {
    Failed { error: String },
    Crashed { error: String },
    TurnedOff,
    Retried { failure: String },
}

impl Trigger {
    fn name(&self) -> &'static str {
        match self {
            Self::Failed { .. } => "failed",
            Self::Crashed { .. } => "crashed",
            Self::TurnedOff => "turned-off",
            Self::Retried { .. } => "retried",
        }
    }

    fn message(self) -> String {
        match self {
            Self::Failed { error } | Self::Crashed { error } => error,
            Self::TurnedOff => "Turned off".to_owned(),
            Self::Retried { failure } => format!("Retried: {failure}"),
        }
    }
}

pub struct Report {
    pub at: Instant,
    pub feature: &'static str,
    pub trigger: Trigger,
    pub card: Option<Snapshot>,
    pub settings: Saved,
    pub client: Option<Rect>,
    pub integrity: Integrity,
    pub model: Option<Runner>,
}

pub(super) fn reports(directory: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "zip")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("huss-"))
        })
        .collect();
    found.sort();
    found
}

pub(super) fn zip(
    version: &str,
    report: &Report,
    frames: &VecDeque<(Instant, Vec<u8>)>,
    events: &[(Instant, Event)],
) -> wda_core::Result<(String, Vec<u8>)> {
    let saved_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let name = format!(
        "huss-{saved_at}-{}-{}.zip",
        report.feature,
        report.trigger.name()
    );
    let about = About::gather(version, report, saved_at);
    let mut file = Cursor::new(Vec::new());
    write(&mut file, &about, frames, events, report.at)?;
    Ok((name, file.into_inner()))
}

pub(super) fn store(directory: &Path, name: &str, zip: &[u8]) -> wda_core::Result<()> {
    let path = directory.join(name);
    let partial = path.with_extension("zip.part");
    let written = std::fs::write(&partial, zip).and_then(|()| std::fs::rename(&partial, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written?;
    for old in reports(directory).iter().rev().skip(REPORTS_KEPT) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

#[derive(Deserialize)]
struct Described {
    huss: String,
    windows: Windows,
    roblox_client: Option<(i32, i32)>,
    feature: String,
    trigger: Trigger,
}

pub(super) fn describe(zip: &[u8]) -> Option<Details> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).ok()?;
    let about: Described = serde_json::from_reader(archive.by_name("report.json").ok()?).ok()?;
    Some(Details {
        message: about.trigger.message(),
        feature: Some(about.feature),
        huss: about.huss,
        windows: about.windows.name(),
        roblox: about
            .roblox_client
            .map(|(width, height)| format!("{width} × {height}")),
    })
}

#[derive(Serialize)]
pub(super) struct About<'a> {
    huss: &'a str,
    windows: Windows,
    display_scale: Option<f64>,
    roblox_client: Option<(i32, i32)>,
    integrity: Integrity,
    ocr_languages: Vec<String>,
    model: &'a Option<Runner>,
    feature: &'static str,
    trigger: &'a Trigger,
    saved_at_unix_ms: u128,
    card: &'a Option<Snapshot>,
    settings: &'a Saved,
}

impl<'a> About<'a> {
    pub(super) fn gather(version: &'a str, report: &'a Report, saved_at: u128) -> Self {
        Self {
            huss: version,
            windows: Windows::read(),
            display_scale: report.client.and_then(display_scale),
            roblox_client: report.client.map(|client| (client.width, client.height)),
            integrity: report.integrity,
            ocr_languages: ocr::languages().unwrap_or_default(),
            model: &report.model,
            feature: report.feature,
            trigger: &report.trigger,
            saved_at_unix_ms: saved_at,
            card: &report.card,
            settings: &report.settings,
        }
    }
}

fn display_scale(client: Rect) -> Option<f64> {
    let (x, y) = (client.x + client.width / 2, client.y + client.height / 2);
    screen::monitors()
        .ok()?
        .into_iter()
        .find(|monitor| {
            let bounds = monitor.bounds;
            x >= bounds.x
                && x < bounds.x + bounds.width
                && y >= bounds.y
                && y < bounds.y + bounds.height
        })
        .map(|monitor| monitor.scale_factor)
}

#[derive(Serialize)]
struct Line<'a> {
    before_ms: u128,
    #[serde(flatten)]
    event: &'a Event,
}

pub(super) fn write(
    file: impl Write + Seek,
    about: &About,
    frames: &VecDeque<(Instant, Vec<u8>)>,
    events: &[(Instant, Event)],
    end: Instant,
) -> wda_core::Result<()> {
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let zipped = |error: zip::result::ZipError| wda_core::Error::new(error.to_string());
    zip.start_file("report.json", deflated).map_err(zipped)?;
    serde_json::to_writer_pretty(&mut zip, about)
        .map_err(|error| wda_core::Error::new(error.to_string()))?;
    zip.start_file("events.jsonl", deflated).map_err(zipped)?;
    for (at, event) in events {
        let line = Line {
            before_ms: end.saturating_duration_since(*at).as_millis(),
            event,
        };
        serde_json::to_writer(&mut zip, &line)
            .map_err(|error| wda_core::Error::new(error.to_string()))?;
        zip.write_all(b"\n")?;
    }
    let recent = |at: &Instant| *at <= end && end.duration_since(*at) <= FRAME_WINDOW;
    for (index, (at, jpeg)) in frames.iter().filter(|(at, _)| recent(at)).enumerate() {
        let before = end.saturating_duration_since(*at).as_millis();
        zip.start_file(format!("frames/{index:03}-{before:05}ms.jpg"), stored)
            .map_err(zipped)?;
        zip.write_all(jpeg)?;
    }
    zip.finish().map_err(zipped)?;
    Ok(())
}
