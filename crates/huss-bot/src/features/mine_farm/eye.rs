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
        Ok(view)
    }
}
