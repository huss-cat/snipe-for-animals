use std::path::Path;
use wda_core::win::window::{self, WindowInfo};
use wda_core::{Error, Result};

// Windows shows the window of the older Microsoft Store version through ApplicationFrameHost.
const PROGRAMS: [&str; 3] = [
    "RobloxPlayerBeta.exe",
    "Windows10Universal.exe",
    "ApplicationFrameHost.exe",
];

pub fn find() -> Result<isize> {
    let info = window::list(false)?
        .into_iter()
        .find(is_roblox)
        .ok_or_else(|| Error::new("no window titled Roblox is open"))?;
    Ok(info.handle)
}

pub fn is_roblox(window: &WindowInfo) -> bool {
    let program = window.process_path.as_deref().map(Path::new);
    window.title == "Roblox"
        && program.and_then(Path::file_name).is_some_and(|name| {
            PROGRAMS
                .iter()
                .any(|program| name.eq_ignore_ascii_case(program))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wda_core::Rect;

    fn window(title: &str, program: Option<&str>) -> WindowInfo {
        let area = Rect::new(0, 0, 1328, 885);
        WindowInfo {
            handle: 1,
            title: title.to_owned(),
            class_name: String::new(),
            pid: 1,
            process_path: program.map(|program| format!(r"C:\Some folder\{program}")),
            bounds: area,
            client: area,
            outer: area,
            visible: true,
            minimized: false,
            maximized: false,
            foreground: true,
        }
    }

    #[test]
    fn the_website_and_the_store_version_are_roblox() {
        for program in [
            "RobloxPlayerBeta.exe",
            "robloxplayerbeta.exe",
            "Windows10Universal.exe",
            "ApplicationFrameHost.exe",
        ] {
            assert!(is_roblox(&window("Roblox", Some(program))), "{program}");
        }
    }

    #[test]
    fn another_program_with_the_same_title_is_not_roblox() {
        for program in [Some("explorer.exe"), Some("chrome.exe"), None] {
            assert!(!is_roblox(&window("Roblox", program)), "{program:?}");
        }
        assert!(!is_roblox(&window(
            "Calculator",
            Some("ApplicationFrameHost.exe")
        )));
    }
}
