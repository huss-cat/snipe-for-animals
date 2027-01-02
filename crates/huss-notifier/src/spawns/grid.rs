use wda_core::shape::Shape;

const CELLS: usize = 16;
const CELLS_PER_BLOCK: usize = 4;
const BLOCKS: usize = CELLS / CELLS_PER_BLOCK;

pub struct Grid {
    cells: [f32; CELLS * CELLS],
    blocks: [f32; BLOCKS * BLOCKS],
}

impl Grid {
    pub fn of(shape: &Shape) -> Self {
        let [left, top, width, height] = [
            shape.bounds.x,
            shape.bounds.y,
            shape.bounds.width,
            shape.bounds.height,
        ]
        .map(|side| side as usize);
        let columns = cell_overlaps(width);
        let rows = cell_overlaps(height);
        let mut cells = [0.0; CELLS * CELLS];
        for run in &shape.runs {
            for &(cell_row, row_share) in &rows[run.y as usize - top] {
                for column in run.start..run.end {
                    for &(cell_column, column_share) in &columns[column as usize - left] {
                        cells[cell_row * CELLS + cell_column] += row_share * column_share;
                    }
                }
            }
        }
        let mut blocks = [0.0; BLOCKS * BLOCKS];
        for (index, value) in cells.iter().enumerate() {
            let (row, column) = (index / CELLS, index % CELLS);
            blocks[row / CELLS_PER_BLOCK * BLOCKS + column / CELLS_PER_BLOCK] += value;
        }
        Self { cells, blocks }
    }

    pub fn likeness_over(&self, other: &Self, floor: f32) -> Option<f32> {
        let most_alike = likeness(&self.blocks, &other.blocks);
        if most_alike < floor {
            return None;
        }
        let found = likeness(&self.cells, &other.cells);
        (found >= floor).then_some(found)
    }
}

fn cell_overlaps(length: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = CELLS as f32 / length as f32;
    (0..length)
        .map(|index| {
            let (start, end) = (index as f32 * scale, (index + 1) as f32 * scale);
            (start.floor() as usize..(end.ceil() as usize).min(CELLS))
                .map(|cell| (cell, end.min(cell as f32 + 1.0) - start.max(cell as f32)))
                .collect()
        })
        .collect()
}

fn likeness(one: &[f32], other: &[f32]) -> f32 {
    let (mut shared, mut either) = (0.0, 0.0);
    for (&first, &second) in one.iter().zip(other) {
        shared += first.min(second);
        either += first.max(second);
    }
    shared / either
}
