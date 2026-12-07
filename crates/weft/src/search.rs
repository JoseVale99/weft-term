//! In-screen search over the lines a pane is showing.
//!
//! The viewport, not the shell, is searched: what the user typed and what the
//! program printed are the same lines here. A match is a (line, column) pair in
//! the local frame of the pane's viewport, so the front-ends can paint it
//! without knowing anything about the scrollback.

/// Where a query matched: the row of the viewport and the column of its first
/// character. Columns are counted in characters, not bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub row: usize,
    pub column: usize,
}

/// Which match is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The match the typed query ends at.
    Last,
    /// The match the user stepped to with a key, remembered by position so
    /// it survives the query growing after a backspace.
    At(usize),
}

/// One search over one pane.
#[derive(Debug)]
pub struct Search {
    query: String,
    hits: Vec<Hit>,
    reach: Reach,
}

impl Search {
    /// Opens a search with no query, so nothing matches yet.
    pub fn new() -> Self {
        Self {
            query: String::new(),
            hits: Vec::new(),
            reach: Reach::Last,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Matches of the current query, top to bottom.
    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// Whether the query covers column `column` of `row`.
    pub fn covers(&self, row: usize, column: usize) -> bool {
        let width = self.query.chars().count();
        self.hits
            .iter()
            .any(|hit| hit.row == row && (hit.column..hit.column + width).contains(&column))
    }

    /// Index of the match that counts as current, if any.
    pub fn current(&self) -> Option<usize> {
        match self.reach {
            Reach::Last => self.hits.len().checked_sub(1),
            Reach::At(index) => Some(index.min(self.hits.len().saturating_sub(1))),
        }
    }

    pub fn push(&mut self, text: &str) {
        self.query.push_str(text);
    }

    /// Removes the last character; returns true when the query is empty.
    pub fn backspace(&mut self) -> bool {
        self.query.pop();
        self.query.is_empty()
    }

    /// Steps to the next match, wrapping around; there is nothing to step to
    /// when the query does not match.
    pub fn next(&mut self) {
        if self.hits.is_empty() {
            return;
        }
        let index = self
            .current()
            .map_or(0, |index| (index + 1) % self.hits.len());
        self.reach = Reach::At(index);
    }

    pub fn previous(&mut self) {
        if self.hits.is_empty() {
            return;
        }
        let index = self.current().map_or(self.hits.len() - 1, |index| {
            (index + self.hits.len() - 1) % self.hits.len()
        });
        self.reach = Reach::At(index);
    }

    /// Takes the matches of `query` just scanned, dropping a stepped
    /// position: a new query means new matches.
    pub fn set_hits(&mut self, query: String, hits: Vec<Hit>) {
        // An empty query matches everywhere and nowhere; scanning it would
        // find a match at every byte, so it has no hits by definition.
        if query.is_empty() {
            self.query = query;
            self.hits.clear();
            self.reach = Reach::Last;
            return;
        }
        if query == self.query {
            // Keeping the stepped position is right while only the pane output
            // grew; jumping back to the last match would be annoying.
            let stepped = matches!(self.reach, Reach::At(_));
            self.query = query;
            self.hits = hits;
            if !stepped {
                self.reach = Reach::Last;
            }
            return;
        }
        self.query = query;
        self.hits = hits;
        self.reach = Reach::Last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use weft_term::Terminal;

    const LINES: [&str; 3] = ["cargo test", "ls -la", "cargo build"];

    /// A terminal showing the given lines, one per row.
    fn term(lines: &[&str]) -> Terminal {
        let mut terminal = Terminal::new(20, lines.len().max(1));
        terminal.feed(lines.join("\r\n").as_bytes());
        terminal
    }

    /// Scans the lines of a terminal for `search`'s query, the way the app
    /// does with the pane it owns.
    fn scan(search: &mut Search, terminal: &Terminal) {
        let query = search.query().to_owned();
        let mut hits = Vec::new();
        for row in 0..terminal.grid.rows() {
            if query.is_empty() {
                break;
            }
            let line = terminal.grid.view_line(row, 0);
            let mut at = 0;
            while let Some(found) = line[at..].find(query.as_str()) {
                let start = at + found;
                hits.push(Hit {
                    row,
                    column: line[..start].chars().count(),
                });
                at = start + 1;
            }
        }
        search.set_hits(query, hits);
    }

    #[test]
    fn a_query_matches_every_line_and_column_it_covers() {
        let mut search = Search::new();
        for ch in "cargo".chars() {
            search.push(&ch.to_string());
        }
        scan(&mut search, &term(&LINES));
        assert_eq!(
            search.hits(),
            &[Hit { row: 0, column: 0 }, Hit { row: 2, column: 0 }]
        );
        assert!((0..5).all(|column| search.covers(0, column)));
        assert!(!search.covers(0, 5));
        assert!((0..20).all(|column| !search.covers(1, column)));
        // The typed query ends at the last match by itself.
        assert_eq!(search.current(), Some(1));
    }

    #[test]
    fn stepping_wraps_and_survives_a_partial_query() {
        let mut search = Search::new();
        search.push("l");
        scan(&mut search, &term(&LINES));
        // `ls -la` once, `build` twice.
        assert_eq!(search.hits().len(), 3);
        assert_eq!(search.current(), Some(2));
        search.next();
        assert_eq!(search.current(), Some(0));
        search.previous();
        assert_eq!(search.current(), Some(2));

        // Growing the query keeps the match the user stepped to: `ls` only
        // matches the second line.
        search.push("s");
        scan(&mut search, &term(&LINES));
        assert_eq!(search.current(), Some(0));

        // Emptying the query leaves nothing to step through; backspace says
        // when the last character went.
        assert!(!search.backspace());
        assert!(search.backspace());
        scan(&mut search, &term(&LINES));
        assert!(search.hits().is_empty());
        assert_eq!(search.current(), None);
        search.next();
        assert_eq!(search.current(), None);

        // A query that matches nothing is the same as no query.
        search.push("zz");
        scan(&mut search, &term(&LINES));
        assert!(search.hits().is_empty());
    }

    #[test]
    fn an_adjacent_match_is_not_skipped() {
        let mut terminal = Terminal::new(20, 1);
        terminal.feed(b"aaaa");
        let mut search = Search::new();
        search.push("aa");
        scan(&mut search, &terminal);
        assert_eq!(
            &search.hits()[..2],
            &[Hit { row: 0, column: 0 }, Hit { row: 0, column: 1 }]
        );
    }
}
