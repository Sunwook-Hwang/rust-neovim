//! The trees of the embedded languages of a buffer, by region, for one state of its text.
//!
//! nvim parses all regions on the screen from the start again whenever their number changes, so with each line that
//! is scrolled. The tree of such a region depends on its language, its ranges and the text alone. So the main
//! thread takes a copy of the tree when the region was parsed before, by itself or by a worker, and the callers see
//! the same as from a parse.
#![forbid(unsafe_code)]

use super::highlight::drop_ts_hl_cache_tree;
use crate::ffi::treesitter::{OwnedTsTree, ParsedText, Range, TsLanguageRef};
use reovim_base::typed_refs::LiveBuffer;
use std::cell::RefCell;
use std::collections::HashMap;

/// Trees of one buffer. When there are more, all are dropped.
const MAX_TREES: usize = 4096;
/// Regions with more text are few and are parsed on their own.
pub(super) const MAX_REGION_BYTES: u32 = 64 * 1024;

#[derive(PartialEq, Eq, Hash)]
struct RegionKey {
    language: usize,
    ranges: Vec<[u32; 6]>,
}

impl RegionKey {
    fn new(language: TsLanguageRef, ranges: &[Range]) -> Self {
        let numbers = |r: &Range| {
            let (start, end) = (r.start, r.end);
            [
                start.row,
                start.column,
                r.start_byte,
                end.row,
                end.column,
                r.end_byte,
            ]
        };
        Self {
            language: language.as_addr(),
            ranges: ranges.iter().map(numbers).collect(),
        }
    }
}

struct RegionTrees {
    text: ParsedText,
    trees: HashMap<RegionKey, OwnedTsTree>,
}

thread_local! {
    static KNOWN: RefCell<HashMap<i32, RegionTrees>> = RefCell::new(HashMap::new());
}

/// Whether trees of `ranges` are kept: not of a whole buffer, of much text, or in the middle of a change.
pub(super) fn is_kept(text: ParsedText, ranges: &[Range]) -> bool {
    let is_small = |(first, last): (&Range, &Range)| {
        last.end_byte.saturating_sub(first.start_byte) <= MAX_REGION_BYTES
    };
    !text.is_inside_change() && ranges.first().zip(ranges.last()).is_some_and(is_small)
}

pub(super) fn is_known(
    buffer: i32,
    text: ParsedText,
    language: TsLanguageRef,
    ranges: &[Range],
) -> bool {
    with_known(buffer, text, language, ranges, |_| ()).is_some()
}

/// A copy of the tree of `ranges`, if the region was parsed in this text.
pub(super) fn known_tree(
    buffer: i32,
    text: ParsedText,
    language: TsLanguageRef,
    ranges: &[Range],
) -> Option<OwnedTsTree> {
    with_known(buffer, text, language, ranges, |tree| {
        Some(tree.as_tree()?.copy())
    })?
}

fn with_known<R>(
    buffer: i32,
    text: ParsedText,
    language: TsLanguageRef,
    ranges: &[Range],
    f: impl FnOnce(&OwnedTsTree) -> R,
) -> Option<R> {
    KNOWN.with_borrow(|known| {
        let known = known.get(&buffer).filter(|known| known.text == text)?;
        known.trees.get(&RegionKey::new(language, ranges)).map(f)
    })
}

/// Keeps `tree`, a parse of `ranges` from the start. Highlighted rows of the region can be of an older text.
pub(super) fn keep_tree(
    buffer: i32,
    text: ParsedText,
    language: TsLanguageRef,
    ranges: &[Range],
    tree: OwnedTsTree,
) {
    drop_ts_hl_cache_tree(buffer, ranges);
    KNOWN.with_borrow_mut(|known| {
        if !known.contains_key(&buffer) {
            known.retain(|&number, _| is_loaded(number));
        }
        let known = known.entry(buffer).or_insert_with(|| RegionTrees {
            text,
            trees: HashMap::new(),
        });
        if known.text != text || known.trees.len() >= MAX_TREES {
            known.trees.clear();
            known.text = text;
        }
        known.trees.insert(RegionKey::new(language, ranges), tree);
    });
}

fn is_loaded(buffer: i32) -> bool {
    LiveBuffer::from_raw(crate::api::helpers::find_buffer(buffer)).is_some()
}

/// The trees of the buffer are not needed any more.
pub(super) fn forget_trees(buffer: i32) {
    KNOWN.with_borrow_mut(|known| known.remove(&buffer));
}
