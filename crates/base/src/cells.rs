//! How many cells text takes on the screen, by the options and tables of now.
use crate::unicode::{self, CHARTAB, CellInterval};
use crate::utf8proc::unicode_property_bits;
use crate::{live_state, utf8};

thread_local! {
    /// The table of setcellwidths().
    static CELLWIDTHS: core::cell::RefCell<Vec<CellInterval>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

/// Sets the table of setcellwidths() and returns the old one.
pub fn replace_cellwidths(next: Vec<CellInterval>) -> Vec<CellInterval> {
    CELLWIDTHS.replace(next)
}

/// Lends `f` the tables that give a character its width: 'isprint', setcellwidths(), 'ambiwidth' and 'emoji'.
pub fn with_width_table<R>(f: impl FnOnce(&unicode::WidthTable<'_>) -> R) -> R {
    CELLWIDTHS.with_borrow(|intervals| {
        f(&unicode::WidthTable {
            chartab: &CHARTAB,
            intervals,
            ambiguous: crate::option_values::AMBIWIDTH.first_byte() == b'd',
            emoji: crate::option_values::EMOJI.get(),
        })
    })
}

/// The cells of the decoded character `c`. `has_vs16` tells whether U+FE0F follows it, which makes
/// an emoji wide. On its own, so that the ASCII path of a caller needs no stack frame.
#[inline(never)]
pub fn decoded_cells(c: i32, has_vs16: impl FnOnce() -> bool) -> i32 {
    with_width_table(|table| unicode::decoded_cells_with(c, table, unicode_property_bits, has_vs16))
}

/// `ptr2cells()`: the cells of the first character of `text`, which goes on to the end of the text.
/// A control character has the cells of what is shown for it.
#[inline]
pub fn first_cells(text: &[u8]) -> i32 {
    let first = text.first().copied().unwrap_or(0);
    if first < 128 {
        return CHARTAB.cells(first);
    }
    let (length, c) = utf8::decode_with_length_slice(text);
    if length == 1 {
        return 4;
    }
    decoded_cells(c, || {
        utf8::decode_with_length_slice(&text[length..]).1 == 0xfe0f
    })
}

/// `utf_ptr2cells()`: [`first_cells`], but every ASCII character counts as one.
#[inline]
pub fn utf_first_cells(text: &[u8]) -> i32 {
    if text.first().is_none_or(|&first| first < 128) {
        1
    } else {
        first_cells(text)
    }
}

/// `utf_char2cells()`: the cells of the character `c`, where every ASCII character counts as one.
pub fn char_cells(c: i32) -> i32 {
    if c < 128 {
        return 1;
    }
    with_width_table(|table| unicode::cells_info_with::<false>(c, table, unicode_property_bits).0)
}

/// `vim_strsize()`: the cells of `text`, a control character as it is shown.
pub fn screen_size(text: &[u8]) -> i32 {
    screen_size_to(text, usize::MAX)
}

/// `vim_strnsize()`: [`screen_size`] of the characters that start in the first `limit` bytes.
pub fn screen_size_to(text: &[u8], limit: usize) -> i32 {
    with_width_table(|table| {
        crate::text::screen_size(text, limit, table, live_state::arabic_shaping())
    })
}

/// `mb_string2cells()`: the cells of `text`, where every ASCII character counts as one.
pub fn string_cells(text: &[u8]) -> usize {
    string_cells_slice::<false>(text)
}

/// `mb_string2cells_len()`: [`string_cells`] of a part of a text, whose end can cut off a character.
pub fn string_cells_within(part: &[u8]) -> usize {
    string_cells_slice::<true>(part)
}

fn string_cells_slice<const BOUNDED: bool>(text: &[u8]) -> usize {
    if text.iter().all(|byte| (1..128).contains(byte)) {
        return text.len();
    }
    with_width_table(|table| {
        unicode::string_cells_slice::<BOUNDED>(text, table, live_state::arabic_shaping())
    })
}

/// The key of a cache of widths, with the options and tables of now.
pub fn display_width_key() -> unicode::DisplayWidthKey {
    let uhex = crate::editor_globals::DY_FLAGS.intersects(unicode::DY_FLAG_UHEX);
    with_width_table(|table| {
        unicode::DisplayWidthKey::new(table, live_state::arabic_shaping(), uhex)
    })
}
