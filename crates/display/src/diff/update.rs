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
    filesystem::tempdir::next_name, storage::memline::buffer_file, value::window::reovim_buf_valid,
};
use reovim_base::diff_blocks::join_section;
use reovim_base::diff_store::{Buffers, TabDiff};
use reovim_base::typed_refs::BufferRef;

pub(super) struct Update {
    pub(super) files: &'static Files,
    pub(super) anchors: &'static Anchors,
    pub(super) updated_event: i32,
}

fn current_buffers() -> Buffers {
    current_diff(|diff| diff.buffers)
}

type Lines = [[i32; MAX_ANCHORS]; SLOTS];

impl Update {
    fn anchors(&self, lines: &mut Lines) -> usize {
        if reovim_base::diff_state::diff_flags() & anchors::ANCHOR == 0 {
            return 0;
        }
        let mut shortest = None;
        for (buf, row) in current_buffers().into_iter().zip(lines) {
            let Some(buf) = buf.map(BufferRef::as_live) else {
                continue;
            };
            let Some(count) =
                anchors::reovim_parse_diffanchors(false, buf, Some(row), self.anchors)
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

fn diff_try_update(io: &mut Io, src: usize, force: bool, h: &Update) {
    let files = h.files;
    if io.internal {
        io.output.hunks.reserve(100);
    } else {
        io.original.filename = next_name();
        io.new.filename = next_name();
        io.output.filename = next_name();
        if io.original.filename.is_none()
            || io.new.filename.is_none()
            || io.output.filename.is_none()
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
        // The function in 'diffexpr' or an autocommand can have wiped the first buffer out, or
        // gone to a tab page without diffs: there is nothing left to compare then.
        let Some(buf) = current_buffers()[src].map(BufferRef::as_live) else {
            return;
        };
        if !files::reovim_diff_write(buf, &mut io.original, start, end) {
            return;
        }
        for (slot, row) in lines.iter().enumerate().skip(src + 1) {
            let Some(buf) = current_buffers()[slot].map(BufferRef::as_live) else {
                continue;
            };
            if buffer_file(&buf).is_none() {
                continue;
            }
            let (start, end) = section(row, index, count);
            if !files::reovim_diff_write(buf, &mut io.new, start, end)
                || !files::reovim_diff_file(io, files)
            {
                continue;
            }
            if !hunk::reovim_diff_read(
                src,
                slot,
                io.internal,
                io.output.filename.as_deref(),
                &io.output.hunks,
            ) {
                (files.error)(3);
            }
            hunk::reovim_clear_diffin(io.new.filename.as_deref(), &mut io.new.memory);
            hunk::reovim_clear_diffout(io.output.filename.as_deref(), &mut io.output.hunks);
        }
        hunk::reovim_clear_diffin(io.original.filename.as_deref(), &mut io.original.memory);
        if index != 0 {
            update_current_diff(|diff| {
                join_section(&mut diff.blocks, previous, &lines, index - 1);
            });
        }
    }
}

pub fn reovim_ex_diffupdate(force: bool) {
    let h = diff_update_host();
    if reovim_base::diff_state::diff_busy() {
        reovim_base::diff_state::set_diff_pending(true);
        return;
    }
    let had_diffs = update_current_diff(|diff| {
        diff.invalid.set(false);
        diff.ordered = false;
        !core::mem::take(&mut diff.blocks).is_empty()
    });

    let buffers = current_buffers();
    let mut active = super::active_slots(&buffers);
    if let (Some(src), Some(_)) = (active.next(), active.next()) {
        let mut io = Io::new(reovim_diff_internal(
            reovim_base::diff_state::diff_flags(),
            &reovim_base::option_values::DIFFEXPR.read(),
        ));
        diff_try_update(&mut io, src, force, h);
        update_current_diff(TabDiff::check_order);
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
        crate::autocmd::fire(crate::autocmd::AutoEvent::current(h.updated_event));
    }
}
