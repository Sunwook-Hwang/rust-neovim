//! The edited text of a large file: pages with a number, so that a line of a page can be read
//! without going through the tree of the spans.

use super::OwnedPage;

/// The number of a page. It goes to another page after [`Pages::release`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct PageId(u32);

#[derive(Default)]
pub(super) struct Pages {
    slots: Vec<OwnedPage>,
    free: Vec<PageId>,
}

impl Pages {
    pub(super) fn add(&mut self, page: OwnedPage) -> PageId {
        if let Some(id) = self.free.pop() {
            *self.get_mut(id) = page;
            return id;
        }
        self.slots.push(page);
        PageId(self.slots.len() as u32 - 1)
    }

    #[inline]
    pub(super) fn get(&self, id: PageId) -> &OwnedPage {
        &self.slots[id.0 as usize]
    }

    #[inline]
    pub(super) fn get_mut(&mut self, id: PageId) -> &mut OwnedPage {
        &mut self.slots[id.0 as usize]
    }

    /// Takes out a page that no span has any more.
    pub(super) fn release(&mut self, id: PageId) -> OwnedPage {
        self.free.push(id);
        std::mem::take(self.get_mut(id))
    }

    /// How many pages are in use.
    #[cfg(test)]
    pub(super) fn in_use(&self) -> usize {
        self.slots.len() - self.free.len()
    }
}
