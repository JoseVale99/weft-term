//! Text selection over a terminal grid.
//!
//! A selection is the pair of cells the pointer went through. It is pure data:
//! the front-end decides how to paint it and what to do with the text.

use weft_term::grid::{Grid, Wide};

/// A rectangular run of cells between an anchor and a focus, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Id of the pane that owns the cells.
    pub pane: usize,
    anchor: (usize, usize),
    focus: (usize, usize),
}

impl Selection {
    /// Starts a selection at one cell.
    pub fn new(pane: usize, x: usize, y: usize) -> Self {
        Self {
            pane,
            anchor: (x, y),
            focus: (x, y),
        }
    }

    /// Moves the free end of the selection, keeping the anchor put.
    pub fn update(&mut self, x: usize, y: usize) {
        self.focus = (x, y);
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// Anchor and focus in reading order: by row first, then by column.
    pub fn normalized(&self) -> ((usize, usize), (usize, usize)) {
        let start = (self.anchor.1, self.anchor.0);
        let end = (self.focus.1, self.focus.0);
        if start <= end {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    /// Whether one cell belongs to the selection.
    pub fn contains(&self, x: usize, y: usize) -> bool {
        let (start, end) = self.normalized();
        if y < start.1 || y > end.1 {
            return false;
        }
        if start.1 == end.1 {
            return x >= start.0 && x <= end.0;
        }
        if y == start.1 {
            return x >= start.0;
        }
        if y == end.1 {
            return x <= end.0;
        }
        true
    }

    /// The selected text, with trailing blanks trimmed from every row.
    pub fn text(&self, grid: &Grid) -> String {
        let (start, end) = self.normalized();
        let mut lines = Vec::new();
        for y in start.1..=end.1.min(grid.rows().saturating_sub(1)) {
            let from = if y == start.1 { start.0 } else { 0 };
            let to = if y == end.1 {
                end.0.min(grid.cols().saturating_sub(1))
            } else {
                grid.cols().saturating_sub(1)
            };
            let mut line = String::new();
            let mut x = from;
            while x <= to {
                let cell = grid.cell(x, y);
                if cell.wide != Wide::Trailing {
                    line.push(cell.ch);
                }
                x += 1;
            }
            lines.push(line.trim_end().to_owned());
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_with(rows: &[&str]) -> Grid {
        let width = rows
            .iter()
            .map(|row| row.chars().count())
            .max()
            .unwrap_or(1)
            + 1;
        let mut grid = Grid::new(width, rows.len());
        for (y, row) in rows.iter().enumerate() {
            grid.set_cursor(0, y);
            grid.write_str(row);
        }
        grid
    }

    #[test]
    fn a_single_cell_selection_is_empty() {
        let selection = Selection::new(0, 1, 1);
        assert!(selection.is_empty());
        assert!(selection.contains(1, 1));
        assert!(!selection.contains(0, 1));
        assert!(!selection.contains(1, 0));
    }

    #[test]
    fn a_multi_row_selection_includes_the_middle_rows() {
        let mut selection = Selection::new(0, 3, 1);
        selection.update(1, 3);
        assert_eq!(
            selection.text(&grid_with(&["abcd", "efgh", "ijkl", "mnop"])),
            "h\nijkl\nmn"
        );
        assert!(selection.contains(0, 2));
        assert!(!selection.contains(0, 1));
    }

    #[test]
    fn selecting_upwards_normalizes() {
        let mut selection = Selection::new(0, 4, 3);
        selection.update(2, 1);
        assert_eq!(selection.normalized(), ((2, 1), (4, 3)));
        assert_eq!(
            selection.text(&grid_with(&["abcd", "efgh", "ijkl", "mnop"])),
            "gh\nijkl\nmnop"
        );
    }

    #[test]
    fn trailing_blanks_and_wide_tails_are_trimmed() {
        let mut grid = Grid::new(7, 2);
        grid.write_str("漢x");
        let mut selection = Selection::new(0, 0, 0);
        selection.update(5, 1);
        assert_eq!(selection.text(&grid), "漢x\n");
    }
}
