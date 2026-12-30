use super::map::{CRYSTALS, HIGH_CRYSTALS, LIGHTS, PRESS_MIDDLE, Spot, TILE, apart};
use crate::actions::walk::Place;

// In window heights, for the 70 degrees that Roblox shows from top to bottom.
const FOCAL: f64 = 0.714;
// All the way down, the camera still looks 10 degrees ahead.
const TILT: f64 = 10.0;
// The camera is about 14 tiles above the floor. The ceiling pushes it down by a bit.
const HIGH: f64 = 14.1 * TILE;
// The camera looks this way when nobody turned it, in degrees.
const USUAL_YAW: f64 = -8.0;

// On the floor as the camera sees it: to the right and up, in heights of the camera.
fn on_floor(place: Place) -> (f64, f64) {
    let (sine, cosine) = TILT.to_radians().sin_cos();
    let deep = sine * place.1 + cosine * FOCAL;
    let down = (cosine * place.1 - sine * FOCAL) / deep + TILT.to_radians().tan();
    (place.0 / deep, -down)
}

fn in_picture((right, up): (f64, f64)) -> Place {
    let (sine, cosine) = TILT.to_radians().sin_cos();
    let down = -up - TILT.to_radians().tan();
    let y = FOCAL * (sine + down * cosine) / (cosine - down * sine);
    (right * (sine * y + cosine * FOCAL), y)
}

// Where the character stands, and which way of the table is up in the picture.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub at: Spot,
    pub yaw: f64,
    pub high: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Crystal,
    Light,
    Press,
}

impl Kind {
    pub fn known(self) -> impl Iterator<Item = Spot> {
        let (some, more): (&[Spot], &[Spot]) = match self {
            Self::Crystal => (&CRYSTALS, &HIGH_CRYSTALS),
            Self::Light => (&LIGHTS, &[]),
            Self::Press => (&[PRESS_MIDDLE], &[]),
        };
        some.iter().chain(more).copied()
    }

    pub fn nearest(self, to: Spot) -> Option<(f64, Spot)> {
        self.known()
            .map(|spot| (apart(spot, to), spot))
            .min_by(|one, other| one.0.total_cmp(&other.0))
    }
}

impl Pose {
    pub fn level(at: Spot, yaw: f64) -> Self {
        Self {
            at,
            yaw,
            high: HIGH,
        }
    }

    pub fn usual() -> Self {
        Self::level((0.0, 0.0), USUAL_YAW.to_radians())
    }

    // How far the camera has to turn to the right for the view the model knows.
    pub fn off_usual(&self) -> f64 {
        let off = USUAL_YAW.to_radians() - self.yaw;
        off.sin().atan2(off.cos()).to_degrees()
    }

    #[cfg(test)]
    pub fn new(at: Spot, yaw: f64, share: f64) -> Self {
        Self {
            at,
            yaw,
            high: HIGH * share,
        }
    }

    pub fn spot(&self, place: Place) -> Spot {
        self.moved_by(on_floor(place))
    }

    fn moved_by(&self, (right, up): (f64, f64)) -> Spot {
        let (sine, cosine) = self.yaw.sin_cos();
        (
            self.at.0 + self.high * (right * cosine + up * sine),
            self.at.1 + self.high * (up * cosine - right * sine),
        )
    }

    pub fn place(&self, spot: Spot) -> Place {
        let (sine, cosine) = self.yaw.sin_cos();
        let (across, up) = (
            (spot.0 - self.at.0) / self.high,
            (spot.1 - self.at.1) / self.high,
        );
        in_picture((across * cosine - up * sine, across * sine + up * cosine))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_picture_goes_to_the_floor_and_back() {
        let pose = Pose::new((0.4, 0.9), 0.7, 0.95);
        for place in [(0.0, 0.0), (0.6, -0.4), (-0.5, 0.35)] {
            let back = pose.place(pose.spot(place));
            assert!(
                (back.0 - place.0).hypot(back.1 - place.1) < 1e-9,
                "{place:?}"
            );
        }
        assert!(apart(pose.spot((0.0, 0.0)), pose.at) < 1e-9);
    }
}
