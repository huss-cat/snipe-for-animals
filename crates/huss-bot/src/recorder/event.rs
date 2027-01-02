use crate::model::Device;
use huss_input::Key;
use huss_notifier::Ending;
use serde::Serialize;
use wda_core::win::hooks::InputEvent;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Started {
        feature: &'static str,
    },
    Status {
        feature: &'static str,
        text: String,
    },
    Sent {
        file: &'static str,
        line: u32,
        allowed: bool,
    },
    FrameDropped,
    StreamFailed {
        error: String,
    },
    OpenFailed {
        error: String,
    },
    ModelLoaded {
        device: Device,
        refused: Option<String>,
    },
    SpawnRead {
        rarity: String,
        animal: String,
        zone: String,
    },
    SpawnReported {
        animal: String,
        ending: Ending,
    },
    Key {
        vk: u32,
        down: bool,
        injected: bool,
    },
    Button {
        button: u32,
        down: bool,
        x: i32,
        y: i32,
        injected: bool,
    },
    Move {
        x: i32,
        y: i32,
        injected: bool,
    },
    Wheel {
        dx: f64,
        dy: f64,
        x: i32,
        y: i32,
        injected: bool,
    },
}

impl Event {
    pub(super) fn from_input(event: InputEvent) -> Option<Self> {
        Some(match event {
            InputEvent::Key {
                down, vk, injected, ..
            } if Key::ALL.iter().any(|key| u32::from(key.vk()) == vk) => {
                Self::Key { vk, down, injected }
            }
            InputEvent::MouseButton {
                button,
                down,
                x,
                y,
                injected,
            } => Self::Button {
                button,
                down,
                x,
                y,
                injected,
            },
            InputEvent::MouseMove { x, y, injected } => Self::Move { x, y, injected },
            InputEvent::Wheel {
                dx,
                dy,
                x,
                y,
                injected,
            } => Self::Wheel {
                dx,
                dy,
                x,
                y,
                injected,
            },
            _ => return None,
        })
    }
}
