use serde::Serialize;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::Owned;

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Integrity {
    pub huss: Option<u32>,
    pub roblox: Option<u32>,
}

impl Integrity {
    pub(crate) fn blocks_input(self) -> bool {
        self.huss
            .zip(self.roblox)
            .is_some_and(|(huss, roblox)| roblox > huss)
    }
}

pub(crate) fn level(pid: u32) -> Option<u32> {
    let mut token = HANDLE::default();
    let mut label = [0u64; 16];
    let mut size = 0;
    // SAFETY: both handles are owned here and closed once. label is aligned for a
    // TOKEN_MANDATORY_LABEL and outlives the SID pointer, which points into it.
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        OpenProcessToken(*process, TOKEN_QUERY, &raw mut token).ok()?;
        let token = Owned::new(token);
        GetTokenInformation(
            *token,
            TokenIntegrityLevel,
            Some(label.as_mut_ptr().cast()),
            size_of_val(&label) as u32,
            &raw mut size,
        )
        .ok()?;
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = (*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, u32::from(last)))
    }
}
