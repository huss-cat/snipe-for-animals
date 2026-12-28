use super::font::FONT;
use super::matches::Match;

const PEN_SLACK: f32 = 1.5;
const PEN_SLACK_PER_EM: f32 = 0.06;
const NARROWEST_UNREAD: f32 = 0.35;
const WIDEST_UNREAD: f32 = 1.0;
const CLEAR_LIKENESS: f32 = 0.82;
pub const UNREAD: char = '?';
const UNREAD_TEXT: &str = "?";

#[derive(Clone)]
pub struct Letter {
    pub text: &'static str,
    pub pen: f32,
    pub advance: f32,
    pub likeness: f32,
    pub rival_likeness: f32,
    pub starts_word: bool,
}

impl Letter {
    pub fn is_clear(&self) -> bool {
        self.likeness >= CLEAR_LIKENESS && self.likeness > self.rival_likeness
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Gap {
    None,
    Space,
    Unread,
}

struct Link {
    score: f32,
    previous: Option<usize>,
    gap: Gap,
}

pub struct Ink<'a> {
    pub letter_middles: &'a [f32],
    pub shape_middles: &'a [f32],
}

pub fn chain(members: &[&Match], ink: &Ink, size: f32) -> (f32, Vec<Letter>) {
    let links = links(members, ink, size);
    let Some(last) =
        (0..links.len()).max_by(|&one, &other| links[one].score.total_cmp(&links[other].score))
    else {
        return (0.0, Vec::new());
    };
    let mut path = Vec::new();
    let mut at = Some(last);
    while let Some(index) = at {
        path.push(index);
        at = links[index].previous;
    }
    path.reverse();
    let mut letters = Vec::new();
    for position in 0..path.len() {
        let gap = links[path[position]].gap;
        let mut letter = letter(members, &path[position..], size);
        if gap == Gap::Unread {
            let end = letters
                .last()
                .map_or(letter.pen, |earlier: &Letter| earlier.pen + earlier.advance);
            letters.push(unread(end, letter.pen));
        }
        letter.starts_word = gap == Gap::Space;
        letters.push(letter);
    }
    (links[last].score, letters)
}

fn links(members: &[&Match], ink: &Ink, size: f32) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::with_capacity(members.len());
    for (index, found) in members.iter().enumerate() {
        let mut best_link = Link {
            score: found.likeness,
            previous: None,
            gap: Gap::None,
        };
        for (before, earlier) in members[..index].iter().enumerate() {
            let Some(gap) = gap(earlier, found, ink, size) else {
                continue;
            };
            let score = links[before].score + found.likeness;
            if score > best_link.score {
                best_link = Link {
                    score,
                    previous: Some(before),
                    gap,
                };
            }
        }
        links.push(best_link);
    }
    links
}

fn gap(earlier: &Match, found: &Match, ink: &Ink, size: f32) -> Option<Gap> {
    let slack = PEN_SLACK.max(PEN_SLACK_PER_EM * size);
    let space = FONT.space * size;
    let end = earlier.pen + earlier.template.advance * size;
    let gap = found.pen - end;
    let inked = |middles: &[f32]| {
        middles
            .iter()
            .any(|&middle| middle > end && middle < found.pen)
    };
    if gap.abs() <= slack {
        Some(Gap::None)
    } else if (gap - space).abs() <= slack {
        (!inked(ink.letter_middles)).then_some(Gap::Space)
    } else if gap >= NARROWEST_UNREAD * size && gap <= WIDEST_UNREAD * size {
        inked(ink.shape_middles).then_some(Gap::Unread)
    } else {
        None
    }
}

fn letter(members: &[&Match], path_from_here: &[usize], size: f32) -> Letter {
    let found = members[path_from_here[0]];
    let read_from_here: String = path_from_here
        .iter()
        .map(|&index| members[index].template.text.as_str())
        .collect();
    let slack = PEN_SLACK.max(PEN_SLACK_PER_EM * size);
    let rival_likeness = members
        .iter()
        .filter(|other| {
            (other.pen - found.pen).abs() <= slack
                && !read_from_here.starts_with(other.template.text.as_str())
        })
        .map(|other| other.likeness)
        .fold(0.0, f32::max);
    Letter {
        text: &found.template.text,
        pen: found.pen,
        advance: found.template.advance * size,
        likeness: found.likeness,
        rival_likeness,
        starts_word: false,
    }
}

fn unread(start: f32, end: f32) -> Letter {
    Letter {
        text: UNREAD_TEXT,
        pen: start,
        advance: end - start,
        likeness: 0.0,
        rival_likeness: 0.0,
        starts_word: false,
    }
}

pub fn fills_a_space(letters: &[Letter], index: usize, size: f32) -> bool {
    let slack = PEN_SLACK.max(PEN_SLACK_PER_EM * size);
    let joined_after = letters.get(index + 1).is_some_and(|next| !next.starts_word);
    let letter = &letters[index];
    index > 0
        && !letter.starts_word
        && joined_after
        && (letter.advance - FONT.space * size).abs() <= slack
}
