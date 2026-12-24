//! Read ed and unified diff headers, or take hunks directly from xdiff output.
use crate::{
    fileio::vim_fgets,
    filesystem::{operations::os_remove, reovim_os_fopen as os_fopen},
};
use core::ffi::{CStr, c_void};
pub(super) use reovim_base::diff_external::Hunk;
use reovim_base::diff_external::{parse_diff_ed, parse_diff_unified};

pub(super) use crate::ffi::libc_ext::fclose;

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Unknown,
    Ed,
    Unified,
}

fn reovim_extract_hunk(file: *mut c_void, style: &mut Style) -> Option<Hunk> {
    let mut line = [0; 50];
    let read = |line: &mut [u8; 50]| {
        // SAFETY: Caller passes an open readable `FILE*` diff output stream.
        !unsafe { vim_fgets(line.as_mut_ptr(), line.len() as i32, file) }
    };
    while read(&mut line) {
        if *style == Style::Unknown {
            if line[0].is_ascii_digit() {
                *style = Style::Ed;
            } else if line.starts_with(b"@@ ")
                || (line.starts_with(b"--- ")
                    && read(&mut line)
                    && line.starts_with(b"+++ ")
                    && read(&mut line)
                    && line.starts_with(b"@@ "))
            {
                *style = Style::Unified;
            } else {
                continue;
            }
        }
        let parsed = match *style {
            Style::Ed if line[0].is_ascii_digit() => parse_diff_ed(&line),
            Style::Unified if line.starts_with(b"@@ ") => parse_diff_unified(&line),
            _ => None,
        };
        if parsed.is_some() {
            return parsed;
        }
    }
    None
}

pub(crate) unsafe extern "C-unwind" fn reovim_xdiff_out(
    old: i32,
    old_count: i32,
    new: i32,
    new_count: i32,
    data: *mut c_void,
) -> i32 {
    // SAFETY: `data` points to a live `Vec<Hunk>` passed by `reovim_diff_file_internal`.
    unsafe {
        let hunks = &mut *data.cast::<Vec<Hunk>>();
        hunks.push(Hunk {
            old_line: old + 1,
            old_count,
            new_line: new + 1,
            new_count,
        });
    }
    0
}

use super::{Block, Buffers, diff_copy_entry, update_current_diff};
use core::ptr;

pub(super) fn reovim_clear_diffin(filename: Option<&CStr>, data: &mut *mut u8) {
    if let Some(filename) = filename {
        os_remove(filename);
    } else {
        // SAFETY: `data` is null or the allocation of the internal diff, freed once.
        unsafe { crate::allocation::xfree((*data).cast()) };
        *data = ptr::null_mut();
    }
}

pub(super) fn reovim_clear_diffout(filename: Option<&CStr>, hunks: &mut Vec<Hunk>) {
    if let Some(filename) = filename {
        os_remove(filename);
    } else {
        hunks.clear();
    }
}

// An existing block can absorb multiple hunks before we advance to the next one.
struct MergeCursor {
    idx: usize,
    fresh: bool,
}
impl MergeCursor {
    fn advance(&mut self, blocks: &mut [Block], src: usize, dst: usize) {
        if self.fresh {
            if self.idx == 0 {
                diff_copy_entry(None, &mut blocks[0], src, dst);
            } else {
                let (head, tail) = blocks.split_at_mut(self.idx);
                diff_copy_entry(Some(&head[self.idx - 1]), &mut tail[0], src, dst);
            }
        }
        self.idx += 1;
        self.fresh = true;
    }

    fn process_hunk(
        &mut self,
        h: Hunk,
        src: usize,
        dst: usize,
        blocks: &mut Vec<Block>,
        buffers: &Buffers,
    ) {
        let active = |start: usize| (start..dst).filter(|&slot| buffers[slot].is_some());
        while self.idx < blocks.len()
            && h.old_line > blocks[self.idx].line[src] + blocks[self.idx].count[src]
        {
            self.advance(blocks, src, dst);
        }
        let end = h.old_line + h.old_count;
        if self.idx >= blocks.len() || end < blocks[self.idx].line[src] {
            let mut b = Block::default();
            b.line[src] = h.old_line;
            b.count[src] = h.old_count;
            b.line[dst] = h.new_line;
            b.count[dst] = h.new_count;
            let prev = self.idx.checked_sub(1).map(|i| &blocks[i]);
            for slot in active(src + 1) {
                diff_copy_entry(prev, &mut b, src, slot);
            }
            blocks.insert(self.idx, b);
        } else {
            let mut last_idx = self.idx;
            while last_idx + 1 < blocks.len() && blocks[last_idx + 1].line[src] <= end {
                last_idx += 1;
            }
            let leading = blocks[self.idx].line[src] - h.old_line;
            if leading > 0 {
                let b = &mut blocks[self.idx];
                for slot in active(src) {
                    b.line[slot] -= leading;
                    b.count[slot] += leading;
                }
                b.line[dst] = h.new_line;
                b.count[dst] = h.new_count;
            } else if self.fresh {
                let b = &mut blocks[self.idx];
                b.line[dst] = h.new_line + leading;
                b.count[dst] = h.new_count - leading;
            } else {
                let b = &mut blocks[self.idx];
                // Replace the source lines already included by an earlier hunk.
                let included = h.old_count.min(b.line[src] + b.count[src] - h.old_line);
                b.count[dst] += h.new_count - included;
                b.count[dst] = b.count[dst].max(h.new_line + h.new_count - b.line[dst]);
            }
            let last_line = blocks[last_idx].line;
            let last_count = blocks[last_idx].count;
            let trailing = end - (last_line[src] + last_count[src]);
            let b = &mut blocks[self.idx];
            if trailing < 0 && (self.fresh || self.idx != last_idx) {
                b.count[dst] -= trailing;
            }
            for slot in active(src) {
                b.count[slot] = last_line[slot] + last_count[slot] - b.line[slot] + trailing.max(0);
            }
            if last_idx > self.idx {
                blocks.drain((self.idx + 1)..=last_idx);
            }
        }
        self.fresh = false;
    }
}

// The same hunk merger is used for a tab's line diff and private token diffs.
fn merge(
    blocks: &mut Vec<Block>,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: impl Iterator<Item = Hunk>,
) {
    let mut cursor = MergeCursor {
        idx: 0,
        fresh: true,
    };
    for hunk in hunks {
        cursor.process_hunk(hunk, src, dst, blocks, buffers);
    }
    while cursor.idx < blocks.len() {
        cursor.advance(blocks, src, dst);
    }
}

pub(super) fn merge_internal(
    blocks: &mut Vec<Block>,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: &[Hunk],
) {
    merge(blocks, buffers, src, dst, hunks.iter().copied())
}

/// Merges the differences between buffer `src` and buffer `dst` into the current tab page.
/// Returns `false` when the output of the external diff cannot be read.
pub(super) fn reovim_diff_read(
    src: usize,
    dst: usize,
    internal: bool,
    filename: *const u8,
    hunks: &[Hunk],
) -> bool {
    if internal {
        update_current_diff(|diff| {
            merge_internal(&mut diff.blocks, &diff.buffers, src, dst, hunks)
        });
        return true;
    }
    // SAFETY: `filename` is a NUL-terminated path; the file is closed after its last read.
    let read = unsafe {
        let file = os_fopen(filename, c"r".as_ptr().cast());
        if file.is_null() {
            return false;
        }
        let mut style = Style::Unknown;
        let read: Vec<Hunk> =
            core::iter::from_fn(|| reovim_extract_hunk(file, &mut style)).collect();
        fclose(file);
        read
    };
    update_current_diff(|diff| merge_internal(&mut diff.blocks, &diff.buffers, src, dst, &read));
    true
}
