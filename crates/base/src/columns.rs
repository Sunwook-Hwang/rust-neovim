//! The column lists that options keep: 'vartabstop', 'varsofttabstop' and 'colorcolumn'.

use core::ops::Deref;
use std::rc::Rc;

/// A counted list of columns. A reader holds the list that it began with: `:set` puts another one
/// into the option and does not free this one.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Columns(Option<Rc<Box<[i32]>>>);

const _: () = assert!(size_of::<Columns>() == size_of::<usize>());

impl Columns {
    pub(crate) const NONE: Self = Self(None);

    pub fn new(columns: &[i32]) -> Self {
        Self((!columns.is_empty()).then(|| Rc::new(columns.into())))
    }
}

impl Deref for Columns {
    type Target = [i32];

    #[inline]
    fn deref(&self) -> &[i32] {
        match &self.0 {
            Some(columns) => columns,
            None => &[],
        }
    }
}

/// The part of a [`Columns`] that a drawn line has not reached yet.
#[derive(Clone, Default, Debug)]
pub struct ColumnsAhead {
    columns: Columns,
    passed: usize,
}

impl From<Columns> for ColumnsAhead {
    fn from(columns: Columns) -> Self {
        Self { columns, passed: 0 }
    }
}

impl ColumnsAhead {
    /// Leaves the first column behind.
    #[inline]
    pub fn pass_first(&mut self) {
        self.passed += 1;
    }
}

impl Deref for ColumnsAhead {
    type Target = [i32];

    #[inline]
    fn deref(&self) -> &[i32] {
        self.columns.get(self.passed..).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Columns, ColumnsAhead};

    #[test]
    fn a_reader_keeps_the_list_that_the_option_drops() {
        let mut option = Columns::new(&[4, 8]);
        let reader = option.clone();
        option = Columns::new(&[2]);
        assert_eq!(*reader, [4, 8]);
        assert_eq!(*option, [2]);
        assert!(Columns::new(&[]).is_empty());
    }

    #[test]
    fn columns_ahead_end_empty() {
        let mut ahead = ColumnsAhead::from(Columns::new(&[3, 7]));
        ahead.pass_first();
        assert_eq!(*ahead, [7]);
        ahead.pass_first();
        ahead.pass_first();
        assert!(ahead.is_empty());
    }
}
