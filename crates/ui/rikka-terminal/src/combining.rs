use alacritty_terminal::Term;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Cell;

const MOST_MARKS: usize = 64;

const REACH: usize = 2;

pub(crate) fn bound_marks<T>(term: &mut Term<T>) {
    let grid = term.grid_mut();
    let at = grid.cursor.point;
    let first = at.column.0.saturating_sub(REACH);
    for cell in &mut grid[at.line][Column(first)..at.column + 1] {
        if let Some(bounded) = bounded(cell) {
            *cell = bounded;
        }
    }
}

fn bounded(cell: &Cell) -> Option<Cell> {
    let marks = cell.zerowidth()?.get(..MOST_MARKS + 1)?;
    let mut bounded = Cell {
        extra: None,
        ..cell.clone()
    };
    for mark in &marks[..MOST_MARKS] {
        bounded.push_zerowidth(*mark);
    }
    bounded.set_underline_color(cell.underline_color());
    bounded.set_hyperlink(cell.hyperlink());
    Some(bounded)
}
