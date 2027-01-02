use serde::{Deserialize, Serialize};
use wda_core::win::hotkey::{self as native, Modifiers};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyNameTextW, MAPVK_VK_TO_VSC, MapVirtualKeyW, VIRTUAL_KEY, VK_DELETE, VK_ESCAPE, VK_F1,
    VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12, VK_PRIOR,
    VK_SNAPSHOT,
};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};

const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    ..SHIFT
};

const ROBLOX_SHORTCUTS: [Hotkey; 13] = [
    Hotkey::with(SHIFT, VK_F1),
    Hotkey::with(SHIFT, VK_F2),
    Hotkey::with(SHIFT, VK_F3),
    Hotkey::with(SHIFT, VK_F4),
    Hotkey::with(SHIFT, VK_F5),
    Hotkey::with(CTRL, VK_F6),
    Hotkey::with(CTRL_SHIFT, VK_F7),
    Hotkey::F9,
    Hotkey::F10,
    Hotkey::with(SHIFT, VK_F10),
    Hotkey::alone(VK_F11),
    Hotkey::alone(VK_F12),
    Hotkey::alone(VK_SNAPSHOT),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub struct Hotkey(native::Hotkey);

#[derive(Serialize, Deserialize)]
#[serde(remote = "Modifiers")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each modifier is held or not on its own, and settings.json stores them by name"
)]
struct StoredModifiers {
    #[serde(default)]
    ctrl: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    win: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Key(u16),
    Combo {
        #[serde(with = "StoredModifiers")]
        modifiers: Modifiers,
        key: u16,
    },
}

impl From<Stored> for Hotkey {
    fn from(stored: Stored) -> Self {
        let (modifiers, key) = match stored {
            Stored::Key(key) => (Modifiers::NONE, key),
            Stored::Combo { modifiers, key } => (modifiers, key),
        };
        Self(native::Hotkey::new(modifiers, key))
    }
}

impl From<Hotkey> for Stored {
    fn from(Hotkey(native::Hotkey { modifiers, vk: key }): Hotkey) -> Self {
        if modifiers == Modifiers::NONE {
            Self::Key(key)
        } else {
            Self::Combo { modifiers, key }
        }
    }
}

impl From<native::Hotkey> for Hotkey {
    fn from(hotkey: native::Hotkey) -> Self {
        Self(hotkey)
    }
}

impl Hotkey {
    pub const F4: Self = Self::alone(VK_F4);
    pub const F5: Self = Self::alone(VK_F5);
    pub const F6: Self = Self::alone(VK_F6);
    pub const F7: Self = Self::alone(VK_F7);
    pub const F8: Self = Self::alone(VK_F8);
    pub const F9: Self = Self::alone(VK_F9);
    pub const F10: Self = Self::alone(VK_F10);

    const fn alone(key: VIRTUAL_KEY) -> Self {
        Self::with(Modifiers::NONE, key)
    }

    const fn with(modifiers: Modifiers, key: VIRTUAL_KEY) -> Self {
        Self(native::Hotkey::new(modifiers, key.0))
    }

    #[must_use]
    pub fn without_shift(self) -> Self {
        Self(native::Hotkey {
            modifiers: Modifiers {
                shift: false,
                ..self.0.modifiers
            },
            ..self.0
        })
    }

    pub fn is_roblox_shortcut(self) -> bool {
        ROBLOX_SHORTCUTS.contains(&self)
    }

    pub fn is_escape(self) -> bool {
        self.0.vk == VK_ESCAPE.0
    }

    pub fn is_modifier(self) -> bool {
        self.0.is_modifier()
    }

    pub fn is_taken(self) -> bool {
        self.is_roblox_shortcut() || self.0.is_registered().unwrap_or(false)
    }

    pub fn name(self) -> String {
        let modifiers = [
            (self.0.modifiers.win, "Win"),
            (self.0.modifiers.ctrl, "Ctrl"),
            (self.0.modifiers.alt, "Alt"),
            (self.0.modifiers.shift, "Shift"),
        ];
        let mut name = String::new();
        for (held, label) in modifiers {
            if held {
                name.push_str(label);
                name.push('+');
            }
        }
        name.push_str(&key_name(self.0.vk));
        name
    }
}

fn key_name(key: u16) -> String {
    // SAFETY: MapVirtualKeyW only reads its arguments.
    let scan = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) };
    let navigation = (VK_PRIOR.0..=VK_DELETE.0).contains(&key);
    let lparam = (scan << 16) | if navigation { 1 << 24 } else { 0 };
    let mut name = [0; 32];
    // SAFETY: GetKeyNameTextW writes at most name.len() UTF-16 units into name.
    let length = unsafe { GetKeyNameTextW(lparam as i32, &mut name) };
    match usize::try_from(length) {
        Ok(length) if length > 0 => String::from_utf16_lossy(&name[..length]),
        _ => format!("Key {key}"),
    }
}
