use super::chain::UNREAD;
use super::sentence::Read;

pub fn agreed(readings: &[&[Read]]) -> String {
    let likeness = |reading: &&[Read]| reading.iter().map(|read| read.likeness).sum();
    let Some(length) = best(
        readings
            .iter()
            .map(|reading| (reading.len(), likeness(reading))),
    ) else {
        return String::new();
    };
    let same_length: Vec<&[Read]> = readings
        .iter()
        .copied()
        .filter(|reading| reading.len() == length)
        .collect();
    (0..length)
        .filter_map(|position| {
            let votes = same_length.iter().map(|reading| reading[position]);
            best(votes.map(|read| (read.character, read.likeness)))
        })
        .filter(|&character| character != UNREAD)
        .collect()
}

fn best<Choice: PartialEq>(votes: impl Iterator<Item = (Choice, f32)>) -> Option<Choice> {
    let mut totals: Vec<(Choice, f32)> = Vec::new();
    for (choice, weight) in votes {
        match totals.iter_mut().find(|(counted, _)| *counted == choice) {
            Some((_, total)) => *total += weight,
            None => totals.push((choice, weight)),
        }
    }
    totals
        .into_iter()
        .max_by(|one, other| one.1.total_cmp(&other.1))
        .map(|(choice, _)| choice)
}
