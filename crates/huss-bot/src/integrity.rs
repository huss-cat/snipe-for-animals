use serde::Serialize;
use wda_core::win::process;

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
    process::integrity(pid).ok().map(|level| level.0)
}
