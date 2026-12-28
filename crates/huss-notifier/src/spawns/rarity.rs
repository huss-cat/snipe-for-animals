use super::typos::typos;
use crate::game::RARITIES;
use std::sync::LazyLock;

const MAX_TYPOS: usize = 1;
const MIN_MARGIN: usize = 2;
const GLOBAL: [&str; 2] = ["Ascended", "Infinite"];
const VOWELS: [char; 5] = ['A', 'E', 'I', 'O', 'U'];

static KNOWN: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut known: Vec<String> = RARITIES
        .iter()
        .map(|rarity| rarity.to_uppercase())
        .chain(GLOBAL.iter().map(|rarity| rarity.to_uppercase()))
        .collect();
    known.sort();
    known.dedup();
    known
});

pub fn certain(article: &str, read: &str) -> Option<&'static str> {
    let read = read.to_uppercase();
    let mut by_typos: Vec<(usize, &String)> = KNOWN
        .iter()
        .map(|rarity| (typos(&read, rarity), rarity))
        .collect();
    by_typos.sort();
    let [(fewest, closest), (next_fewest, _), ..] = by_typos[..] else {
        return None;
    };
    let expected_article = if closest.starts_with(VOWELS) {
        "An"
    } else {
        "A"
    };
    let certain = fewest <= MAX_TYPOS
        && next_fewest >= fewest + MIN_MARGIN
        && typos(article, expected_article) <= MAX_TYPOS;
    certain.then_some(closest.as_str())
}

pub fn global(certain: &str) -> Option<&'static str> {
    GLOBAL
        .into_iter()
        .find(|rarity| rarity.to_uppercase() == certain)
}
