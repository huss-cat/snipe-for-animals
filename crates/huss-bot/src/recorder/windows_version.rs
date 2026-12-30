use serde::{Deserialize, Serialize};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{PCWSTR, w};

#[derive(Serialize, Deserialize)]
pub(super) struct Windows {
    build: Option<String>,
    revision: Option<u32>,
    release: Option<String>,
}

const CURRENT_VERSION: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

impl Windows {
    pub(super) fn read() -> Self {
        Self {
            build: registry_text(w!("CurrentBuild")),
            revision: registry_number(w!("UBR")),
            release: registry_text(w!("DisplayVersion")),
        }
    }

    pub(super) fn name(&self) -> Option<String> {
        let release = self.release.as_deref().unwrap_or("Unknown release");
        Some(format!(
            "{release} ({}.{})",
            self.build.as_deref()?,
            self.revision?
        ))
    }
}

fn registry_text(name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 64];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: buffer and size are live locals, and size holds the buffer's length in bytes.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CURRENT_VERSION,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    }
    .ok()
    .ok()?;
    let length = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..length]))
}

fn registry_number(name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of_val(&value) as u32;
    // SAFETY: value and size are live locals, and size holds the value's length in bytes.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CURRENT_VERSION,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    }
    .ok()
    .ok()?;
    Some(value)
}
