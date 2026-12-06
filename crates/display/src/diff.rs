//! Project line alignment onto the editor's linked diff blocks.
mod anchors;
mod commands;
pub(crate) mod compare;
mod edit;
pub use reovim_storage::diff_engine as engine;
mod files;
mod functions;
pub(crate) mod hunk;
mod inline;
mod options;
mod patch;
pub mod retired;
mod status;
mod tokens;
mod transfer;
mod update;
pub(crate) mod windows;

pub use edit::reovim_diff_mark_adjust;
pub(crate) use retired::diff_tabs;
pub use status::reovim_diff_redraw;

use crate::allocation::{xcalloc, xfree};
use crate::garray::{GArray, ga_clear, ga_init};
use crate::linematch::{File, linematch_nbuffers};
use crate::options::{field, load};
use core::{ffi::c_void, ptr};

const SLOTS: usize = 8;
type Buffers = [*mut c_void; SLOTS];

// Shared with diff_T so native consumers can traverse the same list.
#[repr(C)]
struct Block {
    next: *mut Block,
    line: [i32; SLOTS],
    count: [i32; SLOTS],
    matched: bool,
    has_changes: bool,
    changes: GArray,
}

unsafe extern "C" fn reovim_diff_copy_entry(
    prev: *const Block,
    block: *mut Block,
    src: i32,
    dst: i32,
) {
    let (src, dst) = (src as usize, dst as usize);
    unsafe {
        let offset = prev.as_ref().map_or(0, |p| {
            (p.line[src] + p.count[src]) - (p.line[dst] + p.count[dst])
        });
        (*block).line[dst] = (*block).line[src] - offset;
        (*block).count[dst] = (*block).count[src];
    }
}

fn active_slots(buffers: &Buffers) -> impl Iterator<Item = usize> + '_ {
    (0..SLOTS).filter(|&i| !buffers[i].is_null())
}

unsafe extern "C" fn reovim_diff_linematch(
    block: *const Block,
    buffers: &Buffers,
    enabled: bool,
    limit: i32,
) -> bool {
    enabled
        && active_slots(buffers)
            .try_fold(0i64, |total, i| {
                let count = unsafe { (*block).count[i] };
                (count >= 0).then_some(total + i64::from(count))
            })
            .is_some_and(|total| total <= i64::from(limit))
}

extern "C" fn reovim_get_max_diff_length(block: &Block, buffers: &Buffers) -> i32 {
    active_slots(buffers).fold(0, |max, i| max.max(block.count[i]))
}

unsafe fn link(first: *mut *mut Block, prev: *mut Block, next: *mut Block) {
    unsafe {
        if prev.is_null() {
            *first = next;
        } else {
            (*prev).next = next;
        }
    }
}

unsafe extern "C" fn reovim_diff_alloc_new(
    first: *mut *mut Block,
    prev: *mut Block,
    next: *mut Block,
) -> *mut Block {
    unsafe {
        let block = xcalloc(1, size_of::<Block>()).cast::<Block>();
        (*block).next = next;
        link(first, prev, block);
        ga_init(
            &raw mut (*block).changes,
            size_of::<[[i32; SLOTS]; 4]>() as i32,
            20,
        );
        block
    }
}

unsafe extern "C" fn reovim_clear_diffblock(block: *mut Block) {
    unsafe {
        ga_clear(&raw mut (*block).changes);
        xfree(block.cast());
    }
}

unsafe extern "C" fn reovim_diff_free(
    first: *mut *mut Block,
    prev: *mut Block,
    block: *mut Block,
) -> *mut Block {
    unsafe {
        let next = (*block).next;
        reovim_clear_diffblock(block);
        link(first, prev, next);
        next
    }
}

unsafe extern "C" fn reovim_diff_clear(first: *mut *mut Block) {
    unsafe {
        let mut block = *first;
        while !block.is_null() {
            let next = (*block).next;
            reovim_clear_diffblock(block);
            block = next;
        }
        *first = ptr::null_mut();
    }
}

unsafe fn apply_linematch_results(
    mut block: *mut Block,
    buffers: &Buffers,
    decisions: &[i32],
    first: *mut *mut Block,
) {
    let mut lines = unsafe { (*block).line };
    unsafe {
        (*block).matched = true;
    }
    for slot in active_slots(buffers) {
        unsafe {
            (*block).count[slot] = 0;
        }
    }
    for (i, &decision) in decisions.iter().enumerate() {
        if i > 0 && decision != decisions[i - 1] {
            unsafe {
                block = reovim_diff_alloc_new(first, block, (*block).next);
                (*block).matched = true;
                for slot in active_slots(buffers) {
                    (*block).line[slot] = lines[slot];
                }
            }
        }
        for (bit, slot) in active_slots(buffers).enumerate() {
            if decision & (1 << bit) != 0 {
                unsafe {
                    (*block).count[slot] += 1;
                }
                lines[slot] += 1;
            }
        }
    }
}

unsafe extern "C" fn reovim_run_linematch_algorithm(
    block: *mut Block,
    buffers: &Buffers,
    white: bool,
    first: *mut *mut Block,
    ignore_case: bool,
) {
    let mut files = [File {
        data: ptr::null_mut(),
        size: 0,
    }; SLOTS];
    let mut lengths = [0; SLOTS];
    let mut used = 0;
    for slot in active_slots(buffers) {
        let count = unsafe { (*block).count[slot] };
        if count > 0 {
            let start = unsafe { (*block).line[slot] };
            if !unsafe {
                engine::reovim_diff_write_buffer(
                    buffers[slot],
                    &mut files[used],
                    start,
                    start + (count - 1),
                    ignore_case,
                )
            } {
                for file in &files[..used] {
                    unsafe {
                        xfree(file.data.cast());
                    }
                }
                return;
            }
        }
        lengths[used] = count;
        used += 1;
    }
    let decisions = unsafe { linematch_nbuffers(&files[..used], &lengths[..used], white) };
    for file in &files[..used] {
        unsafe {
            xfree(file.data.cast());
        }
    }
    if decisions.is_empty() && lengths[..used].iter().any(|&n| n > 0) {
        // SAFETY: `block` is a live diff block owned by the caller for the duration of this call.
        unsafe {
            (*block).matched = true;
        }
        return;
    }
    unsafe {
        apply_linematch_results(block, buffers, &decisions, first);
    }
}

/// Return the first and past-the-end blocks of the adjacent group containing line.
unsafe fn find_top_diff_block(
    mut current: *const Block,
    slot: usize,
    line: i32,
) -> (*const Block, *const Block) {
    let mut first = current;
    let mut found = false;
    while let Some(block) = unsafe { current.as_ref() } {
        let end = block.line[slot] + block.count[slot];
        found |= (block.line[slot]..=end).contains(&line);
        current = block.next;
        if unsafe { current.as_ref() }.is_none_or(|next| next.line[slot] != end) {
            if found {
                return (first, current);
            }
            first = current;
        }
    }
    (ptr::null(), ptr::null())
}

unsafe fn reovim_calculate_topfill_and_topline(
    first: *const Block,
    buffers: &Buffers,
    src: i32,
    dst: i32,
    line: i32,
    fill: i32,
    filler: bool,
) -> (i32, i32) {
    let (src, dst) = (src as usize, dst as usize);
    let (start, end) = unsafe { find_top_diff_block(first, src, line) };
    // Distance in screen rows from the start of the group in the source window.
    let mut passed = 0;
    let mut current = start;
    while let Some(block) = unsafe { current.as_ref() } {
        if block.line[src] + block.count[src] > line {
            if current != end {
                passed += line - block.line[src];
            }
            break;
        }
        passed += reovim_get_max_diff_length(block, buffers);
        current = block.next;
    }
    passed = (passed - fill).max(0);

    let mut target = unsafe { start.as_ref() }.map_or(1, |b| b.line[dst]);
    let mut left = passed;
    current = start;
    while left > 0 && current != end {
        let block = unsafe { &*current };
        target += left.min(block.count[dst]);
        left -= left.min(reovim_get_max_diff_length(block, buffers));
        current = block.next;
    }
    if !filler {
        return (target, 0);
    }
    let mut rows = 0;
    current = start;
    while let Some(block) = unsafe { current.as_ref() } {
        if block.line[dst] + block.count[dst] > target {
            rows += (target - block.line[dst]).max(0);
            break;
        }
        rows += reovim_get_max_diff_length(block, buffers);
        current = block.next;
    }
    (target, rows - passed)
}

fn buffer_slot(buffers: &Buffers, buffer: *mut c_void) -> Option<usize> {
    buffers.iter().position(|&b| b == buffer)
}

extern "C" fn reovim_diff_buf_idx(buffer: *mut c_void, buffers: &Buffers) -> i32 {
    buffer_slot(buffers, buffer).unwrap_or(SLOTS) as i32
}

unsafe extern "C" fn reovim_diff_set_topline(from: *mut c_void, to: *mut c_void, tabs: &DiffTabs) {
    unsafe {
        let from_buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let tab = *crate::value::window::host::current_tab();
        let src = reovim_diff_buf_idx(from_buffer, &*field(tab, tabs.buffers));
        if src == SLOTS as i32 {
            return;
        }
        if load::<i32>(tab, tabs.invalid) != 0 {
            update::reovim_ex_diffupdate(false);
        }
        // Updating the diff can rebuild the list or change the current tab.
        let tab = *crate::value::window::host::current_tab();
        let first = load::<*const Block>(tab, tabs.first);
        let mut cur = first;
        let line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let to_line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::TOPLINE);
        let to_fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::TOPFILL);
        let to_buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let last = reovim_state::typed_refs::BufferRef::from_raw_unchecked(to_buffer)
            .read(reovim_state::typed_refs::buf::LINES);
        *to_fill = 0;
        while let Some(block) = cur.as_ref() {
            if line <= block.line[src as usize] + block.count[src as usize] {
                break;
            }
            cur = block.next;
        }
        if let Some(block) = cur.as_ref() {
            let buffers = &*field(tab, tabs.buffers);
            let dst = reovim_diff_buf_idx(to_buffer, buffers);
            if dst == SLOTS as i32 {
                return;
            }
            *to_line = line + (block.line[dst as usize] - block.line[src as usize]);
            if line >= block.line[src as usize] {
                (*to_line, *to_fill) = reovim_calculate_topfill_and_topline(
                    first,
                    buffers,
                    src,
                    dst,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
                        .read(reovim_state::typed_refs::win::TOPFILL),
                    *tabs.flags & 1 != 0,
                );
            }
        } else {
            *to_line = last
                - (reovim_state::typed_refs::BufferRef::from_raw_unchecked(from_buffer)
                    .read(reovim_state::typed_refs::buf::LINES)
                    - line);
        }
        let botfill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::BOTFILL);
        *botfill = *to_line > last;
        if *botfill {
            *to_line = last;
        }
        if *to_line < 1 {
            *to_line = 1;
            *to_fill = 0;
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(to);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs_win(to);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(to, false);
        crate::value::window::eval_retired::reovim_window_folding(
            to,
            *to_line,
            to_line,
            ptr::null_mut(),
        );
    }
}

unsafe extern "C" fn reovim_diff_check_sanity(
    block: &Block,
    buffers: &Buffers,
    line_count: usize,
) -> bool {
    active_slots(buffers).all(|slot| {
        let last = i64::from(block.line[slot]) + i64::from(block.count[slot]) - 1;
        last <= i64::from(unsafe { load::<i32>(buffers[slot], line_count) })
    })
}

#[repr(C)]
pub(crate) struct DiffTabs {
    pub(super) buffers: usize,
    pub(super) invalid: usize,
    pub(super) update: usize,
    pub(super) first: usize,
    pub(super) flags: *mut i32,
    pub(super) match_limit: *const i32,
}

use status::reovim_diff_redraw as diff_redraw;

impl DiffTabs {
    unsafe fn slot(&self, tab: *mut c_void, buffer: *mut c_void) -> Option<usize> {
        let slots = unsafe { &*field::<Buffers>(tab, self.buffers) };
        buffer_slot(slots, buffer)
    }

    unsafe fn set_slot(&self, tab: *mut c_void, slot: usize, buffer: *mut c_void) {
        unsafe {
            (*field::<Buffers>(tab, self.buffers))[slot] = buffer;
            *field::<i32>(tab, self.invalid) = 1;
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_buf_add(buffer: *mut c_void, tabs: &DiffTabs) -> bool {
    unsafe {
        let tab = *crate::value::window::host::current_tab();
        if tabs.slot(tab, buffer).is_some() {
            return true;
        }
        let Some(slot) = tabs.slot(tab, ptr::null_mut()) else {
            return false;
        };
        tabs.set_slot(tab, slot, buffer);
        diff_redraw(true);
        true
    }
}

unsafe extern "C" fn reovim_diff_buf_adjust(win: *mut c_void, tabs: &DiffTabs) -> bool {
    unsafe {
        let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::DIFF)
            != 0
        {
            return reovim_diff_buf_add(buf, tabs);
        }
        let mut other = *crate::value::window::host::first_win();
        while !other.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(other)
                .read(reovim_state::typed_refs::win::BUFFER)
                == buf
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(other)
                    .read(reovim_state::typed_refs::win::DIFF)
                    != 0
            {
                return true;
            }
            other = reovim_state::typed_refs::WindowRef::from_raw_unchecked(other)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        let tab = *crate::value::window::host::current_tab();
        if let Some(slot) = tabs.slot(tab, buf) {
            tabs.set_slot(tab, slot, ptr::null_mut());
            diff_redraw(true);
        }
        true
    }
}

unsafe extern "C" fn reovim_diff_buf_clear(tabs: &DiffTabs) {
    unsafe {
        for slot in 0..SLOTS {
            let tab = *crate::value::window::host::current_tab();
            if !(*field::<Buffers>(tab, tabs.buffers))[slot].is_null() {
                tabs.set_slot(tab, slot, ptr::null_mut());
                diff_redraw(true);
            }
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_buf_delete(
    buf: *mut c_void,
    tabs: &DiffTabs,
    redraw: *mut bool,
    valid: i32,
) {
    unsafe {
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if let Some(slot) = tabs.slot(tab, buf) {
                tabs.set_slot(tab, slot, ptr::null_mut());
                if tab == *crate::value::window::host::current_tab() {
                    *redraw = true;
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                        *crate::value::window::host::current_win(),
                        valid,
                    );
                }
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_invalidate(buf: *mut c_void, tabs: &DiffTabs) {
    unsafe {
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if tabs.slot(tab, buf).is_some() {
                *field::<i32>(tab, tabs.invalid) = 1;
                if tab == *crate::value::window::host::current_tab() {
                    diff_redraw(true);
                }
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_mode_buf(buffer: *mut c_void, tabs: &DiffTabs) -> bool {
    unsafe {
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if tabs.slot(tab, buffer).is_some() {
                return true;
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        false
    }
}

impl DiffTabs {
    unsafe fn current_head(&self) -> *const Block {
        unsafe { load(*crate::value::window::host::current_tab(), self.first) }
    }

    unsafe fn updated_head(&self) -> *const Block {
        unsafe {
            if load::<i32>(*crate::value::window::host::current_tab(), self.invalid) != 0 {
                update::reovim_ex_diffupdate(false);
            }
            self.current_head()
        }
    }
}

// The caller keeps the list live and unchanged for the duration of the traversal.
unsafe fn blocks(first: Option<&Block>) -> impl Iterator<Item = &Block> {
    core::iter::successors(first, |block| unsafe { block.next.as_ref() })
}

unsafe extern "C" fn reovim_diff_move_to(dir: i32, count: i32, tabs: &DiffTabs) -> bool {
    use crate::value::mbyte::Position;
    unsafe {
        let mut line = load::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        )
        .line;
        let Some(slot) = tabs.slot(
            *crate::value::window::host::current_tab(),
            *crate::value::window::host::current_buf(),
        ) else {
            return false;
        };
        if tabs.current_head().is_null() {
            return false;
        }
        let Some(first) = tabs.updated_head().as_ref() else {
            return false;
        };
        for _ in 0..count {
            let next = match dir {
                1 => blocks(Some(first)).find(|b| b.line[slot] > line),
                -1 if line > first.line[slot] => blocks(Some(first))
                    .find(|b| b.next.as_ref().is_none_or(|n| n.line[slot] >= line)),
                _ => None,
            };
            let Some(block) = next else {
                break;
            };
            line = block.line[slot];
        }
        line = line.min(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::LINES),
        );
        if line
            == load::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            )
            .line
        {
            return false;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        let cursor = field::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        );
        (*cursor).line = line;
        (*cursor).col = 0;
        true
    }
}

unsafe fn diff_get_corresponding_line_int(source: *mut c_void, line: i32, tabs: &DiffTabs) -> i32 {
    unsafe {
        let tab = *crate::value::window::host::current_tab();
        let (Some(src), Some(dst)) = (
            tabs.slot(tab, source),
            tabs.slot(tab, *crate::value::window::host::current_buf()),
        ) else {
            return line;
        };
        if tabs.current_head().is_null() {
            return line;
        }
        let head = tabs.updated_head();
        let cursor = load::<crate::value::mbyte::Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        )
        .line;
        let mut offset = 0;
        for b in blocks(head.as_ref()) {
            if line < b.line[src] {
                break;
            }
            if line < b.line[src] + b.count[src] {
                return b.line[dst] + (line - b.line[src]).min(b.count[dst]);
            }
            // Keep the target cursor in an insertion when switching windows repeatedly.
            if line == b.line[src]
                && b.count[src] == 0
                && (b.line[dst]..b.line[dst] + b.count[dst]).contains(&cursor)
            {
                return cursor;
            }
            offset = (b.line[src] + b.count[src]) - (b.line[dst] + b.count[dst]);
        }
        line - offset
    }
}

unsafe extern "C" fn reovim_diff_get_corresponding_line(
    source: *mut c_void,
    line: i32,
    tabs: &DiffTabs,
) -> i32 {
    unsafe {
        let mapped = diff_get_corresponding_line_int(source, line, tabs);
        mapped.min(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::LINES),
        )
    }
}

unsafe extern "C" fn reovim_diff_lnum_win(line: i32, target: *mut c_void, tabs: &DiffTabs) -> i32 {
    unsafe {
        let Some(src) = tabs.slot(
            *crate::value::window::host::current_tab(),
            *crate::value::window::host::current_buf(),
        ) else {
            return 0;
        };
        let head = tabs.updated_head();
        let dest = reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let Some(b) = blocks(head.as_ref()).find(|b| line <= b.line[src] + b.count[src]) else {
            return reovim_state::typed_refs::BufferRef::from_raw_unchecked(dest)
                .read(reovim_state::typed_refs::buf::LINES)
                - (reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::LINES)
                    - line);
        };
        let Some(dst) = tabs.slot(*crate::value::window::host::current_tab(), dest) else {
            return 0;
        };
        (line + (b.line[dst] - b.line[src])).min(b.line[dst] + b.count[dst])
    }
}

unsafe extern "C" fn reovim_diff_infold(
    win: *mut c_void,
    line: i32,
    context: *const i32,
    tabs: &DiffTabs,
) -> bool {
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::DIFF)
            == 0
        {
            return false;
        }
        let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let slots = &*field::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let Some(slot) = buffer_slot(slots, buf) else {
            return false;
        };
        if !slots.iter().any(|&b| !b.is_null() && b != buf) {
            return false;
        }
        let head = tabs.updated_head();
        let context = i64::from(*context);
        for b in blocks(head.as_ref()) {
            let start = i64::from(b.line[slot]);
            if start - context > i64::from(line) {
                break;
            }
            if start + i64::from(b.count[slot]) + context > i64::from(line) {
                return false;
            }
        }
        true
    }
}
