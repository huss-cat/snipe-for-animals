use super::chain::{Ink, Letter, chain};
use super::font::{FONT, Outline};
use super::matches::{Match, matches};
use super::shapes::Shape;

const SEED_LIKENESS: f32 = 0.75;
const SEED_HEIGHT: f32 = 0.4;
const SAME_SIZE: f32 = 0.03;
const SAME_BASELINE: f32 = 1.0;
const FIT_SLACK: f32 = 1.6;
const FIT_SLACK_PER_EM: f32 = 0.05;
const LETTER_HEIGHT: f32 = 0.35;
const LETTER_TOP: f32 = 0.75;
const MARK_HEIGHT: f32 = 0.12;
const MIN_LETTERS: usize = 5;
const MAX_LINES: usize = 6;

#[derive(Clone)]
pub struct Line {
    pub size: f32,
    pub baseline: f32,
    pub letters: Vec<Letter>,
}

pub fn lines(shapes: &[Shape]) -> Vec<Line> {
    let matches = matches(shapes);
    let mut taken = vec![false; shapes.len()];
    let mut lines = Vec::new();
    while lines.len() < MAX_LINES {
        let Some((line, members)) = likeliest_line(shapes, &matches, &taken) else {
            break;
        };
        if line.letters.len() < MIN_LETTERS {
            break;
        }
        for shape in members {
            taken[shape] = true;
        }
        lines.push(line);
    }
    lines.sort_by(|one, other| one.baseline.total_cmp(&other.baseline));
    lines
}

fn likeliest_line(
    shapes: &[Shape],
    matches: &[Match],
    taken: &[bool],
) -> Option<(Line, Vec<usize>)> {
    let mut likeliest: Option<(f32, Line, Vec<usize>)> = None;
    for seed in seeds(matches, taken) {
        let mut members: Vec<&Match> = matches
            .iter()
            .filter(|found| !taken[found.shape] && belongs(shapes, found, seed))
            .collect();
        members.sort_by(|one, other| one.pen.total_cmp(&other.pen));
        let letter_middles: Vec<f32> = members
            .iter()
            .filter(|found| found.template.outline.height >= LETTER_HEIGHT)
            .map(|found| middle(found.pen, &found.template.outline, seed.size))
            .collect();
        let shape_middles = ink_in_line(shapes, taken, seed);
        let ink = Ink {
            letter_middles: &letter_middles,
            shape_middles: &shape_middles,
        };
        let (score, letters) = chain(&members, &ink, seed.size);
        if likeliest.as_ref().is_none_or(|best| score > best.0) {
            let line = Line {
                size: measured_size(&letters, seed.size),
                baseline: seed.baseline,
                letters,
            };
            let shapes = members.iter().map(|found| found.shape).collect();
            likeliest = Some((score, line, shapes));
        }
    }
    likeliest.map(|(_, line, members)| (line, members))
}

fn seeds<'a>(matches: &'a [Match], taken: &[bool]) -> Vec<&'a Match> {
    let mut candidates: Vec<&Match> = matches
        .iter()
        .filter(|seed| {
            !taken[seed.shape]
                && seed.likeness >= SEED_LIKENESS
                && seed.template.outline.height >= SEED_HEIGHT
        })
        .collect();
    candidates.sort_by(|one, other| other.likeness.total_cmp(&one.likeness));
    let mut seeds: Vec<&Match> = Vec::new();
    for candidate in candidates {
        let alike = |seed: &&Match| {
            (candidate.size - seed.size).abs() <= SAME_SIZE * seed.size
                && (candidate.baseline - seed.baseline).abs() <= SAME_BASELINE
        };
        if !seeds.iter().any(alike) {
            seeds.push(candidate);
        }
    }
    seeds
}

fn belongs(shapes: &[Shape], found: &Match, seed: &Match) -> bool {
    let sits = |shape: &Shape, outline: &Outline| {
        let error = (shape.left - (found.pen + outline.left * seed.size))
            .abs()
            .max((shape.top - (seed.baseline + outline.top * seed.size)).abs())
            .max((shape.width - outline.width * seed.size).abs())
            .max((shape.height - outline.height * seed.size).abs());
        error <= FIT_SLACK.max(FIT_SLACK_PER_EM * seed.size)
    };
    sits(&shapes[found.shape], &found.template.outline)
        && found
            .template
            .marks
            .iter()
            .all(|mark| shapes.iter().any(|shape| sits(shape, mark)))
}

fn middle(pen: f32, outline: &Outline, size: f32) -> f32 {
    pen + (outline.left + outline.width / 2.0) * size
}

fn ink_in_line(shapes: &[Shape], taken: &[bool], seed: &Match) -> Vec<f32> {
    let (top, bottom) = (seed.baseline - LETTER_TOP * seed.size, seed.baseline);
    shapes
        .iter()
        .enumerate()
        .filter(|&(index, shape)| {
            !taken[index]
                && shape.height >= MARK_HEIGHT * seed.size
                && shape.top < bottom
                && shape.top + shape.height > top
        })
        .map(|(_, shape)| shape.left + shape.width / 2.0)
        .collect()
}

fn measured_size(letters: &[Letter], seed_size: f32) -> f32 {
    let (Some(first), Some(last)) = (letters.first(), letters.last()) else {
        return seed_size;
    };
    let spaces = letters.iter().filter(|letter| letter.starts_word).count();
    let expected: f32 = letters[..letters.len() - 1]
        .iter()
        .map(|letter| letter.advance)
        .sum::<f32>()
        + spaces as f32 * FONT.space * seed_size;
    if expected <= 0.0 {
        return seed_size;
    }
    seed_size * (last.pen - first.pen) / expected
}
