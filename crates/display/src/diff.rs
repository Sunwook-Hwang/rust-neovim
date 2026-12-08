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
use core::{ffi::c_void, ops::Range, ptr};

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

/// Safe, copyable snapshot of a `Block`'s line/count geometry across all diff buffer slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlockSpan {
    line: [i32; SLOTS],
    count: [i32; SLOTS],
}

impl BlockSpan {
    #[inline]
    fn from_block(block: &Block) -> Self {
        Self {
            line: block.line,
            count: block.count,
        }
    }

    #[inline]
    fn max_diff_length(&self, active_mask: u8) -> i32 {
        active_indices(active_mask).fold(0, |max, i| max.max(self.count[i]))
    }

    fn within_linematch_limit(&self, active_mask: u8, enabled: bool, limit: i32) -> bool {
        enabled
            && active_indices(active_mask)
                .try_fold(0i64, |total, i| {
                    let count = self.count[i];
                    (count >= 0).then_some(total + i64::from(count))
                })
                .is_some_and(|total| total <= i64::from(limit))
    }

    fn copy_entry_from(
        prev: Option<&BlockSpan>,
        dst_block: &mut BlockSpan,
        src: usize,
        dst: usize,
    ) {
        let offset = prev.map_or(0, |p| {
            (p.line[src] + p.count[src]) - (p.line[dst] + p.count[dst])
        });
        dst_block.line[dst] = dst_block.line[src] - offset;
        dst_block.count[dst] = dst_block.count[src];
    }
}

#[inline]
fn active_mask(buffers: &Buffers) -> u8 {
    let mut mask = 0u8;
    for (i, b) in buffers.iter().enumerate() {
        if !b.is_null() {
            mask |= 1u8 << i;
        }
    }
    mask
}

#[inline]
fn active_indices(mask: u8) -> impl Iterator<Item = usize> {
    (0..SLOTS).filter(move |&i| (mask & (1u8 << i)) != 0)
}

fn active_slots(buffers: &Buffers) -> impl Iterator<Item = usize> + '_ {
    (0..SLOTS).filter(|&i| !buffers[i].is_null())
}

/// Collect a linked list of live `Block`s into a Safe `Vec<BlockSpan>`.
unsafe fn collect_spans(mut cur: *const Block) -> Vec<BlockSpan> {
    let mut spans = Vec::new();
    // SAFETY: Caller guarantees the linked list starting at `cur` is valid and immutable for this call.
    unsafe {
        while let Some(block) = cur.as_ref() {
            spans.push(BlockSpan::from_block(block));
            cur = block.next;
        }
    }
    spans
}

unsafe extern "C" fn reovim_diff_copy_entry(
    prev: *const Block,
    block: *mut Block,
    src: i32,
    dst: i32,
) {
    let (src, dst) = (src as usize, dst as usize);
    // SAFETY: Caller passes optional `prev` and live mutable `block`.
    unsafe {
        let prev_span = prev.as_ref().map(BlockSpan::from_block);
        let mut span = BlockSpan::from_block(&*block);
        BlockSpan::copy_entry_from(prev_span.as_ref(), &mut span, src, dst);
        (*block).line[dst] = span.line[dst];
        (*block).count[dst] = span.count[dst];
    }
}

unsafe extern "C" fn reovim_diff_linematch(
    block: *const Block,
    buffers: &Buffers,
    enabled: bool,
    limit: i32,
) -> bool {
    // SAFETY: Caller passes a live `Block` pointer.
    let span = unsafe { BlockSpan::from_block(&*block) };
    span.within_linematch_limit(active_mask(buffers), enabled, limit)
}

extern "C" fn reovim_get_max_diff_length(block: &Block, buffers: &Buffers) -> i32 {
    BlockSpan::from_block(block).max_diff_length(active_mask(buffers))
}

unsafe fn link(first: *mut *mut Block, prev: *mut Block, next: *mut Block) {
    // SAFETY: Caller passes valid list head pointer `first` and optional predecessor `prev`.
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
    // SAFETY: `xcalloc` returns zeroed memory for `Block`; `first`/`prev`/`next` are valid list links.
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
    // SAFETY: `block` was allocated by `reovim_diff_alloc_new` and is owned by the caller.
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
    // SAFETY: `block` is a live node in the list headed by `first` with predecessor `prev`.
    unsafe {
        let next = (*block).next;
        reovim_clear_diffblock(block);
        link(first, prev, next);
        next
    }
}

unsafe extern "C" fn reovim_diff_clear(first: *mut *mut Block) {
    // SAFETY: `first` points to the head of a valid `Block` linked list.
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

/// Partition a diff block according to linematch `decisions` into one or more `BlockSpan`s.
fn plan_linematch_blocks(initial: BlockSpan, active_mask: u8, decisions: &[i32]) -> Vec<BlockSpan> {
    let mut lines = initial.line;
    let mut first = initial;
    for slot in active_indices(active_mask) {
        first.count[slot] = 0;
    }
    let mut out = vec![first];
    for (i, &decision) in decisions.iter().enumerate() {
        if i > 0 && decision != decisions[i - 1] {
            let mut next = BlockSpan {
                line: [0; SLOTS],
                count: [0; SLOTS],
            };
            for slot in active_indices(active_mask) {
                next.line[slot] = lines[slot];
            }
            out.push(next);
        }
        let current = out.last_mut().expect("non-empty linematch plan");
        for (bit, slot) in active_indices(active_mask).enumerate() {
            if decision & (1 << bit) != 0 {
                current.count[slot] += 1;
                lines[slot] += 1;
            }
        }
    }
    out
}

/// RAII guard owning temporary `File` buffers allocated by `reovim_diff_write_buffer`.
struct OwnedDiffFiles {
    files: [File; SLOTS],
    used: usize,
}

impl OwnedDiffFiles {
    fn new() -> Self {
        Self {
            files: [File {
                data: ptr::null_mut(),
                size: 0,
            }; SLOTS],
            used: 0,
        }
    }
}

impl Drop for OwnedDiffFiles {
    fn drop(&mut self) {
        // SAFETY: Every `File::data` in `files[..used]` was allocated by `reovim_diff_write_buffer` or is null.
        unsafe {
            for file in &self.files[..self.used] {
                xfree(file.data.cast());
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
    let mut owned = OwnedDiffFiles::new();
    let mut lengths = [0; SLOTS];
    let mask = active_mask(buffers);
    // SAFETY: Caller passes a live `block`, live `buffers`, and valid list head `first`.
    unsafe {
        let initial = BlockSpan::from_block(&*block);
        for slot in active_slots(buffers) {
            let count = initial.count[slot];
            if count > 0 {
                let start = initial.line[slot];
                if !engine::reovim_diff_write_buffer(
                    buffers[slot],
                    &mut owned.files[owned.used],
                    start,
                    start + (count - 1),
                    ignore_case,
                ) {
                    return;
                }
            }
            lengths[owned.used] = count;
            owned.used += 1;
        }
        let used = owned.used;
        let decisions = linematch_nbuffers(&owned.files[..used], &lengths[..used], white);
        drop(owned);
        if decisions.is_empty() && lengths[..used].iter().any(|&n| n > 0) {
            (*block).matched = true;
            return;
        }
        let planned = plan_linematch_blocks(initial, mask, &decisions);
        let mut cur = block;
        for (i, span) in planned.iter().enumerate() {
            if i > 0 {
                cur = reovim_diff_alloc_new(first, cur, (*cur).next);
            }
            (*cur).matched = true;
            (*cur).line = span.line;
            (*cur).count = span.count;
        }
    }
}

/// Return the slice range of the adjacent diff-block group containing `line`.
fn find_top_diff_group(spans: &[BlockSpan], slot: usize, line: i32) -> Option<Range<usize>> {
    let mut start = 0usize;
    let mut found = false;
    for (idx, block) in spans.iter().enumerate() {
        let end = block.line[slot] + block.count[slot];
        found |= (block.line[slot]..=end).contains(&line);
        let next_idx = idx + 1;
        let adjacent = spans
            .get(next_idx)
            .is_some_and(|next| next.line[slot] == end);
        if !adjacent {
            if found {
                return Some(start..next_idx);
            }
            start = next_idx;
        }
    }
    None
}

/// Pure Safe Rust calculation of `(topline, topfill)` in destination window `dst` matching
/// `(line, fill)` in source window `src`.
fn calculate_topfill_and_topline_spans(
    spans: &[BlockSpan],
    active_mask: u8,
    src: usize,
    dst: usize,
    line: i32,
    fill: i32,
    filler: bool,
) -> (i32, i32) {
    let Some(group) = find_top_diff_group(spans, src, line) else {
        return (1, 0);
    };
    // Distance in screen rows from the start of the group in the source window.
    let mut passed = 0;
    for (offset, block) in spans[group.start..].iter().enumerate() {
        if block.line[src] + block.count[src] > line {
            if group.start + offset != group.end {
                passed += line - block.line[src];
            }
            break;
        }
        passed += block.max_diff_length(active_mask);
    }
    passed = (passed - fill).max(0);

    let mut target = spans[group.start].line[dst];
    let mut left = passed;
    for block in &spans[group.clone()] {
        if left <= 0 {
            break;
        }
        target += left.min(block.count[dst]);
        left -= left.min(block.max_diff_length(active_mask));
    }
    if !filler {
        return (target, 0);
    }
    let mut rows = 0;
    for block in &spans[group.start..] {
        if block.line[dst] + block.count[dst] > target {
            rows += (target - block.line[dst]).max(0);
            break;
        }
        rows += block.max_diff_length(active_mask);
    }
    (target, rows - passed)
}

fn buffer_slot(buffers: &Buffers, buffer: *mut c_void) -> Option<usize> {
    buffers.iter().position(|&b| b == buffer)
}

extern "C" fn reovim_diff_buf_idx(buffer: *mut c_void, buffers: &Buffers) -> i32 {
    buffer_slot(buffers, buffer).unwrap_or(SLOTS) as i32
}

/// Compute target line for `[c` / `]c` motion across `spans`.
fn next_diff_line_in_spans(
    spans: &[BlockSpan],
    slot: usize,
    mut line: i32,
    dir: i32,
    count: i32,
) -> i32 {
    let Some(first) = spans.first() else {
        return line;
    };
    for _ in 0..count {
        let next = match dir {
            1 => spans.iter().find(|b| b.line[slot] > line),
            -1 if line > first.line[slot] => spans
                .iter()
                .enumerate()
                .find(|(idx, _)| spans.get(idx + 1).is_none_or(|n| n.line[slot] >= line))
                .map(|(_, b)| b),
            _ => None,
        };
        let Some(block) = next else {
            break;
        };
        line = block.line[slot];
    }
    line
}

/// Map `line` from `src` buffer slot to its corresponding line in `dst` buffer slot.
fn corresponding_line_in_spans(
    spans: &[BlockSpan],
    src: usize,
    dst: usize,
    line: i32,
    cursor: i32,
) -> i32 {
    let mut offset = 0;
    for b in spans {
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

/// Map `line` from `src` to `dst` using the first diff block ending at or after `line`.
fn lnum_for_win_in_spans(spans: &[BlockSpan], src: usize, dst: usize, line: i32) -> Option<i32> {
    let b = spans.iter().find(|b| line <= b.line[src] + b.count[src])?;
    Some((line + (b.line[dst] - b.line[src])).min(b.line[dst] + b.count[dst]))
}

/// Return `true` when `line` in `slot` lies outside `context` lines of every diff block.
fn is_line_in_fold(spans: &[BlockSpan], slot: usize, line: i32, context: i64) -> bool {
    for b in spans {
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

unsafe extern "C" fn reovim_diff_set_topline(from: *mut c_void, to: *mut c_void, tabs: &DiffTabs) {
    // SAFETY: Caller passes live window pointers `from` and `to` and verified `tabs` offsets.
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
        let spans = collect_spans(first);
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
        let src_idx = src as usize;
        if let Some(block) = spans
            .iter()
            .find(|b| line <= b.line[src_idx] + b.count[src_idx])
        {
            let buffers = &*field(tab, tabs.buffers);
            let dst = reovim_diff_buf_idx(to_buffer, buffers);
            if dst == SLOTS as i32 {
                return;
            }
            let dst_idx = dst as usize;
            *to_line = line + (block.line[dst_idx] - block.line[src_idx]);
            if line >= block.line[src_idx] {
                (*to_line, *to_fill) = calculate_topfill_and_topline_spans(
                    &spans,
                    active_mask(buffers),
                    src_idx,
                    dst_idx,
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
        // SAFETY: Every active `buffers[slot]` is a live buffer with valid `line_count` field.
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
        // SAFETY: `tab` is a live `tabpage_T` with verified `self.buffers` offset.
        let slots = unsafe { &*field::<Buffers>(tab, self.buffers) };
        buffer_slot(slots, buffer)
    }

    unsafe fn set_slot(&self, tab: *mut c_void, slot: usize, buffer: *mut c_void) {
        // SAFETY: `tab` is a live `tabpage_T` with verified `self.buffers` and `self.invalid` offsets.
        unsafe {
            (*field::<Buffers>(tab, self.buffers))[slot] = buffer;
            *field::<i32>(tab, self.invalid) = 1;
        }
    }

    unsafe fn current_head(&self) -> *const Block {
        // SAFETY: Current tabpage is live with verified `self.first` offset.
        unsafe { load(*crate::value::window::host::current_tab(), self.first) }
    }

    unsafe fn updated_head(&self) -> *const Block {
        // SAFETY: Current tabpage is live; `reovim_ex_diffupdate` updates diff blocks in place.
        unsafe {
            if load::<i32>(*crate::value::window::host::current_tab(), self.invalid) != 0 {
                update::reovim_ex_diffupdate(false);
            }
            self.current_head()
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_buf_add(buffer: *mut c_void, tabs: &DiffTabs) -> bool {
    // SAFETY: Caller passes a live `buffer` pointer and valid `tabs` descriptor.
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
    // SAFETY: Caller passes a live window pointer `win` and valid `tabs` descriptor.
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
    // SAFETY: Current tabpage is live and `tabs` offsets are verified.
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
    // SAFETY: Caller passes a live `buf` pointer, writable `redraw`, and valid `tabs`.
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
    // SAFETY: Caller passes a live `buf` pointer and valid `tabs`.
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
    // SAFETY: Caller passes a live `buffer` pointer and valid `tabs`.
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

unsafe extern "C" fn reovim_diff_move_to(dir: i32, count: i32, tabs: &DiffTabs) -> bool {
    use crate::value::mbyte::Position;
    // SAFETY: Current window, buffer, and tabpage are live editor objects.
    unsafe {
        let cur_line = load::<Position>(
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
        let spans = collect_spans(tabs.updated_head());
        if spans.is_empty() {
            return false;
        }
        let max_line = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::LINES);
        let line = next_diff_line_in_spans(&spans, slot, cur_line, dir, count).min(max_line);
        if line == cur_line {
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

unsafe extern "C" fn reovim_diff_get_corresponding_line(
    source: *mut c_void,
    line: i32,
    tabs: &DiffTabs,
) -> i32 {
    // SAFETY: Caller passes a live `source` buffer and valid `tabs`; editor globals are live.
    unsafe {
        let tab = *crate::value::window::host::current_tab();
        let cur_buf = *crate::value::window::host::current_buf();
        let max_line = reovim_state::typed_refs::BufferRef::from_raw_unchecked(cur_buf)
            .read(reovim_state::typed_refs::buf::LINES);
        let mapped = match (tabs.slot(tab, source), tabs.slot(tab, cur_buf)) {
            (Some(src), Some(dst)) if !tabs.current_head().is_null() => {
                let spans = collect_spans(tabs.updated_head());
                let cursor = load::<crate::value::mbyte::Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                )
                .line;
                corresponding_line_in_spans(&spans, src, dst, line, cursor)
            }
            _ => line,
        };
        mapped.min(max_line)
    }
}

unsafe extern "C" fn reovim_diff_lnum_win(line: i32, target: *mut c_void, tabs: &DiffTabs) -> i32 {
    // SAFETY: Caller passes a live `target` window and valid `tabs`; editor globals are live.
    unsafe {
        let tab = *crate::value::window::host::current_tab();
        let cur_buf = *crate::value::window::host::current_buf();
        let Some(src) = tabs.slot(tab, cur_buf) else {
            return 0;
        };
        let spans = collect_spans(tabs.updated_head());
        let dest = reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let Some(dst) = tabs.slot(tab, dest) else {
            // Preserve original fallback order: if no block matches, compute from buffer lengths
            // before checking whether `dest` is in `tabs`.
            if spans.iter().any(|b| line <= b.line[src] + b.count[src]) {
                return 0;
            }
            let dest_lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(dest)
                .read(reovim_state::typed_refs::buf::LINES);
            let cur_lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(cur_buf)
                .read(reovim_state::typed_refs::buf::LINES);
            return dest_lines - (cur_lines - line);
        };
        if let Some(mapped) = lnum_for_win_in_spans(&spans, src, dst, line) {
            return mapped;
        }
        let dest_lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(dest)
            .read(reovim_state::typed_refs::buf::LINES);
        let cur_lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(cur_buf)
            .read(reovim_state::typed_refs::buf::LINES);
        dest_lines - (cur_lines - line)
    }
}

unsafe extern "C" fn reovim_diff_infold(
    win: *mut c_void,
    line: i32,
    context: *const i32,
    tabs: &DiffTabs,
) -> bool {
    // SAFETY: Caller passes a live window `win`, readable `context`, and valid `tabs`.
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
        let spans = collect_spans(tabs.updated_head());
        is_line_in_fold(&spans, slot, line, i64::from(*context))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(l0: i32, c0: i32, l1: i32, c1: i32) -> BlockSpan {
        let mut s = BlockSpan {
            line: [0; SLOTS],
            count: [0; SLOTS],
        };
        s.line[0] = l0;
        s.count[0] = c0;
        s.line[1] = l1;
        s.count[1] = c1;
        s
    }

    #[test]
    fn block_span_copy_entry_and_linematch_limit() {
        let prev = span(2, 3, 2, 1); // end src=5, end dst=3 -> offset=2
        let mut cur = span(10, 4, 0, 0);
        BlockSpan::copy_entry_from(Some(&prev), &mut cur, 0, 1);
        assert_eq!(cur.line[1], 8);
        assert_eq!(cur.count[1], 4);

        let mask = 0b11u8;
        assert_eq!(prev.max_diff_length(mask), 3);
        assert!(prev.within_linematch_limit(mask, true, 4));
        assert!(!prev.within_linematch_limit(mask, true, 3));
        assert!(!prev.within_linematch_limit(mask, false, 100));
    }

    #[test]
    fn plan_linematch_blocks_splits_on_decision_transitions() {
        let initial = span(5, 3, 10, 2);
        // Decisions: both(3), src-only(1), src-only(1), both(3)
        let planned = plan_linematch_blocks(initial, 0b11, &[3, 1, 1, 3]);
        assert_eq!(planned.len(), 3);
        assert_eq!(
            (
                planned[0].line[0],
                planned[0].count[0],
                planned[0].line[1],
                planned[0].count[1]
            ),
            (5, 1, 10, 1)
        );
        assert_eq!(
            (
                planned[1].line[0],
                planned[1].count[0],
                planned[1].line[1],
                planned[1].count[1]
            ),
            (6, 2, 11, 0)
        );
        assert_eq!(
            (
                planned[2].line[0],
                planned[2].count[0],
                planned[2].line[1],
                planned[2].count[1]
            ),
            (8, 1, 11, 1)
        );
    }

    #[test]
    fn top_diff_group_and_topfill_calculation() {
        // Two adjacent blocks in slot 0: [5..7) and [7..10), then a separate block [20..22).
        let spans = [span(5, 2, 5, 4), span(7, 3, 9, 1), span(20, 2, 20, 2)];
        assert_eq!(find_top_diff_group(&spans, 0, 6), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 10), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 15), None);
        assert_eq!(find_top_diff_group(&spans, 0, 21), Some(2..3));

        // Line 7 in slot 0 is 4 screen rows into the group (max(2,4)=4).
        // In slot 1, block 0 has 4 lines (5..9), so target is line 9 with 0 filler.
        let (target, fill) = calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 7, 0, true);
        assert_eq!((target, fill), (9, 0));
        // With filler disabled, fill is always 0.
        let (target_nf, fill_nf) =
            calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 6, 0, false);
        assert_eq!((target_nf, fill_nf), (6, 0));
    }

    #[test]
    fn diff_navigation_mapping_and_fold_context() {
        let spans = [span(5, 2, 5, 4), span(15, 0, 17, 3)];
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 1), 5);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 2), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 20, -1, 1), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 15, -1, 1), 5);

        // Inside block 0: line 6 -> 5 + min(1, 4) = 6.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 6, 1), 6);
        // After block 0, before block 1: offset = (5+2)-(5+4) = -2 -> line 10 -> 12.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 10, 1), 12);
        // Insertion at line 15 keeps target cursor if inside [17..20).
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 15, 18), 18);

        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 6), Some(6));
        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 30), None);

        // Fold context = 2 around block 0 [5..7): lines 3..8 not in fold, line 2 and line 9 in fold.
        assert!(is_line_in_fold(&spans, 0, 2, 2));
        assert!(!is_line_in_fold(&spans, 0, 3, 2));
        assert!(!is_line_in_fold(&spans, 0, 8, 2));
        assert!(is_line_in_fold(&spans, 0, 9, 2));
    }
}
