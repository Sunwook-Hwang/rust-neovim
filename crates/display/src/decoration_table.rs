//! What marks show besides one highlight: virtual text, virtual lines, signs, urls.
//!
//! A mark names its decoration by [`DecorId`], a place in the table and a stamp. The stamp of a place
//! changes when its decoration is freed, so a name that is kept too long finds nothing.
use reovim_state::decoration::{DecorId, InlineDecoration, SignHighlight, VirtText};
use std::{cell::RefCell, mem::ManuallyDrop, rc::Rc};

/// The decoration of one mark.
#[derive(Clone, Default)]
pub struct ExtDecor {
    /// Its highlights in the order they are drawn, and then its sign.
    pub items: Box<[SignHighlight]>,
    /// Shared with the ranges that a redraw shows.
    pub lines: Option<Rc<VirtText>>,
    pub text: Option<Rc<VirtText>>,
}

impl ExtDecor {
    /// The sign among the items.
    #[inline]
    pub fn sign(&self) -> Option<&SignHighlight> {
        self.items.iter().find(|item| item.flags & 1 != 0)
    }
}

struct Place {
    stamp: u32,
    decor: ExtDecor,
}

pub struct Table {
    places: Vec<Place>,
    /// The places without a decoration.
    free: Vec<u32>,
}

impl Table {
    fn put(&mut self, decor: ExtDecor) -> DecorId {
        if let Some(index) = self.free.pop() {
            let place = &mut self.places[index as usize];
            place.decor = decor;
            let stamp = place.stamp;
            return DecorId { index, stamp };
        }
        let index = self.places.len() as u32;
        self.places.push(Place { stamp: 0, decor });
        DecorId { index, stamp: 0 }
    }

    #[inline(always)]
    pub fn get(&self, id: DecorId) -> Option<&ExtDecor> {
        let place = self.places.get(id.index as usize)?;
        (place.stamp == id.stamp).then_some(&place.decor)
    }

    #[inline]
    fn get_mut(&mut self, id: DecorId) -> Option<&mut ExtDecor> {
        let place = self.places.get_mut(id.index as usize)?;
        (place.stamp == id.stamp).then_some(&mut place.decor)
    }

    fn take(&mut self, id: DecorId) -> Option<ExtDecor> {
        let decor = core::mem::take(self.get_mut(id)?);
        let stamp = &mut self.places[id.index as usize].stamp;
        *stamp = stamp.wrapping_add(1);
        self.free.push(id.index);
        Some(decor)
    }
}

thread_local! {
    // The process ends with it, and without a destructor an access is not checked for one.
    static TABLE: ManuallyDrop<RefCell<Table>> = const {
        ManuallyDrop::new(RefCell::new(Table { places: Vec::new(), free: Vec::new() }))
    };
}

/// Puts `decor` into the table for a mark to carry.
pub fn decor_put(decor: ExtDecor) -> InlineDecoration {
    InlineDecoration::Ext(TABLE.with(|table| table.borrow_mut().put(decor)))
}

/// Runs `f` on the decoration `id`; `None` when it was freed. `f` must not put or free one.
#[inline]
pub fn with_ext_decor<R>(id: DecorId, f: impl FnOnce(&ExtDecor) -> R) -> Option<R> {
    TABLE.with(|table| table.borrow().get(id).map(f))
}

/// Runs `f`, which must not put or free one, on all decorations.
#[inline]
pub fn with_decor_table<R>(f: impl FnOnce(&Table) -> R) -> R {
    TABLE.with(|table| f(&table.borrow()))
}

/// [`with_ext_decor`] for a change.
#[inline]
pub(crate) fn with_ext_decor_mut<R>(id: DecorId, f: impl FnOnce(&mut ExtDecor) -> R) -> Option<R> {
    TABLE.with(|table| table.borrow_mut().get_mut(id).map(f))
}

/// Runs `f` on the highlights and signs of all marks.
pub fn for_each_decor_item(mut f: impl FnMut(&mut SignHighlight)) {
    TABLE.with(|table| {
        let mut table = table.borrow_mut();
        for place in &mut table.places {
            place.decor.items.iter_mut().for_each(&mut f);
        }
    });
}

/// Frees `decor`. Ranges that a redraw shows keep the text they have.
pub fn decor_free(decor: InlineDecoration) {
    if let InlineDecoration::Ext(id) = decor {
        TABLE.with(|table| table.borrow_mut().take(id));
    }
}
