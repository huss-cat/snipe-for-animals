use super::catch_screen::is_catch_screen;
use super::plot::on_plot;
use super::range::is_range;
use crate::controller::{Context, Halt, Outcome};
use crate::disconnect::DisconnectReason;
use crate::text::{Ink, Region, WHITE_FLOOR, find_word};
use std::time::{Duration, Instant};
use wda_core::{Error, Image};

const PANEL: [u8; 3] = [61, 59, 57];
const MIN_PANEL_PIXELS: usize = 20_000;
const TITLE_SHARE: f64 = 0.25;
const REASON_TIMEOUT: Duration = Duration::from_secs(1);
const REASON_POLL: Duration = Duration::from_millis(50);
pub(crate) const WELCOME_LOOKS: usize = 8;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);
const WELCOME_BACK: Region = Region {
    left: 0.3,
    top: 0.5,
    width: 0.4,
    height: 0.35,
    ocr_heights: &[240.0],
    ink: Ink::White(WHITE_FLOOR),
};

impl Context {
    pub fn reconnect(&self) -> Outcome {
        self.status("Reconnecting");
        self.ask_reopen();
        #[expect(
            clippy::disallowed_methods,
            reason = "Closing Roblox ends this run, so this only waits for its own end"
        )]
        self.signal.sleep(CLOSE_TIMEOUT)?;
        Ok(())
    }

    pub fn reconnect_after_losing_the_game(&self) -> Outcome {
        if self.disconnect_reason()? == Some(DisconnectReason::AnotherDevice) {
            return Err(Error::new(
                "You joined from another device. Click Reconnect in Roblox to play here.",
            )
            .into());
        }
        self.reconnect()
    }

    fn disconnect_reason(&self) -> Outcome<Option<DisconnectReason>> {
        let deadline = Instant::now() + REASON_TIMEOUT;
        loop {
            let reason = self.roblox().disconnect_reason();
            if reason.is_some() || Instant::now() >= deadline {
                return Ok(reason);
            }
            #[expect(
                clippy::disallowed_methods,
                reason = "The time between two looks at the log"
            )]
            self.signal.sleep(REASON_POLL)?;
        }
    }

    pub fn reconnect_when_due(&self) -> Outcome {
        if self.is_rejoin_due() {
            self.reconnect()?;
        }
        Ok(())
    }

    pub fn arrive(&self) -> Outcome {
        if self.is_arriving() {
            self.status("Waiting for the game to load");
            while !has_loaded(&*self.next_grab()?).map_err(Halt::Unreadable)? {}
            for _ in 0..WELCOME_LOOKS {
                if claim_button(&*self.next_grab()?)
                    .map_err(Halt::Unreadable)?
                    .is_some()
                {
                    break;
                }
            }
        }
        self.claim_offline_earnings()?;
        self.arrived();
        Ok(())
    }

    fn claim_offline_earnings(&self) -> Outcome {
        if claim_button(&*self.grab()?)
            .map_err(Halt::Unreadable)?
            .is_none()
        {
            return Ok(());
        }
        self.status("Claiming your offline earnings");
        if self.press(claim_button, |frame| Ok(claim_button(frame)?.is_none()))? {
            return Ok(());
        }
        Err(Error::new("The Welcome Back popup stayed open after clicking CLAIM").into())
    }
}

fn claim_button(frame: &Image) -> wda_core::Result<Option<(i32, i32)>> {
    find_word(frame, &WELCOME_BACK, "CLAIM")
}

fn in_game(frame: &Image) -> wda_core::Result<bool> {
    Ok(is_range(frame)? || on_plot(frame)? || is_catch_screen(frame)?)
}

fn has_loaded(frame: &Image) -> wda_core::Result<bool> {
    Ok(claim_button(frame)?.is_some() || in_game(frame)?)
}

pub fn is_disconnected(frame: &Image) -> wda_core::Result<bool> {
    let width = frame.width as usize;
    let mut count = 0;
    let (mut left, mut right, mut top, mut bottom) = (usize::MAX, 0, usize::MAX, 0);
    for (pixel, bgra) in frame.data.as_chunks::<4>().0.iter().enumerate() {
        if bgra[..3] != PANEL {
            continue;
        }
        count += 1;
        let (column, row) = (pixel % width, pixel / width);
        left = left.min(column);
        right = right.max(column);
        top = top.min(row);
        bottom = bottom.max(row);
    }
    if count < MIN_PANEL_PIXELS {
        return Ok(false);
    }
    let (panel_width, panel_height) = ((right - left) as f64, (bottom - top) as f64);
    let title = Region {
        left: left as f64 / f64::from(frame.width),
        top: top as f64 / f64::from(frame.height),
        width: panel_width / f64::from(frame.width),
        height: panel_height * TITLE_SHARE / f64::from(frame.height),
        ocr_heights: &[48.0, 72.0],
        ink: Ink::White(WHITE_FLOOR),
    };
    Ok(find_word(frame, &title, "DISCONNECTED")?.is_some())
}

#[cfg(test)]
mod tests {
    use super::{claim_button, in_game, is_disconnected};
    use crate::text::scripted::{Read, reads};
    use huss_fixtures::{at_sizes, load};

    const SCREENS: [&str; 12] = [
        "disconnected.png",
        "loading.png",
        "welcome-back.png",
        "range.jpg",
        "range-maximized.jpg",
        "range-no-lucky-snipe.png",
        "catch-screen.png",
        "catch-screen-dim.png",
        "moth-catch.jpg",
        "sell-confirm.jpg",
        "training.jpg",
        "zoom-full.jpg",
    ];

    #[test]
    fn the_welcome_back_claim_button_is_found_and_hit() {
        const SCREEN: &str = "welcome-back.png";
        for frame in at_sizes(SCREEN) {
            let scale = f64::from(frame.width) / 1395.0;
            let (x, y) = claim_button(&frame).expect("a clean read").expect(SCREEN);
            let (x, y) = (f64::from(x) / scale, f64::from(y) / scale);
            assert!(
                (547.0..849.0).contains(&x) && (585.0..675.0).contains(&y),
                "{x},{y}"
            );
        }
        for name in SCREENS.iter().filter(|&&name| name != SCREEN) {
            for frame in at_sizes(name) {
                assert_eq!(claim_button(&frame).expect("a clean read"), None, "{name}");
            }
        }
    }

    #[test]
    fn a_loaded_game_is_recognized_without_mistaking_loading_or_a_popup_for_it() {
        for name in [
            "range.jpg",
            "training.jpg",
            "training-landscape.jpg",
            "training-maximized.jpg",
            "catch-screen.png",
            "disconnected.png",
            "loading.png",
            "welcome-back.png",
        ] {
            for frame in at_sizes(name) {
                let playable = !matches!(
                    name,
                    "disconnected.png" | "loading.png" | "welcome-back.png"
                );
                assert_eq!(
                    in_game(&frame).expect("a clean read"),
                    playable,
                    "{name} at {}px",
                    frame.width
                );
            }
        }
    }

    #[test]
    fn only_the_disconnected_dialog_is_a_lost_game() {
        for name in SCREENS {
            for frame in at_sizes(name) {
                assert_eq!(
                    is_disconnected(&frame).expect("a clean read"),
                    name == "disconnected.png",
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn ocr_a_failed_read_is_neither_a_dialog_a_claim_nor_gameplay() {
        let disconnected = load("disconnected.png");
        reads(&[Read::Miss, Read::Miss]);
        assert!(!is_disconnected(&disconnected).expect("a clean read"));
        reads(&[Read::Fail]);
        assert!(is_disconnected(&disconnected).is_err());
        let welcome_back = load("welcome-back.png");
        reads(&[Read::Fail]);
        assert!(claim_button(&welcome_back).is_err());
        let range = load("range.jpg");
        reads(&[Read::Fail]);
        assert!(in_game(&range).is_err());
    }
}
