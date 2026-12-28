mod chain;
mod components;
mod font;
mod grid;
mod line;
mod matches;
mod names;
mod rarity;
mod sentence;
mod shapes;
#[cfg(test)]
mod tests;
mod typos;
mod vote;
mod watch;

use sentence::Sentence;
use shapes::Band;
use wda_core::Image;

pub use typos::typos;
pub use watch::Watch;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Spawn {
    pub rarity: String,
    pub animal: String,
    pub zone: String,
}

pub struct Sighting {
    pub spawn: Spawn,
    pub picture: Option<Image>,
}

fn read(frame: &Image) -> Option<Sentence> {
    let band = Band::of(frame);
    sentence::read(&line::lines(&band.shapes()), band.width as f32)
}
