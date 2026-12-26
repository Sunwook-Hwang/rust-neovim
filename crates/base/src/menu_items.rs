//! The items of a popup menu: one text for all of them and the places of each item in it.
use core::{cell::RefCell, ffi::CStr, num::NonZeroU32};
use std::{cell::Ref, rc::Rc};

/// The place of one string in a [`MenuText`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// One more than where it starts, so that an `Option<Piece>` needs no more room.
    after: NonZeroU32,
    len: u32,
}

impl Piece {
    fn start(self) -> usize {
        self.after.get() as usize - 1
    }

    /// All bytes of this string in `text`.
    #[inline]
    pub fn bytes(self, text: &[u8]) -> &[u8] {
        let start = self.start();
        text.get(start..start + self.len as usize)
            .unwrap_or_default()
    }

    /// This string in `text` up to its first NUL.
    #[inline]
    pub fn shown(self, text: &[u8]) -> &CStr {
        text.get(self.start()..)
            .and_then(|rest| CStr::from_bytes_until_nul(rest).ok())
            .unwrap_or_default()
    }
}

/// Strings that are only added while a menu may show them, each with a NUL after it.
#[derive(Debug, Default)]
pub struct MenuText(RefCell<Vec<u8>>);

impl MenuText {
    pub const fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    /// Adds `bytes` at the end.
    ///
    /// # Panics
    /// When the strings together need 4 GiB.
    #[inline]
    pub fn add(&self, bytes: &[u8]) -> Piece {
        let mut text = self.0.borrow_mut();
        let place = |at: usize| u32::try_from(at).expect("the text of a menu is under 4 GiB");
        let start = place(text.len());
        text.extend_from_slice(bytes);
        text.push(0);
        // The end is checked too: every place inside the text fits.
        place(text.len());
        Piece {
            after: NonZeroU32::MIN.saturating_add(start),
            len: bytes.len() as u32,
        }
    }

    /// The whole text. It must not be held while a string is added.
    #[inline]
    pub fn read(&self) -> Ref<'_, [u8]> {
        Ref::map(self.0.borrow(), Vec::as_slice)
    }

    /// Forgets every string; room for more than `keep` bytes is given back.
    pub fn clear(&mut self, keep: usize) {
        let text = self.0.get_mut();
        text.clear();
        text.shrink_to(keep);
    }
}

/// One line of a menu.
#[derive(Clone, Copy, Debug)]
pub struct MenuItem {
    pub text: Option<Piece>,
    pub kind: Option<Piece>,
    pub extra: Option<Piece>,
    pub info: Option<Piece>,
    pub abbreviation_highlight: i32,
    pub kind_highlight: i32,
}

impl MenuItem {
    /// An item with only a text, in the colours of the menu.
    pub const fn plain(text: Piece) -> Self {
        Self {
            text: Some(text),
            kind: None,
            extra: None,
            info: None,
            abbreviation_highlight: -1,
            kind_highlight: -1,
        }
    }
}

/// What a menu shows. The menu and its owner share it, so neither can lose it to the other.
#[derive(Debug, Default)]
pub struct MenuItems {
    pub text: Rc<MenuText>,
    pub items: Vec<MenuItem>,
}

impl MenuItems {
    /// A menu with one plain item for each of `names`.
    pub fn plain<'n>(names: impl Iterator<Item = &'n [u8]>) -> Self {
        let text = MenuText::new();
        let items = names.map(|name| MenuItem::plain(text.add(name))).collect();
        Self {
            text: Rc::new(text),
            items,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_keep_their_places_when_the_text_grows() {
        let text = MenuText::new();
        let pieces: Vec<Piece> = (0..3000)
            .map(|index| text.add(format!("word{index}").as_bytes()))
            .collect();
        let bytes = text.read();
        for (index, piece) in pieces.iter().enumerate() {
            assert_eq!(piece.bytes(&bytes), format!("word{index}").as_bytes());
            assert_eq!(piece.shown(&bytes).to_bytes(), piece.bytes(&bytes));
        }
        assert_eq!(size_of::<Option<Piece>>(), 8);
    }

    #[test]
    fn a_string_is_shown_up_to_its_nul_and_empty_is_not_missing() {
        let text = MenuText::new();
        let (cut, empty) = (text.add(b"ab\0cd"), text.add(b""));
        assert_ne!(cut, empty);
        let bytes = text.read();
        assert_eq!(cut.bytes(&bytes), b"ab\0cd");
        assert_eq!(cut.shown(&bytes), c"ab");
        assert_eq!(empty.shown(&bytes), c"");
    }

    #[test]
    fn a_place_outside_of_the_text_is_empty() {
        let mut text = MenuText::new();
        let old = text.add(b"gone");
        text.clear(0);
        assert_eq!(old.bytes(&text.read()), b"");
        assert_eq!(old.shown(&text.read()), c"");
    }

    #[test]
    fn plain_menus_hold_one_item_for_each_name() {
        let menu = MenuItems::plain([&b"one"[..], b"two"].into_iter());
        let text = menu.text.read();
        let shown: Vec<_> = menu.items.iter().filter_map(|item| item.text).collect();
        assert_eq!(shown[1].shown(&text), c"two");
        assert_eq!(menu.items[0].kind_highlight, -1);
    }
}
