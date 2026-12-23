//! Rebuild a tab's diff blocks, combining the sections between ordered anchors.
pub(super) use super::retired::diff_update_host;
use super::{
    SLOTS,
    anchors::{self, Anchors, MAX_ANCHORS},
    current_diff, diff_redraw,
    files::{self, Files, Io},
    hunk,
    options::reovim_diff_internal,
    update_current_diff,
};
use crate::fileio::retired::c_buf_check_timestamp as buf_check_timestamp;
use crate::{
    allocation::xfree, autocmd::dispatch::reovim_autocmd_apply,
    filesystem::tempdir::tempname as vim_tempname, options::load, value::window::reovim_buf_valid,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::diff_store::{Block, Buffers, TabDiff};
use reovim_base::typed_refs::LiveBuffer;

pub(super) struct Update {
    pub(super) files: &'static Files,
    pub(super) anchors: &'static Anchors,
    pub(super) memfile: usize,
    pub(super) updated_event: i32,
}

fn current_buffers() -> Buffers {
    current_diff(|diff| diff.buffers)
}

type Lines = [[i32; MAX_ANCHORS]; SLOTS];

impl Update {
    fn anchors(&self, lines: &mut Lines) -> usize {
        if super::retired::diff_flags() & anchors::ANCHOR == 0 {
            return 0;
        }
        let mut shortest = None;
        for (buf, row) in current_buffers().into_iter().zip(lines) {
            let Some(buf) = buf else {
                continue;
            };
            let Some(count) =
                anchors::reovim_parse_diffanchors(false, buf.as_ptr(), Some(row), self.anchors)
            else {
                (self.anchors.error)(3);
                return 0;
            };
            row[..count].sort_unstable();
            shortest = Some(shortest.map_or(count, |n: usize| n.min(count)));
        }
        shortest.unwrap_or(0)
    }
}

fn section(row: &[i32; MAX_ANCHORS], index: usize, count: usize) -> (i32, i32) {
    let start = if index == 0 { 1 } else { row[index - 1] };
    let end = if index == count { -1 } else { row[index] - 1 };
    (start, end)
}

/// Moves the blocks of the section behind `anchor` to their lines in the buffers and puts them
/// behind the `previous` ones.
fn join_section(blocks: &mut Vec<Block>, previous: Vec<Block>, lines: &Lines, anchor: usize) {
    for block in blocks.iter_mut() {
        for (line, row) in block.line.iter_mut().zip(lines) {
            if row[anchor] > 0 {
                *line += row[anchor] - 1;
            }
        }
    }
    let section = core::mem::replace(blocks, previous);
    blocks.extend(section);
}

fn diff_try_update(io: &mut Io, src: usize, force: bool, h: &Update) {
    // SAFETY: `io` and `h` hold initialized diff file/anchor descriptors on the main thread.
    unsafe {
        let files = h.files;
        // The names stay allocated until the caller of this function frees them.
        let name = |file: *mut u8| (!file.is_null()).then(|| CStr::from_ptr(file.cast()));
        if io.internal != 0 {
            io.output.hunks.reserve(100);
        } else {
            io.original.filename = vim_tempname();
            io.new.filename = vim_tempname();
            io.output.filename = vim_tempname();
            if io.original.filename.is_null()
                || io.new.filename.is_null()
                || io.output.filename.is_null()
                || !files::reovim_check_external_diff(io, files)
            {
                return;
            }
        }
        if force {
            for buf in current_buffers().into_iter().skip(src).flatten() {
                if reovim_buf_valid(buf.as_ptr()) {
                    buf_check_timestamp(buf.as_ptr());
                }
            }
        }

        let mut lines = [[0; MAX_ANCHORS]; SLOTS];
        let count = h.anchors(&mut lines);
        for index in 0..=count {
            let previous = if index == 0 {
                Vec::new()
            } else {
                update_current_diff(|diff| core::mem::take(&mut diff.blocks))
            };
            let (start, end) = section(&lines[src], index, count);
            let original = current_buffers()[src].map_or(ptr::null_mut(), |buf| buf.as_ptr());
            if !files::reovim_diff_write(original, &mut io.original, start, end, files) {
                return;
            }
            for (slot, row) in lines.iter().enumerate().skip(src + 1) {
                let Some(buf) = current_buffers()[slot].map(|buf| buf.as_ptr()) else {
                    continue;
                };
                if load::<*mut c_void>(buf, h.memfile).is_null() {
                    continue;
                }
                let (start, end) = section(row, index, count);
                if !files::reovim_diff_write(buf, &mut io.new, start, end, files)
                    || !files::reovim_diff_file(io, files)
                {
                    continue;
                }
                if !hunk::reovim_diff_read(
                    src,
                    slot,
                    io.internal != 0,
                    io.output.filename,
                    &io.output.hunks,
                ) {
                    (files.error)(3);
                }
                hunk::reovim_clear_diffin(name(io.new.filename), &mut io.new.memory.data);
                hunk::reovim_clear_diffout(name(io.output.filename), &mut io.output.hunks);
            }
            hunk::reovim_clear_diffin(name(io.original.filename), &mut io.original.memory.data);
            if index != 0 {
                update_current_diff(|diff| {
                    join_section(&mut diff.blocks, previous, &lines, index - 1);
                });
            }
        }
    }
}

pub(super) fn reovim_ex_diffupdate(force: bool) {
    // SAFETY: Main-thread `:diffupdate` on the live current tabpage.
    unsafe {
        let h = diff_update_host();
        if super::retired::diff_busy() {
            super::retired::set_diff_pending(true);
            return;
        }
        let files = h.files;
        let had_diffs = update_current_diff(|diff| {
            diff.invalid.set(false);
            diff.ordered = false;
            !core::mem::take(&mut diff.blocks).is_empty()
        });

        let buffers = current_buffers();
        let mut active = super::active_slots(&buffers);
        if let (Some(src), Some(_)) = (active.next(), active.next()) {
            let mut io = Io::new(i32::from(reovim_diff_internal(
                super::retired::diff_flags(),
                *files.expr,
            )));
            diff_try_update(&mut io, src, force, h);
            update_current_diff(TabDiff::check_order);
            for name in [io.original.filename, io.new.filename, io.output.filename] {
                xfree(name.cast());
            }
            if let Some(mut cur_win) = crate::value::window::host::curwin_live_mut() {
                let mut valid_cursor = cur_win
                    .as_ref()
                    .read(reovim_state::typed_refs::win::VALID_CURSOR);
                valid_cursor.line = 0;
                cur_win.write(reovim_state::typed_refs::win::VALID_CURSOR, valid_cursor);
            }
        }
        if had_diffs || current_diff(|diff| !diff.blocks.is_empty()) {
            diff_redraw(true);
            let cur_buf = crate::value::window::host::curbuf_live()
                .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            reovim_autocmd_apply(
                h.updated_event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                cur_buf,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_blocks_move_to_their_lines_behind_the_earlier_sections() {
        let block = |line| Block {
            line: [line; SLOTS],
            ..Block::default()
        };
        let mut lines = [[0; MAX_ANCHORS]; SLOTS];
        lines[0][1] = 11;
        lines[1][1] = 21;
        let mut blocks = vec![block(2)];
        join_section(&mut blocks, vec![block(5)], &lines, 1);
        let first_lines: Vec<_> = blocks
            .iter()
            .map(|b| [b.line[0], b.line[1], b.line[2]])
            .collect();
        assert_eq!(first_lines, [[5, 5, 5], [12, 22, 2]]);
    }
}
