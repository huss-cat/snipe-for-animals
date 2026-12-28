use super::chain::{Letter, fills_a_space};
use super::line::Line;
use super::rarity;
use super::typos::typos;
use std::ops::RangeInclusive;

const MIDDLE_SLACK_PER_EM: f32 = 0.15;
const SIZE_SLACK: f32 = 0.06;
const LINE_SPACING: RangeInclusive<f32> = 1.0..=1.7;
const SPAWNING_IN: &str = "is spawning in";
const SPAWNING_IN_TYPOS: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub rarity: &'static str,
    pub animal: Vec<Read>,
    pub zone: Vec<Read>,
    pub clear: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    pub character: char,
    pub likeness: f32,
}

pub fn read(lines: &[Line], width: f32) -> Option<Sentence> {
    let centered: Vec<Line> = lines
        .iter()
        .filter_map(|line| centered_part(line, width / 2.0))
        .collect();
    (0..centered.len()).find_map(|first| {
        let paragraph = paragraph_from(&centered[first..]);
        (1..=paragraph.len())
            .rev()
            .find_map(|count| parse(&paragraph[..count]))
    })
}

fn paragraph_from(lines: &[Line]) -> Vec<Line> {
    let mut paragraph = vec![lines[0].clone()];
    for line in &lines[1..] {
        if paragraph
            .last()
            .is_some_and(|last| one_paragraph(last, line))
        {
            paragraph.push(line.clone());
        }
    }
    paragraph
}

fn centered_part(line: &Line, middle: f32) -> Option<Line> {
    let letters = &line.letters;
    let slack = MIDDLE_SLACK_PER_EM * line.size;
    let spans =
        (0..letters.len()).flat_map(|first| (first..letters.len()).map(move |last| (first, last)));
    let (first, last) = spans
        .filter(|&(first, last)| {
            let end = letters[last].pen + letters[last].advance;
            (letters[first].pen.midpoint(end) - middle).abs() <= slack
        })
        .max_by_key(|&(first, last)| last - first)?;
    Some(Line {
        letters: letters[first..=last].to_vec(),
        ..*line
    })
}

fn one_paragraph(upper: &Line, lower: &Line) -> bool {
    let size = upper.size.midpoint(lower.size);
    (upper.size - lower.size).abs() <= SIZE_SLACK * size
        && LINE_SPACING.contains(&((lower.baseline - upper.baseline) / size))
}

fn parse(paragraph: &[Line]) -> Option<Sentence> {
    // A fragment of text behind the pop-up can fill a word gap exactly as a narrow letter would,
    // so when the sentence does not read, each such letter is tried as a gap instead.
    let maybe_strays = paragraph.iter().enumerate().flat_map(|(row, line)| {
        (0..line.letters.len())
            .filter(|&index| fills_a_space(&line.letters, index, line.size))
            .map(move |index| (row, index))
    });
    std::iter::once(None)
        .chain(maybe_strays.map(Some))
        .find_map(|stray| {
            let (words, guessed) = words(paragraph, stray);
            sentence(&words, !guessed)
        })
}

fn sentence(words: &[Vec<&Letter>], as_seen: bool) -> Option<Sentence> {
    let mut words = words.to_vec();
    let exclaimed = words.last()?.last()?.text == "!";
    if exclaimed {
        words.last_mut()?.pop();
    }
    let (spawning_in, typos_in_it) = spawning_in(&words)?;
    let rarity = rarity::certain(&text(&words[0]), &text(&words[1]))?;
    let animal = reads(&words[2..spawning_in]);
    let zone = reads(&words[spawning_in + 3..]);
    if animal.iter().chain(&zone).any(|read| read.character == '!') {
        return None;
    }
    let letters_clear = words.iter().flatten().all(|letter| letter.is_clear());
    Some(Sentence {
        rarity,
        animal,
        zone,
        clear: as_seen && exclaimed && typos_in_it == 0 && letters_clear,
    })
}

fn spawning_in(words: &[Vec<&Letter>]) -> Option<(usize, usize)> {
    let (start, typos_in_it) = (3..words.len().saturating_sub(3))
        .map(|start| {
            let read: Vec<String> = words[start..start + 3]
                .iter()
                .map(|word| text(word))
                .collect();
            (start, typos(&read.join(" "), SPAWNING_IN))
        })
        .min_by_key(|&(_, typos_in_it)| typos_in_it)?;
    (typos_in_it <= SPAWNING_IN_TYPOS).then_some((start, typos_in_it))
}

fn text(word: &[&Letter]) -> String {
    word.iter().map(|letter| letter.text).collect()
}

fn words(paragraph: &[Line], stray: Option<(usize, usize)>) -> (Vec<Vec<&Letter>>, bool) {
    let mut words: Vec<Vec<&Letter>> = Vec::new();
    let mut guessed = stray.is_some();
    for (row, line) in paragraph.iter().enumerate() {
        let mut word_starts = true;
        for (index, letter) in line.letters.iter().enumerate() {
            let before_capital = line
                .letters
                .get(index + 1)
                .is_some_and(|next| next.text.starts_with(char::is_uppercase));
            let gap_before_word = before_capital && fills_a_space(&line.letters, index, line.size);
            if stray == Some((row, index)) || gap_before_word {
                guessed = true;
                word_starts = true;
                continue;
            }
            match words.last_mut() {
                Some(word) if !word_starts && !letter.starts_word => word.push(letter),
                _ => words.push(vec![letter]),
            }
            word_starts = false;
        }
    }
    (words, guessed)
}

fn reads(words: &[Vec<&Letter>]) -> Vec<Read> {
    let mut reads = Vec::new();
    for word in words {
        if !reads.is_empty() {
            reads.push(Read {
                character: ' ',
                likeness: 1.0,
            });
        }
        for letter in word {
            reads.extend(letter.text.chars().map(|character| Read {
                character,
                likeness: letter.likeness,
            }));
        }
    }
    reads
}
