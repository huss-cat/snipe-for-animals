use crate::disconnect::{is_game_log, logs_folder};
use crate::roblox;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const HOME_PAGE: &str = "[FLog::SingleSurfaceApp] setStage: (stage:LuaApp)";
const JOINED: &str = "Report game_join_loadtime: ";
const UNIVERSE: &str = "universeid:";
const SNIPE_FOR_ANIMALS: &str = "10776692342";
const CONNECTED: &str = "Connection accepted from";
const LOG_CREATED_WITHIN: Duration = Duration::from_secs(10);

#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Place {
    #[default]
    Unknown,
    HomePage,
    SnipeForAnimals,
    AnotherGame,
}

impl Place {
    fn after(self, line: &str) -> Self {
        if line.contains(HOME_PAGE) {
            return Self::HomePage;
        }
        if let Some((_, report)) = line.split_once(JOINED) {
            let universe = report
                .split_once(UNIVERSE)
                .and_then(|(_, rest)| rest.split(',').next());
            return match universe {
                None => Self::Unknown,
                Some(SNIPE_FOR_ANIMALS) => Self::SnipeForAnimals,
                Some(_) => Self::AnotherGame,
            };
        }
        // The log names the game before it connects. If it didn't, its text changed and can't be trusted.
        if self == Self::HomePage && line.contains(CONNECTED) {
            return Self::Unknown;
        }
        self
    }
}

struct Log {
    window: isize,
    reader: BufReader<File>,
    line: Vec<u8>,
    place: Place,
}

impl Log {
    fn read_on(&mut self) {
        while self
            .reader
            .read_until(b'\n', &mut self.line)
            .is_ok_and(|read| read > 0)
            && self.line.ends_with(b"\n")
        {
            self.place = self.place.after(&String::from_utf8_lossy(&self.line));
            self.line.clear();
        }
    }
}

#[derive(Default)]
pub struct Whereabouts(Option<Log>);

impl Whereabouts {
    pub fn is_elsewhere(&mut self, window: isize) -> bool {
        let started =
            roblox::open_for(window).and_then(|open_for| SystemTime::now().checked_sub(open_for));
        let (Some(logs), Some(started)) = (logs_folder(), started) else {
            return false;
        };
        self.is_elsewhere_in(window, &logs, started)
    }

    fn is_elsewhere_in(&mut self, window: isize, logs: &Path, started: SystemTime) -> bool {
        if self.0.as_ref().is_none_or(|log| log.window != window) {
            self.0 = log_since(logs, started)
                .and_then(|path| File::open(path).ok())
                .map(|file| Log {
                    window,
                    reader: BufReader::new(file),
                    line: Vec::new(),
                    place: Place::default(),
                });
        }
        self.0.as_mut().is_some_and(|log| {
            log.read_on();
            matches!(log.place, Place::HomePage | Place::AnotherGame)
        })
    }
}

fn log_since(folder: &Path, started: SystemTime) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_game_log(path))
        .filter_map(|path| {
            let created = fs::metadata(&path).and_then(|meta| meta.created()).ok()?;
            let delay = created.duration_since(started).ok()?;
            (delay < LOG_CREATED_WITHIN).then_some((delay, path))
        })
        .min()
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::Whereabouts;
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    const HOME: &str = "2026-12-30T00:34:48.445Z,95692.445312,bde0,6 [FLog::SingleSurfaceApp] setStage: (stage:LuaApp)\n";
    const LAUNCHED: &str = "2026-12-30T00:34:57.437Z,95701.437500,bde0,6 [FLog::SingleSurfaceApp] setStage: (stage:UGCGame)\n";
    const JOINED: &str = "2026-12-30T00:34:57.671Z,95701.671875,bb90,6 [FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:134649509355224, join_time:0.24, universeid:10776692342, referral_page:, sid:x, userid:1, \n";
    const JOINED_ANOTHER: &str = "2026-12-30T00:34:57.671Z,95701.671875,bb90,6 [FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:1818, join_time:0.24, universeid:13058, referral_page:, sid:x, userid:1, \n";
    const CONNECTED: &str = "2026-12-30T00:34:57.742Z,95701.742188,c1fc,6,Info [DFLog::NetworkClient] Connection accepted from 10.0.0.1|61527\n";
    const WINDOW: isize = 1;

    struct Logs(PathBuf);

    impl Logs {
        fn new(test: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("huss-whereabouts-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("a folder");
            Self(folder)
        }

        fn create(&self, name: &str) -> File {
            File::create(self.0.join(format!("0.751.0_{name}_last.log"))).expect("a log")
        }
    }

    impl Drop for Logs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn just_now() -> SystemTime {
        SystemTime::now() - Duration::from_secs(1)
    }

    #[test]
    fn the_home_page_and_another_game_are_elsewhere_and_an_unclear_log_is_not() {
        for (test, lines, elsewhere) in [
            ("empty", &[][..], false),
            ("home", &[HOME], true),
            ("launching", &[HOME, LAUNCHED], true),
            ("joined", &[HOME, LAUNCHED, JOINED, CONNECTED], false),
            (
                "another",
                &[HOME, LAUNCHED, JOINED_ANOTHER, CONNECTED],
                true,
            ),
            ("left", &[HOME, LAUNCHED, JOINED, CONNECTED, HOME], true),
            ("rejoined", &[JOINED, CONNECTED, JOINED, CONNECTED], false),
            (
                "moved",
                &[JOINED, CONNECTED, JOINED_ANOTHER, CONNECTED],
                true,
            ),
            ("no-join-line", &[HOME, LAUNCHED, CONNECTED], false),
        ] {
            let logs = Logs::new(test);
            let started = just_now();
            write!(logs.create("Player_A"), "{}", lines.concat()).expect("written");
            let found = Whereabouts::default().is_elsewhere_in(WINDOW, &logs.0, started);
            assert_eq!(found, elsewhere, "{test}");
        }
    }

    #[test]
    fn a_log_is_followed_while_roblox_writes_it_also_through_half_a_line() {
        let logs = Logs::new("followed");
        let started = just_now();
        let mut log = logs.create("Player_A");
        let mut whereabouts = Whereabouts::default();
        let mut after = |text: &str| {
            write!(log, "{text}").expect("written");
            whereabouts.is_elsewhere_in(WINDOW, &logs.0, started)
        };
        assert!(after(HOME));
        let (start, end) = JOINED.split_at(JOINED.len() / 2);
        assert!(after(start));
        assert!(!after(end));
        assert!(after(HOME));
    }

    #[test]
    fn only_the_log_of_the_windows_own_roblox_counts() {
        let logs = Logs::new("own");
        write!(logs.create("Player_A"), "{HOME}").expect("written");
        write!(logs.create("Player_B_CrashHandler"), "{HOME}").expect("written");
        let long_ago = SystemTime::now() - Duration::from_hours(1);
        let later = SystemTime::now() + Duration::from_mins(1);
        let mut whereabouts = Whereabouts::default();
        assert!(!whereabouts.is_elsewhere_in(WINDOW, &logs.0, long_ago));
        assert!(!whereabouts.is_elsewhere_in(WINDOW, &logs.0, later));
        assert!(whereabouts.is_elsewhere_in(WINDOW, &logs.0, just_now()));
        assert!(!whereabouts.is_elsewhere_in(WINDOW + 1, &logs.0, later));
    }
}
