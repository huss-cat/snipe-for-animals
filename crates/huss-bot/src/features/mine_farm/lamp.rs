use crate::actions::walk::Place;
use std::f64::consts::TAU;
use wda_core::Image;
use wda_core::shape::{Connect, Mask, find_shapes};

const ROWS: usize = 252;
// In rows.
const SMALLEST: f64 = 6.0;
const LARGEST: f64 = 14.0;
const ROUND: std::ops::Range<f64> = 0.7..1.45;
const FILLED: f64 = 0.78;
const RING_LOOKS: u32 = 24;
const RING_WIDE: u32 = 5;
// The statue leans over a part of the ring.
const RING_SHOWS: f64 = 0.28;

fn is_lit([blue, green, red, _]: [u8; 4]) -> bool {
    let [blue, green, red] = [blue, green, red].map(i32::from);
    blue > 185 && green > 165 && blue - red > 45 && green - red > 30
}

fn is_ring([blue, green, red, _]: [u8; 4]) -> bool {
    let [blue, green, red] = [blue, green, red].map(i32::from);
    red > 105 && red - blue > 45 && red - green > 12
}

// The lights are bright discs with an orange ring. The model misses some of them in the dark.
pub fn lamps(frame: &Image) -> Vec<Place> {
    let step = f64::from(frame.height) / ROWS as f64;
    let wide = (f64::from(frame.width) / step) as usize;
    let pixel = |x: f64, y: f64| {
        let is_inside = x >= 0.0 && y >= 0.0 && x < wide as f64 && y < ROWS as f64;
        is_inside.then(|| {
            let along = |at: f64, end: u32| ((at * step) as u32).min(end - 1);
            frame.pixel(along(x, frame.width), along(y, frame.height))
        })
    };
    let looks = Image {
        width: wide as u32,
        height: ROWS as u32,
        data: (0..wide * ROWS)
            .filter_map(|at| pixel((at % wide) as f64 + 0.5, (at / wide) as f64 + 0.5))
            .flatten()
            .collect(),
    };
    let mut lamps = Vec::new();
    for spot in find_shapes(&Mask::of(&looks, is_lit), Connect::Sides) {
        let [left, top, right, bottom] = [
            spot.bounds.x,
            spot.bounds.y,
            spot.bounds.right(),
            spot.bounds.bottom(),
        ]
        .map(f64::from);
        let (across, down) = (right - left, bottom - top);
        let is_disc = (SMALLEST..LARGEST).contains(&across)
            && (SMALLEST..LARGEST).contains(&down)
            && ROUND.contains(&(across / down))
            && spot.pixels().count() as f64 > FILLED * TAU / 8.0 * across * down;
        if !is_disc {
            continue;
        }
        let (x, y) = (f64::midpoint(left, right), f64::midpoint(top, bottom));
        let has_ring = |number: &u32| {
            let turn = TAU * f64::from(*number) / f64::from(RING_LOOKS);
            (1..=RING_WIDE).any(|out| {
                let far = (across + down) / 4.0 + f64::from(out) / 2.0;
                pixel(x + far * turn.cos(), y + far * turn.sin()).is_some_and(is_ring)
            })
        };
        let ring = (0..RING_LOOKS).filter(has_ring).count();
        if ring as f64 >= RING_SHOWS * f64::from(RING_LOOKS) {
            let rows = ROWS as f64;
            lamps.push(((x - wide as f64 / 2.0) / rows, y / rows - 0.5));
        }
    }
    lamps
}
