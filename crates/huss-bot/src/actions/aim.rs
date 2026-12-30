use crate::controller::{Context, Outcome};
use crate::scope::view::HEIGHT;
use huss_input::glide_by;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const DEGREES_PER_SENSITIVITY: f64 = 0.22;
const PLOT_TILT_OVER_RANGE: f64 = 1.75;
const PLOT_TURN_OVER_RANGE: f64 = 2.27;
const DEFAULT_SENSITIVITY: f64 = 0.3;
const SENSITIVITY_TAG: &str = "<float name=\"MouseSensitivity\">";
const INVERTED_TAG: &str = "<bool name=\"CameraYInverted\">true";
const SETTINGS_PREFIX: &str = "GlobalBasicSettings_";
pub const FLOOR_AIM: f64 = 9.25;
const HALF_VIEW_DEGREES: f64 = 35.0;
const SHORTEST_GLIDE: f64 = 0.04;
const GLIDE_PER_SECOND: f64 = 6000.0;

pub type Place = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    degrees_per_unit: f64,
    is_inverted: bool,
}

impl Turn {
    fn at_sensitivity(sensitivity: f64) -> Self {
        Self {
            degrees_per_unit: DEGREES_PER_SENSITIVITY * sensitivity,
            is_inverted: false,
        }
    }

    pub fn from_settings() -> Self {
        let settings = newest_settings().unwrap_or_default();
        Self {
            is_inverted: settings.contains(INVERTED_TAG),
            ..Self::at_sensitivity(sensitivity(&settings).unwrap_or(DEFAULT_SENSITIVITY))
        }
    }

    pub fn units(self, degrees: f64) -> i32 {
        (degrees / self.degrees_per_unit).round() as i32
    }

    // The range ignores the setting that turns the camera's up and down around. The plot obeys it,
    // and there the same movement tilts the camera further.
    pub fn tilt_units(self, degrees: f64) -> i32 {
        let degrees = degrees / PLOT_TILT_OVER_RANGE;
        self.units(if self.is_inverted { -degrees } else { degrees })
    }

    // With the right button held, the camera behind the character turns further than the scope.
    pub fn turn_units(self, degrees: f64) -> i32 {
        self.units(degrees / PLOT_TURN_OVER_RANGE)
    }

    pub fn degrees(self, units: i32) -> f64 {
        f64::from(units) * self.degrees_per_unit
    }
}

pub struct Facing {
    per_unit: f64,
    turned: (i32, i32),
}

impl Facing {
    pub fn ahead() -> Self {
        Self {
            per_unit: Turn::from_settings().degrees(1).to_radians() * focal(HEIGHT as u32),
            turned: (0, 0),
        }
    }

    pub fn place(&self) -> Place {
        (
            f64::from(self.turned.0) * self.per_unit,
            f64::from(self.turned.1) * self.per_unit,
        )
    }

    pub fn turn_to(&mut self, context: &Context, (x, y): Place) -> Outcome {
        let facing = self.place();
        let (across, down) = (x - facing.0, y - facing.1);
        let units = |distance: f64| (distance / self.per_unit).round() as i32;
        let turn = (units(across), units(down));
        if turn == (0, 0) {
            return Ok(());
        }
        let seconds = (across.hypot(down) / GLIDE_PER_SECOND).max(SHORTEST_GLIDE);
        glide_by(context, turn.0, turn.1, Duration::from_secs_f64(seconds))?;
        self.turned = (self.turned.0 + turn.0, self.turned.1 + turn.1);
        Ok(())
    }
}

impl Context {
    pub fn aim_down(&self, degrees: f64, duration: Duration) -> Outcome {
        glide_by(self, 0, Turn::from_settings().units(degrees), duration)
    }
}

pub fn focal(height: u32) -> f64 {
    f64::from(height) / 2.0 / HALF_VIEW_DEGREES.to_radians().tan()
}

fn newest_settings() -> Option<String> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Roblox");
    let newest = fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix(SETTINGS_PREFIX)?.strip_suffix(".xml"))
                .is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
        .max_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok())?;
    fs::read_to_string(newest.path()).ok()
}

fn sensitivity(settings: &str) -> Option<f64> {
    let (_, after) = settings.split_once(SENSITIVITY_TAG)?;
    let (value, _) = after.split_once('<')?;
    let value: f64 = value.trim().parse().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sensitivity_comes_from_the_settings_file() {
        let setting = |value: &str| {
            sensitivity(&format!(
                "<Item><float name=\"MouseSensitivity\">{value}</float>\
                 <Vector2 name=\"MouseSensitivityFirstPerson\"><X>2</X></Vector2></Item>"
            ))
        };
        assert_eq!(setting("0.300000012"), Some(0.300_000_012));
        assert_eq!(setting("3"), Some(3.0));
        for broken in ["", "0", "-1", "NaN", "inf", "fast"] {
            assert_eq!(setting(broken), None, "{broken}");
        }
        assert_eq!(sensitivity("<Item></Item>"), None);
    }

    #[test]
    fn an_inverted_camera_only_turns_the_tilt_around() {
        let usual = Turn::at_sensitivity(0.3);
        let inverted = Turn {
            is_inverted: true,
            ..usual
        };
        assert_eq!(inverted.units(9.25), usual.units(9.25));
        assert_eq!(inverted.tilt_units(9.25), -usual.tilt_units(9.25));
    }

    #[test]
    fn the_plot_tilts_from_one_end_to_the_other_with_the_measured_movement() {
        let units = Turn::at_sensitivity(0.3).tilt_units(160.0);
        assert!((1325..=1445).contains(&units), "{units}");
    }

    #[test]
    fn higher_sensitivity_turns_the_same_angle_with_fewer_units() {
        assert_eq!(Turn::at_sensitivity(0.3).units(9.25), 140);
        assert_eq!(Turn::at_sensitivity(1.0).units(9.25), 42);
        assert_eq!(Turn::at_sensitivity(3.0).units(9.25), 14);
    }
}
