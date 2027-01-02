use super::Size;
use crate::actions::LUCKY_RARITIES;
use crate::hotkey::Hotkey;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RareSpawns {
    pub(crate) hunt: bool,
    pub(super) lucky_for: Vec<String>,
    pub(crate) left_on: bool,
}

impl RareSpawns {
    pub(crate) fn uses_lucky_on(&self, rarity: &str) -> bool {
        LUCKY_RARITIES.contains(&rarity) && self.lucky_for.iter().any(|chosen| chosen == rarity)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub(super) hotkeys: BTreeMap<String, Hotkey>,
    pub(super) has_ordered_hotkeys: bool,
    pub(super) are_hotkeys_reset: bool,
    pub(super) choices: BTreeMap<String, String>,
    pub(super) targets: BTreeMap<String, String>,
    #[serde(deserialize_with = "size_or_medium")]
    pub(super) size: Size,
    pub(super) equip_every: u32,
    pub(super) rejoin_hours: u32,
    pub(super) rare_spawns: RareSpawns,
}

fn size_or_medium<'de, D: Deserializer<'de>>(stored: D) -> Result<Size, D::Error> {
    let stored = serde_json::Value::deserialize(stored)?;
    Ok(Size::deserialize(stored).unwrap_or_default())
}

impl Saved {
    pub(super) fn load(path: &PathBuf) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| Self::parse(&text).ok())
            .unwrap_or_default()
    }

    pub(super) fn parse(text: &str) -> serde_json::Result<Self> {
        let mut saved: Self = serde_json::from_str(text)?;
        if !saved.has_ordered_hotkeys && !saved.hotkeys.is_empty() {
            saved.hotkeys.clear();
            saved.are_hotkeys_reset = true;
        }
        Ok(saved)
    }

    pub(super) fn store(&self, path: &PathBuf) -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let partial = path.with_extension("json.part");
        std::fs::write(&partial, text)?;
        std::fs::rename(partial, path)
    }
}
