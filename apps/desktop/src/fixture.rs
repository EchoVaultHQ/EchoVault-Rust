use echovault_domain::Source;
use std::ops::Range;

pub const COUNT: usize = 10_000;
pub const PANEL_WIDTH: usize = 250;

pub fn album(id: usize) -> (String, Source) {
    let titles = [
        "North Sea",
        "Daybreak",
        "Blue Hour",
        "夜明け",
        "Solstice",
        "After Rain",
        "Orbits",
    ];
    let title = format!("{} {:04}", titles[id % titles.len()], id + 1);
    let source = if id.is_multiple_of(2) {
        Source::Local
    } else {
        Source::AppleMusic
    };
    (title, source)
}

pub struct Library {
    query: String,
    matches: Vec<usize>,
    cursor: usize,
    pub panel: bool,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            query: String::new(),
            matches: (0..COUNT).collect(),
            cursor: 0,
            panel: true,
        }
    }
}

impl Library {
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn search(&mut self, query: String) {
        let needle = query.to_lowercase();
        self.matches = (0..COUNT)
            .filter(|&id| needle.is_empty() || album(id).0.to_lowercase().contains(&needle))
            .collect();
        self.query = query;
        self.cursor = 0;
    }

    pub fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }

    pub fn select(&mut self, index: usize) {
        self.cursor = index.min(self.matches.len().saturating_sub(1));
    }

    pub fn step(&mut self, delta: isize) {
        self.select(self.cursor.saturating_add_signed(delta));
    }

    pub fn layout(&self, logical_width: usize) -> Grid {
        let panel = self.panel && logical_width >= 640;
        let width = logical_width.saturating_sub(if panel { PANEL_WIDTH } else { 0 });
        Grid {
            panel,
            columns: (width.saturating_sub(40) / 172).max(1),
        }
    }

    pub fn count(&self) -> usize {
        self.matches.len()
    }
    pub fn cursor_row(&self, grid: Grid) -> usize {
        self.cursor / grid.columns
    }

    pub fn visible(
        &self,
        rows: Range<usize>,
        grid: Grid,
    ) -> impl Iterator<Item = (usize, usize)> + '_ {
        let bound = |row: usize| row.saturating_mul(grid.columns).min(self.count());
        self.matches
            .iter()
            .copied()
            .enumerate()
            .take(bound(rows.end))
            .skip(bound(rows.start))
    }
}

#[derive(Clone, Copy)]
pub struct Grid {
    pub panel: bool,
    pub columns: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_last_row_and_offscreen_ranges() {
        let library = Library::default();
        let grid = library.layout(810);
        assert_eq!(grid.columns, 3);
        assert_eq!(library.visible(10..13, grid).count(), 9);
        assert_eq!(
            library.visible(3333..3335, grid).collect::<Vec<_>>(),
            [(9999, 9999)]
        );
        assert_eq!(library.visible(usize::MAX - 1..usize::MAX, grid).count(), 0);
    }

    #[test]
    fn keyboard_selection_survives_reflow_and_panel_toggle() {
        let mut library = Library::default();
        assert_eq!(album(0).1, Source::Local);
        library.step(1);
        assert_eq!(album(library.selected().unwrap()).1, Source::AppleMusic);
        library.step(isize::MAX);
        assert_eq!(library.cursor_row(library.layout(810)), 3333);
        library.panel = false;
        assert_eq!(library.cursor_row(library.layout(810)), 2499);
        assert_eq!(library.layout(0).columns, 1);
        assert_eq!(library.selected(), Some(9999));
        library.step(isize::MIN);
        assert_eq!(library.selected(), Some(0));
    }

    #[test]
    fn filter_handles_empty_and_unicode_results() {
        let mut library = Library::default();
        library.search("zzz".into());
        library.step(1);
        assert_eq!(library.selected(), None);
        library.search("夜明け".into());
        assert_eq!(library.selected(), Some(3));
        library.search("DAYBREAK".into());
        assert_eq!(library.selected(), Some(1));
        library.search(String::new());
        assert_eq!(library.count(), COUNT);
    }
}
