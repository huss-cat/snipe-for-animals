use super::font::{FONT, Template};
use super::shapes::Shape;

const SMALLEST_LETTER: f32 = 5.0;
const MIN_LIKENESS: f32 = 0.62;
const LIKELIEST_PER_SHAPE: usize = 14;
const ASPECT_SLACK: f32 = 2.5;
const ASPECT_SLACK_SHARE: f32 = 0.06;

pub struct Match {
    pub shape: usize,
    pub template: &'static Template,
    pub likeness: f32,
    pub size: f32,
    pub baseline: f32,
    pub pen: f32,
}

pub fn matches(shapes: &[Shape]) -> Vec<Match> {
    let mut matches = Vec::new();
    for (index, shape) in shapes.iter().enumerate() {
        if shape.height < SMALLEST_LETTER {
            continue;
        }
        let (narrowest, widest) = aspects(shape);
        let templates = &FONT.templates;
        let first = templates.partition_point(|template| template.aspect() < narrowest);
        let last = templates.partition_point(|template| template.aspect() <= widest);
        let mut likely: Vec<Match> = templates[first..last]
            .iter()
            .filter_map(|template| match_of(index, shape, template))
            .collect();
        likely.sort_by(|one, other| other.likeness.total_cmp(&one.likeness));
        likely.truncate(LIKELIEST_PER_SHAPE);
        matches.extend(likely);
    }
    matches
}

fn aspects(shape: &Shape) -> (f32, f32) {
    let slack = |length: f32| ASPECT_SLACK.max(ASPECT_SLACK_SHARE * length);
    let (width, height) = (shape.width, shape.height);
    let narrowest = (width - slack(width)) / (height + slack(height));
    let widest = if height > slack(height) {
        (width + slack(width)) / (height - slack(height))
    } else {
        f32::INFINITY
    };
    (narrowest, widest)
}

fn match_of(index: usize, shape: &Shape, template: &'static Template) -> Option<Match> {
    let likeness = shape.grid.likeness_over(&template.grid, MIN_LIKENESS)?;
    let outline = &template.outline;
    let size = (shape.width + shape.height) / (outline.width + outline.height);
    Some(Match {
        shape: index,
        template,
        likeness,
        size,
        baseline: shape.top + shape.height - (outline.top + outline.height) * size,
        pen: shape.left - outline.left * size,
    })
}
