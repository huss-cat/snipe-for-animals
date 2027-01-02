use super::lamp::lamps;
use super::miner::Crystal;
use crate::actions::walk::Place;
use crate::model::Model;
use wda_core::{Image, Result};

const MODEL: &[u8] = include_bytes!("../../../model/coin-farm.onnx");
const WIDTH: u32 = 1024;
const TALL: u32 = 640;
const KINDS: usize = 3;
const CRYSTAL: usize = 0;
const LIGHT: usize = 1;
const PRESS: usize = 2;
const SURE: f32 = 0.5;
const SAME_LIGHT: f64 = 0.06;

#[derive(Debug, Clone, Default)]
pub struct View {
    pub crystals: Vec<Crystal>,
    pub lights: Vec<Place>,
    pub press: Option<Place>,
}

impl View {
    pub fn count(&self) -> usize {
        self.crystals.len() + self.lights.len() + usize::from(self.press.is_some())
    }

    // The things keep their size once the camera is as far away as it goes.
    pub fn usual_size(&self) -> f64 {
        let mut sizes: Vec<f64> = self.crystals.iter().map(|one| one.size).collect();
        sizes.sort_by(f64::total_cmp);
        sizes.get(sizes.len() / 2).copied().unwrap_or(0.0)
    }
}

pub struct Eye {
    model: Model,
}

impl Eye {
    pub fn load() -> Result<Self> {
        Ok(Self {
            model: Model::load(MODEL, WIDTH, TALL)?,
        })
    }

    pub fn look(&self, frame: &Image) -> Result<View> {
        let mut view = View::default();
        for one in self.model.find_in_window(frame, KINDS, |_| SURE)? {
            match one.kind {
                CRYSTAL => view.crystals.push(Crystal {
                    middle: one.middle,
                    size: one.size.0.max(one.size.1),
                }),
                LIGHT => view.lights.push(one.middle),
                PRESS => {
                    view.press.get_or_insert(one.middle);
                }
                _ => {}
            }
        }
        for lamp in lamps(frame)? {
            let is_same = |&(x, y): &Place| (x - lamp.0).hypot(y - lamp.1) < SAME_LIGHT;
            if !view.lights.iter().any(is_same) {
                view.lights.push(lamp);
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huss_fixtures::at_sizes;

    #[test]
    fn it_sees_the_lights_and_the_press_from_above() {
        let eye = Eye::load().expect("a model");
        for frame in at_sizes("mine-above.jpg") {
            let view = eye.look(&frame).expect("a view");
            assert!(view.lights.len() >= 2, "{view:?} at {}", frame.width);
            assert!(!view.crystals.is_empty(), "{view:?} at {}", frame.width);
            assert!(view.press.is_some(), "{view:?} at {}", frame.width);
        }
    }

    // Nothing else is in sight in that corner, so without them it doesn't know where it is.
    #[test]
    fn it_sees_the_lights_in_the_dark_corner() {
        let eye = Eye::load().expect("a model");
        for frame in at_sizes("mine-dark.jpg") {
            let view = eye.look(&frame).expect("a view");
            for lit in [(0.31, -0.445), (0.615, 0.264)] {
                let is_seen = |&(x, y): &Place| (x - lit.0).hypot(y - lit.1) < 0.02;
                let count = view.lights.iter().filter(|place| is_seen(place)).count();
                assert_eq!(count, 1, "{lit:?} in {view:?} at {}", frame.width);
            }
            assert!(view.lights.len() <= 3, "{view:?} at {}", frame.width);
        }
    }
}
