//! What a mouse click does in each screen column of a status line, winbar, status column or tab
//! line (nvim's `StlClickDefinition` arrays).

use core::ffi::CStr;
use core::ops::Range;
use std::cell::RefCell;
use std::rc::Rc;

/// The effect of a click on one column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ClickAction {
    #[default]
    None,
    /// `%nT`: go to tab page `n`. Behind the last label of the tab line `n` is 0.
    SelectTab(i32),
    /// `%nX`: close tab page `n`, 999 for the current one.
    CloseTab(i32),
    /// `%n@function@`: call `function` with `n`.
    Call { function: Rc<CStr>, id: i32 },
}

impl ClickAction {
    /// The number the format gave with the item, 0 without one.
    pub const fn number(&self) -> i32 {
        match self {
            Self::None => 0,
            Self::SelectTab(tab) | Self::CloseTab(tab) => *tab,
            Self::Call { id, .. } => *id,
        }
    }
}

/// The click actions of one line, by screen column.
#[derive(Debug, Default)]
pub struct ClickTable {
    /// The columns of the line. Outside them a click has no meaning.
    width: i32,
    /// Columns with an action. A later run lies over the earlier ones.
    runs: Vec<(Range<i32>, ClickAction)>,
}

impl ClickTable {
    pub const fn new() -> Self {
        Self {
            width: 0,
            runs: Vec::new(),
        }
    }

    /// True until the line was laid out once.
    pub const fn is_empty(&self) -> bool {
        self.width == 0
    }

    /// Forgets every action and makes room for `width` columns.
    /// A line that got narrower keeps its columns: a click there does nothing.
    pub fn reset(&mut self, width: i32) {
        self.runs.clear();
        self.width = self.width.max(width);
    }

    /// Gives `columns` the same action, as far as the line has them.
    pub fn fill(&mut self, columns: Range<i32>, action: &ClickAction) {
        let columns = columns.start.max(0)..columns.end.min(self.width);
        if !columns.is_empty() && (!self.runs.is_empty() || *action != ClickAction::None) {
            self.runs.push((columns, action.clone()));
        }
    }

    /// The action at `column`, `None` outside the line.
    pub fn get(&self, column: i32) -> Option<&ClickAction> {
        let run = self
            .runs
            .iter()
            .rfind(|(columns, _)| columns.contains(&column));
        run.map(|(_, action)| action).or_else(|| {
            (0..self.width)
                .contains(&column)
                .then_some(&ClickAction::None)
        })
    }
}

/// The lines of a window that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickArea {
    Status,
    Winbar,
    StatusColumn,
}

/// The click tables of one window.
#[derive(Debug, Default)]
pub(crate) struct WindowClicks {
    status: ClickTable,
    winbar: ClickTable,
    status_column: ClickTable,
}

impl WindowClicks {
    pub(crate) const fn area(&mut self, area: ClickArea) -> &mut ClickTable {
        match area {
            ClickArea::Status => &mut self.status,
            ClickArea::Winbar => &mut self.winbar,
            ClickArea::StatusColumn => &mut self.status_column,
        }
    }
}

std::thread_local! {
    static TABLINE: RefCell<ClickTable> = const { RefCell::new(ClickTable::new()) };
}

/// Forgets the click actions of the tab line, which is now `width` columns wide.
pub fn reset_tabline_clicks(width: i32) {
    TABLINE.with_borrow_mut(|table| table.reset(width));
}

/// Moves the table of the tab line out, to be filled and stored again.
pub fn take_tabline_clicks() -> ClickTable {
    TABLINE.take()
}

pub fn store_tabline_clicks(table: ClickTable) {
    TABLINE.set(table);
}

/// The action at `column` of the tab line, `None` outside it or before it was laid out.
pub fn tabline_click_at(column: i32) -> Option<ClickAction> {
    TABLINE.with_borrow(|table| table.get(column).cloned())
}

/// True once the tab line has a click table.
pub fn tabline_is_laid_out() -> bool {
    TABLINE.with_borrow(|table| !table.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_never_shrinks_and_reset_forgets_all() {
        let mut table = ClickTable::new();
        assert!(table.is_empty());
        table.reset(4);
        table.fill(1..9, &ClickAction::SelectTab(2));
        assert_eq!(table.get(0), Some(&ClickAction::None));
        assert_eq!(table.get(3).map(ClickAction::number), Some(2));
        assert_eq!(table.get(4), None);
        assert_eq!(table.get(-1), None);
        table.reset(2);
        assert_eq!(table.get(3), Some(&ClickAction::None));
    }

    #[test]
    fn a_span_holds_its_function_name_until_the_reset() {
        let function: Rc<CStr> = c"Click".into();
        let mut table = ClickTable::new();
        table.reset(3);
        table.fill(
            0..3,
            &ClickAction::Call {
                function: Rc::clone(&function),
                id: 7,
            },
        );
        assert_eq!(Rc::strong_count(&function), 2);
        table.reset(3);
        assert_eq!(Rc::strong_count(&function), 1);
    }

    #[test]
    fn a_later_span_lies_over_the_earlier_ones() {
        let mut table = ClickTable::new();
        table.reset(6);
        table.fill(0..5, &ClickAction::SelectTab(1));
        table.fill(1..2, &ClickAction::CloseTab(2));
        table.fill(3..4, &ClickAction::None);
        let numbers: Vec<_> = (0..6).map(|c| table.get(c).unwrap().number()).collect();
        assert_eq!(numbers, [1, 2, 1, 0, 1, 0]);
    }

    #[test]
    fn an_empty_span_fills_nothing() {
        let mut table = ClickTable::new();
        table.reset(3);
        for (start, end) in [(2, 1), (-3, 0), (3, 8)] {
            table.fill(start..end, &ClickAction::CloseTab(1));
        }
        assert!((0..3).all(|column| table.get(column) == Some(&ClickAction::None)));
    }
}
