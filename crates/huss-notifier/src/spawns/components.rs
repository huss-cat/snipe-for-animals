#[derive(Clone, Copy)]
pub struct Run {
    pub row: usize,
    pub start: usize,
    pub end: usize,
}

pub struct Component {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    pub runs: Vec<Run>,
}

pub fn components(lit: &[bool], width: usize) -> Vec<Component> {
    let runs = runs(lit, width);
    let mut parents: Vec<usize> = (0..runs.len()).collect();
    let mut above = 0;
    for (index, run) in runs.iter().enumerate() {
        let touches = |other: &Run| other.row + 1 == run.row && other.start < run.end;
        while runs[above].row + 1 < run.row
            || (runs[above].row + 1 == run.row && runs[above].end <= run.start)
        {
            above += 1;
        }
        for other in (above..index).take_while(|&other| touches(&runs[other])) {
            let (one, two) = (root(&mut parents, other), root(&mut parents, index));
            parents[one] = two;
        }
    }
    let mut slots: Vec<Option<usize>> = vec![None; runs.len()];
    let mut grouped: Vec<Vec<Run>> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let root = root(&mut parents, index);
        let slot = *slots[root].get_or_insert_with(|| {
            grouped.push(Vec::new());
            grouped.len() - 1
        });
        grouped[slot].push(*run);
    }
    grouped.into_iter().map(Component::of).collect()
}

pub fn ink(lit: &[bool], width: usize) -> Component {
    Component::of(runs(lit, width))
}

fn runs(lit: &[bool], width: usize) -> Vec<Run> {
    let mut runs = Vec::new();
    for (row, line) in lit.chunks_exact(width).enumerate() {
        let mut column = 0;
        while column < width {
            let start = column;
            while column < width && line[column] {
                column += 1;
            }
            if column > start {
                runs.push(Run {
                    row,
                    start,
                    end: column,
                });
            }
            column += 1;
        }
    }
    runs
}

fn root(parents: &mut [usize], mut at: usize) -> usize {
    while parents[at] != at {
        parents[at] = parents[parents[at]];
        at = parents[at];
    }
    at
}

impl Component {
    fn of(runs: Vec<Run>) -> Self {
        let left = runs.iter().map(|run| run.start).min().unwrap_or(0);
        let right = runs.iter().map(|run| run.end).max().unwrap_or(0);
        let top = runs.first().map_or(0, |run| run.row);
        let bottom = runs.last().map_or(0, |run| run.row);
        Self {
            left,
            top,
            width: right - left,
            height: bottom + 1 - top,
            runs,
        }
    }
}
