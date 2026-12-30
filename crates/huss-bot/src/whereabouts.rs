use std::path::Path;
use std::time::SystemTime;

#[derive(Default)]
pub struct Whereabouts;

impl Whereabouts {
    fn is_elsewhere_in(&mut self, _window: isize, _logs: &Path, _started: SystemTime) -> bool {
        false
    }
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
