use super::panel::Panel;
use crate::controller::{Context, Outcome};
use wda_core::{Error, Image};

const COLOR: [u8; 3] = [48, 41, 39];
const TITLE_SHARE: f64 = 0.12;
const CLOSE: (f64, f64) = (0.105, 0.06);

fn close_button(frame: &Image) -> wda_core::Result<Option<(i32, i32)>> {
    let Some(panel) = Panel::find(frame, COLOR) else {
        return Ok(None);
    };
    let is_event = panel.is_titled(frame, "EVENT", TITLE_SHARE)?;
    Ok(is_event.then(|| panel.at(CLOSE)))
}

pub fn shows_event_popup(frame: &Image) -> wda_core::Result<bool> {
    Ok(close_button(frame)?.is_some())
}

impl Context {
    // The range holds the pointer in the middle, over the pop-up's own buttons, so it has to go first.
    pub fn close_event_popup(&self) -> Outcome {
        self.leave_range()?;
        self.status("Closing the event pop-up");
        if self.press(close_button, |frame| Ok(close_button(frame)?.is_none()))? {
            return Ok(());
        }
        Err(Error::new("The event pop-up stayed open after clicking its X").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::load;

    #[test]
    fn the_event_popup_is_closed_at_its_x() {
        let popup = load("join-event.png");
        let (x, y) = close_button(&popup).expect("a clean read").expect("an X");
        assert!(
            (415..=432).contains(&x) && (205..=222).contains(&y),
            "{x}, {y}"
        );
        for name in ["disconnected.png", "plot.jpg", "range.jpg", "menu-main.jpg"] {
            assert!(
                !shows_event_popup(&load(name)).expect("a clean read"),
                "{name}"
            );
        }
    }
}
