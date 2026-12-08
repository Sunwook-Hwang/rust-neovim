//! Rebuild a tab's diff blocks, combining the sections between ordered anchors.
pub(super) use super::retired::diff_update_host;
use super::{
    Block, Buffers, SLOTS,
    anchors::{self, Anchors, MAX_ANCHORS},
    diff_redraw,
    files::{self, Files, Io},
    hunk,
    options::reovim_diff_internal,
    reovim_diff_clear,
};
use crate::fileio::retired::c_buf_check_timestamp as buf_check_timestamp;
use crate::{
    allocation::xfree,
    autocmd::dispatch::reovim_autocmd_apply,
    filesystem::tempdir::tempname as vim_tempname,
    garray::ga_init,
    options::{field, load},
    value::window::reovim_buf_valid,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct Update {
    pub(super) files: *const Files,
    pub(super) anchors: *const Anchors,
    pub(super) memfile: usize,
    pub(super) updated_event: i32,
}

type Lines = [[i32; MAX_ANCHORS]; SLOTS];

impl Update {
    fn first(&self) -> *mut *mut Block {
        // SAFETY: `self.files` and current tabpage are live main-thread editor state.
        unsafe {
            let tabs = &*(*self.files).tabs;
            field(*crate::value::window::host::current_tab(), tabs.first)
        }
    }

    fn buffers(&self) -> Buffers {
        // SAFETY: `self.files` and current tabpage are live main-thread editor state.
        unsafe {
            let tabs = &*(*self.files).tabs;
            load(*crate::value::window::host::current_tab(), tabs.buffers)
        }
    }

    fn anchors(&self, lines: &mut Lines) -> usize {
        if super::retired::diff_flags() & anchors::ANCHOR == 0 {
            return 0;
        }
        // SAFETY: `self.anchors` and current tabpage diff buffers are live main-thread state.
        unsafe {
            let h = &*self.anchors;
            let mut shortest = None;
            for (slot, row) in lines.iter_mut().enumerate() {
                let buf = self.buffers()[slot];
                if buf.is_null() {
                    continue;
                }
                let mut count = 0;
                if anchors::reovim_parse_diffanchors(false, buf, row.as_mut_ptr(), &mut count, h)
                    == 0
                {
                    (h.error)(3);
                    return 0;
                }
                row[..count as usize].sort_unstable();
                shortest = Some(shortest.map_or(count, |n: i32| n.min(count)));
            }
            shortest.unwrap_or(0) as usize
        }
    }
}

fn section(row: &[i32; MAX_ANCHORS], index: usize, count: usize) -> (i32, i32) {
    let start = if index == 0 { 1 } else { row[index - 1] };
    let end = if index == count { -1 } else { row[index] - 1 };
    (start, end)
}

unsafe fn join_section(first: &mut *mut Block, previous: *mut Block, lines: &Lines, anchor: usize) {
    // SAFETY: `first` and `previous` head valid disjoint `Block` linked lists.
    unsafe {
        let mut block = *first;
        while !block.is_null() {
            for (line, row) in (*block).line.iter_mut().zip(lines) {
                if row[anchor] > 0 {
                    *line += row[anchor] - 1;
                }
            }
            block = (*block).next;
        }
        if !previous.is_null() {
            let mut tail = previous;
            while !(*tail).next.is_null() {
                tail = (*tail).next;
            }
            (*tail).next = *first;
            *first = previous;
        }
    }
}

unsafe fn diff_try_update(io: &mut Io, src: usize, force: bool, h: &Update) {
    // SAFETY: Caller passes initialized `io`, valid `src` slot, and live `Update` host offsets.
    unsafe {
        let files = &*h.files;
        let tabs = &*files.tabs;
        if io.internal != 0 {
            ga_init(&mut io.output.hunks, size_of::<hunk::Hunk>() as i32, 100);
        } else {
            io.original.filename = vim_tempname();
            io.new.filename = vim_tempname();
            io.output.filename = vim_tempname();
            if io.original.filename.is_null()
                || io.new.filename.is_null()
                || io.output.filename.is_null()
                || files::reovim_check_external_diff(io, files) == 0
            {
                return;
            }
        }
        if force {
            for slot in src..SLOTS {
                let buf = h.buffers()[slot];
                if reovim_buf_valid(buf) {
                    buf_check_timestamp(buf);
                }
            }
        }

        let mut lines = [[0; MAX_ANCHORS]; SLOTS];
        let count = h.anchors(&mut lines);
        for index in 0..=count {
            let previous = if index == 0 {
                ptr::null_mut()
            } else {
                h.first().replace(ptr::null_mut())
            };
            let (start, end) = section(&lines[src], index, count);
            if files::reovim_diff_write(h.buffers()[src], &mut io.original, start, end, files) == 0
            {
                if !previous.is_null() {
                    *h.first() = previous;
                    reovim_diff_clear(&mut *h.first());
                }
                return;
            }
            for (slot, row) in lines.iter().enumerate().skip(src + 1) {
                let buf = h.buffers()[slot];
                if buf.is_null() || load::<*mut c_void>(buf, h.memfile).is_null() {
                    continue;
                }
                let (start, end) = section(row, index, count);
                if files::reovim_diff_write(buf, &mut io.new, start, end, files) == 0
                    || files::reovim_diff_file(io, files) == 0
                {
                    continue;
                }
                if !hunk::reovim_diff_read(
                    src,
                    slot,
                    io.internal != 0,
                    io.output.filename,
                    &io.output.hunks,
                    tabs,
                ) {
                    (files.error)(3);
                }
                hunk::reovim_clear_diffin(io.new.filename, &mut io.new.memory.data);
                hunk::reovim_clear_diffout(io.output.filename, &mut io.output.hunks);
            }
            hunk::reovim_clear_diffin(io.original.filename, &mut io.original.memory.data);
            if index != 0 {
                join_section(&mut *h.first(), previous, &lines, index - 1);
            }
        }
    }
}

pub(super) fn reovim_ex_diffupdate(force: bool) {
    if super::retired::diff_busy() {
        super::retired::set_diff_pending(true);
        return;
    }
    let h = diff_update_host();
    // SAFETY: `h` holds initialized host offsets/globals and current tabpage/window/buffer are live.
    unsafe {
        let files = &*h.files;
        let tabs = &*files.tabs;
        let had_diffs = !(*h.first()).is_null();
        reovim_diff_clear(&mut *h.first());
        *field::<i32>(*crate::value::window::host::current_tab(), tabs.invalid) = 0;

        let buffers = h.buffers();
        let mut active = super::active_slots(&buffers);
        if let (Some(src), Some(_)) = (active.next(), active.next()) {
            // All Io fields are C pointers or integers, with zero as their initial state.
            let mut io: Io = core::mem::zeroed();
            io.internal = i32::from(reovim_diff_internal(
                super::retired::diff_flags(),
                CStr::from_ptr((*files.expr).cast()),
            ));
            diff_try_update(&mut io, src, force, h);
            for name in [io.original.filename, io.new.filename, io.output.filename] {
                xfree(name.cast());
            }
            (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::VALID_CURSOR))
            .line = 0;
        }
        if had_diffs || !(*h.first()).is_null() {
            diff_redraw(true);
            reovim_autocmd_apply(
                h.updated_event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *crate::value::window::host::current_buf(),
            );
        }
    }
}
