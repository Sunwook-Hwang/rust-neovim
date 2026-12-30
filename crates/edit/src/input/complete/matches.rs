//! The matches of insert-mode completion: one list that owns every match and its strings.
//!
//! A [`MatchId`] is a place in the list. User code that runs during a completion can end it or
//! start another one, so an id is not kept over such a call: `first_match()`, `curr_match()` and
//! `shown_match()` give the ids of the completion that is there now.
use super::host;
use crate::value::Value;
use core::{cell::RefCell, ffi::CStr, num::NonZeroU32};
use reovim_base::menu_items::{MenuItem, MenuItems, MenuText, Piece};
use std::rc::Rc;

/// Room for matches and for their text that stays between completions.
const KEPT_MATCHES: usize = 256;
const KEPT_TEXT: usize = 64 * 1024;

/// The number of a match in the list, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MatchId(NonZeroU32);

#[derive(Clone, Copy, Debug)]
pub(super) struct Match {
    pub next: Option<MatchId>,
    pub previous: Option<MatchId>,
    /// The next match of the menu, only while the menu is built.
    pub matched_next: Option<MatchId>,
    /// `None` once the match was removed.
    pub text: Option<Piece>,
    /// What the menu shows: abbreviation, kind, menu text and info.
    pub display: [Option<Piece>; 4],
    pub filename: Option<Piece>,
    /// The number of its `user_data` in the list, counted from 1.
    user_data: Option<NonZeroU32>,
    pub flags: i32,
    pub number: i32,
    pub score: i32,
    pub in_array: bool,
    pub abbreviation_highlight: i32,
    pub kind_highlight: i32,
    pub source_index: i32,
}

/// The file name of a new match.
#[derive(Clone, Copy)]
pub(super) enum MatchFile<'a> {
    None,
    /// The same string as another match has.
    Shared(Piece),
    New(&'a [u8]),
}

/// What a new match is made of.
pub(super) struct NewMatch<'a> {
    pub text: &'a [u8],
    pub display: [Option<&'a [u8]>; 4],
    pub filename: MatchFile<'a>,
    /// The list takes it over.
    pub user_data: Value,
    pub flags: i32,
    pub score: i32,
    pub highlight: [i32; 2],
    pub source_index: i32,
}

struct MatchList {
    /// The menu shares it while it shows matches.
    text: Rc<MenuText>,
    matches: Vec<Match>,
    values: Vec<Value>,
}

impl MatchList {
    fn new() -> Self {
        Self {
            text: Rc::default(),
            matches: Vec::new(),
            values: Vec::new(),
        }
    }

    #[inline]
    fn get(&self, id: MatchId) -> &Match {
        &self.matches[id.0.get() as usize - 1]
    }

    #[inline]
    fn get_mut(&mut self, id: MatchId) -> &mut Match {
        &mut self.matches[id.0.get() as usize - 1]
    }

    fn add(&mut self, new: NewMatch<'_>) -> MatchId {
        let text = self.text.add(new.text);
        let filename = match new.filename {
            MatchFile::None => None,
            MatchFile::Shared(piece) => Some(piece),
            MatchFile::New(name) => Some(self.text.add(name)),
        };
        let display = new.display.map(|bytes| {
            bytes
                .filter(|bytes| !bytes.is_empty())
                .map(|bytes| self.text.add(bytes))
        });
        let user_data = (new.user_data.kind() != 0).then(|| {
            self.values.push(new.user_data);
            number(self.values.len())
        });
        self.matches.push(Match {
            next: None,
            previous: None,
            matched_next: None,
            text: Some(text),
            display,
            filename,
            user_data,
            flags: new.flags,
            number: if new.flags & 1 != 0 { 0 } else { -1 },
            score: new.score,
            in_array: false,
            abbreviation_highlight: new.highlight[0],
            kind_highlight: new.highlight[1],
            source_index: new.source_index,
        });
        MatchId(number(self.matches.len()))
    }

    /// Forgets every match and gives the values they had, which the caller clears.
    fn clear(&mut self) -> Vec<Value> {
        self.matches.clear();
        self.matches.shrink_to(KEPT_MATCHES);
        match Rc::get_mut(&mut self.text) {
            Some(text) => text.clear(KEPT_TEXT),
            // The menu still shows it.
            None => self.text = Rc::default(),
        }
        core::mem::take(&mut self.values)
    }
}

/// `len` as the number of the last element of a list with that many, which is never empty.
fn number(len: usize) -> NonZeroU32 {
    u32::try_from(len)
        .ok()
        .and_then(NonZeroU32::new)
        .expect("a list of matches has 1 to 2^32 - 1 elements")
}

thread_local! {
    static MATCHES: RefCell<MatchList> = RefCell::new(MatchList::new());
}

/// Adds a match that is not linked to the others yet.
pub(super) fn add_match(new: NewMatch<'_>) -> MatchId {
    MATCHES.with_borrow_mut(|list| list.add(new))
}

/// Forgets every match. Ids of matches must not be used after this.
pub(super) fn clear_matches() {
    // The values are cleared when the list is free again: that can free a whole dictionary.
    let mut values = MATCHES.with_borrow_mut(MatchList::clear);
    values.iter_mut().for_each(host::clear_tv);
}

/// The menu that shows the matches of `items`.
pub(super) fn menu_of(items: Vec<MenuItem>) -> Rc<MenuItems> {
    MATCHES.with_borrow(|list| {
        Rc::new(MenuItems {
            text: Rc::clone(&list.text),
            items,
        })
    })
}

impl MatchId {
    #[inline]
    pub(super) fn get(self) -> Match {
        MATCHES.with_borrow(|list| *list.get(self))
    }

    #[inline]
    pub(super) fn update(self, change: impl FnOnce(&mut Match)) {
        MATCHES.with_borrow_mut(|list| change(list.get_mut(self)));
    }

    #[inline]
    pub(super) fn next(self) -> Option<Self> {
        self.get().next
    }

    #[inline]
    pub(super) fn previous(self) -> Option<Self> {
        self.get().previous
    }

    #[inline]
    pub(super) fn matched_next(self) -> Option<Self> {
        self.get().matched_next
    }

    #[inline]
    pub(super) fn is_original(self) -> bool {
        self.get().flags & 1 != 0
    }

    #[inline]
    pub(super) fn set_next(self, next: Option<Self>) {
        self.update(|entry| entry.next = next);
    }

    #[inline]
    pub(super) fn set_previous(self, previous: Option<Self>) {
        self.update(|entry| entry.previous = previous);
    }

    #[inline]
    pub(super) fn set_matched_next(self, next: Option<Self>) {
        self.update(|entry| entry.matched_next = next);
    }

    /// Reads the text of the match, empty when it was removed. `read` must not change the list.
    #[inline]
    pub(super) fn with_text<R>(self, read: impl FnOnce(&[u8]) -> R) -> R {
        MATCHES.with_borrow(|list| {
            let text = list.text.read();
            read(list.get(self).text.map_or(&[], |piece| piece.bytes(&text)))
        })
    }

    /// Reads the text of the match up to its NUL, like `with_text`.
    pub(super) fn with_text_cstr<R>(self, read: impl FnOnce(&CStr) -> R) -> R {
        MATCHES.with_borrow(|list| {
            let text = list.text.read();
            read(list.get(self).text.map_or(c"", |piece| piece.shown(&text)))
        })
    }

    /// Reads the texts of this match and of `other`, like `with_text`.
    pub(super) fn with_both_texts<R>(self, other: Self, read: impl FnOnce(&[u8], &[u8]) -> R) -> R {
        self.with_text(|left| other.with_text(|right| read(left, right)))
    }

    /// The text of the match for a caller that changes the list or runs user code.
    pub(super) fn text(self) -> Vec<u8> {
        self.with_text(<[u8]>::to_vec)
    }

    pub(super) fn set_text(self, bytes: &[u8]) {
        MATCHES.with_borrow_mut(|list| {
            let text = list.text.add(bytes);
            list.get_mut(self).text = Some(text);
        });
    }

    /// Reads a string of the match up to its NUL, empty when there is none.
    fn with_shown<R>(self, piece: Option<Piece>, read: impl FnOnce(&[u8]) -> R) -> R {
        MATCHES.with_borrow(|list| {
            let text = list.text.read();
            read(piece.map_or(&[], |piece| piece.shown(&text).to_bytes()))
        })
    }

    pub(super) fn with_filename_bytes<R>(self, read: impl FnOnce(&[u8]) -> R) -> R {
        self.with_shown(self.get().filename, read)
    }

    pub(super) fn with_display_bytes<R>(self, index: usize, read: impl FnOnce(&[u8]) -> R) -> R {
        self.with_shown(self.get().display[index], read)
    }

    /// Reads the text, the four texts that the menu shows and the `user_data` in one go, like
    /// `with_text`.
    pub(super) fn with_all<R>(
        self,
        read: impl FnOnce(&[u8], [&[u8]; 4], Option<&Value>) -> R,
    ) -> R {
        MATCHES.with_borrow(|list| {
            let entry = list.get(self);
            let text = list.text.read();
            read(
                entry.text.map_or(&[], |piece| piece.bytes(&text)),
                entry
                    .display
                    .map(|piece| piece.map_or(&[][..], |piece| piece.shown(&text).to_bytes())),
                entry
                    .user_data
                    .and_then(|at| list.values.get(at.get() as usize - 1)),
            )
        })
    }

    /// Reads the `user_data` of the match.
    pub(super) fn with_user_data<R>(self, read: impl FnOnce(Option<&Value>) -> R) -> R {
        MATCHES.with_borrow(|list| {
            let at = list.get(self).user_data;
            read(at.and_then(|at| list.values.get(at.get() as usize - 1)))
        })
    }

    /// Frees what the match shows and holds; its place in the list stays.
    pub(super) fn empty(self) {
        let value = MATCHES.with_borrow_mut(|list| {
            let entry = list.get_mut(self);
            entry.text = None;
            entry.filename = None;
            entry.display = [None; 4];
            let at = entry.user_data.take()?;
            let value = list.values.get_mut(at.get() as usize - 1)?;
            Some(core::mem::replace(value, Value::unknown()))
        });
        if let Some(mut value) = value {
            host::clear_tv(&mut value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_match(text: &[u8], score: i32) -> NewMatch<'_> {
        NewMatch {
            text,
            display: [None; 4],
            filename: MatchFile::None,
            user_data: Value::unknown(),
            flags: 0,
            score,
            highlight: [-1; 2],
            source_index: 0,
        }
    }

    #[test]
    fn matches_keep_their_strings_and_changes() {
        clear_matches();
        let ids: Vec<_> = (0..2000)
            .map(|index| add_match(new_match(format!("word{index}").as_bytes(), index)))
            .collect();
        for (index, id) in ids.iter().enumerate() {
            id.with_text(|text| assert_eq!(text, format!("word{index}").as_bytes()));
            assert_eq!(id.get().score, index as i32);
        }
        ids[3].update(|entry| entry.score = 42);
        assert_eq!((ids[3].get().score, ids[4].get().score), (42, 4));
        clear_matches();
    }

    #[test]
    fn a_match_shows_its_strings() {
        clear_matches();
        let first = add_match(NewMatch {
            display: [Some(b"foo()"), Some(b""), None, None],
            filename: MatchFile::New(b"src/lib.rs"),
            ..new_match(b"foo", 7)
        });
        let name = first.get().filename.expect("a file name");
        let second = add_match(NewMatch {
            filename: MatchFile::Shared(name),
            ..new_match(b"food", 7)
        });
        second.with_filename_bytes(|name| assert_eq!(name, b"src/lib.rs"));
        first.with_display_bytes(0, |text| assert_eq!(text, b"foo()"));
        assert!(first.get().display[1].is_none());
        first.with_both_texts(second, |left, right| assert!(right.starts_with(left)));
        first.set_text(b"other");
        assert_eq!(first.text(), b"other");
        first.empty();
        assert!(first.get().text.is_none() && first.text().is_empty());
        clear_matches();
    }

    #[test]
    fn a_menu_keeps_the_text_of_a_completion_that_ended() {
        clear_matches();
        let id = add_match(new_match(b"shown", 0));
        let menu = menu_of(vec![MenuItem::plain(id.get().text.expect("a text"))]);
        clear_matches();
        add_match(new_match(b"later", 0));
        let piece = menu.items[0].text.expect("a text");
        assert_eq!(piece.shown(&menu.text.read()), c"shown");
        clear_matches();
    }
}
