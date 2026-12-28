use super::typos::typos;
use crate::animals::ANIMALS;
use crate::game::AREAS;

const LETTERS_PER_TYPO: usize = 4;

pub fn zone(read: &str) -> String {
    only_close(read, AREAS)
}

pub fn animal(rarity: &str, read: &str) -> String {
    let same_rarity = ANIMALS
        .iter()
        .filter(|animal| animal.rarity.eq_ignore_ascii_case(rarity))
        .map(|animal| animal.name);
    only_close(read, same_rarity)
}

fn only_close(read: &str, names: impl IntoIterator<Item = &'static str>) -> String {
    let allowed = read.chars().count().div_ceil(LETTERS_PER_TYPO);
    let mut close = names
        .into_iter()
        .filter(|name| typos(&read.to_lowercase(), &name.to_lowercase()) <= allowed);
    match (close.next(), close.next()) {
        (Some(name), None) => name.to_owned(),
        _ => read.to_owned(),
    }
}
