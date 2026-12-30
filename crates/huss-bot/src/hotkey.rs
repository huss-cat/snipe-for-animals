use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::ERROR_HOTKEY_ALREADY_REGISTERED;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, MapVirtualKeyW, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL,
    VK_DELETE, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_F10,
    VK_F11, VK_F12, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_PRIOR, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SNAPSHOT,
};

const PROBE_ID: i32 = 0x7007;
// Windows registers a hotkey for one thread at a time, so two probes at once would find each other.
static PROBING: Mutex<()> = Mutex::new(());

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

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each modifier is held or not on its own, and settings.json stores them by name"
)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    };

    fn read(down: impl Fn(VIRTUAL_KEY) -> bool) -> Self {
        let alt_gr = down(VK_RMENU) && down(VK_LCONTROL);
        Self {
            ctrl: down(VK_RCONTROL) || (down(VK_LCONTROL) && !alt_gr),
            alt: down(VK_LMENU) || (down(VK_RMENU) && !alt_gr),
            shift: down(VK_LSHIFT) || down(VK_RSHIFT),
            win: down(VK_LWIN) || down(VK_RWIN),
        }
    }
}

#[derive(Default)]
pub struct HeldKeys(HashSet<u32>);

impl HeldKeys {
    pub fn follow(&mut self, vk: u32, down: bool, injected: bool) -> Option<Hotkey> {
        if !down {
            self.0.remove(&vk);
            return None;
        }
        let hotkey = Hotkey::new(self.modifiers(), vk)?;
        if injected && !hotkey.is_modifier() {
            return None;
        }
        (self.0.insert(vk) && !injected).then_some(hotkey)
    }

    // Locking Windows hides key-ups from the hook, which would leave Win held forever.
    pub fn forget_released_modifiers(&mut self) {
        self.0.retain(|&vk| {
            // SAFETY: GetAsyncKeyState only reads the keyboard state.
            let is_down = || unsafe { GetAsyncKeyState(vk as i32) } < 0;
            Hotkey::new(Modifiers::NONE, vk).is_some_and(|key| !key.is_modifier()) || is_down()
        });
    }

    fn modifiers(&self) -> Modifiers {
        Modifiers::read(|key| self.0.contains(&u32::from(key.0)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "every u16 is a virtual-key code RegisterHotKey accepts"
)]
pub struct Hotkey {
    modifiers: Modifiers,
    key: u16,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Key(u16),
    Combo { modifiers: Modifiers, key: u16 },
}

impl From<Stored> for Hotkey {
    fn from(stored: Stored) -> Self {
        match stored {
            Stored::Key(key) => Self {
                modifiers: Modifiers::NONE,
                key,
            },
            Stored::Combo { modifiers, key } => Self { modifiers, key },
        }
    }
}

impl From<Hotkey> for Stored {
    fn from(hotkey: Hotkey) -> Self {
        if hotkey.modifiers == Modifiers::NONE {
            Self::Key(hotkey.key)
        } else {
            Self::Combo {
                modifiers: hotkey.modifiers,
                key: hotkey.key,
            }
        }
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
        Self {
            modifiers,
            key: key.0,
        }
    }

    pub fn new(modifiers: Modifiers, vk: u32) -> Option<Self> {
        u16::try_from(vk).ok().map(|key| Self { modifiers, key })
    }

    #[must_use]
    pub fn without_shift(self) -> Self {
        Self {
            modifiers: Modifiers {
                shift: false,
                ..self.modifiers
            },
            ..self
        }
    }

    pub fn is_roblox_shortcut(self) -> bool {
        ROBLOX_SHORTCUTS.contains(&self)
    }

    pub fn is_escape(self) -> bool {
        self.key == VK_ESCAPE.0
    }

    pub fn is_modifier(self) -> bool {
        [
            VK_SHIFT,
            VK_CONTROL,
            VK_MENU,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_LMENU,
            VK_RMENU,
            VK_LWIN,
            VK_RWIN,
        ]
        .contains(&VIRTUAL_KEY(self.key))
    }

    pub fn is_taken(self) -> bool {
        if self.is_roblox_shortcut() {
            return true;
        }
        let mut modifiers = MOD_NOREPEAT;
        for (held, flag) in [
            (self.modifiers.ctrl, MOD_CONTROL),
            (self.modifiers.alt, MOD_ALT),
            (self.modifiers.shift, MOD_SHIFT),
            (self.modifiers.win, MOD_WIN),
        ] {
            if held {
                modifiers |= flag;
            }
        }
        let _probing = PROBING.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: registers a thread hotkey with no window and unregisters it at once on the same thread.
        match unsafe { RegisterHotKey(None, PROBE_ID, modifiers, u32::from(self.key)) } {
            Ok(()) => {
                // SAFETY: PROBE_ID was registered on this thread just above.
                let _ = unsafe { UnregisterHotKey(None, PROBE_ID) };
                false
            }
            Err(error) => error.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult(),
        }
    }

    pub fn name(self) -> String {
        let modifiers = [
            (self.modifiers.win, "Win"),
            (self.modifiers.ctrl, "Ctrl"),
            (self.modifiers.alt, "Alt"),
            (self.modifiers.shift, "Shift"),
        ];
        let mut name = String::new();
        for (held, label) in modifiers {
            if held {
                name.push_str(label);
                name.push('+');
            }
        }
        name.push_str(&key_name(self.key));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(keys: &[VIRTUAL_KEY]) -> Option<Hotkey> {
        let mut held = HeldKeys::default();
        keys.iter()
            .map(|key| held.follow(u32::from(key.0), true, false))
            .last()?
    }

    #[test]
    fn a_shortcut_counts_the_modifiers_of_its_own_key_events() {
        for (modifier, expected) in [
            (VK_LCONTROL, "Ctrl"),
            (VK_RCONTROL, "Ctrl"),
            (VK_LMENU, "Alt"),
            (VK_RMENU, "Alt"),
            (VK_LSHIFT, "Shift"),
            (VK_RSHIFT, "Shift"),
            (VK_LWIN, "Win"),
            (VK_RWIN, "Win"),
        ] {
            let hotkey = pressed(&[modifier, VK_F7]).expect("a shortcut");
            assert_eq!(hotkey.name(), format!("{expected}+F7"), "{modifier:?}");
        }
        assert_eq!(
            pressed(&[VK_LCONTROL, VK_RMENU, VK_F7]),
            Some(Hotkey::F7),
            "AltGr"
        );
    }

    #[test]
    fn a_modifier_pressed_alone_is_not_held_with_itself() {
        for modifier in [VK_LCONTROL, VK_LSHIFT, VK_RMENU, VK_LWIN] {
            assert_eq!(pressed(&[modifier]), Some(Hotkey::alone(modifier)));
        }
    }

    #[test]
    fn alt_gr_is_not_read_as_ctrl_and_alt() {
        let alt_gr = [VK_RMENU, VK_MENU, VK_LCONTROL, VK_CONTROL];
        assert_eq!(
            Modifiers::read(|key| alt_gr.contains(&key)),
            Modifiers::NONE
        );
        let left_ctrl_and_alt = [VK_LCONTROL, VK_CONTROL, VK_LMENU, VK_MENU];
        let both = Modifiers::read(|key| left_ctrl_and_alt.contains(&key));
        assert!(both.ctrl && both.alt);
    }
}
