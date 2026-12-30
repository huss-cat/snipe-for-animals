use std::fs;
use std::path::{Path, PathBuf};

const JOINING: &str = "[FLog::Output] ! Joining game '";
const LOST: &str = "[FLog::Network] Lost connection with reason : ";
const LEFT: [&str; 2] = [
    "[FLog::SingleSurfaceApp] leaveUGCGameInternal",
    "[FLog::SingleSurfaceApp] shutDown:",
];
const ANOTHER_DEVICE: &str = "from another device";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisconnectReason {
    AnotherDevice,
    Other,
}

pub fn last_reason() -> Option<DisconnectReason> {
    parse(&newest_log()?)
}

pub fn player_left() -> bool {
    newest_log().is_some_and(|log| ends_with_leaving(&log))
}

pub(crate) fn logs_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(folder.join("Roblox").join("logs"))
}

fn newest_log() -> Option<String> {
    let newest = fs::read_dir(logs_folder()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_game_log(path))
        .max_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok())?;
    Some(String::from_utf8_lossy(&fs::read(newest).ok()?).into_owned())
}

pub(crate) fn is_game_log(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.contains("_Player_")
                && name.ends_with("_last.log")
                && !name.ends_with("_CrashHandler_last.log")
        })
}

fn ends_with_leaving(log: &str) -> bool {
    log.lines()
        .rev()
        .find(|line| line.contains(JOINING) || LEFT.iter().any(|left| line.contains(left)))
        .is_some_and(|line| !line.contains(JOINING))
}

pub(crate) fn parse(log: &str) -> Option<DisconnectReason> {
    let line = log
        .lines()
        .rev()
        .find(|line| line.contains(JOINING) || line.contains(LOST))?;
    let (_, reason) = line.split_once(LOST)?;
    Some(if reason.contains(ANOTHER_DEVICE) {
        DisconnectReason::AnotherDevice
    } else {
        DisconnectReason::Other
    })
}

#[cfg(test)]
mod tests {
    use super::ends_with_leaving;

    const JOINED: &str = "2026-12-21T10:34:21.540Z,3437.540771,2b78,6 [FLog::Output] ! Joining game 'x' place 134649509355224 at 10.0.0.1";
    const CLOSED: &str = "2026-12-21T10:34:38.637Z,3454.637695,0f84,6 [FLog::SingleSurfaceApp] shutDown: (stage:UGCGame).";
    const LEFT: &str =
        "2026-12-21T10:34:38.662Z,3454.662598,0f84,6 [FLog::SingleSurfaceApp] leaveUGCGameInternal";

    #[test]
    fn only_leaving_after_the_last_join_counts() {
        for (lines, left) in [
            (&[JOINED, CLOSED, LEFT][..], true),
            (&[JOINED, CLOSED], true),
            (&[JOINED], false),
            (&[JOINED, LEFT, JOINED], false),
            (&[], false),
        ] {
            assert_eq!(ends_with_leaving(&lines.join("\n")), left, "{lines:?}");
        }
    }
}
