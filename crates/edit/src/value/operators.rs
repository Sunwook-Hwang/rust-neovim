//! Operators (ops.c).
#[path = "operators_retired.rs"]
pub mod retired;
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;
use crate::value::mbyte::Position;
use core::cell::Cell;
use core::ffi::c_void;
use core::mem::offset_of;
use core::ptr;
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf,
    win,
};
use retired::ops_hf;

// Compile-time verification that `Command` (`cmdarg_T`) and `OperatorArguments` (`oparg_T`)
// match the pinned C ABI offsets previously accessed via raw byte offsets.
const _: () = assert!(offset_of!(Command, operator) == 0);
const _: () = assert!(offset_of!(Command, character) == 12);
const _: () = assert!(offset_of!(Command, next) == 16);
const _: () = assert!(offset_of!(Command, count) == 64);
const _: () = assert!(offset_of!(Command, count_one) == 68);
const _: () = assert!(offset_of!(Command, argument) == 72);
const _: () = assert!(offset_of!(Command, result) == 76);

const _: () = assert!(offset_of!(OperatorArguments, operation) == 0);
const _: () = assert!(offset_of!(OperatorArguments, register) == 4);
const _: () = assert!(offset_of!(OperatorArguments, motion) == 8);
const _: () = assert!(offset_of!(OperatorArguments, force) == 12);
const _: () = assert!(offset_of!(OperatorArguments, use_register_one) == 16);
const _: () = assert!(offset_of!(OperatorArguments, inclusive) == 17);
const _: () = assert!(offset_of!(OperatorArguments, end_adjusted) == 18);
const _: () = assert!(offset_of!(OperatorArguments, start) == 20);
const _: () = assert!(offset_of!(OperatorArguments, end) == 32);
const _: () = assert!(offset_of!(OperatorArguments, line_count) == 56);
const _: () = assert!(offset_of!(OperatorArguments, empty) == 60);
const _: () = assert!(offset_of!(OperatorArguments, visual) == 61);
const _: () = assert!(offset_of!(OperatorArguments, start_column) == 64);
const _: () = assert!(offset_of!(OperatorArguments, end_column) == 68);
const _: () = assert!(offset_of!(OperatorArguments, exclude_whitespace) == 80);

/// `offsetof(buf_T, b_ml.ml_line_textlen)` (`int`).
const BUF_ML_LINE_TEXTLEN: FieldOffset<BufferTag, i32> = FieldOffset::new(44);
/// `offsetof(buf_T, b_visual.vi_end)` (`pos_T`).
const BUF_VISUAL_END: FieldOffset<BufferTag, Position> = FieldOffset::new(1436);
/// `offsetof(buf_T, b_op_start_orig)` (`pos_T`).
const BUF_OP_START_ORIG: FieldOffset<BufferTag, Position> = FieldOffset::new(7716);
/// `offsetof(buf_T, b_p_fp)` (`char *`).
const BUF_P_FP: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10512);
/// `offsetof(buf_T, b_p_nf)` (`char *`).
const BUF_P_NF: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10592);
/// `kOptVeFlagNone | kOptVeFlagNoneU` masked off by `get_ve_flags`.
const VE_VIRTUAL_MASK: u32 = 48;

#[inline]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("live curwin")
}

#[inline]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("live curwin")
}

#[inline]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("live curbuf")
}

#[inline]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("live curbuf")
}

#[inline]
fn cursor_pos() -> Position {
    crate::cursor::cursor_pos(crate::cursor::curwin())
}

#[inline]
fn with_cursor_mut<R>(f: impl FnOnce(&mut Position) -> R) -> R {
    crate::cursor::with_cursor_mut(crate::cursor::curwin(), f)
}

#[inline]
fn set_cursor_pos(pos: Position) {
    with_cursor_mut(|cur| *cur = pos);
}

#[inline]
fn global_rw_at<T: Copy, const N: usize, const OFFSET: usize>(
    slot: &reovim_base::SyncCell<crate::startup::globals_retired::Align8<N>>,
    write: Option<T>,
) -> T {
    // A `T` that does not fit the slot is a build error, never a runtime abort (#145).
    const {
        assert!(OFFSET + size_of::<T>() <= N);
        assert!(align_of::<T>() <= 8 && OFFSET.is_multiple_of(align_of::<T>()));
    };
    // SAFETY: Single-threaded editor runtime; `slot` is 8-byte aligned `Align8<N>` and bounds/alignment were checked at compile time.
    unsafe {
        let ptr = slot.get().cast::<u8>().add(OFFSET).cast::<T>();
        if let Some(val) = write {
            ptr.replace(val)
        } else {
            *ptr
        }
    }
}

#[inline]
fn read_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<crate::startup::globals_retired::Align8<N>>,
) -> T {
    global_rw_at::<T, N, 0>(slot, None)
}

#[inline]
fn write_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<crate::startup::globals_retired::Align8<N>>,
    value: T,
) {
    let _ = global_rw_at::<T, N, 0>(slot, Some(value));
}

#[inline]
fn swap_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<crate::startup::globals_retired::Align8<N>>,
    value: T,
) -> T {
    global_rw_at::<T, N, 0>(slot, Some(value))
}

#[inline]
fn cmdmod_keep_op_marks() -> bool {
    (global_rw_at::<i32, _, 8>(&crate::startup::globals_retired::cmdmod, None) & 0x0040) != 0
}

#[inline]
fn with_option_bytes<R, const N: usize>(
    slot: &reovim_base::SyncCell<crate::startup::globals_retired::Align8<N>>,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    let p = read_global::<*const core::ffi::c_char, N>(slot);
    let bytes = if p.is_null() {
        &[]
    } else {
        // SAFETY: Non-null `p` from option slot points to a valid NUL-terminated C string.
        unsafe { core::ffi::CStr::from_ptr(p).to_bytes() }
    };
    f(bytes)
}

/// Named 'cpoptions' flags (C `CPO_*`).
pub(crate) mod cpo {
    pub(crate) const EMPTYREGION: u8 = b'E';
    pub(crate) const DOLLAR: u8 = b'$';
    pub(crate) const FILTER: u8 = b'!';
    pub(crate) const JOINCOL: u8 = b'q';
    pub(crate) const JOINSP: u8 = b'j';
    pub(crate) const MATCHBSL: u8 = b'M';
    pub(crate) const REDO: u8 = b'r';
    pub(crate) const SENTENCE_JOIN: u8 = b'J';
    pub(crate) const YANK: u8 = b'y';
    pub(crate) const CHANGEW: u8 = b'_';
}

/// Whether 'cpoptions' contains `flag` (one of [`cpo`]).
#[inline]
pub(crate) fn cpo_has(flag: u8) -> bool {
    with_option_bytes(&crate::startup::globals_retired::p_cpo, |b| {
        b.contains(&flag)
    })
}

#[inline]
fn selection_first_byte() -> u8 {
    with_option_bytes(&crate::startup::globals_retired::p_sel, |b| {
        b.first().copied().unwrap_or(0)
    })
}

#[inline]
fn opfunc_is_empty() -> bool {
    with_option_bytes(&crate::startup::globals_retired::p_opfunc, <[u8]>::is_empty)
}

#[inline]
fn formatprg_is_empty() -> bool {
    with_option_bytes(&crate::startup::globals_retired::p_fp, <[u8]>::is_empty)
}

#[inline]
fn with_equalprg_bytes<R>(f: impl FnOnce(&[u8]) -> R) -> R {
    let local = curbuf_live().read_cstr_bytes(buf::EQUAL_PROGRAM);
    if !local.is_empty() {
        f(local)
    } else {
        with_option_bytes(&crate::startup::globals_retired::p_ep, f)
    }
}

#[inline]
fn ml_replace_line(lnum: i32, line: XmallocLineBuf) {
    let len = line.len();
    let newp = line.into_xmalloc_cstr();
    // SAFETY: `newp` is a freshly allocated NUL-terminated `xmalloc` buffer transferred to `ml_replace_len`.
    unsafe {
        let _ = crate::storage::memline::native::ml_replace_len(lnum, newp, len, false);
    }
}

#[inline]
fn changed_lines_full(lnum: i32, lnume: i32) {
    let b = crate::cursor::curbuf();
    // SAFETY: `curbuf` change tracking is live on the main editor thread.
    unsafe {
        crate::storage::change::retired::changed_lines(b.as_ptr(), lnum, 0, lnume, 0, true);
    }
}

#[inline]
fn u_save(top: i32, bot: i32) -> bool {
    // SAFETY: Main-thread editor runtime; `curbuf` undo state is live for `top..bot`.
    unsafe { ops_hf::u_save(top, bot) != 0 }
}

#[inline]
fn u_save_cursor() -> bool {
    let line = cursor_pos().line;
    u_save(if line > 0 { line - 1 } else { 0 }, line + 1)
}

#[inline]
fn redraw_curbuf_later(kind: i32) {
    // SAFETY: Main-thread editor runtime; screen redraw queue is live.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(kind);
    }
}

#[inline]
fn ins_char(c: i32) {
    // SAFETY: Main-thread editor runtime; `curbuf` and `curwin->w_cursor` are live.
    unsafe {
        ops_hf::ins_char(c);
    }
}

#[inline]
fn del_bytes(count: i32, fixpos: bool, use_delcombine: bool) {
    // SAFETY: Main-thread editor runtime; `curbuf` and `curwin->w_cursor` are live.
    unsafe {
        let _ = crate::storage::change::retired::del_bytes(count, fixpos, use_delcombine);
    }
}

#[inline]
fn smsg_bytes_safe(attr: i32, bytes: &[u8]) {
    crate::message::smsg_bytes(attr, bytes);
}

fn emsg_cstr(msg: &core::ffi::CStr) {
    // SAFETY: `msg` is a valid NUL-terminated static diagnostic string.
    unsafe {
        crate::message::retired::msg::emsg(msg.as_ptr().cast::<u8>());
    }
}

#[inline]
fn curwin_ve_flags() -> u32 {
    let local = curwin_live().read(win::VIRTUAL_FLAGS);
    let flags = if local != 0 {
        local
    } else {
        reovim_base::editor_globals::VE_FLAGS.get()
    };
    flags & !VE_VIRTUAL_MASK
}

#[inline]
fn is_dos_fileformat(b: LiveBuffer<'_>) -> bool {
    b.read(buf::BINARY) == 0
        && !matches!(
            b.read_cstr_bytes(buf::FORMAT).first().copied(),
            Some(b'u' | b'm')
        )
}

#[inline]
fn trailing_eol_absent(b: LiveBuffer<'_>) -> bool {
    b.read(buf::EOL) == 0 && (b.read(buf::BINARY) != 0 || b.read(buf::FIXEOL) == 0)
}

#[inline]
fn set_curbuf_op_marks(start: Position, end: Position) {
    if !cmdmod_keep_op_marks() {
        let mut b = curbuf_live_mut();
        b.write(buf::OP_START, start);
        b.write(buf::OP_END, end);
    }
}

/// Pure Safe Rust grapheme-cluster byte length at `col` within a line slice.
fn cluster_len_in_slice(line: &[u8], col: usize, arabic_shaping: bool) -> usize {
    let tail = line.get(col..).unwrap_or(&[]);
    let Some(&b0) = tail.first() else {
        return 0;
    };
    if b0 == 0 {
        return 0;
    }
    if b0 < 0x80 && tail.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    crate::grapheme::cluster_len_slice::<false>(tail, arabic_shaping, |c1, c2, state| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
    })
}

fn cluster_len_at_pos(pos: Position) -> i32 {
    let Ok(col) = usize::try_from(pos.col) else {
        return 0;
    };
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::cursor::with_buf_line(crate::cursor::curbuf(), pos.line, |line| {
        cluster_len_in_slice(line, col, arabic) as i32
    })
}

/// The character at `pos` without its composing characters, and its length in bytes.
fn base_char_at_pos(pos: Position) -> (i32, i32) {
    if pos.col == i32::MAX {
        return (0, 0);
    }
    let Ok(col) = usize::try_from(pos.col) else {
        return (0, 0);
    };
    crate::cursor::with_buf_line(crate::cursor::curbuf(), pos.line, |line| {
        if col >= line.len() {
            (0, 0)
        } else {
            let (len, c) = crate::utf8::decode_with_length_slice(&line[col..]);
            (c, len as i32)
        }
    })
}

fn gchar_at_pos(pos: Position) -> i32 {
    base_char_at_pos(pos).0
}

fn pos_line_tail_len(pos: Position) -> i32 {
    crate::cursor::buf_line_len(crate::cursor::curbuf(), pos.line) - pos.col
}

fn inc_pos_on_slice(pos: &mut Position, line: &[u8], line_count: i32, arabic_shaping: bool) -> i32 {
    if pos.col != i32::MAX
        && let Ok(col) = usize::try_from(pos.col)
        && col < line.len()
        && line[col] != 0
    {
        let len = cluster_len_in_slice(line, col, arabic_shaping);
        pos.col += len as i32;
        return if col + len < line.len() && line[col + len] != 0 {
            0
        } else {
            2
        };
    }
    if pos.line != line_count {
        pos.col = 0;
        pos.line += 1;
        pos.extra = 0;
        1
    } else {
        -1
    }
}

fn ml_inc(pos: &mut Position) -> i32 {
    let b = curbuf_live();
    let line_count = b.line_count();
    let buf_ref = b.raw();
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::cursor::with_buf_line(buf_ref, pos.line, |line| {
        inc_pos_on_slice(pos, line, line_count, arabic)
    })
}

fn dec_pos_step(pos: &mut Position) -> Option<i32> {
    pos.extra = 0;
    if pos.col == i32::MAX {
        Some(0)
    } else if pos.col > 0 {
        pos.col -= 1;
        Some(0)
    } else if pos.line > 1 {
        pos.line -= 1;
        Some(1)
    } else {
        None
    }
}

fn dec_pos_finish_on_slice(pos: &mut Position, line: &[u8], step_result: i32) -> i32 {
    if pos.col == i32::MAX || step_result == 1 {
        pos.col = line.len() as i32;
    }
    if let Ok(col_idx) = usize::try_from(pos.col) {
        pos.col -= crate::value::mbyte::utf_head_off_slice(line, col_idx) as i32;
    }
    step_result
}

fn ml_dec(pos: &mut Position) -> i32 {
    let Some(step_result) = dec_pos_step(pos) else {
        return -1;
    };
    crate::cursor::with_buf_line(crate::cursor::curbuf(), pos.line, |line| {
        dec_pos_finish_on_slice(pos, line, step_result)
    })
}

fn ml_decl(pos: &mut Position) -> i32 {
    let r = ml_dec(pos);
    if r == 1 && pos.col != 0 {
        ml_dec(pos)
    } else {
        r
    }
}

fn adjust_opend_col_on_slice(line: &[u8], col: i32, arabic_shaping: bool) -> i32 {
    let Ok(idx) = usize::try_from(col) else {
        return col;
    };
    if idx >= line.len() || line[idx] == 0 {
        return col;
    }
    let head_idx = idx - crate::value::mbyte::utf_head_off_slice(line, idx);
    let clen = cluster_len_in_slice(line, head_idx, arabic_shaping);
    head_idx as i32 + clen as i32 - 1
}

const EMPTY_REDO_VISUAL: RedoVisual = RedoVisual {
    rv_mode: 0,
    rv_line_count: 0,
    rv_vcol: 0,
    rv_count: 0,
    rv_arg: 0,
};

std::thread_local! {
    /// Safe Rust thread-local state for redoing Visual-mode operators, replacing the
    /// `reovim_redo_VIsual` `SyncCell<RedoVisual>` global.
    static REDO_VISUAL: Cell<RedoVisual> = const { Cell::new(EMPTY_REDO_VISUAL) };
}

fn redo_visual_get() -> RedoVisual {
    REDO_VISUAL.with(Cell::get)
}

fn redo_visual_set(rv: RedoVisual) {
    REDO_VISUAL.with(|cell| cell.set(rv));
}

/// Unwind-safe RAII guard that snapshots and restores `REDO_VISUAL` around `'operatorfunc'`.
struct RedoVisualGuard {
    saved: RedoVisual,
}

impl RedoVisualGuard {
    fn save() -> Self {
        Self {
            saved: redo_visual_get(),
        }
    }
}

/// Safe Rust line builder that assembles edited buffer lines in a `Vec<u8>` and hands off a
/// NUL-terminated `xmalloc` buffer to `ml_replace` at a single centralized FFI boundary.
pub(crate) struct XmallocLineBuf(Vec<u8>);

impl XmallocLineBuf {
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self(Vec::with_capacity(cap))
    }

    pub(crate) fn from_slice(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }

    pub(crate) fn from_vec(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub(crate) fn push_slice(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub(crate) fn push_repeat(&mut self, byte: u8, count: usize) {
        self.0.resize(self.0.len() + count, byte);
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Allocates a NUL-terminated `xmalloc` buffer containing the assembled bytes for `ml_replace`.
    pub(crate) fn into_xmalloc_cstr(self) -> *mut u8 {
        let len = self.0.len();
        // SAFETY: `xmalloc` returns a freshly allocated, non-overlapping writable buffer of `len + 1` bytes.
        unsafe {
            let ptr = crate::foundations::memory_retired::xmalloc(len + 1).cast::<u8>();
            ptr::copy_nonoverlapping(self.0.as_ptr(), ptr, len);
            *ptr.add(len) = 0;
            ptr
        }
    }
}

/// Pure Safe Rust builder for right-shifted block lines in `shift_block`.
fn build_shift_right_line(
    old_line: &[u8],
    prefix_len: usize,
    tabs: usize,
    spaces: usize,
    tail_offset: usize,
) -> XmallocLineBuf {
    let tail = old_line.get(tail_offset..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(prefix_len + tabs + spaces + tail.len());
    out.push_slice(&old_line[..prefix_len.min(old_line.len())]);
    out.push_repeat(TAB, tabs);
    out.push_repeat(b' ', spaces);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for joined lines in `do_join`, assembling the merged line in
/// `XmallocLineBuf` while recording `(col_amount, spaces_removed)` mark-shift tuples.
struct JoinLineBuilder {
    buf: XmallocLineBuf,
    shifts: Vec<(i32, i32)>,
}

impl JoinLineBuilder {
    fn with_count(count: usize) -> Self {
        Self {
            buf: XmallocLineBuf::with_capacity(0),
            shifts: Vec::with_capacity(count),
        }
    }

    fn push_segment(&mut self, trimmed_line: &[u8], spaces: i32, trimmed_prefix: i32) {
        let offset_before_spaces = self.buf.len() as i32;
        if spaces > 0 {
            self.buf.push_repeat(b' ', spaces as usize);
        }
        self.buf.push_slice(trimmed_line);
        let spaces_removed = trimmed_prefix - spaces;
        let col_amount = offset_before_spaces - spaces_removed;
        self.shifts.push((col_amount, spaces_removed));
    }

    fn len(&self) -> usize {
        self.buf.len()
    }

    fn finish(self) -> (XmallocLineBuf, Vec<(i32, i32)>) {
        (self.buf, self.shifts)
    }
}

/// Result of assembling a block-mode replacement line in `op_replace`.
struct BlockReplaceLine {
    line: XmallocLineBuf,
    /// Trailing split line (NUL-terminated) when replacing with a literal CR/NL split.
    split_tail: Option<Vec<u8>>,
    newrows: i32,
    newcols: i32,
}

/// Input specification for assembling a block-mode replacement line in `op_replace`.
struct BlockReplaceSpec<'a> {
    old_line: &'a [u8],
    textcol: usize,
    textlen: usize,
    startspaces: usize,
    endspaces: usize,
    is_short: bool,
    replace_chars: bool,
    replacement_char: &'a [u8],
    num_chars: i32,
}

/// Pure Safe Rust builder for block-mode `op_replace` lines.
fn build_block_replace_line(spec: BlockReplaceSpec<'_>) -> BlockReplaceLine {
    let prefix_end = spec.textcol.min(spec.old_line.len());
    let tail_start = (spec.textcol + spec.textlen).min(spec.old_line.len());
    let tail = &spec.old_line[tail_start..];
    let repeat_count = spec.num_chars.max(0) as usize;

    if spec.replace_chars {
        let mut out = XmallocLineBuf::with_capacity(
            prefix_end
                + spec.startspaces
                + repeat_count * spec.replacement_char.len()
                + if spec.is_short {
                    0
                } else {
                    spec.endspaces + tail.len()
                },
        );
        out.push_slice(&spec.old_line[..prefix_end]);
        out.push_repeat(b' ', spec.startspaces);
        for _ in 0..repeat_count {
            out.push_slice(spec.replacement_char);
        }
        let newp_len = out.len() + if spec.is_short { 0 } else { spec.endspaces };
        if !spec.is_short {
            out.push_repeat(b' ', spec.endspaces);
            out.push_slice(tail);
        }
        BlockReplaceLine {
            line: out,
            split_tail: None,
            newrows: 0,
            newcols: (newp_len - spec.textcol) as i32,
        }
    } else {
        let mut out = XmallocLineBuf::with_capacity(prefix_end + spec.startspaces);
        out.push_slice(&spec.old_line[..prefix_end]);
        out.push_repeat(b' ', spec.startspaces);
        let mut split_tail = Vec::with_capacity(tail.len() + 1);
        split_tail.extend_from_slice(tail);
        split_tail.push(0);
        BlockReplaceLine {
            line: out,
            split_tail: Some(split_tail),
            newrows: 1,
            newcols: 0,
        }
    }
}

/// Pure Safe Rust builder for left-shifted block lines in `shift_block`.
fn build_shift_left_line(
    old_line: &[u8],
    fixedlen: usize,
    fill: usize,
    non_white_offset: usize,
) -> XmallocLineBuf {
    let tail = old_line.get(non_white_offset..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(fixedlen + fill + tail.len());
    out.push_slice(&old_line[..fixedlen.min(old_line.len())]);
    out.push_repeat(b' ', fill);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for visual-block insert/append lines in `block_insert`.
/// Returns `(built_line, end_col, skipped_tab_bytes)`.
fn build_block_insert_line(
    old_line: &[u8],
    startcol: usize,
    spaces: usize,
    inserted: &[u8],
    split_tab_width: Option<usize>,
) -> (XmallocLineBuf, usize, i32) {
    let prefix_end = startcol.min(old_line.len());
    let (post_spaces, tail_start, skipped) = match split_tab_width {
        Some(ts_val) if spaces > 0 && old_line.get(prefix_end) == Some(&TAB) => {
            (ts_val.saturating_sub(spaces), prefix_end + 1, 1)
        }
        _ => (0, prefix_end, 0),
    };
    let tail = old_line.get(tail_start..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(
        prefix_end + spaces + inserted.len() + post_spaces + tail.len(),
    );
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', spaces);
    out.push_slice(inserted);
    out.push_repeat(b' ', post_spaces);
    let end_col = out.len();
    out.push_slice(tail);
    (out, end_col, skipped)
}

/// Pure Safe Rust builder for visual-block change continuation lines in `op_change`.
fn build_block_change_line(
    old_line: &[u8],
    textcol: usize,
    extra_spaces: usize,
    inserted: &[u8],
) -> XmallocLineBuf {
    let prefix_end = textcol.min(old_line.len());
    let tail = old_line.get(prefix_end..).unwrap_or(&[]);
    let mut out =
        XmallocLineBuf::with_capacity(prefix_end + extra_spaces + inserted.len() + tail.len());
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', extra_spaces);
    out.push_slice(inserted);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for visual-block deleted lines in `op_delete`.
fn build_block_delete_line(
    old_line: &[u8],
    textcol: usize,
    textlen: usize,
    spaces: usize,
) -> XmallocLineBuf {
    let prefix_end = textcol.min(old_line.len());
    let tail_start = textcol.saturating_add(textlen).min(old_line.len());
    let tail = &old_line[tail_start..];
    let mut out = XmallocLineBuf::with_capacity(prefix_end + spaces + tail.len());
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', spaces);
    out.push_slice(tail);
    out
}

impl Drop for RedoVisualGuard {
    fn drop(&mut self) {
        redo_visual_set(self.saved);
    }
}

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid editor pointers per the operators contract.
            unsafe { $body }
        }
    };
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $kernel($($arg),*));
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty => $body:expr) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $body);
    };
}

const OP_YANK: i32 = 2;
const OP_LSHIFT: i32 = 4;
const OP_RSHIFT: i32 = 5;
const OP_TILDE: i32 = 7;
const OP_REPLACE: i32 = 16;
const OP_NR_ADD: i32 = 28;
const OP_NR_SUB: i32 = 29;
const OPF_LINES: i32 = 1; // operator always works on lines
const OPF_CHANGE: i32 = 2; // operator changes text
const MT_BLOCK_WISE: i32 = 2;
const VREPLACE_FLAG: i32 = 0x200;
const CTRL_A: i32 = 1;
const CTRL_X: i32 = 24;

fn opchar(op: i32, index: usize) -> i32 {
    ops_hf::opchars_table()
        .get(op as usize)
        .map_or(0, |row| i32::from(row[index] as i8))
}
fn trim_to_int(n: i64) -> i32 {
    n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// Resolve a 2-character operator sequence against the 3-byte-per-entry `opchars` table.
fn resolve_op_type(table: &[[u8; 3]], char1: i32, char2: i32) -> Option<i32> {
    if char1 == i32::from(b'r') {
        return Some(OP_REPLACE);
    }
    if char1 == i32::from(b'~') {
        return Some(OP_TILDE);
    }
    if char1 == i32::from(b'g') && char2 == CTRL_A {
        return Some(OP_NR_ADD);
    }
    if char1 == i32::from(b'g') && char2 == CTRL_X {
        return Some(OP_NR_SUB);
    }
    if char1 == i32::from(b'z') && char2 == i32::from(b'y') {
        return Some(OP_YANK);
    }
    for (idx, row) in table.iter().enumerate() {
        if i32::from(row[0] as i8) == char1 && i32::from(row[1] as i8) == char2 {
            return Some(idx as i32);
        }
    }
    None
}

/// Translate a command name into an operator type.
/// Must only be called with a valid operator name!
fn get_op_type(char1: i32, char2: i32) -> i32 {
    let table = ops_hf::opchars_table();
    if let Some(op) = resolve_op_type(table, char1, char2) {
        op
    } else {
        // SAFETY: Static NUL-terminated diagnostic string for `internal_error`.
        unsafe { ops_hf::internal_error(c"get_op_type()".as_ptr().cast()) };
        table.len() as i32 - 1
    }
}
export!(safe reovim_get_op_type,get_op_type,(char1:i32,char2:i32) -> i32);

/// @return  true if operator "op" always works on whole lines.
fn op_on_lines(op: i32) -> i32 {
    opchar(op, 2) & OPF_LINES
}
pub extern "C-unwind" fn reovim_op_on_lines(op: i32) -> i32 {
    op_on_lines(op)
}

/// @return  true if operator "op" changes text.
fn op_is_change(op: i32) -> i32 {
    opchar(op, 2) & OPF_CHANGE
}
pub extern "C-unwind" fn reovim_op_is_change(op: i32) -> i32 {
    op_is_change(op)
}

/// Get first operator command character.
fn get_op_char(optype: i32) -> i32 {
    opchar(optype, 0)
}
pub extern "C-unwind" fn reovim_get_op_char(optype: i32) -> i32 {
    get_op_char(optype)
}

/// Get second operator command character.
fn get_extra_op_char(optype: i32) -> i32 {
    opchar(optype, 1)
}
pub extern "C-unwind" fn reovim_get_extra_op_char(optype: i32) -> i32 {
    get_extra_op_char(optype)
}

/// handle a shift operation
fn op_shift(oap: &mut OperatorArguments, curs_top: bool, amount: i32) {
    let start = oap.start;
    let end = oap.end;
    let motion_type = oap.motion;
    let line_count = oap.line_count;
    let op_type = oap.operation;

    if !u_save(start.line - 1, end.line + 1) {
        return;
    }

    let block_col = if motion_type == MT_BLOCK_WISE {
        cursor_pos().col
    } else {
        0
    };

    for _ in 0..line_count {
        let cur_line = cursor_pos().line;
        let first_char = crate::cursor::with_buf_line(crate::cursor::curbuf(), cur_line, |s| {
            s.first().copied().unwrap_or(0)
        });
        if first_char == 0 {
            // empty line
            with_cursor_mut(|cur| cur.col = 0);
        } else if motion_type == MT_BLOCK_WISE {
            shift_block(oap, amount);
        } else if first_char != b'#' || !crate::value::indent_options::preprocs_left() {
            // Move the line right if it doesn't start with '#', 'smartindent'
            // isn't set or 'cindent' isn't set or '#' isn't in 'cino'.
            let round = reovim_base::option_values::SHIFTROUND.get();
            shift_line(op_type == OP_LSHIFT, round, amount, 0);
        }
        with_cursor_mut(|cur| cur.line += 1);
    }

    if motion_type == MT_BLOCK_WISE {
        with_cursor_mut(|cur| {
            cur.line = start.line;
            cur.col = block_col;
        });
    } else if curs_top {
        // put cursor on first line, for ">>"
        with_cursor_mut(|cur| cur.line = start.line);
        crate::input::edit::motion::reovim_beginline(0x02 | 0x04); // shift_line() may have set cursor.col
    } else {
        // put cursor on last line, for ":>"
        with_cursor_mut(|cur| cur.line -= 1);
    }

    // The cursor line is not in a closed fold
    crate::fold::reovim_fold_open_cursor();

    if i64::from(line_count) > reovim_base::option_values::REPORT.get() {
        ops_hf::shift_message(line_count, op_type == OP_RSHIFT, amount);
    }

    // Set "'[" and "']" marks.
    if !cmdmod_keep_op_marks() {
        let end_len = crate::cursor::buf_line_len(crate::cursor::curbuf(), end.line);
        let mut b = curbuf_live_mut();
        b.write(buf::OP_START, start);
        let mut op_end = b.read(buf::OP_END);
        op_end.line = end.line;
        op_end.col = if end_len > 0 { end_len - 1 } else { 0 };
        b.write(buf::OP_END, op_end);
    }

    changed_lines_full(start.line, end.line + 1);
}
export!(reovim_op_shift,(oap:*mut c_void,curs_top:bool,amount:i32) -> () => op_shift(&mut *oap.cast(),curs_top,amount));

/// Pure Safe lookup into a 1-based `'vartabstop'` widths slice; indices past the end repeat the
/// final width, and indices `< 1` return `0`.
fn vts_at(vts: &[i32], index: i32) -> i32 {
    if index < 1 || vts.is_empty() {
        0
    } else if (index as usize) <= vts.len() {
        vts[index as usize - 1]
    } else {
        *vts.last().unwrap_or(&0)
    }
}

/// Pure Safe prefix sum of the first `index` 1-based `'vartabstop'` widths, repeating the final
/// width for indices past `vts.len()`.
fn vts_sum(vts: &[i32], index: i32) -> i32 {
    if index < 1 || vts.is_empty() {
        return 0;
    }
    let idx = index as usize;
    let within = idx.min(vts.len());
    let mut sum = 0i32;
    for &w in &vts[..within] {
        sum = sum.wrapping_add(w);
    }
    if idx > vts.len() {
        let last = *vts.last().unwrap_or(&0);
        sum = sum.wrapping_add(last.wrapping_mul(index - vts.len() as i32));
    }
    sum
}

/// Pure Safe shiftwidth indent calculation for `shift_line`.
fn compute_new_sw_indent(
    current_indent: i64,
    left: bool,
    round: bool,
    mut amount: i64,
    sw_val: i64,
) -> i64 {
    let mut count = current_indent;
    if round {
        let mut i = i64::from(trim_to_int(count / sw_val));
        let j = i64::from(trim_to_int(count % sw_val));
        if j != 0 && left {
            amount -= 1;
        }
        if left {
            i = (i - amount).max(0);
        } else {
            i += amount;
        }
        count = i.wrapping_mul(sw_val);
    } else if left {
        count = (count - sw_val.wrapping_mul(amount)).max(0);
    } else {
        count += sw_val.wrapping_mul(amount);
    }
    count
}

/// Pure Safe variable-tabstop indent calculation for `shift_line`.
fn compute_new_vts_indent(
    current_indent: i64,
    left: bool,
    round: bool,
    amount: i32,
    vts: &[i32],
) -> i64 {
    let mut vtsi = 0;
    let mut vts_indent = 0i32;
    let mut ts = 0;
    while i64::from(vts_indent) <= current_indent {
        vtsi += 1;
        ts = vts_at(vts, vtsi);
        vts_indent = vts_indent.wrapping_add(ts);
    }
    vts_indent = vts_indent.wrapping_sub(ts);
    vtsi -= 1;

    let offset = current_indent - i64::from(vts_indent);
    if round {
        if left {
            if offset == 0 {
                i64::from(vts_sum(vts, vtsi - amount))
            } else {
                i64::from(vts_sum(vts, vtsi - (amount - 1)))
            }
        } else {
            i64::from(vts_sum(vts, vtsi + amount))
        }
    } else if left {
        if amount > vtsi {
            0
        } else {
            i64::from(vts_sum(vts, vtsi - amount)) + offset
        }
    } else {
        i64::from(vts_sum(vts, vtsi + amount)) + offset
    }
}

/// # Safety
/// `vts_array` must point to a valid `'vartabstop'` array whose `[0]` element is the length.
pub(super) unsafe fn vts_slice_raw<'a>(vts_array: *const i32) -> &'a [i32] {
    // SAFETY: Caller guarantees `vts_array` points to a length-prefixed `'vartabstop'` array.
    unsafe {
        let len = (*vts_array).max(0) as usize;
        core::slice::from_raw_parts(vts_array.add(1), len)
    }
}

/// Return the tabstop width at the index of the variable tabstop array.  If an
/// index greater than the length of the array is given, the last tabstop width
/// in the array is returned.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn get_vts(vts_array: *const i32, index: i32) -> i32 {
    // SAFETY: `vts_array` is a `'vartabstop'` array with its length in element 0.
    vts_at(unsafe { vts_slice_raw(vts_array) }, index)
}
pub use self::get_vts as reovim_get_vts;

/// Return the sum of all the tabstops through the index-th.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn get_vts_sum(vts_array: *const i32, index: i32) -> i32 {
    // SAFETY: `vts_array` is a `'vartabstop'` array with its length in element 0.
    vts_sum(unsafe { vts_slice_raw(vts_array) }, index)
}
pub use self::get_vts_sum as reovim_get_vts_sum;

/// @param left    true if shift is to the left
/// @param round   true if new indent is to be to a tabstop
/// @param amount  number of shifts
/// @param sw_val  shift width value
pub fn reovim_get_new_sw_indent(left: bool, round: bool, amount: i64, sw_val: i64) -> i64 {
    let current = i64::from(crate::value::indent::retired::entry_get_indent());
    compute_new_sw_indent(current, left, round, amount, sw_val)
}
use reovim_get_new_sw_indent as get_new_sw_indent;

/// @param left       true if shift is to the left
/// @param round      true if new indent is to be to a tabstop
/// @param amount     number of shifts
/// @param vts_array  variable tabstop array
fn get_new_vts_indent(left: bool, round: bool, amount: i32, vts: &[i32]) -> i64 {
    let current = i64::from(crate::value::indent::retired::entry_get_indent());
    compute_new_vts_indent(current, left, round, amount, vts)
}
export!(reovim_get_new_vts_indent,(left:bool,round:bool,amount:i32,vts_array:*mut i32) -> i64 => {
    get_new_vts_indent(left, round, amount, vts_slice_raw(vts_array))
});

/// Shift the current line 'amount' shiftwidth(s) left (if 'left' is true) or
/// right.
///
/// The rules for choosing a shiftwidth are:  If 'shiftwidth' is non-zero, use
/// 'shiftwidth'; else if 'vartabstop' is not empty, use 'vartabstop'; else use
/// 'tabstop'.
fn shift_line(left: bool, round: bool, amount: i32, call_changed_bytes: i32) {
    let b = curbuf_live();
    let sw_val = b.read(buf::SHIFTWIDTH);
    let ts_val = b.read(buf::TABSTOP_VALUE);
    let vts_array = b.read(buf::TABSTOPS);
    let vreplace =
        (read_global::<i32, _>(&crate::startup::globals_retired::State) & VREPLACE_FLAG) != 0;

    // SAFETY: Single-threaded editor runtime; `vts_array` (if non-null) and indent state are live.
    unsafe {
        let count = if sw_val != 0 {
            // 'shiftwidth' is not zero; use it as the shift size.
            get_new_sw_indent(left, round, i64::from(amount), sw_val)
        } else if vts_array.is_null() {
            get_new_sw_indent(left, round, i64::from(amount), ts_val)
        } else {
            let slice = vts_slice_raw(vts_array);
            if slice.is_empty() {
                // 'shiftwidth' is zero and 'vartabstop' is empty; use 'tabstop' as the
                // shift size.
                get_new_sw_indent(left, round, i64::from(amount), ts_val)
            } else {
                // 'shiftwidth' is zero and 'vartabstop' is defined; use 'vartabstop'
                // to determine the new indent.
                get_new_vts_indent(left, round, amount, slice)
            }
        };

        // Set new indent
        if vreplace {
            crate::value::indent::retired::entry_change_indent(
                1,
                trim_to_int(count),
                0,
                call_changed_bytes != 0,
            );
        } else {
            let _ = crate::value::indent::reovim_set_indent(
                trim_to_int(count),
                i32::from(call_changed_bytes != 0),
            );
        }
    }
}
export!(safe reovim_shift_line,shift_line,(left:bool,round:bool,amount:i32,call_changed_bytes:i32) -> ());

/// struct block_def
#[repr(C)]
pub struct BlockDef {
    startspaces: i32,
    endspaces: i32,
    textlen: i32,
    textstart: *mut u8,
    textcol: i32,
    start_vcol: i32,
    end_vcol: i32,
    is_short: i32,
    is_max: i32,
    is_one_char: i32,
    pre_whitesp: i32,
    pre_whitesp_c: i32,
    end_char_vcols: i32,
    start_char_vcols: i32,
}

impl Default for BlockDef {
    fn default() -> Self {
        Self {
            startspaces: 0,
            endspaces: 0,
            textlen: 0,
            textstart: ptr::null_mut(),
            textcol: 0,
            start_vcol: 0,
            end_vcol: 0,
            is_short: 0,
            is_max: 0,
            is_one_char: 0,
            pre_whitesp: 0,
            pre_whitesp_c: 0,
            end_char_vcols: 0,
            start_char_vcols: 0,
        }
    }
}
const MODE_INSERT: i32 = 0x10;
const TAB: u8 = b'\t';

/// Shift one line of the current block one shiftwidth right or left.
/// Leaves cursor on first character in block.
fn shift_block(oap: &mut OperatorArguments, amount: i32) {
    let cur_pos = cursor_pos();
    let oldcol = cur_pos.col;
    let cur_line = cur_pos.line;
    let left = oap.operation == OP_LSHIFT;
    let sw_val = crate::value::indent_options::get_sw_value_indent(crate::cursor::curbuf(), left);
    let (ts_val, et_val, vts_array) = {
        let b = curbuf_live();
        (
            b.read(buf::TABSTOP_VALUE) as i32,
            b.read(buf::EXPANDTAB),
            b.read(buf::TABSTOPS),
        )
    };
    let mut bd = BlockDef::default();
    let old_p_ri = reovim_base::option_values::REVINS.replace(false); // don't want revins in indent
    let oldstate = swap_global(&crate::startup::globals_retired::State, MODE_INSERT); // don't want MODE_REPLACE for State

    block_prep(oap, &mut bd, cur_line, true);
    if bd.is_short != 0 {
        return;
    }

    // total is number of screen columns to be inserted/removed
    let mut total = (amount as u32).wrapping_mul(sw_val as u32) as i32;
    // A zero "sw_val" divides to zero here, as the C division does on arm64
    // (no trap), so the shift is skipped instead of panicking.
    if total.checked_div(sw_val).unwrap_or(0) != amount {
        return; // multiplication overflow
    }

    let (startcol, oldlen, newlen) = {
        // SAFETY: `cur_line` and `bd.textstart` point into the live memline buffer line.
        unsafe {
            let oldp = ops_hf::line(cur_line);
            let old_line_len = ops_hf::line_len(cur_line);
            let (startcol, oldlen, newlen, built) = if !left {
                //  1. Get start vcol
                //  2. Total ws vcols
                //  3. Divvy into TABs & spp
                //  4. Construct new string
                total += bd.pre_whitesp; // all virtual WS up to & incl a split TAB
                let mut ws_vcol = bd.start_vcol - bd.pre_whitesp;
                let old_textstart = bd.textstart;
                if bd.startspaces != 0 {
                    if ops_hf::ptr2len(bd.textstart) == 1 {
                        bd.textstart = bd.textstart.add(1);
                    } else {
                        ws_vcol = 0;
                        bd.startspaces = 0;
                    }
                }

                // TODO(vim): is passing bd.textstart for start of the line OK?
                let mut vcol = bd.start_vcol;
                bd.textstart = ops_hf::white_right(bd.textstart, &raw mut vcol, &raw mut total);
                bd.start_vcol = vcol;

                let mut tabs = 0;
                let mut spaces = 0;
                // OK, now total=all the VWS reqd, and textstart points at the 1st
                // non-ws char in the block.
                if et_val == 0 {
                    ops_hf::tabstop_fromto(
                        ws_vcol,
                        ws_vcol + total,
                        ts_val,
                        vts_array,
                        &raw mut tabs,
                        &raw mut spaces,
                    );
                } else {
                    spaces = total;
                }

                // if we're splitting a TAB, let's make sure everything before it is
                // whitespace
                let col_pre = bd.pre_whitesp_c - i32::from(bd.startspaces != 0);
                bd.textcol -= col_pre;

                let old_slice = core::slice::from_raw_parts(oldp, old_line_len as usize);
                let tail_offset = bd.textstart.offset_from(oldp) as usize;
                (
                    bd.textcol,
                    bd.textstart.offset_from(old_textstart) as i32 + col_pre,
                    tabs + spaces,
                    build_shift_right_line(
                        old_slice,
                        bd.textcol as usize,
                        tabs as usize,
                        spaces as usize,
                        tail_offset,
                    ),
                )
            } else {
                // left
                // The character column position of the beginning of the block is
                // the first non-white character after the block's start.
                let mut non_white = bd.textstart;

                // If "bd.startspaces" is set, "bd.textstart" points to the character,
                // the part of which is displayed at the block's beginning. Let's start
                // searching from the next character.
                if bd.startspaces != 0 {
                    non_white = non_white.add(ops_hf::ptr2len(non_white) as usize);
                }

                // The first character is the non-white character's virtual column.
                let mut non_white_col = bd.start_vcol;
                non_white = ops_hf::white_left(bd.textstart, non_white, &raw mut non_white_col);

                let block_space_width = non_white_col - oap.start_column;
                // We will shift by "total" or "block_space_width", whichever is less.
                let shift_amount = block_space_width.min(total);
                // The column to which we will shift the text.
                let destination_col = non_white_col - shift_amount;

                // Now let's find out how much of the beginning of the line we can
                // reuse without modification.
                let mut verbatim_copy_width = bd.start_vcol;

                // If "bd.startspaces" is set, "bd.textstart" points to the character
                // preceding the block. We have to subtract its width to obtain its
                // column number.
                if bd.startspaces != 0 {
                    verbatim_copy_width -= bd.start_char_vcols;
                }
                let verbatim_copy_end = ops_hf::verbatim_end(
                    bd.textstart,
                    &raw mut verbatim_copy_width,
                    destination_col,
                );

                // If "destination_col" is different from the width of the initial
                // part of the line that will be copied, it means we encountered a tab
                // character, which we will have to partly replace with spaces.
                let fill = destination_col - verbatim_copy_width;

                let fixedlen = verbatim_copy_end.offset_from(oldp) as i32;
                let old_slice = core::slice::from_raw_parts(oldp, old_line_len as usize);
                let non_white_offset = non_white.offset_from(oldp) as usize;
                (
                    fixedlen,
                    bd.textcol + non_white.offset_from(bd.textstart) as i32 - fixedlen,
                    fill,
                    build_shift_left_line(
                        old_slice,
                        fixedlen as usize,
                        fill as usize,
                        non_white_offset,
                    ),
                )
            };
            ml_replace_line(cur_line, built);
            ops_hf::changed_bytes(cur_line, bd.textcol);
            (startcol, oldlen, newlen)
        }
    };
    ops_hf::splice_cols(cur_line - 1, startcol, oldlen, newlen);
    write_global(&crate::startup::globals_retired::State, oldstate);
    with_cursor_mut(|cur| cur.col = oldcol);
    reovim_base::option_values::REVINS.set(old_p_ri);
}
export!(reovim_shift_block,(oap:*mut c_void,amount:i32) -> () => shift_block(&mut *oap.cast(),amount));

/// Insert string "s" (b_insert ? before : after) block :AKelly
/// Caller must prepare for undo.
fn block_insert(oap: &mut OperatorArguments, s_slice: &[u8], b_insert: bool, bdp: &mut BlockDef) {
    let start = oap.start;
    let end = oap.end;
    let oldstate = swap_global(&crate::startup::globals_retired::State, MODE_INSERT); // don't want MODE_REPLACE for State

    for lnum in (start.line + 1)..=end.line {
        block_prep(oap, bdp, lnum, true);
        if bdp.is_short != 0 && b_insert {
            continue; // OP_INSERT, line ends before block start
        }

        let (ts_val, mut spaces, mut offset) = if b_insert {
            (bdp.start_char_vcols, bdp.startspaces, bdp.textcol)
        } else {
            // append
            let sp = if bdp.is_short == 0 {
                // spaces = padding after block
                if bdp.endspaces != 0 {
                    bdp.end_char_vcols - bdp.endspaces
                } else {
                    0
                }
            } else if bdp.is_max == 0 {
                // spaces = number of spaces after the end of the line
                (oap.end_column - bdp.end_vcol) + 1
            } else {
                0
            };
            let off = if bdp.is_short == 0 {
                bdp.textcol + bdp.textlen - i32::from(sp != 0)
            } else {
                bdp.textcol + bdp.textlen
            };
            (bdp.end_char_vcols, sp, off)
        };

        let (built, startcol, end_col, skipped) =
            crate::cursor::with_buf_line(crate::cursor::curbuf(), lnum, |old_slice| {
                if spaces > 0
                    && let Ok(off_idx) = usize::try_from(offset)
                {
                    // avoid copying part of a multi-byte character
                    offset -= crate::value::mbyte::utf_head_off_slice(old_slice, off_idx) as i32;
                }
                spaces = spaces.max(0); // can happen when the cursor was moved
                let startcol = offset;
                let split_tab_width = (bdp.is_short == 0).then_some(ts_val as usize);
                let (built, end_col, skipped) = build_block_insert_line(
                    old_slice,
                    startcol as usize,
                    spaces as usize,
                    s_slice,
                    split_tab_width,
                );
                (built, startcol, end_col, skipped)
            });
        let end_offset = end_col as i32;

        ml_replace_line(lnum, built);
        ops_hf::splice_cols(lnum - 1, startcol, skipped, end_offset - startcol);

        if lnum == end.line {
            // Set "']" mark to the end of the block instead of the end of
            // the insert in the first line.
            let mut b = curbuf_live_mut();
            let mut op_end = b.read(buf::OP_END);
            op_end.line = end.line;
            op_end.col = end_offset;
            b.write(buf::OP_END, op_end);
            let mut vi_end = b.read(BUF_VISUAL_END);
            if vi_end.extra != 0 {
                vi_end.col += vi_end.extra;
                vi_end.extra = 0;
                b.write(BUF_VISUAL_END, vi_end);
            }
        }
    }

    write_global(&crate::startup::globals_retired::State, oldstate);

    // Only call changed_lines if we actually modified additional lines beyond the first
    // This matches the condition for the for loop above: start + 1 <= end
    if start.line < end.line {
        changed_lines_full(start.line + 1, end.line + 1);
    }
}
export!(reovim_block_insert,(oap:*mut c_void,s:*const u8,slen:usize,b_insert:bool,bdp:*mut BlockDef) -> () => block_insert(&mut *oap.cast(),if slen == 0 || s.is_null() { &[] } else { core::slice::from_raw_parts(s,slen) },b_insert,&mut *bdp));

const OP_UPPER: i32 = 11;
const OP_LOWER: i32 = 12;
const OP_ROT13: i32 = 15;
const MT_LINE_WISE: i32 = 1;
const MODE_REPLACE: i32 = 0x100 | MODE_INSERT;

/// Adjust end of operating area for ending on a multi-byte character.
/// Used for deletion.
fn mb_adjust_opend(oap: &mut OperatorArguments) {
    if !oap.inclusive {
        return;
    }
    let end_line = oap.end.line;
    let end_col = oap.end.col;
    let arabic = crate::value::mbyte::arabic_shaping();
    oap.end.col = crate::cursor::with_buf_line(crate::cursor::curbuf(), end_line, |line| {
        adjust_opend_col_on_slice(line, end_col, arabic)
    });
}
export!(reovim_mb_adjust_opend,(oap:*mut c_void) -> () => mb_adjust_opend(&mut *oap.cast()));

/// put byte 'c' at position 'lp', but verify that the position is valid
fn pbyte(mut lp: Position, c: i32) {
    let b = crate::cursor::curbuf();
    // SAFETY: Single-threaded editor runtime; `curbuf` line at `lp` is live.
    unsafe {
        let p = crate::storage::memline::native::ml_get_buf_mut(b.as_ptr(), lp.line);
        let len = curbuf_live().read(BUF_ML_LINE_TEXTLEN);

        // safety check
        if lp.col >= len {
            lp.col = if len > 1 { len - 2 } else { 0 };
        }
        *p.offset(lp.col as isize) = c as u8;
    }
    if reovim_base::editor_globals::curbuf_splice_pending() == 0 {
        ops_hf::splice_cols(lp.line - 1, lp.col, 1, 1);
    }
}
export!(safe reovim_pbyte,pbyte,(lp:Position,c:i32) -> ());

/// Replace the character under the cursor with "c".
/// This takes care of multi-byte characters.
fn replace_character(c: i32) {
    let n = swap_global(&crate::startup::globals_retired::State, MODE_REPLACE);
    ins_char(c);
    write_global(&crate::startup::globals_retired::State, n);
    // Backup to the replaced character.
    let _ = crate::cursor::reovim_dec_cursor();
}
export!(safe reovim_replace_character,replace_character,(c:i32) -> ());

/// Handle the (non-standard vi) tilde operator.  Also for "gu", "gU" and "g?".
fn op_tilde(oap: &mut OperatorArguments) {
    let motion_type = oap.motion;
    let op_type = oap.operation;
    let line_count = oap.line_count;
    let mut bd = BlockDef::default();
    let mut did_change = false;

    if !u_save(oap.start.line - 1, oap.end.line + 1) {
        return;
    }

    let mut pos = oap.start;
    if motion_type == MT_BLOCK_WISE {
        // Visual block mode
        while pos.line <= oap.end.line {
            block_prep(oap, &mut bd, pos.line, false);
            pos.col = bd.textcol;
            let one_change = swapchars(op_type, &mut pos, bd.textlen) != 0;
            did_change |= one_change;
            pos.line += 1;
        }
        if did_change {
            changed_lines_full(oap.start.line, oap.end.line + 1);
        }
    } else {
        // not block mode
        if motion_type == MT_LINE_WISE {
            oap.start.col = 0;
            pos.col = 0;
            let end_len = crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.end.line);
            oap.end.col = if end_len != 0 { end_len - 1 } else { 0 };
        } else if !oap.inclusive {
            let _ = ml_dec(&mut oap.end);
        }

        if pos.line == oap.end.line {
            let len = oap.end.col - pos.col + 1;
            did_change = swapchars(op_type, &mut pos, len) != 0;
        } else {
            loop {
                let length = if pos.line == oap.end.line {
                    oap.end.col + 1
                } else {
                    pos_line_tail_len(pos)
                };
                did_change |= swapchars(op_type, &mut pos, length) != 0;
                if pos_le(oap.end, pos) || ml_inc(&mut pos) == -1 {
                    break;
                }
            }
        }
        if did_change {
            ops_hf::changed_lines_col(oap.start.line, oap.start.col, oap.end.line + 1);
        }
    }

    if !did_change && oap.visual {
        // No change: need to remove the Visual selection
        redraw_curbuf_later(20);
    }

    // Set '[ and '] marks.
    set_curbuf_op_marks(oap.start, oap.end);

    if i64::from(line_count) > reovim_base::option_values::REPORT.get() {
        let mut buf = [0u8; 64];
        let word = if line_count == 1 { "line" } else { "lines" };
        let n = crate::message::format_into_stack_buf(
            &mut buf,
            format_args!("{} {word} changed", i64::from(line_count)),
        );
        smsg_bytes_safe(0, &buf[..n]);
    }
}
export!(reovim_op_tilde,(oap:*mut c_void) -> () => op_tilde(&mut *oap.cast()));

/// Invoke swapchar() on "length" bytes at position "pos".
///
/// @param pos     is advanced to just after the changed characters.
/// @param length  is rounded up to include the whole last multi-byte character.
/// Also works correctly when the number of bytes changes.
///
/// @return  true if some character was changed.
fn swapchars(op_type: i32, pos: &mut Position, length: i32) -> i32 {
    let mut did_change = 0;

    let mut todo = length;
    while todo > 0 {
        let len = cluster_len_at_pos(*pos);

        // we're counting bytes, not characters
        if len > 0 {
            todo -= len - 1;
        }
        did_change |= i32::from(swapchar(op_type, pos));
        if ml_inc(pos) == -1 {
            // at end of file
            break;
        }
        todo -= 1;
    }
    did_change
}

/// @param op_type
///                 == OP_UPPER: make uppercase,
///                 == OP_LOWER: make lowercase,
///                 == OP_ROT13: do rot13 encoding,
///                 else swap case of character at 'pos'
///
/// @return  true when something actually changed.
pub(crate) fn swapchar(op_type: i32, pos: &Position) -> bool {
    let (c, len) = base_char_at_pos(*pos);

    // Only do rot13 encoding for ASCII characters.
    if c >= 0x80 && op_type == OP_ROT13 {
        return false;
    }

    let rot13 = |c: i32, a: u8| ((c - i32::from(a) + 13) % 26) + i32::from(a);
    let mut nc = c;
    if crate::value::mbyte::reovim_mb_islower(c) {
        if op_type == OP_ROT13 {
            nc = rot13(c, b'a');
        } else if op_type != OP_LOWER {
            nc = crate::value::mbyte::reovim_mb_toupper(c);
        }
    } else if crate::value::mbyte::reovim_mb_isupper(c) {
        if op_type == OP_ROT13 {
            nc = rot13(c, b'A');
        } else if op_type != OP_UPPER {
            nc = crate::value::mbyte::reovim_mb_tolower(c);
        }
    }
    if nc != c {
        if c >= 0x80 || nc >= 0x80 {
            let sp = cursor_pos();
            set_cursor_pos(*pos);
            // don't use del_char(), it also removes composing chars
            del_bytes(len, false, false);
            ins_char(nc);
            set_cursor_pos(sp);
        } else {
            pbyte(*pos, nc);
        }
        return true;
    }
    false
}
export!(reovim_swapchar,(op_type:i32,pos:*mut Position) -> bool => swapchar(op_type, &*pos));

/// When the cursor is on the NUL past the end of the line and it should not be
/// there move it left.
fn adjust_cursor_eol() {
    // bit 0: "onemore", bit 1: "all" among others, bit 2: exactly "all"
    let ve = retired::encode_ve_state(curwin_ve_flags());
    let cur = cursor_pos();
    let state: i32 = read_global(&crate::startup::globals_retired::State);

    let adj_cursor = cur.col > 0
        && crate::cursor::reovim_gchar_cursor() == 0
        && (ve & 1) == 0
        && (ve & 2) == 0
        && !(reovim_base::editor_globals::restart_edit() != 0 || (state & MODE_INSERT) != 0);
    if !adj_cursor {
        return;
    }

    // Put the cursor on the last character in the line.
    let _ = crate::cursor::reovim_dec_cursor();

    if (ve & 4) != 0 {
        // In virtual edit mode keep the cursor past the end of the line.
        let w = crate::cursor::curwin();
        with_cursor_mut(|cur| {
            let mut scol = 0i32;
            let mut ecol = 0i32;
            crate::cursor::plines::vcol(w, cur, Some(&mut scol), None, Some(&mut ecol));
            cur.extra = ecol - scol + 1;
        });
    }
}
export!(safe reovim_adjust_cursor_eol,adjust_cursor_eol,() -> ());

/// Reset 'linebreak' and take care of side effects.
/// @return  the previous value, to be passed to restore_lbr().
fn reset_lbr() -> bool {
    let w = crate::cursor::curwin();
    let lbr_field =
        reovim_state::typed_refs::FieldOffset::<reovim_state::typed_refs::WindowTag, i32>::new(
            ops_hf::win_lbr(),
        );
    if crate::cursor::win_read(w, lbr_field) == 0 {
        return false;
    }
    // changing 'linebreak' may require w_virtcol to be updated
    crate::cursor::win_write(w, lbr_field, 0);
    crate::cursor::win_flags_and_not(w, crate::cursor::VALID_DISPLAY_COLUMNS);
    true
}
export!(safe reovim_reset_lbr,reset_lbr,() -> bool);

/// Restore 'linebreak' and take care of side effects.
fn restore_lbr(lbr_saved: bool) {
    let w = crate::cursor::curwin();
    let lbr_field =
        reovim_state::typed_refs::FieldOffset::<reovim_state::typed_refs::WindowTag, i32>::new(
            ops_hf::win_lbr(),
        );
    if crate::cursor::win_read(w, lbr_field) != 0 || !lbr_saved {
        return;
    }

    // changing 'linebreak' may require w_virtcol to be updated
    crate::cursor::win_write(w, lbr_field, 1);
    crate::cursor::win_flags_and_not(w, crate::cursor::VALID_DISPLAY_COLUMNS);
}
export!(safe reovim_restore_lbr,restore_lbr,(lbr_saved:bool) -> ());

fn clear_oparg(oap: &mut crate::input::buffer::OperatorArguments) {
    let zero_pos = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    *oap = crate::input::buffer::OperatorArguments {
        operation: 0,
        register: 0,
        motion: 0,
        force: 0,
        use_register_one: false,
        inclusive: false,
        end_adjusted: false,
        start: zero_pos,
        end: zero_pos,
        cursor_start: zero_pos,
        line_count: 0,
        empty: false,
        visual: false,
        start_column: 0,
        end_column: 0,
        previous_operator_count: 0,
        previous_count: 0,
        exclude_whitespace: false,
    };
}
export!(reovim_clear_oparg,(oap:*mut c_void) -> () => clear_oparg(&mut *oap.cast()));

/// @return  true if "cap" is the ":" or the "<Cmd>" command character.
fn is_ex_cmdchar(cap: &crate::cursor::mouse::control::Command) -> bool {
    cap.character == i32::from(b':') || ops_hf::is_command_key(cap.character)
}
export!(reovim_is_ex_cmdchar,(cap:*mut c_void) -> bool => is_ex_cmdchar(&*cap.cast()));

/// Process the 'operatorfunc' option value.
fn did_set_operatorfunc(_args: *mut c_void) -> *const u8 {
    let opfunc: *mut u8 = read_global(&crate::startup::globals_retired::p_opfunc);
    // SAFETY: Main-thread editor runtime; `p_opfunc` and `opfunc_cb_ptr` are live globals.
    unsafe {
        if crate::options::option_retired::c_option_set_callback_func(
            opfunc,
            retired::opfunc_cb_ptr(),
        ) == 0
        {
            return reovim_base::errors::E_INVARG.as_ptr().cast();
        }
        ptr::null()
    }
}
export!(safe reovim_did_set_operatorfunc,did_set_operatorfunc,(args:*mut c_void) -> *const u8);

use ops_hf::{opfunc_free as free_operatorfunc_option, opfunc_set_ref as set_ref_in_opfunc};
export!(safe reovim_free_operatorfunc_option,free_operatorfunc_option,() -> ());

// Mark the global 'operatorfunc' callback with "copyID" so that it is not
// garbage collected.
export!(safe reovim_set_ref_in_opfunc,set_ref_in_opfunc,(copy_id:i32) -> bool);

/// Compute the byte count of the region from (start_lnum, start_col) to
/// (end_lnum, end_col).
fn get_region_bytecount(
    buf: reovim_state::typed_refs::BufferRef,
    start_lnum: i32,
    end_lnum: i32,
    start_col: i32,
    end_col: i32,
) -> i64 {
    let max_lnum = crate::cursor::buf_line_count(buf);
    if start_lnum > max_lnum {
        return 0;
    }
    if start_lnum == end_lnum {
        return i64::from(end_col - start_col);
    }
    let mut deleted_bytes = i64::from(crate::cursor::buf_line_len(buf, start_lnum) - start_col + 1);

    let mut i = 1;
    while i < end_lnum - start_lnum {
        if start_lnum + i > max_lnum {
            return deleted_bytes;
        }
        deleted_bytes += i64::from(crate::cursor::buf_line_len(buf, start_lnum + i) + 1);
        i += 1;
    }
    if end_lnum > max_lnum {
        return deleted_bytes;
    }
    deleted_bytes + i64::from(end_col)
}
export!(reovim_get_region_bytecount,(buf:*mut c_void,start_lnum:i32,end_lnum:i32,start_col:i32,end_col:i32) -> i64 => get_region_bytecount(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf),start_lnum,end_lnum,start_col,end_col));

fn line_count_info_bytes(
    bytes: &[u8],
    wc: &mut i64,
    cc: &mut i64,
    limit: i64,
    eol_size: i32,
    arabic: bool,
) -> i64 {
    let space = |c: u8| (9..=13).contains(&c) || c == b' ';
    let mut i = 0i64;
    let mut words = 0i64;
    let mut chars = 0i64;
    let mut is_word = false;

    while i < limit && (i as usize) < bytes.len() {
        let idx = i as usize;
        let c = bytes[idx];
        if is_word {
            if space(c) {
                words += 1;
                is_word = false;
            }
        } else if !space(c) {
            is_word = true;
        }
        chars += 1;
        let step = crate::value::normal_mode::retired::callbacks::grapheme_cluster_len(
            &bytes[idx..],
            arabic,
        );
        i += i64::from(step);
    }

    if is_word {
        words += 1;
    }
    *wc += words;

    // Add eol_size if the end of line was reached before hitting limit.
    if i < limit && (i as usize) >= bytes.len() {
        i += i64::from(eol_size);
        chars += i64::from(eol_size);
    }
    *cc += chars;
    i
}

/// Get block text from "start" to "end"
fn charwise_block_prep(
    mut start: Position,
    mut end: Position,
    bdp: &mut BlockDef,
    lnum: i32,
    inclusive: bool,
) {
    let w = crate::cursor::curwin();
    let b = crate::cursor::curbuf();
    let virt = reovim_base::editor_globals::virtual_op().is_on();
    let incl = i32::from(inclusive);
    let mut startcol = 0;
    let mut endcol = i32::MAX;
    let mut cs = 0;
    let mut ce = 0;

    bdp.startspaces = 0;
    bdp.endspaces = 0;
    bdp.is_one_char = 0;
    bdp.start_char_vcols = 0;

    if lnum == start.line {
        startcol = start.col;
        if virt {
            crate::cursor::plines::vcol(w, &mut start, Some(&mut cs), None, Some(&mut ce));
            if ce != cs && start.extra > 0 {
                // Part of a tab selected -- but don't double-count it.
                bdp.start_char_vcols = ce - cs + 1;
                bdp.startspaces = (bdp.start_char_vcols - start.extra).max(0);
                startcol += 1;
            }
        }
    }

    let mut end_vcol_checked = false;
    if lnum == end.line {
        endcol = end.col;
        if virt {
            crate::cursor::plines::vcol(w, &mut end, Some(&mut cs), None, Some(&mut ce));
            end_vcol_checked = true;
        }
    }

    let (plen, line_ptr) = crate::cursor::with_buf_line(b, lnum, |p| {
        if end_vcol_checked {
            let end_idx = usize::try_from(endcol).ok();
            let at_end = end_idx.and_then(|i| p.get(i).copied()).unwrap_or(0) == 0;
            let on_lead =
                end_idx.is_some_and(|i| crate::value::mbyte::utf_head_off_slice(p, i) == 0);
            if at_end || (cs + end.extra < ce && on_lead) {
                if start.line == end.line && start.col == end.col {
                    // Special case: inside a single char
                    bdp.is_one_char = 1;
                    bdp.startspaces = end.extra - start.extra + incl;
                    endcol = startcol;
                } else {
                    bdp.endspaces = end.extra + incl;
                    endcol -= incl;
                }
            }
        }
        (p.len() as i32, p.as_ptr().cast_mut())
    });

    if endcol == i32::MAX {
        endcol = plen;
    }
    if startcol > endcol || bdp.is_one_char != 0 {
        bdp.textlen = 0;
    } else {
        bdp.textlen = endcol - startcol + incl;
    }
    bdp.textcol = startcol;
    bdp.textstart = if startcol <= plen {
        line_ptr.wrapping_add(startcol.max(0) as usize)
    } else {
        line_ptr
    };
}
export!(reovim_charwise_block_prep,(start:Position,end:Position,bdp:*mut BlockDef,lnum:i32,inclusive:bool) -> () => charwise_block_prep(start,end,&mut *bdp,lnum,inclusive));

/// Return true if a `'comments'` flag prefix contains `COM_END` (`'e'`) before `':'`.
fn comment_flags_has_com_end(flags: &[u8]) -> bool {
    for &b in flags {
        if b == b'e' {
            return true;
        }
        if b == b':' {
            return false;
        }
    }
    false
}

/// @param process        if false, will only check whether the line starts
///                       with an unclosed comment.
/// @param include_space  whether to skip space following the comment leader
/// @param[out] is_comment  whether the current line ends with an unclosed
///                         comment.
///
/// @return  the character position after the comment leader, or "line".
fn skip_comment(
    line: &core::ffi::CStr,
    process: bool,
    include_space: bool,
    is_comment: &mut bool,
) -> usize {
    // SAFETY: `line` is a valid NUL-terminated buffer line and `curbuf` comment options are live.
    unsafe {
        let raw = line.as_ptr().cast_mut().cast::<u8>();
        let mut comment_flags: *mut u8 = ptr::null_mut();
        let leader_offset = ops_hf::last_leader_offset(raw, &raw mut comment_flags);

        *is_comment = false;
        if leader_offset != -1 {
            let flags = core::ffi::CStr::from_ptr(comment_flags.cast()).to_bytes();
            if !comment_flags_has_com_end(flags) {
                *is_comment = true;
            }
        }

        if !process {
            return 0;
        }

        let lead_len = crate::storage::change::retired::get_leader_len(
            raw,
            &raw mut comment_flags,
            false,
            include_space,
        );

        if lead_len == 0 {
            return 0;
        }

        let flags = core::ffi::CStr::from_ptr(comment_flags.cast()).to_bytes();
        if !comment_flags_has_com_end(flags) {
            return lead_len as usize;
        }

        0
    }
}
export!(reovim_skip_comment,(line:*mut u8,process:bool,include_space:bool,is_comment:*mut bool) -> *mut u8 => {
    line.add(skip_comment(core::ffi::CStr::from_ptr(line.cast()), process, include_space, &mut *is_comment))
});

const OP_INDENT: i32 = 8;
const OP_FORMAT: i32 = 9;
const OP_COLON: i32 = 10;

/// Handle the ":" and filter operators: stuff the command line start.
fn op_colon(oap: &mut OperatorArguments) {
    let cur_line = cursor_pos().line;
    let start = oap.start;
    let end = oap.end;
    let op_type = oap.operation;
    let stuff = |bytes: &[u8]| {
        // SAFETY: `bytes` is a valid readable slice passed to `reovim_stuffReadbuffLen`.
        unsafe {
            crate::input::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), bytes.len() as isize);
        }
    };

    crate::input::buffer::reovim_stuffcharReadbuff(i32::from(b':'));
    if oap.visual {
        stuff(b"'<,'>");
    } else {
        // Make the range look nice, so it can be repeated.
        if start.line == cur_line {
            crate::input::buffer::reovim_stuffcharReadbuff(i32::from(b'.'));
        } else {
            crate::input::buffer::reovim_stuffnumReadbuff(start.line);
        }

        // When using !! on a closed fold the range ".!" works best to operate
        // on, it will be made the whole closed fold later.
        let end_of_start_fold =
            crate::fold::finish::closed_fold(start.line).map_or(start.line, |(_, last)| last);
        if end.line != start.line && end.line != end_of_start_fold {
            // Make it a range with the end line.
            crate::input::buffer::reovim_stuffcharReadbuff(i32::from(b','));
            if end.line == cur_line {
                crate::input::buffer::reovim_stuffcharReadbuff(i32::from(b'.'));
            } else if end.line == curbuf_live().line_count() {
                crate::input::buffer::reovim_stuffcharReadbuff(i32::from(b'$'));
            } else if start.line == cur_line
                // do not use ".+number" for a closed fold, it would count
                // folded lines twice
                && crate::fold::finish::closed_fold(end.line).is_none()
            {
                stuff(b".+");
                crate::input::buffer::reovim_stuffnumReadbuff(oap.line_count - 1);
            } else {
                crate::input::buffer::reovim_stuffnumReadbuff(end.line);
            }
        }
    }
    if op_type != OP_COLON {
        stuff(b"!");
    }
    if op_type == OP_INDENT {
        with_equalprg_bytes(stuff);
        stuff(b"\n");
    } else if op_type == OP_FORMAT {
        let local_fp = curbuf_live().read_cstr_bytes(BUF_P_FP);
        if !local_fp.is_empty() {
            stuff(local_fp);
        } else if !formatprg_is_empty() {
            with_option_bytes(&crate::startup::globals_retired::p_fp, stuff);
        } else {
            stuff(b"fmt");
        }
        stuff(b"\n']");
    }

    // do_cmdline() does the rest
}
export!(reovim_op_colon,(oap:*mut c_void) -> () => op_colon(&mut *oap.cast()));

/// Set the start and end virtual columns of a blockwise operation.
fn get_op_vcol(oap: &mut OperatorArguments, redo_visual_vcol: i32, initial: bool) {
    let w = crate::cursor::curwin();
    let (view_width, curswant) = {
        let live = curwin_live();
        (live.view_width(), live.read(win::CURSWANT))
    };
    let mut start = 0;
    let mut end = 0;

    if reovim_base::editor_globals::visual_mode() != 22 || (!initial && oap.end.col < view_width) {
        return;
    }

    oap.motion = MT_BLOCK_WISE;

    // prevent from moving onto a trail byte
    crate::value::marks::adjust_mb_pos(crate::cursor::curbuf(), &mut oap.end);

    crate::cursor::plines::vvcol(
        w,
        &mut oap.start,
        Some(&mut oap.start_column),
        None,
        Some(&mut oap.end_column),
    );
    if reovim_base::editor_globals::redo_visual_busy() == 0 {
        crate::cursor::plines::vvcol(w, &mut oap.end, Some(&mut start), None, Some(&mut end));

        oap.start_column = oap.start_column.min(start);
        if end > oap.end_column {
            if initial && selection_first_byte() == b'e' && start >= 1 && start > oap.end_column {
                oap.end_column = start - 1;
            } else {
                oap.end_column = end;
            }
        }
    }

    // if '$' was used, get oap->end_vcol from longest line
    if curswant == i32::MAX {
        oap.end_column = 0;
        let start_line = oap.start.line;
        let end_line = oap.end.line;
        with_cursor_mut(|cur| {
            cur.col = i32::MAX;
            cur.line = start_line;
            while cur.line <= end_line {
                crate::cursor::plines::vvcol(w, cur, None, None, Some(&mut end));
                oap.end_column = oap.end_column.max(end);
                cur.line += 1;
            }
        });
    } else if reovim_base::editor_globals::redo_visual_busy() != 0 {
        oap.end_column = oap.start_column + redo_visual_vcol - 1;
    }

    // Correct oap->end.col and oap->start.col to be the
    // upper-left and lower-right corner of the block area.
    //
    // (Actually, this does convert column positions into character
    // positions)
    with_cursor_mut(|cur| cur.line = oap.end.line);
    let _ = crate::cursor::reovim_coladvance(w, oap.end_column);
    oap.end = cursor_pos();

    set_cursor_pos(oap.start);
    let _ = crate::cursor::reovim_coladvance(w, oap.start_column);
    oap.start = cursor_pos();
}
export!(reovim_get_op_vcol,(oap:*mut c_void,redo_visual_vcol:i32,initial:bool) -> () => get_op_vcol(&mut *oap.cast(),redo_visual_vcol,initial));

/// Handle the "g@" operator: call 'operatorfunc'.
fn op_function(oap: &OperatorArguments) {
    let (orig_start, orig_end) = {
        let b = curbuf_live();
        (b.read(buf::OP_START), b.read(buf::OP_END))
    };

    if opfunc_is_empty() {
        emsg_cstr(c"E774: 'operatorfunc' is empty");
    } else {
        // Set '[ and '] marks to text to be operated on.
        let mut op_end = oap.end;
        let motion_type = oap.motion;
        if motion_type != MT_LINE_WISE && !oap.inclusive {
            // Exclude the end position.
            let _ = ml_decl(&mut op_end);
        }
        {
            let mut b = curbuf_live_mut();
            b.write(buf::OP_START, oap.start);
            b.write(buf::OP_END, op_end);
        }

        // Reset virtual_op and finish_op so that 'virtualedit' can be changed
        // in the function; the callback shim saves and restores them.
        ops_hf::opfunc_call(motion_type);

        if cmdmod_keep_op_marks() {
            // the function may have switched buffers
            let mut b = curbuf_live_mut();
            b.write(buf::OP_START, orig_start);
            b.write(buf::OP_END, orig_end);
        }
    }
}
export!(reovim_op_function,(oap:*const c_void) -> () => op_function(&*oap.cast()));

const OP_INSERT: i32 = 17;
const OP_APPEND: i32 = 18;

/// prepare a few things for block mode yank/delete/tilde
///
/// for delete:
/// - textlen includes the first/last char to be (partly) deleted
/// - start/endspaces is the number of columns that are taken by the
///   first/last deleted char minus the number of columns that have to be
///   deleted.
///
/// for yank and tilde:
/// - textlen includes the first/last char to be wholly yanked
/// - start/endspaces is the number of columns of the first/last yanked char
///   that are to be yanked.
fn block_prep(oap: &mut OperatorArguments, bdp: &mut BlockDef, lnum: i32, is_del: bool) {
    let op_type = oap.operation;
    let o_start_vcol = oap.start_column;
    let o_end_vcol = oap.end_column;
    let virt = reovim_base::editor_globals::virtual_op().is_on();
    let mut incr = 0;
    // Avoid a problem with unwanted linebreaks.
    let lbr_saved = reset_lbr();

    // `is_max` is the caller's input ('$' block, curswant == MAXCOL), recorded
    // before edit() changes curswant; everything else is recomputed here.
    *bdp = BlockDef {
        is_max: bdp.is_max,
        ..BlockDef::default()
    };

    // SAFETY: `bdp` is a valid mutable ref, and `line`/`pstart`/`pend` point into live memline `lnum`.
    unsafe {
        let line = ops_hf::line(lnum);
        let mut prev_pstart = line;

        // Scan up to the block start; the charsize loop stays in C and fills
        // start_vcol, pre_whitesp and pre_whitesp_c.
        let mut pstart = ops_hf::block_scan_start(
            lnum,
            line,
            o_start_vcol,
            bdp,
            &raw mut incr,
            &raw mut prev_pstart,
        );
        bdp.start_char_vcols = incr;
        if bdp.start_vcol < o_start_vcol {
            // line too short
            bdp.end_vcol = bdp.start_vcol;
            bdp.is_short = 1;
            if !is_del || op_type == OP_APPEND {
                bdp.endspaces = o_end_vcol - o_start_vcol + 1;
            }
        } else {
            // notice: this converts partly selected Multibyte characters to
            // spaces, too.
            bdp.startspaces = bdp.start_vcol - o_start_vcol;
            if is_del && bdp.startspaces != 0 {
                bdp.startspaces = bdp.start_char_vcols - bdp.startspaces;
            }
            let mut pend = pstart;
            bdp.end_vcol = bdp.start_vcol;
            if bdp.end_vcol > o_end_vcol {
                // it's all in one character
                bdp.is_one_char = 1;
                if op_type == OP_INSERT {
                    bdp.endspaces = bdp.start_char_vcols - bdp.startspaces;
                } else if op_type == OP_APPEND {
                    bdp.startspaces += o_end_vcol - o_start_vcol + 1;
                    bdp.endspaces = bdp.start_char_vcols - bdp.startspaces;
                } else {
                    bdp.startspaces = o_end_vcol - o_start_vcol + 1;
                    if is_del && op_type != OP_LSHIFT {
                        // just putting the sum of those two into
                        // bdp->startspaces doesn't work for Visual replace,
                        // so we have to split the tab in two
                        bdp.startspaces = bdp.start_char_vcols - (bdp.start_vcol - o_start_vcol);
                        bdp.endspaces = bdp.end_vcol - o_end_vcol - 1;
                    }
                }
            } else {
                let mut vcol = bdp.end_vcol;
                let mut prev_pend = pend;
                pend = ops_hf::block_scan_end(
                    lnum,
                    line,
                    pend,
                    o_end_vcol,
                    &raw mut vcol,
                    &raw mut incr,
                    &raw mut prev_pend,
                );
                bdp.end_vcol = vcol;
                if bdp.end_vcol <= o_end_vcol
                    && (!is_del || op_type == OP_APPEND || op_type == OP_REPLACE)
                {
                    bdp.is_short = 1;
                    if op_type == OP_APPEND || virt {
                        bdp.endspaces = o_end_vcol - bdp.end_vcol + i32::from(oap.inclusive);
                    }
                } else if bdp.end_vcol > o_end_vcol {
                    bdp.endspaces = bdp.end_vcol - o_end_vcol - 1;
                    if !is_del && bdp.endspaces != 0 {
                        bdp.endspaces = incr - bdp.endspaces;
                        if pend != pstart {
                            pend = prev_pend;
                        }
                    }
                }
            }
            bdp.end_char_vcols = incr;
            if is_del && bdp.startspaces != 0 {
                pstart = prev_pstart;
            }
            bdp.textlen = pend.offset_from(pstart) as i32;
        }
        bdp.textcol = pstart.offset_from(line) as i32;
        bdp.textstart = pstart;
    }
    restore_lbr(lbr_saved);
}
export!(reovim_block_prep,(oap:*mut c_void,bdp:*mut BlockDef,lnum:i32,is_del:bool) -> () => block_prep(&mut *oap.cast(),&mut *bdp,lnum,is_del));

const ML_EMPTY: i32 = 1;

/// Handle a change operation
///
/// @return  true if edit() returns because of a CTRL-O command
fn op_change(oap: &mut OperatorArguments) -> i32 {
    let ostart = oap.start;
    let motion_type = oap.motion;
    let mut pre_textlen = 0;
    let mut pre_indent = 0;
    let mut bd = BlockDef::default();

    let mut l = ostart.col;
    if motion_type == MT_LINE_WISE {
        l = 0;
        reovim_base::editor_globals::set_can_si(crate::value::indent_options::may_do_si());
    }

    // First delete the text in the region.  In an empty buffer only need to
    // save for undo
    if (curbuf_live().read(buf::MLFLAGS) & ML_EMPTY) != 0 {
        if !u_save_cursor() {
            return 0;
        }
    } else if op_delete(oap) == 0 {
        return 0;
    }

    let cur = cursor_pos();
    if l > cur.col
        && crate::cursor::buf_line_len(crate::cursor::curbuf(), cur.line) != 0
        && !reovim_base::editor_globals::virtual_op().is_on()
    {
        let _ = crate::cursor::reovim_inc_cursor();
    }

    // check for still on same line (<CR> in inserted text meaningless)
    // skip blank lines too
    if motion_type == MT_BLOCK_WISE {
        // Add spaces before getting the current length.
        if reovim_base::editor_globals::virtual_op().is_on()
            && (cursor_pos().extra > 0 || crate::cursor::reovim_gchar_cursor() == 0)
        {
            let _ = crate::cursor::reovim_coladvance_force(crate::cursor::reovim_getviscol());
        }
        pre_textlen = crate::cursor::buf_line_len(crate::cursor::curbuf(), ostart.line);
        pre_indent = crate::cursor::with_buf_line(crate::cursor::curbuf(), ostart.line, |s| {
            leading_ascii_blanks(s) as i32
        });
        bd.textcol = cursor_pos().col;
    }

    if motion_type == MT_LINE_WISE {
        crate::value::indent::reovim_fix_indent();
    }

    // Reset finish_op now, don't want it set inside edit().
    let save_finish_op = reovim_base::editor_globals::replace_finish_op(false);
    let r = crate::input::edit::machine::reovim_edit(0, false, 1);
    reovim_base::editor_globals::set_finish_op(save_finish_op);
    let retval = i32::from(r);

    // In Visual block mode, handle copying the new text to all lines of the
    // block.
    // Don't repeat the insert when Insert mode ended with CTRL-C.
    let oend = oap.end;
    if motion_type == MT_BLOCK_WISE
        && ostart.line != oend.line
        && !reovim_base::editor_globals::got_int()
    {
        // Auto-indenting may have changed the indent.  If the cursor was past
        // the indent, exclude that indent change from the inserted text.
        if bd.textcol > pre_indent {
            let new_indent =
                crate::cursor::with_buf_line(crate::cursor::curbuf(), ostart.line, |s| {
                    leading_ascii_blanks(s) as i32
                });
            pre_textlen += new_indent - pre_indent;
            bd.textcol += new_indent - pre_indent;
        }

        let ins_len =
            crate::cursor::buf_line_len(crate::cursor::curbuf(), ostart.line) - pre_textlen;
        if ins_len > 0 {
            // Subsequent calls to ml_get() flush the firstline data - take an owned
            // Safe Rust copy of the inserted text.
            let ins_text =
                crate::cursor::with_buf_line(crate::cursor::curbuf(), ostart.line, |s| {
                    let start_idx = bd.textcol.max(0) as usize;
                    let end_idx = start_idx.saturating_add(ins_len as usize).min(s.len());
                    s.get(start_idx..end_idx).unwrap_or(&[]).to_vec()
                });
            for linenr in (ostart.line + 1)..=oend.line {
                block_prep(oap, &mut bd, linenr, true);
                if bd.is_short == 0 || reovim_base::editor_globals::virtual_op().is_on() {
                    let mut vpos = Position {
                        line: 0,
                        col: 0,
                        extra: 0,
                    };

                    // If the block starts in virtual space, count the
                    // initial coladd offset as part of "startspaces"
                    if bd.is_short != 0 {
                        vpos.line = linenr;
                        let _ = crate::cursor::reovim_getvpos(
                            crate::cursor::curwin(),
                            &mut vpos,
                            oap.start_column,
                        );
                    }
                    let built = crate::cursor::with_buf_line(
                        crate::cursor::curbuf(),
                        linenr,
                        |old_slice| {
                            build_block_change_line(
                                old_slice,
                                bd.textcol as usize,
                                vpos.extra as usize,
                                &ins_text,
                            )
                        },
                    );
                    ml_replace_line(linenr, built);
                    ops_hf::splice_cols(linenr - 1, bd.textcol, 0, vpos.extra + ins_len);
                }
            }
            crate::cursor::check_cursor(crate::cursor::curwin());
            changed_lines_full(ostart.line + 1, oend.line + 1);
        }
    }
    ops_hf::auto_format();

    retval
}
export!(reovim_op_change,(oap:*mut c_void) -> i32 => op_change(&mut *oap.cast()));

/// Handle CTRL-A and CTRL-X in Normal and Visual mode.
///
/// @param[in]  oap      Arguments of operator.
/// @param[in]  Prenum1  Amount of addition or subtraction.
/// @param[in]  g_cmd    Prefixed with `g`.
fn op_addsub(oap: &mut OperatorArguments, prenum1: i32, g_cmd: bool) {
    let op_type = oap.operation;
    let motion_type = oap.motion;
    let mut bd = BlockDef::default();
    let mut change_cnt = 0i64;
    let mut amount = prenum1;

    // do_addsub() might trigger re-evaluation of 'foldexpr' halfway, when the
    // buffer is not completely updated yet. Postpone updating folds until before
    // the call to changed_lines().
    reovim_base::editor_globals::add_disable_fold_update(1);

    if !reovim_base::editor_globals::visual_active() {
        let mut pos = cursor_pos();
        if !u_save_cursor() {
            reovim_base::editor_globals::add_disable_fold_update(-1);
            return;
        }
        change_cnt = i64::from(do_addsub(op_type, &mut pos, 0, amount));
        reovim_base::editor_globals::add_disable_fold_update(-1);
        if change_cnt != 0 {
            changed_lines_full(pos.line, pos.line + 1);
        }
    } else {
        let mut length;
        let mut startpos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };

        if !u_save(oap.start.line - 1, oap.end.line + 1) {
            reovim_base::editor_globals::add_disable_fold_update(-1);
            return;
        }

        let mut pos = oap.start;
        while pos.line <= oap.end.line {
            if motion_type == MT_BLOCK_WISE {
                // Visual block mode
                block_prep(oap, &mut bd, pos.line, false);
                pos.col = bd.textcol;
                length = bd.textlen;
            } else if motion_type == MT_LINE_WISE {
                with_cursor_mut(|cur| cur.col = 0);
                pos.col = 0;
                length = crate::cursor::buf_line_len(crate::cursor::curbuf(), pos.line);
            } else {
                // oap->motion_type == kMTCharWise
                if pos.line == oap.start.line && !oap.inclusive {
                    let _ = ml_dec(&mut oap.end);
                }
                length = crate::cursor::buf_line_len(crate::cursor::curbuf(), pos.line);
                pos.col = 0;
                if pos.line == oap.start.line {
                    pos.col += oap.start.col;
                    length -= oap.start.col;
                }
                if pos.line == oap.end.line {
                    length = crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.end.line);
                    oap.end.col = oap.end.col.min(length - 1);
                    length = oap.end.col - pos.col + 1;
                }
            }
            let one_change = do_addsub(op_type, &mut pos, length, amount);
            if one_change {
                // Remember the start position of the first change.
                if change_cnt == 0 {
                    startpos = curbuf_live().read(buf::OP_START);
                }
                change_cnt += 1;
            }

            if g_cmd && one_change {
                amount += prenum1;
            }
            pos.line += 1;
        }

        reovim_base::editor_globals::add_disable_fold_update(-1);
        if change_cnt != 0 {
            changed_lines_full(oap.start.line, oap.end.line + 1);
        }

        if change_cnt == 0 && oap.visual {
            // No change: need to remove the Visual selection
            redraw_curbuf_later(20);
        }

        // Set '[ mark if something changed. Keep the last end
        // position from do_addsub().
        if change_cnt > 0 && !cmdmod_keep_op_marks() {
            curbuf_live_mut().write(buf::OP_START, startpos);
        }

        if change_cnt > reovim_base::option_values::REPORT.get() {
            let mut buf = [0u8; 64];
            let n = crate::message::format_into_stack_buf(
                &mut buf,
                format_args!("{change_cnt} lines changed"),
            );
            smsg_bytes_safe(0, &buf[..n]);
        }
    }
}
export!(reovim_op_addsub,(oap:*mut c_void,prenum1:i32,g_cmd:bool) -> () => op_addsub(&mut *oap.cast(),prenum1,g_cmd));

const NUMBUFLEN: usize = 65;
/// C keeps this as a function-local static: the case of the last hex digit seen.
static HEXUPPER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn has_flag_bytes(flags: &[u8], c: u8) -> bool {
    flags.contains(&c)
}

#[derive(Debug, PartialEq, Eq)]
struct AddsubTarget {
    col: i32,
    length: i32,
    firstdigit: i32,
    negative: bool,
    was_positive: bool,
    blank_unsigned: bool,
    is_alpha: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum AddsubScanOutcome {
    Found(AddsubTarget),
    OutOfRange,
    Beep,
}

struct AddsubScanConfig {
    start_col: i32,
    save_coladd: i32,
    length: i32,
    visual: bool,
    do_hex: bool,
    do_bin: bool,
    do_alpha: bool,
    do_unsigned: bool,
    do_blank: bool,
    arabic_shaping: bool,
}

/// Pure Safe Rust scanner that locates the target number or alphabetic character
/// for `<C-A>`/`<C-X>` on a line slice, along with sign and boundary metadata.
fn find_addsub_target(line: &[u8], cfg: AddsubScanConfig) -> AddsubScanOutcome {
    let linelen = line.len() as i32;
    let at = |i: i32| -> u8 {
        usize::try_from(i)
            .ok()
            .and_then(|idx| line.get(idx).copied())
            .unwrap_or(0)
    };
    let head = |i: i32| -> i32 {
        usize::try_from(i).ok().map_or(0, |idx| {
            crate::value::mbyte::utf_head_off_slice(line, idx) as i32
        })
    };
    let is_bin = |c: u8| c == b'0' || c == b'1';
    let is_alpha = |c: u8| c.is_ascii_alphabetic();
    let is_white = |c: u8| c == b' ' || c == b'\t';

    let mut col = cfg.start_col;
    let mut length = cfg.length;
    let mut blank_unsigned = false;
    let mut negative = false;
    let mut was_positive = true;

    if col + i32::from(cfg.save_coladd != 0) >= linelen {
        return AddsubScanOutcome::OutOfRange;
    }

    // First check if we are on a hexadecimal/binary number, after "0x"/"0b".
    if !cfg.visual {
        if cfg.do_bin {
            while col > 0 && is_bin(at(col)) {
                col -= 1;
                col -= head(col);
            }
        }
        if cfg.do_hex {
            while col > 0 && at(col).is_ascii_hexdigit() {
                col -= 1;
                col -= head(col);
            }
        }
        if cfg.do_bin
            && cfg.do_hex
            && !(col > 0
                && (at(col) == b'X' || at(col) == b'x')
                && at(col - 1) == b'0'
                && head(col - 1) == 0
                && at(col + 1).is_ascii_hexdigit())
        {
            // In case of binary/hexadecimal pattern overlap match, rescan.
            col = cfg.start_col;
            while col > 0 && at(col).is_ascii_digit() {
                col -= 1;
                col -= head(col);
            }
        }

        if (cfg.do_hex
            && col > 0
            && (at(col) == b'X' || at(col) == b'x')
            && at(col - 1) == b'0'
            && head(col - 1) == 0
            && at(col + 1).is_ascii_hexdigit())
            || (cfg.do_bin
                && col > 0
                && (at(col) == b'B' || at(col) == b'b')
                && at(col - 1) == b'0'
                && head(col - 1) == 0
                && is_bin(at(col + 1)))
        {
            // Found hexadecimal or binary number, move to its start.
            col -= 1;
            col -= head(col);
        } else {
            // Search forward and then backward to find the start of number.
            col = cfg.start_col;
            while at(col) != 0 && !at(col).is_ascii_digit() && !(cfg.do_alpha && is_alpha(at(col)))
            {
                col += 1;
            }
            while col > 0 && at(col - 1).is_ascii_digit() && !(cfg.do_alpha && is_alpha(at(col))) {
                col -= 1;
            }
        }
    }

    if cfg.visual {
        while at(col) != 0
            && length > 0
            && !at(col).is_ascii_digit()
            && !(cfg.do_alpha && is_alpha(at(col)))
        {
            let mb_len = cluster_len_in_slice(line, col.max(0) as usize, cfg.arabic_shaping) as i32;
            col += mb_len;
            length -= mb_len;
        }
        if length == 0 {
            return AddsubScanOutcome::OutOfRange;
        }
        if col > cfg.start_col && at(col - 1) == b'-' && head(col - 1) == 0 && !cfg.do_unsigned {
            if cfg.do_blank && col >= 2 && !is_white(at(col - 2)) {
                blank_unsigned = true;
            } else {
                negative = true;
                was_positive = false;
            }
        }
    }

    let firstdigit = i32::from(at(col));
    let fd_alpha = is_alpha(firstdigit as u8);
    if !(firstdigit as u8).is_ascii_digit() && !(cfg.do_alpha && fd_alpha) {
        return AddsubScanOutcome::Beep;
    }

    let is_alpha_target = cfg.do_alpha && fd_alpha;
    if !is_alpha_target
        && col > 0
        && at(col - 1) == b'-'
        && head(col - 1) == 0
        && !cfg.visual
        && !cfg.do_unsigned
    {
        if cfg.do_blank && col >= 2 && !is_white(at(col - 2)) {
            blank_unsigned = true;
        } else {
            col -= 1;
            negative = true;
        }
    }

    AddsubScanOutcome::Found(AddsubTarget {
        col,
        length,
        firstdigit,
        negative,
        was_positive,
        blank_unsigned,
        is_alpha: is_alpha_target,
    })
}

struct AddsubUnsignedMode {
    do_unsigned: bool,
    blank_unsigned: bool,
}

/// Pure Safe Rust value arithmetic for `<C-A>`/`<C-X>`, including sign wraparound and unsigned clamping.
fn compute_addsub_result(
    op_type: i32,
    prenum1: i32,
    mut n: u64,
    pre: i32,
    overflow: bool,
    mut negative: bool,
    unsigned_mode: AddsubUnsignedMode,
) -> (u64, bool) {
    let AddsubUnsignedMode {
        do_unsigned,
        blank_unsigned,
    } = unsigned_mode;
    let mut subtract = op_type == OP_NR_SUB;
    if negative {
        subtract ^= true;
    }

    let oldn = n;
    if !overflow {
        let amount = i64::from(prenum1) as u64;
        n = if subtract {
            n.wrapping_sub(amount)
        } else {
            n.wrapping_add(amount)
        };
    }

    // handle wraparound for decimal numbers
    if pre == 0 {
        if subtract {
            if n > oldn {
                n = 1u64.wrapping_add(n ^ u64::MAX);
                negative ^= true;
            }
        } else if n < oldn {
            n ^= u64::MAX;
            negative ^= true;
        }
        if n == 0 {
            negative = false;
        }
    }

    if (do_unsigned || blank_unsigned) && negative {
        n = if subtract { 0 } else { u64::MAX };
        negative = false;
    }

    (n, negative)
}

#[allow(clippy::cognitive_complexity)]
fn do_addsub(op_type: i32, pos: &mut Position, length_in: i32, prenum1: i32) -> bool {
    let (do_hex, do_oct, do_bin, do_alpha, do_unsigned, do_blank) = {
        let nf_bytes = curbuf_live().read_cstr_bytes(BUF_P_NF);
        (
            has_flag_bytes(nf_bytes, b'x'),
            has_flag_bytes(nf_bytes, b'o'),
            has_flag_bytes(nf_bytes, b'b'),
            has_flag_bytes(nf_bytes, b'p'),
            has_flag_bytes(nf_bytes, b'u'),
            has_flag_bytes(nf_bytes, b'k'),
        )
    };
    let visual: bool = reovim_base::editor_globals::visual_active();
    let save_cursor = cursor_pos();
    let virt_active = crate::input::state::reovim_virtual_active(crate::cursor::curwin());
    let save_coladd = if virt_active {
        let saved = pos.extra;
        pos.extra = 0;
        saved
    } else {
        0
    };
    set_cursor_pos(*pos);

    let arabic = crate::value::mbyte::arabic_shaping();
    let (scan, linelen) = crate::cursor::with_buf_line(crate::cursor::curbuf(), pos.line, |line| {
        let outcome = find_addsub_target(
            line,
            AddsubScanConfig {
                start_col: pos.col,
                save_coladd,
                length: length_in,
                visual,
                do_hex,
                do_bin,
                do_alpha,
                do_unsigned,
                do_blank,
                arabic_shaping: arabic,
            },
        );
        (outcome, line.len() as i32)
    });

    let mut did_change = false;
    match scan {
        AddsubScanOutcome::OutOfRange => {}
        AddsubScanOutcome::Beep => crate::input::reader::reovim_beep_flush(),
        AddsubScanOutcome::Found(target) => {
            let mut col = target.col;
            let mut length = target.length;
            let mut firstdigit = target.firstdigit;
            let mut negative = target.negative;
            let was_positive = target.was_positive;
            let blank_unsigned = target.blank_unsigned;

            let (startpos, endpos) = {
                let b_vis_curswant = curbuf_live().read(buf::VISUAL_CURSWANT);
                // SAFETY: `pos.line` points into a live memline line; `str2nr`, `del_char`,
                // and `ins_str` operate on live `curbuf` / `curwin->w_cursor`.
                unsafe {
                    if target.is_alpha {
                        let upper = (firstdigit as u8).is_ascii_uppercase();
                        let ord = if firstdigit < i32::from(b'a') {
                            firstdigit - i32::from(b'A')
                        } else {
                            firstdigit - i32::from(b'a')
                        };
                        if op_type == OP_NR_SUB {
                            if ord < prenum1 {
                                firstdigit = i32::from(if upper { b'A' } else { b'a' });
                            } else {
                                firstdigit -= prenum1;
                            }
                        } else if 26 - ord - 1 < prenum1 {
                            firstdigit = i32::from(if upper { b'Z' } else { b'z' });
                        } else {
                            firstdigit += prenum1;
                        }
                        with_cursor_mut(|cur| cur.col = col);
                        let sp = cursor_pos();
                        did_change = true;
                        let _ = crate::storage::change::retired::del_char(false);
                        ins_char(firstdigit);
                        let ep = cursor_pos();
                        with_cursor_mut(|cur| cur.col = col);
                        (sp, ep)
                    } else {
                        let maxlen = if visual
                            && reovim_base::editor_globals::visual_mode() != i32::from(b'V')
                        {
                            if b_vis_curswant == i32::MAX {
                                linelen - col
                            } else {
                                length
                            }
                        } else {
                            0
                        };
                        let mut pre = 0i32;
                        let mut n = 0u64;
                        let mut overflow = false;

                        let ptr0 = ops_hf::line(pos.line);
                        ops_hf::str2nr(
                            ptr0.offset(col as isize),
                            &raw mut pre,
                            &raw mut length,
                            do_bin,
                            do_oct,
                            do_hex,
                            &raw mut n,
                            maxlen,
                            &raw mut overflow,
                        );

                        // ignore leading '-' for hex, octal and bin numbers
                        if pre != 0 && negative {
                            col += 1;
                            length -= 1;
                            negative = false;
                        }

                        let (new_n, new_negative) = compute_addsub_result(
                            op_type,
                            prenum1,
                            n,
                            pre,
                            overflow,
                            negative,
                            AddsubUnsignedMode {
                                do_unsigned,
                                blank_unsigned,
                            },
                        );
                        n = new_n;
                        negative = new_negative;

                        if visual && !was_positive && !negative && col > 0 {
                            // need to remove the '-'
                            col -= 1;
                            length += 1;
                        }

                        with_cursor_mut(|cur| cur.col = col);
                        let sp = cursor_pos();
                        did_change = true;
                        let mut todel = length;
                        let mut c = crate::cursor::reovim_gchar_cursor();

                        // Don't include the '-' in the length, only the length of the part
                        // after it is kept the same.
                        if c == i32::from(b'-') {
                            length -= 1;
                        }

                        // Delete the old number, noting the case of its last letter: C formats
                        // after deleting, and keeps the previous case when there is no letter.
                        let mut deleted_upper = None;
                        while todel > 0 {
                            todel -= 1;
                            let u = ops_hf::alpha_upper(c);
                            if u >= 0 {
                                deleted_upper = Some(u != 0);
                            }
                            let _ = crate::storage::change::retired::del_char(false);
                            c = crate::cursor::reovim_gchar_cursor();
                        }
                        let hex_upper = deleted_upper.unwrap_or_else(|| {
                            HEXUPPER.load(core::sync::atomic::Ordering::Relaxed)
                        });
                        HEXUPPER.store(hex_upper, core::sync::atomic::Ordering::Relaxed);

                        let mut buf1 = format_addsub_number(AddsubFormatSpec {
                            n,
                            negative,
                            visual,
                            was_positive,
                            pre,
                            firstdigit,
                            do_oct,
                            hex_upper,
                            length,
                        });
                        let buf1len = buf1.len();
                        buf1.push(0);
                        ops_hf::ins_str(buf1.as_mut_ptr(), buf1len);
                        let ep = cursor_pos();
                        with_cursor_mut(|cur| {
                            if cur.col != 0 {
                                cur.col -= 1;
                            }
                        });
                        (sp, ep)
                    }
                }
            };

            if !cmdmod_keep_op_marks() {
                let mut b = curbuf_live_mut();
                b.write(buf::OP_START, startpos);
                let mut op_end = endpos;
                if op_end.col > 0 {
                    op_end.col -= 1;
                }
                b.write(buf::OP_END, op_end);
            }
        }
    }

    if visual {
        set_cursor_pos(save_cursor);
    } else if did_change {
        curwin_live_mut().write(win::SET_CURSWANT, 1);
    } else if virt_active {
        with_cursor_mut(|cur| cur.extra = save_coladd);
    }

    did_change
}
export!(reovim_do_addsub,(op_type:i32,pos:*mut Position,length:i32,prenum1:i32) -> bool => do_addsub(op_type,&mut *pos,length,prenum1));

fn leading_ascii_blanks(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| b != b' ' && b != TAB)
        .unwrap_or(bytes.len())
}

/// Pure Safe Rust helper finding the start byte of the UTF-8 character immediately before `end`.
fn prev_char_start(bytes: &[u8], end: usize) -> Option<usize> {
    if end == 0 {
        return None;
    }
    let b = bytes[end - 1];
    if b < 0x80 {
        Some(end - 1)
    } else {
        Some(end - 1 - crate::value::mbyte::utf_head_off_slice(bytes, end - 1))
    }
}

/// Pure Safe Rust helper returning `(last_char, second_last_char)` Unicode scalars of `bytes`.
fn trailing_two_chars(bytes: &[u8]) -> (i32, i32) {
    let Some(c1_start) = prev_char_start(bytes, bytes.len()) else {
        return (0, 0);
    };
    let (_, ch1) = crate::utf8::decode_with_length_slice(&bytes[c1_start..]);
    let ch2 = match prev_char_start(bytes, c1_start) {
        Some(c2_start) => crate::utf8::decode_with_length_slice(&bytes[c2_start..]).1,
        None => 0,
    };
    (ch1, ch2)
}

/// Pure Safe Rust computation of how many spaces to insert before `trimmed` when joining lines.
fn compute_join_spaces(
    trimmed: &[u8],
    sumsize: i32,
    mut endcurr1: i32,
    endcurr2: i32,
    fo_m: bool,
    fo_b: bool,
    joinspaces: bool,
) -> i32 {
    let first = trimmed.first().copied().unwrap_or(0);
    if first == 0 || first == b')' || sumsize == 0 || endcurr1 == i32::from(TAB) {
        return 0;
    }
    let next_ch = crate::utf8::decode_with_length_slice(trimmed).1;
    if (fo_m && !(next_ch < 0x100 && endcurr1 < 0x100))
        || (fo_b
            && !(next_ch < 0x100 && !ops_hf::eat_space(endcurr1))
            && !(endcurr1 < 0x100 && !ops_hf::eat_space(next_ch)))
    {
        return 0;
    }
    let mut spaces = 0i32;
    if endcurr1 == i32::from(b' ') {
        endcurr1 = endcurr2;
    } else {
        spaces += 1;
    }
    if joinspaces
        && (endcurr1 == i32::from(b'.')
            || endcurr1 == i32::from(b'?')
            || endcurr1 == i32::from(b'!'))
    {
        spaces += 1;
    }
    spaces
}

/// Join 'count' lines (minimal 2) at cursor position.
/// When "save_undo" is true save lines for undo first.
/// Set "use_formatoptions" to false when e.g. processing backspace and comment
/// leaders should not be removed.
/// When setmark is true, sets the '[ and '] mark, else, the caller is expected
/// to set those marks.
///
/// @return  FAIL for failure, OK otherwise
fn do_join(
    count: usize,
    insert_space: bool,
    save_undo: bool,
    use_formatoptions: bool,
    setmark: bool,
) -> i32 {
    let mut endcurr1 = 0i32;
    let mut endcurr2 = 0i32;
    let mut currsize = 0i32; // size of the current line
    let col;
    let mut sumsize = 0i32; // size of the long new line
    let remove_comments =
        use_formatoptions && crate::value::textformat::reovim_has_format_option(i32::from(b'j'));
    let mut prev_was_comment = false;

    if save_undo {
        let line = cursor_pos().line;
        if !u_save(line - 1, line + count as i32) {
            return 0;
        }
    }
    let cur_line = cursor_pos().line;
    let curbuf_ref = crate::cursor::curbuf();
    let mut spaces = vec![0i32; count];
    let mut join_builder = JoinLineBuilder::with_count(count);
    let mut first_line_len = 0i32;
    let mut line_buf: Vec<u8> = Vec::new();

    // SAFETY: Single-threaded editor runtime; `curbuf` is live for `em_splice` and `del_lines`.
    unsafe {
        // Compute the final joined line, spaces inserted before each line,
        // and mark-shift offsets in a single forward pass.
        for t in 0..count as i32 {
            let ti = t as usize;
            crate::cursor::with_buf_line(curbuf_ref, cur_line + t, |s| {
                line_buf.clear();
                line_buf.extend_from_slice(s);
            });
            line_buf.push(0);
            let orig_bytes = core::ffi::CStr::from_bytes_until_nul(&line_buf)
                .map_or(&line_buf[..], |c| c.to_bytes());
            let mut curr_off = 0usize;

            if t == 0 && setmark && !cmdmod_keep_op_marks() {
                // Set the '[ mark.
                let mut b = curbuf_live_mut();
                let mut op_start = b.read(buf::OP_START);
                op_start.line = cur_line;
                op_start.col = orig_bytes.len() as i32;
                b.write(buf::OP_START, op_start);
            }
            if remove_comments {
                // We don't want to remove the comment leader if the
                // previous line is not a comment.
                let cstr = core::ffi::CStr::from_bytes_until_nul(&line_buf)
                    .expect("NUL-terminated line buffer");
                curr_off += skip_comment(
                    cstr,
                    t > 0 && prev_was_comment,
                    insert_space,
                    &mut prev_was_comment,
                );
            }

            // An on_bytes callback on the preceding splice may have changed the options.
            if insert_space && t > 0 {
                curr_off += leading_ascii_blanks(&orig_bytes[curr_off..]);
                spaces[ti] += compute_join_spaces(
                    &orig_bytes[curr_off..],
                    sumsize,
                    endcurr1,
                    endcurr2,
                    crate::value::textformat::reovim_has_format_option(i32::from(b'M')),
                    crate::value::textformat::reovim_has_format_option(i32::from(b'B')),
                    reovim_base::option_values::JOINSPACES.get(),
                );
            }

            let trimmed_prefix = curr_off as i32;
            if t > 0 && reovim_base::editor_globals::curbuf_splice_pending() == 0 {
                let rem = trimmed_prefix;
                let sp = spaces[ti];
                crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                    curbuf_ref.as_ptr(),
                    cur_line - 1,
                    sumsize,
                    1,
                    rem,
                    rem as isize + 1,
                    0,
                    sp,
                    sp as isize,
                    1,
                );
            }
            let curr_slice = &orig_bytes[curr_off..];
            currsize = curr_slice.len() as i32;
            if t == 0 {
                first_line_len = currsize;
            }
            join_builder.push_segment(curr_slice, spaces[ti], trimmed_prefix);
            sumsize += currsize + spaces[ti];
            (endcurr1, endcurr2) = if insert_space && currsize > 0 {
                trailing_two_chars(curr_slice)
            } else {
                (0, 0)
            };
            crate::input::os::reovim_line_breakcheck();
            if reovim_base::editor_globals::got_int() {
                return 0;
            }
        }

        // store the column position before last line
        col = sumsize - currsize - spaces[count - 1];

        reovim_base::editor_globals::set_curbuf_splice_pending(
            reovim_base::editor_globals::curbuf_splice_pending() + 1,
        );

        let (joined_buf, shifts) = join_builder.finish();
        // One walk of the mark tables for the whole join (RS-041).
        crate::value::marks::mark_join_adjust(cur_line, &shifts);

        ml_replace_line(cur_line, joined_buf);

        if setmark && !cmdmod_keep_op_marks() {
            // Set the '] mark.
            let mut b = curbuf_live_mut();
            let mut op_end = b.read(buf::OP_END);
            op_end.line = cur_line;
            op_end.col = sumsize;
            b.write(buf::OP_END, op_end);
        }

        // Only report the change in the first line here, del_lines() will report
        // the deleted line.
        ops_hf::changed_lines_col(cur_line, first_line_len, cur_line + 1);

        // Delete following lines. To do this we move the cursor there
        // briefly, and then move it back. After del_lines() the cursor may
        // have moved up (last line deleted), so the current lnum is kept in t.
        let t = cursor_pos().line;
        with_cursor_mut(|cur| cur.line += 1);
        crate::storage::change::retired::del_lines(count as i32 - 1, false);
        with_cursor_mut(|cur| cur.line = t);
    }

    reovim_base::editor_globals::set_curbuf_splice_pending(
        reovim_base::editor_globals::curbuf_splice_pending() - 1,
    );
    curbuf_live_mut().write(buf::DELETED_BYTES2, 0);

    // Set the cursor column:
    // Vi compatible: use the column of the first join
    // vim:             use the column of the last join
    with_cursor_mut(|cur| {
        cur.col = if cpo_has(cpo::JOINCOL) {
            first_line_len
        } else {
            col
        };
        cur.extra = 0;
    });
    crate::cursor::check_cursor_col(crate::cursor::curwin());
    // Note: check_cursor_col may set col/extra; clear extra again just like original lines 3415.
    with_cursor_mut(|cur| cur.extra = 0);
    curwin_live_mut().write(win::SET_CURSWANT, 1);

    1
}
export!(safe reovim_do_join,do_join,(count:usize,insert_space:bool,save_undo:bool,use_formatoptions:bool,setmark:bool) -> i32);

/// Give some info about the position of the cursor (for "g CTRL-G").
/// In Visual mode, give some info about the selected region.  (In this case,
/// the *_count_cursor variables store running totals for the selection.)
///
/// @param dict  when not NULL, store the info there instead of showing it.
fn cursor_pos_info(dict: Option<&mut crate::value::Dict>) {
    let dict = dict.map_or(ptr::null_mut(), |d| {
        (d as *mut crate::value::Dict).cast::<c_void>()
    });
    let mut byte_count = 0i64;
    let mut bom_count = 0i64;
    let mut byte_count_cursor = 0i64;
    let mut char_count = 0i64;
    let mut char_count_cursor = 0i64;
    let mut word_count = 0i64;
    let mut word_count_cursor = 0i64;
    let zero = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    let mut min_pos = zero;
    let mut max_pos = zero;
    let mut oparg = crate::cursor::mouse::control::empty_operator_arguments();
    let mut bd = BlockDef::default();
    let l_visual_active = reovim_base::editor_globals::visual_active();
    let l_visual_mode = reovim_base::editor_globals::visual_mode();
    let arabic = crate::value::mbyte::arabic_shaping();

    // SAFETY: `dict` is an optional live `Dict` ref; `getvcols_no_showbreak`, `pos_info_message`,
    // `pos_info_dict`, and `msg` read initialized local slices/structs on the main editor thread.
    unsafe {
        if (curbuf_live().read(buf::MLFLAGS) & ML_EMPTY) != 0 {
            if dict.is_null() {
                crate::message::msg_cstr(reovim_base::errors::NO_LINES_MSG, 0);
                return;
            }
        } else {
            let mut last_check = 100000i64;
            let mut line_count_selected = 0;
            let eol_size = if is_dos_fileformat(curbuf_live()) {
                2
            } else {
                1
            };
            let cur = cursor_pos();

            if l_visual_active {
                let v: Position = reovim_base::editor_globals::VISUAL.get();
                if (v.line, v.col, v.extra) < (cur.line, cur.col, cur.extra) {
                    min_pos = v;
                    max_pos = cur;
                } else {
                    min_pos = cur;
                    max_pos = v;
                }
                if selection_first_byte() == b'e' && max_pos.col > 0 {
                    max_pos.col -= 1;
                }

                if l_visual_mode == 22 {
                    oparg.visual = true;
                    oparg.motion = MT_BLOCK_WISE;
                    oparg.operation = OP_NOP;
                    // 'showbreak' is cleared around this getvcols() call in the callback.
                    ops_hf::getvcols_no_showbreak(
                        &raw mut min_pos,
                        &raw mut max_pos,
                        &raw mut oparg.start_column,
                        &raw mut oparg.end_column,
                    );
                    if curwin_live().read(win::CURSWANT) == i32::MAX {
                        oparg.end_column = i32::MAX;
                    }
                    // Swap the start, end vcol if needed
                    if oparg.end_column < oparg.start_column {
                        core::mem::swap(&mut oparg.start_column, &mut oparg.end_column);
                    }
                }
                line_count_selected = max_pos.line - min_pos.line + 1;
            }

            let line_count = curbuf_live().line_count();
            let curbuf_ref = crate::cursor::curbuf();
            let curwin_ref = crate::cursor::curwin();

            for lnum in 1..=line_count {
                // Check for a CTRL-C every 100000 characters.
                if byte_count > last_check {
                    crate::input::os::reovim_os_breakcheck();
                    if reovim_base::editor_globals::got_int() {
                        return;
                    }
                    last_check = byte_count + 100000;
                }

                // Do extra processing for VIsual mode.
                if l_visual_active && lnum >= min_pos.line && lnum <= max_pos.line {
                    let mut sel_start: Option<usize> = None;
                    let mut len = 0i32;

                    if l_visual_mode == 22 {
                        reovim_base::editor_globals::set_virtual_op(
                            crate::input::state::reovim_virtual_active(curwin_ref).into(),
                        );
                        block_prep(&mut oparg, &mut bd, lnum, false);
                        reovim_base::editor_globals::set_virtual_op(
                            reovim_base::editor_globals::VirtualOp::Unset,
                        );
                        if !bd.textstart.is_null() {
                            sel_start = Some(bd.textcol.max(0) as usize);
                            len = bd.textlen;
                        }
                    } else if l_visual_mode == i32::from(b'V') {
                        sel_start = Some(0);
                        len = i32::MAX;
                    } else if l_visual_mode == i32::from(b'v') {
                        let start_col = if lnum == min_pos.line { min_pos.col } else { 0 };
                        let end_col = if lnum == max_pos.line {
                            max_pos.col - start_col + 1
                        } else {
                            i32::MAX
                        };
                        sel_start = Some(start_col.max(0) as usize);
                        len = end_col;
                    }

                    if let Some(start_idx) = sel_start {
                        let noeol_last = lnum == line_count && trailing_eol_absent(curbuf_live());
                        crate::cursor::with_buf_line(curbuf_ref, lnum, |line_bytes| {
                            let sub = line_bytes.get(start_idx..).unwrap_or(&[]);
                            byte_count_cursor += line_count_info_bytes(
                                sub,
                                &mut word_count_cursor,
                                &mut char_count_cursor,
                                i64::from(len),
                                eol_size,
                                arabic,
                            );
                            if noeol_last && (sub.len() as i32) < len {
                                byte_count_cursor -= i64::from(eol_size);
                            }
                        });
                    }
                } else if lnum == cur.line {
                    // In non-visual mode, check for the line the cursor is on
                    word_count_cursor += word_count;
                    char_count_cursor += char_count;
                    byte_count_cursor = byte_count
                        + crate::cursor::with_buf_line(curbuf_ref, lnum, |line_bytes| {
                            line_count_info_bytes(
                                line_bytes,
                                &mut word_count_cursor,
                                &mut char_count_cursor,
                                i64::from(cur.col) + 1,
                                eol_size,
                                arabic,
                            )
                        });
                }
                // Add to the running totals
                byte_count += crate::cursor::with_buf_line(curbuf_ref, lnum, |line_bytes| {
                    line_count_info_bytes(
                        line_bytes,
                        &mut word_count,
                        &mut char_count,
                        i64::from(i32::MAX),
                        eol_size,
                        arabic,
                    )
                });
            }

            // Correction for when last line doesn't have an EOL.
            if trailing_eol_absent(curbuf_live()) {
                byte_count -= i64::from(eol_size);
            }

            bom_count = i64::from(ops_hf::bomb_size());
            if dict.is_null() {
                // The translated message text is formatted and shown by the callback.
                let counts = [
                    word_count_cursor,
                    word_count,
                    char_count_cursor,
                    char_count,
                    byte_count_cursor,
                    byte_count,
                    bom_count,
                ];
                ops_hf::pos_info_message(
                    l_visual_active,
                    l_visual_mode,
                    &raw mut min_pos,
                    &raw mut max_pos,
                    (&raw mut oparg).cast::<c_void>(),
                    line_count_selected,
                    counts.as_ptr(),
                );
            }
        }

        if !dict.is_null() {
            let counts = [
                word_count,
                char_count,
                byte_count + bom_count,
                byte_count_cursor,
                char_count_cursor,
                word_count_cursor,
            ];
            ops_hf::pos_info_dict(dict, l_visual_active, counts.as_ptr());
        }
    }
}
export!(reovim_cursor_pos_info,(dict:*mut c_void) -> () => cursor_pos_info(dict.cast::<crate::value::Dict>().as_mut()));

fn pos_le(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) <= (b.line, b.col, b.extra)
}

/// Replace the whole area with one character.
fn op_replace(oap: &mut OperatorArguments, mut c: i32) -> i32 {
    let mut bd = BlockDef::default();
    let mut had_ctrl_v_cr = false;

    if (curbuf_live().read(buf::MLFLAGS) & ML_EMPTY) != 0 || oap.empty {
        return 1; // nothing to do
    }
    if c == -1 {
        // REPLACE_CR_NCHAR
        had_ctrl_v_cr = true;
        c = 13;
    } else if c == -2 {
        // REPLACE_NL_NCHAR
        had_ctrl_v_cr = true;
        c = 10;
    }

    mb_adjust_opend(oap);

    if !u_save(oap.start.line - 1, oap.end.line + 1) {
        return 0;
    }

    // block mode replace
    if oap.motion == MT_BLOCK_WISE {
        let o_start_vcol = oap.start_column;
        let o_end_vcol = oap.end_column;
        bd.is_max = i32::from(curwin_live().read(win::CURSWANT) == i32::MAX);
        while cursor_pos().line <= oap.end.line {
            with_cursor_mut(|cur| cur.col = 0); // make sure cursor position is valid
            let cur_line = cursor_pos().line;
            block_prep(oap, &mut bd, cur_line, true);
            let virt = reovim_base::editor_globals::virtual_op().is_on();
            if !(bd.textlen == 0 && (!virt || bd.is_max != 0)) {
                // If the range starts in virtual space, count the initial
                // coladd offset as part of "startspaces"
                if virt
                    && bd.is_short != 0
                    && crate::cursor::with_buf_line(crate::cursor::curbuf(), cur_line, |s| {
                        s.get(bd.textcol.max(0) as usize).copied().unwrap_or(0) == 0
                    })
                {
                    let mut vpos = Position {
                        line: cur_line,
                        col: 0,
                        extra: 0,
                    };
                    let _ = crate::cursor::reovim_getvpos(
                        crate::cursor::curwin(),
                        &mut vpos,
                        o_start_vcol,
                    );
                    bd.startspaces += vpos.extra;
                }

                // Figure out how many characters to replace.
                let mut numc = o_end_vcol - o_start_vcol + 1;
                if bd.is_short != 0 && (!virt || bd.is_max != 0) {
                    numc -= (o_end_vcol - bd.end_vcol) + 1;
                }

                // A double-wide character can be replaced only up to half the
                // times.
                if crate::value::mbyte::retired::utf_char2cells(c) > 1 {
                    if (numc & 1) != 0 && bd.is_short == 0 {
                        bd.endspaces += 1;
                    }
                    numc /= 2;
                }

                let replace_chars =
                    had_ctrl_v_cr || (c != i32::from(b'\r') && c != i32::from(b'\n'));
                let mut char_buf = [0u8; 6];
                let char_len = if replace_chars {
                    crate::unicode::char2bytes_slice(c, &mut char_buf)
                } else {
                    0
                };
                let built =
                    crate::cursor::with_buf_line(crate::cursor::curbuf(), cur_line, |old_line| {
                        build_block_replace_line(BlockReplaceSpec {
                            old_line,
                            textcol: bd.textcol as usize,
                            textlen: bd.textlen as usize,
                            startspaces: bd.startspaces as usize,
                            endspaces: bd.endspaces as usize,
                            is_short: bd.is_short != 0,
                            replace_chars,
                            replacement_char: &char_buf[..char_len],
                            num_chars: numc,
                        })
                    });
                let newrows = built.newrows;
                let newcols = built.newcols;
                ml_replace_line(cur_line, built.line);
                reovim_base::editor_globals::set_curbuf_splice_pending(
                    reovim_base::editor_globals::curbuf_splice_pending() + 1,
                );
                let baselnum = cursor_pos().line;
                if let Some(mut after_buf) = built.split_tail {
                    // SAFETY: `curbuf` is live; `after_buf` is a valid NUL-terminated split tail.
                    unsafe {
                        let _ = crate::storage::memline::native::ml_append(
                            baselnum,
                            after_buf.as_mut_ptr(),
                            after_buf.len() as i32,
                            false,
                        );
                        ops_hf::appended_lines_mark(baselnum + 1, 1);
                    }
                    with_cursor_mut(|cur| cur.line += 1);
                    oap.end.line += 1;
                }
                reovim_base::editor_globals::set_curbuf_splice_pending(
                    reovim_base::editor_globals::curbuf_splice_pending() - 1,
                );
                ops_hf::extmark_splice(
                    baselnum - 1,
                    bd.textcol,
                    0,
                    bd.textlen,
                    i64::from(bd.textlen),
                    newrows,
                    newcols,
                    i64::from(newrows + newcols),
                );
            }
            with_cursor_mut(|cur| cur.line += 1);
        }
    } else {
        // Characterwise or linewise motion replace.
        if oap.motion == MT_LINE_WISE {
            oap.start.col = 0;
            with_cursor_mut(|cur| cur.col = 0);
            let end_len = crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.end.line);
            oap.end.col = if end_len != 0 { end_len - 1 } else { 0 };
        } else if !oap.inclusive {
            let _ = ml_dec(&mut oap.end);
        }

        let new_byte_len = crate::value::mbyte::retired::utf_char2len(c);
        while pos_le(cursor_pos(), oap.end) {
            let mut done = false;
            let n = crate::cursor::reovim_gchar_cursor();
            if n != 0 {
                let old_byte_len = cluster_len_at_pos(cursor_pos());

                if new_byte_len > 1 || old_byte_len > 1 {
                    // This is slow, but it handles replacing characters
                    // with composing characters properly.
                    if cursor_pos().line == oap.end.line {
                        oap.end.col += new_byte_len - old_byte_len;
                    }
                    replace_character(c);
                    done = true;
                } else {
                    if n == i32::from(TAB) {
                        let mut end_vcol = 0;
                        let cur_line = cursor_pos().line;

                        if cur_line == oap.end.line {
                            // oap->end has to be recalculated when
                            // the tab breaks
                            end_vcol = crate::cursor::reovim_getviscol2(oap.end.col, oap.end.extra);
                        }
                        let _ = crate::cursor::reovim_coladvance_force(
                            crate::cursor::reovim_getviscol(),
                        );
                        if cursor_pos().line == oap.end.line {
                            let _ = crate::cursor::reovim_getvpos(
                                crate::cursor::curwin(),
                                &mut oap.end,
                                end_vcol,
                            );
                        }
                    }
                    // with "coladd" set may move to just after a TAB
                    if crate::cursor::reovim_gchar_cursor() != 0 {
                        pbyte(cursor_pos(), c);
                        done = true;
                    }
                }
            }
            if !done
                && reovim_base::editor_globals::virtual_op().is_on()
                && cursor_pos().line == oap.end.line
            {
                let mut virtcols = oap.end.extra;

                if cursor_pos().line == oap.start.line
                    && oap.start.col == oap.end.col
                    && oap.start.extra != 0
                {
                    virtcols -= oap.start.extra;
                }

                // oap->end has been trimmed so it's effectively inclusive;
                // as a result an extra +1 must be counted so we don't
                // trample the NUL byte.
                let _ = crate::cursor::reovim_coladvance_force(
                    crate::cursor::reovim_getviscol2(oap.end.col, oap.end.extra) + 1,
                );
                with_cursor_mut(|cur| cur.col -= virtcols + 1);
                while virtcols >= 0 {
                    if new_byte_len > 1 {
                        replace_character(c);
                    } else {
                        pbyte(cursor_pos(), c);
                    }
                    if crate::cursor::reovim_inc_cursor() == -1 {
                        break;
                    }
                    virtcols -= 1;
                }
            }

            // Advance to next character, stop at the end of the file.
            if crate::cursor::reovim_inc_cursor() == -1 {
                break;
            }
        }
    }

    set_cursor_pos(oap.start);
    crate::cursor::check_cursor(crate::cursor::curwin());
    ops_hf::changed_lines_col(oap.start.line, oap.start.col, oap.end.line + 1);
    set_curbuf_op_marks(oap.start, oap.end);

    1
}
export!(reovim_op_replace,(oap:*mut c_void,c:i32) -> i32 => op_replace(&mut *oap.cast(),c));

/// Insert and append operators for Visual mode.
#[allow(clippy::cognitive_complexity)]
fn op_insert(oap: &mut OperatorArguments, count1: i32) {
    let motion_type = oap.motion;
    let mut pre_textlen = 0;
    let mut ind_pre_col = 0;
    let mut ind_pre_vcol = 0;
    // edit() changes this - record it for OP_APPEND
    let mut bd = BlockDef {
        is_max: i32::from(curwin_live().read(win::CURSWANT) == i32::MAX),
        ..BlockDef::default()
    };

    // vis block is still marked. Get rid of it now.
    with_cursor_mut(|cur| cur.line = oap.start.line);
    redraw_curbuf_later(20);
    // SAFETY: Main-thread editor runtime; screen update queue is live.
    unsafe {
        ops_hf::update_screen();
    }

    if motion_type == MT_BLOCK_WISE {
        if cursor_pos().extra > 0 {
            if !u_save_cursor() {
                return;
            }
            let vcol = if oap.operation == OP_APPEND {
                oap.end_column + 1
            } else {
                crate::cursor::reovim_getviscol()
            };
            let old_ve_flags = curwin_live().read(win::VIRTUAL_FLAGS);
            curwin_live_mut().write(win::VIRTUAL_FLAGS, 0x04);
            let _ = crate::cursor::reovim_coladvance_force(vcol);
            curwin_live_mut().write(win::VIRTUAL_FLAGS, old_ve_flags);
            if oap.operation == OP_APPEND {
                with_cursor_mut(|cur| cur.col -= 1);
            }
        }
        // Get the info about the block before entering the text
        block_prep(oap, &mut bd, oap.start.line, true);
        // Get indent information
        ind_pre_col =
            crate::cursor::with_buf_line(crate::cursor::curbuf(), cursor_pos().line, |s| {
                leading_ascii_blanks(s) as i32
            });
        ind_pre_vcol = crate::value::indent::retired::entry_get_indent();
        pre_textlen =
            crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.start.line) - bd.textcol;
        if oap.operation == OP_APPEND {
            pre_textlen -= bd.textlen;
        }
    }

    if oap.operation == OP_APPEND {
        if motion_type == MT_BLOCK_WISE && cursor_pos().extra == 0 {
            // Move the cursor to the character right of the block.
            curwin_live_mut().write(win::SET_CURSWANT, 1);
            let cur_pos = cursor_pos();
            let next_col =
                crate::cursor::with_buf_line(crate::cursor::curbuf(), cur_pos.line, |s| {
                    let mut col = cur_pos.col;
                    while col < bd.textcol + bd.textlen
                        && usize::try_from(col)
                            .ok()
                            .and_then(|i| s.get(i).copied())
                            .unwrap_or(0)
                            != 0
                    {
                        col += 1;
                    }
                    col
                });
            with_cursor_mut(|cur| cur.col = next_col);
            if bd.is_short != 0 && bd.is_max == 0 {
                // First line was too short, make it longer and adjust the
                // values in "bd".
                if !u_save_cursor() {
                    return;
                }
                for _ in 0..bd.endspaces {
                    ins_char(i32::from(b' '));
                }
                bd.textlen += bd.endspaces;
            }
        } else {
            set_cursor_pos(oap.end);
            crate::cursor::check_cursor_col(crate::cursor::curwin());

            // Works just like an 'i'nsert on the next character.
            if crate::cursor::buf_line_len(crate::cursor::curbuf(), cursor_pos().line) != 0
                && oap.start_column != oap.end_column
            {
                let _ = crate::cursor::reovim_inc_cursor();
            }
        }
    }

    let t1 = oap.start;
    let start_insert = cursor_pos();
    let _ = crate::input::edit::machine::reovim_edit(0, false, count1);

    // When a tab was inserted, and the characters in front of the tab
    // have been converted to a tab as well, the column of the cursor
    // might have actually been reduced, so need to adjust here.
    let orig = curbuf_live().read(BUF_OP_START_ORIG);
    if t1.line == orig.line && !pos_le(t1, orig) {
        oap.start = orig;
    }

    // If user has moved off this line, we don't know what to do, so do
    // nothing.
    // Also don't repeat the insert when Insert mode ended with CTRL-C.
    if cursor_pos().line != oap.start.line || reovim_base::editor_globals::got_int() {
        return;
    }

    if motion_type == MT_BLOCK_WISE {
        let mut ind_post_vcol = 0;
        let mut bd2 = BlockDef::default();
        let mut did_indent = false;

        // if indent kicked in, the firstline might have changed
        // but only do that, if the indent actually increased
        let ind_post_col =
            crate::cursor::with_buf_line(crate::cursor::curbuf(), cursor_pos().line, |s| {
                leading_ascii_blanks(s) as i32
            });
        if curbuf_live().read(buf::OP_START).col > ind_pre_col && ind_post_col > ind_pre_col {
            bd.textcol += ind_post_col - ind_pre_col;
            ind_post_vcol = crate::value::indent::retired::entry_get_indent();
            bd.start_vcol += ind_post_vcol - ind_pre_vcol;
            did_indent = true;
        }

        // The user may have used ":normal" or CTRL-O to change the position
        // of the first line.  Adjust for it: only if the line itself didn't
        // change and it isn't a "$" block.
        let orig = curbuf_live().read(BUF_OP_START_ORIG);
        if oap.start.line == orig.line && bd.is_max == 0 && !did_indent {
            let t = crate::cursor::reovim_getviscol2(orig.col, orig.extra);

            if oap.operation == OP_INSERT
                && oap.start.col + oap.start.extra != orig.col + orig.extra
            {
                oap.start.col = orig.col;
                pre_textlen -= t - oap.start_column;
                oap.start_column = t;
            } else if oap.operation == OP_APPEND
                && oap.start.col + oap.start.extra >= orig.col + orig.extra
            {
                oap.start.col = orig.col;
                // reset pre_textlen to the value of OP_INSERT
                pre_textlen += bd.textlen;
                pre_textlen -= t - oap.start_column;
                oap.start_column = t;
                oap.operation = OP_INSERT;
            }
        }

        // if indent was added and the inserted text was after the indent,
        // correct the selection for the new indent.
        let shift = did_indent && bd.textcol - ind_post_col > 0;
        if shift {
            oap.start.col += ind_post_col - ind_pre_col;
            oap.start_column += ind_post_vcol - ind_pre_vcol;
            oap.end.col += ind_post_col - ind_pre_col;
            oap.end_column += ind_post_vcol - ind_pre_vcol;
        }
        block_prep(oap, &mut bd2, oap.start.line, true);
        if shift {
            // undo for where "oap" is used below
            oap.start.col -= ind_post_col - ind_pre_col;
            oap.start_column -= ind_post_vcol - ind_pre_vcol;
            oap.end.col -= ind_post_col - ind_pre_col;
            oap.end_column -= ind_post_vcol - ind_pre_vcol;
        }
        if bd.is_max == 0 || bd2.textlen < bd.textlen {
            if oap.operation == OP_APPEND {
                pre_textlen += bd2.textlen - bd.textlen;
                if bd2.endspaces != 0 {
                    bd2.textlen -= 1;
                }
            }
            bd.textcol = bd2.textcol;
            bd.textlen = bd2.textlen;
        }

        // Subsequent calls to ml_get() flush the firstline data - take a
        // copy of the required string.
        let mut add = bd.textcol;
        let mut offset = 0;
        if oap.operation == OP_APPEND {
            add += bd.textlen;
            // account for pressing cursor in insert mode when '$' was used
            let ins: Position = reovim_base::editor_globals::INSSTART.get();
            if bd.is_max != 0 && start_insert.line == ins.line && start_insert.col > ins.col {
                offset = start_insert.col - ins.col;
                add -= offset;
                if oap.end_column > offset {
                    oap.end_column -= offset + 1;
                } else {
                    // moved outside of the visual block, what to do?
                    return;
                }
            }
        }
        let ins_text: Option<Vec<u8>> =
            crate::cursor::with_buf_line(crate::cursor::curbuf(), oap.start.line, |firstline| {
                let len = firstline.len() as i32;
                let add_clamped = add.min(len);
                let rem = len - add_clamped;
                let ins_len = rem - pre_textlen - offset;
                if pre_textlen >= 0 && ins_len > 0 {
                    let start_idx = add_clamped.max(0) as usize;
                    let end_idx = start_idx
                        .saturating_add(ins_len as usize)
                        .min(firstline.len());
                    Some(firstline[start_idx..end_idx].to_vec())
                } else {
                    None
                }
            });
        if let Some(ins_text) = ins_text {
            // block handled here
            if u_save(oap.start.line, oap.end.line + 1) {
                block_insert(oap, &ins_text, oap.operation == OP_INSERT, &mut bd);
            }

            with_cursor_mut(|cur| cur.col = oap.start.col);
            crate::cursor::check_cursor(crate::cursor::curwin());
        }
    }
}
export!(reovim_op_insert,(oap:*mut c_void,count1:i32) -> () => op_insert(&mut *oap.cast(),count1));

const OP_DELETE: i32 = 1;
const OP_CHANGE: i32 = 3;
const MT_CHAR_WISE: i32 = 0;

/// Handle a delete operation.
///
/// @return  FAIL if undo failed, OK otherwise.
#[allow(clippy::cognitive_complexity)]
fn op_delete(oap: &mut OperatorArguments) -> i32 {
    let mut bd = BlockDef::default();
    let old_lcount = curbuf_live().line_count();

    if (curbuf_live().read(buf::MLFLAGS) & ML_EMPTY) != 0 {
        // nothing to do
        return 1;
    }

    // Nothing to delete, return here. Do prepare undo, for op_change().
    if oap.empty {
        return i32::from(u_save_cursor());
    }

    if curbuf_live().modifiable() == 0 {
        emsg_cstr(c"E21: Cannot make changes, 'modifiable' is off");
        return 0;
    }

    // use the register given with CTRL_R, defaults to zero
    if reovim_base::editor_globals::visual_select() && oap.visual {
        oap.register = reovim_base::editor_globals::visual_select_reg();
    }

    mb_adjust_opend(oap);

    'setmarks: {
        // Imitate the strange Vi behaviour: If the delete spans more than one
        // line and motion_type == kMTCharWise and the result is a blank line, make the
        // delete linewise.  Don't do this for the change command or Visual mode.
        if oap.motion == MT_CHAR_WISE
            && !oap.visual
            && oap.line_count > 1
            && oap.force == 0
            && oap.operation == OP_DELETE
        {
            let end_line = oap.end.line;
            let end_col = oap.end.col;
            let incl = oap.inclusive;
            let rest_blank = crate::cursor::with_buf_line(crate::cursor::curbuf(), end_line, |s| {
                let mut idx = end_col.max(0) as usize;
                if idx < s.len() && s[idx] != 0 {
                    idx += usize::from(incl);
                }
                let tail = s.get(idx..).unwrap_or(&[]);
                let skipped = &tail[leading_ascii_blanks(tail)..];
                skipped.first().copied().unwrap_or(0) == 0
            });
            if rest_blank && crate::value::indent::reovim_inindent(0) {
                oap.motion = MT_LINE_WISE;
            }
        }

        // Check for trying to delete (e.g. "D") in an empty line.
        // Note: For the change operator it is ok.
        if oap.motion != MT_LINE_WISE
            && oap.line_count == 1
            && oap.operation == OP_DELETE
            && crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.start.line) == 0
        {
            // It's an error to operate on an empty region, when 'E' included in
            // 'cpoptions' (Vi compatible).
            if reovim_base::editor_globals::virtual_op().is_on() {
                // Virtual editing: Nothing gets deleted, but we set the '[ and ']
                // marks as if it happened.
                break 'setmarks;
            }
            if cpo_has(cpo::EMPTYREGION) {
                crate::input::reader::reovim_beep_flush();
            }
            return 1;
        }

        // SAFETY: `oap` is a valid `OperatorArguments` and `curbuf`/`curwin`/undo are live.
        unsafe {
            let oap_ptr = core::ptr::from_mut(oap).cast::<c_void>();
            // If a yank register was specified, put the deleted text into that
            // register.  For the black hole register '_' don't yank anything.
            // The register handling stays in C; it reports an invalid register.
            if !ops_hf::delete_yank(oap_ptr) {
                return 1;
            }

            // block mode delete
            if oap.motion == MT_BLOCK_WISE {
                if !u_save(oap.start.line - 1, oap.end.line + 1) {
                    return 0;
                }

                for lnum in cursor_pos().line..=oap.end.line {
                    block_prep(oap, &mut bd, lnum, true);
                    if bd.textlen == 0 {
                        // nothing to delete
                        continue;
                    }

                    // Adjust cursor position for tab replaced by spaces and 'lbr'.
                    if lnum == cursor_pos().line {
                        with_cursor_mut(|cur| {
                            cur.col = bd.textcol + bd.startspaces;
                            cur.extra = 0;
                        });
                    }

                    let built =
                        crate::cursor::with_buf_line(crate::cursor::curbuf(), lnum, |old_slice| {
                            build_block_delete_line(
                                old_slice,
                                bd.textcol as usize,
                                bd.textlen as usize,
                                (bd.startspaces + bd.endspaces) as usize,
                            )
                        });
                    ml_replace_line(lnum, built);

                    ops_hf::splice_cols(
                        lnum - 1,
                        bd.textcol,
                        bd.textlen,
                        bd.startspaces + bd.endspaces,
                    );
                }

                crate::cursor::check_cursor_col(crate::cursor::curwin());
                let cpos = cursor_pos();
                ops_hf::changed_lines_col(cpos.line, cpos.col, oap.end.line + 1);
                oap.line_count = 0; // no lines deleted
            } else if oap.motion == MT_LINE_WISE {
                if oap.operation == OP_CHANGE {
                    // Delete the lines except the first one.  Temporarily move the
                    // cursor to the next line.  Save the current line number, if the
                    // last line is deleted it may be changed.
                    if oap.line_count > 1 {
                        let lnum = cursor_pos().line;
                        with_cursor_mut(|cur| cur.line += 1);
                        crate::storage::change::retired::del_lines(oap.line_count - 1, true);
                        with_cursor_mut(|cur| cur.line = lnum);
                    }
                    if !u_save_cursor() {
                        return 0;
                    }
                    // cursor on first non-white when 'autoindent' is set (remembered
                    // in did_ai/ai_col by the callback), else at column 0
                    if curbuf_live().read(buf::AUTOINDENT) != 0 {
                        crate::input::edit::motion::reovim_beginline(0x01);
                        reovim_base::editor_globals::set_did_ai(true);
                        reovim_base::editor_globals::set_ai_col(cursor_pos().col);
                    } else {
                        crate::input::edit::motion::reovim_beginline(0);
                    }
                    crate::storage::change::retired::truncate_line(0); // delete the rest of the line
                    if oap.line_count > 1 {
                        crate::storage::undo::retired::entry_u_clearline(
                            crate::cursor::curbuf().as_ptr(),
                        ); // cancel 'U' command
                    }
                } else {
                    crate::storage::change::retired::del_lines(oap.line_count, true);
                    crate::input::edit::motion::reovim_beginline(1 | 4); // BL_WHITE | BL_FIX
                    crate::storage::undo::retired::entry_u_clearline(
                        crate::cursor::curbuf().as_ptr(),
                    ); // cancel 'U' command
                }
            } else {
                let virt = reovim_base::editor_globals::virtual_op().is_on();
                if virt {
                    // For virtualedit: break the tabs that are partly included.
                    if gchar_at_pos(oap.start) == i32::from(TAB) {
                        let mut endcol = 0;

                        if !u_save_cursor() {
                            // save first line for undo
                            return 0;
                        }
                        if oap.line_count == 1 {
                            endcol = crate::cursor::reovim_getviscol2(oap.end.col, oap.end.extra);
                        }
                        let _ = crate::cursor::reovim_coladvance_force(
                            crate::cursor::reovim_getviscol2(oap.start.col, oap.start.extra),
                        );
                        oap.start = cursor_pos();
                        if oap.line_count == 1 {
                            let _ =
                                crate::cursor::reovim_coladvance(crate::cursor::curwin(), endcol);
                            let cpos = cursor_pos();
                            oap.end.col = cpos.col;
                            oap.end.extra = cpos.extra;
                            set_cursor_pos(oap.start);
                        }
                    }

                    // Break a tab only when it's included in the area.
                    if gchar_at_pos(oap.end) == i32::from(TAB)
                        && oap.end.extra == 0
                        && oap.inclusive
                    {
                        // save last line for undo
                        if !u_save(oap.end.line - 1, oap.end.line + 1) {
                            return 0;
                        }
                        set_cursor_pos(oap.end);
                        let _ = crate::cursor::reovim_coladvance_force(
                            crate::cursor::reovim_getviscol2(oap.end.col, oap.end.extra),
                        );
                        oap.end = cursor_pos();
                        set_cursor_pos(oap.start);
                    }
                    mb_adjust_opend(oap);
                }

                let inclusive = oap.inclusive;
                let use_delcombine = oap.operation == OP_DELETE && !oap.visual;
                if oap.line_count == 1 {
                    // delete characters within one line
                    if !u_save_cursor() {
                        // save line for undo
                        return 0;
                    }

                    // if 'cpoptions' contains '$', display '$' at end of change
                    if cpo_has(cpo::DOLLAR)
                        && oap.operation == OP_CHANGE
                        && oap.end.line == cursor_pos().line
                        && !oap.visual
                    {
                        crate::input::edit::ui::reovim_display_dollar(
                            oap.end.col - i32::from(!inclusive),
                        );
                    }

                    let mut n = oap.end.col - oap.start.col + 1 - i32::from(!inclusive);

                    if virt {
                        // fix up things for virtualedit-delete:
                        // break the tabs which are going to get in our way
                        let len = crate::cursor::reovim_get_cursor_line_len();

                        if oap.end.extra != 0
                            && oap.end.col >= len - 1
                            && !(oap.start.extra != 0 && oap.end.col >= len - 1)
                        {
                            n += 1;
                        }
                        // Delete at least one char (e.g, when on a control char).
                        if n == 0 && oap.start.extra != oap.end.extra {
                            n = 1;
                        }

                        // When deleted a char in the line, reset coladd.
                        if crate::cursor::reovim_gchar_cursor() != 0 {
                            with_cursor_mut(|cur| cur.extra = 0);
                        }
                    }

                    del_bytes(n, !virt, use_delcombine);
                } else {
                    // delete characters between lines

                    // save deleted and changed lines for undo
                    if !u_save(cursor_pos().line - 1, cursor_pos().line + oap.line_count) {
                        return 0;
                    }

                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() + 1,
                    );
                    let startpos = cursor_pos(); // start position for delete
                    let deleted_bytes = get_region_bytecount(
                        crate::cursor::curbuf(),
                        startpos.line,
                        oap.end.line,
                        startpos.col,
                        oap.end.col,
                    ) + i64::from(inclusive);
                    crate::storage::change::retired::truncate_line(1); // delete from cursor to end of line

                    let curpos = cursor_pos(); // remember curwin->w_cursor
                    with_cursor_mut(|cur| cur.line += 1);

                    crate::storage::change::retired::del_lines(oap.line_count - 2, false);

                    // delete from start of line until op_end
                    let n = oap.end.col + 1 - i32::from(!inclusive);
                    with_cursor_mut(|cur| cur.col = 0);
                    del_bytes(n, !virt, use_delcombine);
                    set_cursor_pos(curpos); // restore curwin->w_cursor
                    do_join(2, false, false, false, false);
                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() - 1,
                    );
                    ops_hf::extmark_splice(
                        startpos.line - 1,
                        startpos.col,
                        oap.line_count - 1,
                        n,
                        deleted_bytes,
                        0,
                        0,
                        0,
                    );
                }
                if oap.operation == OP_DELETE {
                    ops_hf::auto_format();
                }
            }

            ops_hf::msgmore(curbuf_live().line_count() - old_lcount);
        }
    }

    if !cmdmod_keep_op_marks() {
        let mut b = curbuf_live_mut();
        let mut op_end = b.as_ref().read(buf::OP_END);
        if oap.motion == MT_BLOCK_WISE {
            op_end.line = oap.end.line;
            op_end.col = oap.start.col;
        } else {
            op_end = oap.start;
        }
        b.write(buf::OP_END, op_end);
        b.write(buf::OP_START, oap.start);
    }

    1
}
export!(reovim_op_delete,(oap:*mut c_void) -> i32 => op_delete(&mut *oap.cast()));

/// Information for redoing the previous Visual selection (C `redo_VIsual_T`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RedoVisual {
    rv_mode: i32,       // 'v', 'V', or Ctrl-V
    rv_line_count: i32, // number of lines
    rv_vcol: i32,       // number of cols or end column
    rv_count: i32,      // count for Visual operator
    rv_arg: i32,        // extra argument
}

const OP_NOP: i32 = 0;
const OP_FILTER: i32 = 6;
const OP_JOIN: i32 = 13;
const OP_JOIN_NS: i32 = 14;
const OP_FOLD: i32 = 19;
const OP_FOLDOPEN: i32 = 20;
const OP_FOLDOPENREC: i32 = 21;
const OP_FOLDCLOSE: i32 = 22;
const OP_FOLDCLOSEREC: i32 = 23;
const OP_FOLDDEL: i32 = 24;
const OP_FOLDDELREC: i32 = 25;
const OP_FORMAT2: i32 = 26;
const OP_FUNCTION: i32 = 27;
const CTRL_V: i32 = 22;
const CA_COMMAND_BUSY: i32 = 1;
const CA_NO_ADJ_OP_END: i32 = 2;

fn pos_lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

fn is_fold_op(op_type: i32) -> bool {
    (OP_FOLD..=OP_FOLDDELREC).contains(&op_type)
}

/// Pure Safe Rust motion-force transition (`'V'`, `'v'`) for `(motion, inclusive, force)`.
fn resolve_forced_motion(motion: i32, inclusive: bool, force: i32) -> (i32, bool) {
    if force == i32::from(b'V') {
        (MT_LINE_WISE, inclusive)
    } else if force == i32::from(b'v') {
        let new_incl = if motion == MT_LINE_WISE {
            false
        } else if motion == MT_CHAR_WISE {
            !inclusive
        } else {
            inclusive
        };
        (MT_CHAR_WISE, new_incl)
    } else {
        (motion, inclusive)
    }
}

fn apply_pending_motion_force(oap: &mut OperatorArguments) {
    let (motion, inclusive) = resolve_forced_motion(oap.motion, oap.inclusive, oap.force);
    oap.motion = motion;
    oap.inclusive = inclusive;
    if oap.force == CTRL_V {
        // Change line- or charwise motion into Visual block mode.
        if !reovim_base::editor_globals::visual_active() {
            reovim_base::editor_globals::set_visual_active(true);
            reovim_base::editor_globals::VISUAL.set(oap.start);
        }
        reovim_base::editor_globals::set_visual_mode(CTRL_V);
        reovim_base::editor_globals::set_visual_select(false);
        reovim_base::editor_globals::set_visual_reselect(0);
    }
}

fn adjust_pending_fold_and_bounds(oap: &mut OperatorArguments) {
    let visual_active = reovim_base::editor_globals::visual_active();
    if pos_lt(oap.start, cursor_pos()) {
        // Include folded lines completely.
        if !visual_active {
            if let Some((first, _)) = crate::fold::finish::closed_fold(oap.start.line) {
                oap.start.line = first;
                oap.start.col = 0;
            }
            let cur = cursor_pos();
            if (cur.col > 0 || oap.inclusive || oap.motion == MT_LINE_WISE)
                && let Some((_, last)) = crate::fold::finish::closed_fold(cur.line)
            {
                let end_len = crate::cursor::buf_line_len(crate::cursor::curbuf(), last);
                with_cursor_mut(|c| {
                    c.line = last;
                    c.col = end_len;
                });
            }
        }
        oap.end = cursor_pos();
        set_cursor_pos(oap.start);

        // w_virtcol may have been updated; if the cursor goes back to its
        // previous position w_virtcol becomes invalid and isn't updated
        // automatically.
        crate::cursor::win_flags_and_not(crate::cursor::curwin(), crate::cursor::VALID_VIRTCOL);
    } else {
        // Include folded lines completely.
        if !visual_active && oap.motion == MT_LINE_WISE {
            if let Some((first, _)) = crate::fold::finish::closed_fold(cursor_pos().line) {
                with_cursor_mut(|c| {
                    c.line = first;
                    c.col = 0;
                });
            }
            if let Some((_, last)) = crate::fold::finish::closed_fold(oap.start.line) {
                oap.start.line = last;
                oap.start.col = crate::cursor::buf_line_len(crate::cursor::curbuf(), last);
            }
        }
        oap.end = oap.start;
        oap.start = cursor_pos();
    }

    // Just in case lines were deleted that make the position invalid.
    crate::cursor::reovim_check_pos(crate::cursor::curbuf(), &mut oap.end);
    oap.line_count = oap.end.line - oap.start.line + 1;
}

fn finish_pending_visual_selection(
    oap: &mut OperatorArguments,
    cap: &Command,
    gui_yank: bool,
    redo_yank: bool,
    include_line_break: bool,
    lbr_saved: bool,
) {
    get_op_vcol(oap, redo_visual_get().rv_vcol, true);

    if reovim_base::editor_globals::redo_visual_busy() == 0 && !gui_yank {
        // Prepare to reselect and redo Visual: this is based on the
        // size of the Visual text
        let vis_mode = reovim_base::editor_globals::visual_mode();
        reovim_base::editor_globals::set_resel_visual_mode(vis_mode);
        if curwin_live().read(win::CURSWANT) == i32::MAX {
            reovim_base::editor_globals::set_resel_visual_vcol(i32::MAX);
        } else {
            let w = crate::cursor::curwin();
            if vis_mode != CTRL_V {
                crate::cursor::plines::vvcol(
                    w,
                    &mut oap.end,
                    None,
                    None,
                    Some(&mut oap.end_column),
                );
            }
            if vis_mode == CTRL_V || oap.line_count <= 1 {
                if vis_mode != CTRL_V {
                    crate::cursor::plines::vvcol(
                        w,
                        &mut oap.start,
                        Some(&mut oap.start_column),
                        None,
                        None,
                    );
                }
                reovim_base::editor_globals::set_resel_visual_vcol(
                    oap.end_column - oap.start_column + 1,
                );
            } else {
                reovim_base::editor_globals::set_resel_visual_vcol(oap.end_column);
            }
        }
        reovim_base::editor_globals::set_resel_visual_line_count(oap.line_count);
    }

    // can't redo yank (unless 'y' is in 'cpoptions') and ":"
    if (redo_yank || oap.operation != OP_YANK)
        && oap.operation != OP_COLON
        && !is_fold_op(oap.operation)
        && oap.force == 0
    {
        // Prepare for redoing.  Only use the nchar field for "r",
        // otherwise it might be the second char of the operator.
        if cap.character == i32::from(b'g')
            && (cap.next == i32::from(b'n') || cap.next == i32::from(b'N'))
        {
            // "gn" and "gN" are a bit different
            crate::value::normal_mode::reovim_prep_redo(
                oap.register,
                cap.count,
                get_op_char(oap.operation),
                get_extra_op_char(oap.operation),
                oap.force,
                cap.character,
                cap.next,
            );
        } else if !is_ex_cmdchar(cap) && !ops_hf::is_lua_key(cap.character) {
            let opchar = get_op_char(oap.operation);
            let extra_opchar = get_extra_op_char(oap.operation);
            let mut nc = if oap.operation == OP_REPLACE {
                cap.next
            } else {
                0
            };

            // reverse what nv_replace() did
            if nc == -1 {
                nc = 13;
            } else if nc == -2 {
                nc = 10;
            }

            if opchar == i32::from(b'g') && extra_opchar == i32::from(b'@') {
                // also repeat the count for 'operatorfunc'
                crate::value::normal_mode::reovim_prep_redo_num2(
                    oap.register,
                    0,
                    0,
                    i32::from(b'v'),
                    cap.count,
                    opchar,
                    extra_opchar,
                    nc,
                );
            } else {
                crate::value::normal_mode::reovim_prep_redo(
                    oap.register,
                    0,
                    0,
                    i32::from(b'v'),
                    opchar,
                    extra_opchar,
                    nc,
                );
            }
        }
        if reovim_base::editor_globals::redo_visual_busy() == 0 {
            redo_visual_set(RedoVisual {
                rv_mode: reovim_base::editor_globals::resel_visual_mode(),
                rv_vcol: reovim_base::editor_globals::resel_visual_vcol(),
                rv_line_count: reovim_base::editor_globals::resel_visual_line_count(),
                rv_count: cap.count,
                rv_arg: cap.argument,
            });
        }
    }

    // oap->inclusive defaults to true.
    // If oap->end is on a NUL (empty line) oap->inclusive becomes
    // false.  This makes "d}P" and "v}dP" work the same.
    if oap.force == 0 || oap.motion == MT_LINE_WISE {
        oap.inclusive = true;
    }
    let vis_mode = reovim_base::editor_globals::visual_mode();
    if vis_mode == i32::from(b'V') {
        oap.motion = MT_LINE_WISE;
    } else if vis_mode == i32::from(b'v') {
        oap.motion = MT_CHAR_WISE;
        let end_on_nul = crate::cursor::with_buf_line(crate::cursor::curbuf(), oap.end.line, |s| {
            usize::try_from(oap.end.col)
                .ok()
                .and_then(|i| s.get(i).copied())
                .unwrap_or(0)
                == 0
        });
        let virt_zero = !reovim_base::editor_globals::virtual_op().is_on();
        if end_on_nul && (include_line_break || virt_zero) {
            oap.inclusive = false;
            // Try to include the newline, unless it's an operator
            // that works on lines only.
            if selection_first_byte() != b'o'
                && op_on_lines(oap.operation) == 0
                && oap.end.line < curbuf_live().line_count()
            {
                oap.end.line += 1;
                oap.end.col = 0;
                oap.end.extra = 0;
                oap.line_count += 1;
            }
        }
    }

    reovim_base::editor_globals::set_redo_visual_busy(0);

    // Switch Visual off now, so screen updating does
    // not show inverted text when the screen is redrawn.
    if !gui_yank {
        reovim_base::editor_globals::set_visual_active(false);
        crate::cursor::mouse::reovim_setmouse();
        reovim_base::editor_globals::set_mouse_dragging(0);
        crate::value::normal_mode::reovim_may_clear_cmdline();
        if (oap.operation == OP_YANK
            || oap.operation == OP_COLON
            || oap.operation == OP_FUNCTION
            || oap.operation == OP_FILTER)
            && oap.force == 0
        {
            // Make sure redrawing is correct.
            restore_lbr(lbr_saved);
            redraw_curbuf_later(20);
        }
    }
}

fn adjust_exclusive_linewise_end(oap: &mut OperatorArguments, cap_retval: i32) {
    if oap.motion == MT_CHAR_WISE
        && !oap.inclusive
        && (cap_retval & CA_NO_ADJ_OP_END) == 0
        && oap.end.col == 0
        && (!oap.visual || selection_first_byte() == b'o')
        && oap.line_count > 1
    {
        oap.end_adjusted = true; // remember that we did this
        oap.line_count -= 1;
        oap.end.line -= 1;
        if crate::value::indent::reovim_inindent(0) {
            oap.motion = MT_LINE_WISE;
        } else {
            oap.end.col = crate::cursor::buf_line_len(crate::cursor::curbuf(), oap.end.line);
            if oap.end.col != 0 {
                oap.end.col -= 1;
                oap.inclusive = true;
            }
        }
    } else {
        oap.end_adjusted = false;
    }
}

/// Handle an operator after Visual mode or when the movement is finished.
/// "gui_yank" is true when yanking text for the clipboard.
#[allow(clippy::cognitive_complexity)]
fn do_pending_operator(cap: &mut Command, old_col: i32, gui_yank: bool) {
    let lbr_saved = curwin_live().read(win::LINEBREAK) != 0;
    let old_cursor = cursor_pos();
    let finish_op = reovim_base::editor_globals::finish_op();
    let visual_active: bool = reovim_base::editor_globals::visual_active();

    // SAFETY: `cap.operator` is a live `OperatorArguments` for the duration of this call;
    // `curwin`/`curbuf`/redo buffers are live on the main editor thread.
    unsafe {
        let oap: &mut OperatorArguments = &mut *cap.operator;

        // If an operation is pending, handle it...
        if (finish_op || visual_active) && oap.operation != OP_NOP {
            let mut include_line_break = false;
            // Yank can be redone when 'y' is in 'cpoptions', but not when yanking
            // for the clipboard.
            let redo_yank = cpo_has(cpo::YANK) && !gui_yank;

            // Avoid a problem with unwanted linebreaks.
            reset_lbr();

            oap.visual = visual_active;
            apply_pending_motion_force(oap);

            // Only redo yank when 'y' flag is in 'cpoptions'.
            // Never redo "zf" (define fold).
            let vis_now: bool = reovim_base::editor_globals::visual_active();
            let ex_or_lua = is_ex_cmdchar(cap) || ops_hf::is_lua_key(cap.character);
            if (redo_yank || oap.operation != OP_YANK)
                && ((!vis_now || oap.force != 0)
                    // Also redo Operator-pending Visual mode mappings.
                    || (ex_or_lua && oap.operation != OP_COLON))
                && cap.character != i32::from(b'D')
                && !is_fold_op(oap.operation)
            {
                crate::value::normal_mode::reovim_prep_redo(
                    oap.register,
                    cap.count,
                    get_op_char(oap.operation),
                    get_extra_op_char(oap.operation),
                    oap.force,
                    cap.character,
                    cap.next,
                );
                // the search pattern, command line or Lua reference that goes with it
                ops_hf::redo_append_cmd(core::ptr::from_mut(cap).cast::<c_void>());
            }

            if reovim_base::editor_globals::redo_visual_busy() != 0 {
                // Redo of an operation on a Visual area. Use the same size from
                // redo_VIsual.rv_line_count and redo_VIsual.rv_vcol.
                let rv = redo_visual_get();
                oap.start = cursor_pos();
                let line_count = curbuf_live().line_count();
                with_cursor_mut(|c| {
                    c.line += rv.rv_line_count - 1;
                    c.line = c.line.min(line_count);
                });
                reovim_base::editor_globals::set_visual_mode(rv.rv_mode);
                if rv.rv_vcol == i32::MAX
                    || reovim_base::editor_globals::visual_mode() == i32::from(b'v')
                {
                    let curswant = if reovim_base::editor_globals::visual_mode() == i32::from(b'v')
                    {
                        if rv.rv_line_count <= 1 {
                            let w = crate::cursor::curwin();
                            crate::cursor::viewport::validate_vcol(w);
                            curwin_live().read(win::VIRTUAL_COLUMN) + rv.rv_vcol - 1
                        } else {
                            rv.rv_vcol
                        }
                    } else {
                        i32::MAX
                    };
                    curwin_live_mut().write(win::CURSWANT, curswant);
                    let _ = crate::cursor::reovim_coladvance(crate::cursor::curwin(), curswant);
                }
                cap.count = rv.rv_count;
                cap.count_one = if cap.count == 0 { 1 } else { cap.count };
            } else if reovim_base::editor_globals::visual_active() {
                if !gui_yank {
                    // Save the current VIsual area for '< and '> marks, and "gv"
                    ops_hf::save_visual_for_gv();
                }

                // In Select mode, a linewise selection is operated upon like a
                // charwise selection.
                // Special case: gH<Del> deletes the last line.
                if reovim_base::editor_globals::visual_select()
                    && reovim_base::editor_globals::visual_mode() == i32::from(b'V')
                    && oap.operation != OP_DELETE
                {
                    let vis: Position = reovim_base::editor_globals::VISUAL.get();
                    let cur = cursor_pos();
                    if pos_lt(vis, cur) {
                        let mut v = vis;
                        v.col = 0;
                        reovim_base::editor_globals::VISUAL.set(v);
                        let clen = crate::cursor::buf_line_len(crate::cursor::curbuf(), cur.line);
                        with_cursor_mut(|c| c.col = clen);
                    } else {
                        with_cursor_mut(|c| c.col = 0);
                        let vlen = crate::cursor::buf_line_len(crate::cursor::curbuf(), vis.line);
                        let mut v = vis;
                        v.col = vlen;
                        reovim_base::editor_globals::VISUAL.set(v);
                    }
                    reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                } else if reovim_base::editor_globals::visual_mode() == i32::from(b'v') {
                    // If 'selection' is "exclusive", backup one character for
                    // charwise selections.
                    include_line_break = crate::value::normal_mode::reovim_unadjust_for_sel();
                }

                oap.start = reovim_base::editor_globals::VISUAL.get();
                if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
                    oap.start.col = 0;
                    oap.start.extra = 0;
                }
            }

            // Set oap->start to the first position of the operated text, oap->end
            // to the end of the operated text.  w_cursor is equal to oap->start.
            adjust_pending_fold_and_bounds(oap);

            // Set "virtual_op" before resetting VIsual_active.
            reovim_base::editor_globals::set_virtual_op(
                crate::input::state::reovim_virtual_active(crate::cursor::curwin()).into(),
            );

            if reovim_base::editor_globals::visual_active()
                || reovim_base::editor_globals::redo_visual_busy() != 0
            {
                finish_pending_visual_selection(
                    oap,
                    cap,
                    gui_yank,
                    redo_yank,
                    include_line_break,
                    lbr_saved,
                );
            }

            // Include the trailing byte of a multi-byte char.
            if oap.inclusive {
                let l = cluster_len_at_pos(oap.end);
                if l > 1 {
                    oap.end.col += l - 1;
                }
            }
            curwin_live_mut().write(win::SET_CURSWANT, 1);

            // oap->empty is set when start and end are the same.  The inclusive
            // flag affects this too, unless yanking and the end is on a NUL.
            oap.empty = oap.motion != MT_LINE_WISE
                && (!oap.inclusive || (oap.operation == OP_YANK && gchar_at_pos(oap.end) == 0))
                && (oap.start.line, oap.start.col, oap.start.extra)
                    == (oap.end.line, oap.end.col, oap.end.extra)
                && !(reovim_base::editor_globals::virtual_op().is_on()
                    && oap.start.extra != oap.end.extra);
            // For delete, change and yank, it's an error to operate on an
            // empty region only when 'E' is in 'cpoptions' (Vi compatible).
            let empty_region_error = oap.empty && cpo_has(cpo::EMPTYREGION);

            // Force a redraw when operating on an empty Visual region, when
            // 'modifiable is off or creating a fold.
            if oap.visual
                && (oap.empty || curbuf_live().modifiable() == 0 || oap.operation == OP_FOLD)
            {
                restore_lbr(lbr_saved);
                redraw_curbuf_later(20);
            }

            // If the end of an operator is in column one while oap->motion_type
            // is kMTCharWise and oap->inclusive is false, adjust end.
            adjust_exclusive_linewise_end(oap, cap.result);

            let beep_cancel = || {
                crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(4096);
                crate::input::buffer::reovim_CancelRedo();
            };
            match oap.operation {
                OP_LSHIFT | OP_RSHIFT => {
                    op_shift(oap, true, if oap.visual { cap.count_one } else { 1 });
                    ops_hf::auto_format();
                }

                OP_JOIN_NS | OP_JOIN => {
                    oap.line_count = oap.line_count.max(2);
                    if cursor_pos().line + oap.line_count - 1 > curbuf_live().line_count() {
                        crate::input::reader::reovim_beep_flush();
                    } else {
                        do_join(
                            oap.line_count as usize,
                            oap.operation == OP_JOIN,
                            true,
                            true,
                            true,
                        );
                        ops_hf::auto_format();
                    }
                }

                OP_DELETE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        op_delete(oap);
                        // save cursor line for undo if it wasn't saved yet
                        if oap.motion == MT_LINE_WISE
                            && crate::value::textformat::reovim_has_format_option(i32::from(b'a'))
                            && u_save_cursor()
                        {
                            ops_hf::auto_format();
                        }
                    }
                }

                OP_YANK => {
                    if empty_region_error {
                        if !gui_yank {
                            beep_cancel();
                        }
                    } else {
                        restore_lbr(lbr_saved);
                        oap.exclude_whitespace = cap.character == i32::from(b'z');
                        let _ = crate::input::register::retired::entry_op_yank(
                            core::ptr::from_mut(oap).cast::<c_void>(),
                            !gui_yank,
                        );
                    }
                    crate::cursor::check_cursor_col(crate::cursor::curwin());
                }

                OP_CHANGE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        let restart_edit_save = if reovim_base::editor_globals::key_typed() {
                            0
                        } else {
                            reovim_base::editor_globals::restart_edit()
                        };
                        reovim_base::editor_globals::set_restart_edit(0);

                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        // trigger TextChangedI
                        {
                            let mut b = curbuf_live_mut();
                            let tick = b.as_ref().read(buf::CHANGEDTICK);
                            b.write(buf::LAST_INSERT_TICK, tick);
                        }

                        if op_change(oap) != 0 {
                            // will call edit()
                            cap.result |= CA_COMMAND_BUSY;
                        }
                        if reovim_base::editor_globals::restart_edit() == 0 {
                            reovim_base::editor_globals::set_restart_edit(restart_edit_save);
                        }
                    }
                }

                OP_FILTER | OP_INDENT | OP_COLON => {
                    if oap.operation == OP_FILTER {
                        // "!\r" goes to the redo buffer, or bangredo is set
                        if cpo_has(cpo::FILTER) {
                            crate::input::buffer::retired::AppendToRedobuff(
                                c"!\r".as_ptr().cast::<u8>(),
                            );
                        } else {
                            reovim_base::editor_globals::set_bangredo(true);
                        }
                    }
                    // If 'equalprg' is empty, do the indenting internally.
                    if oap.operation == OP_INDENT && with_equalprg_bytes(<[u8]>::is_empty) {
                        // the callback picks lisp, 'indentexpr' or C indenting
                        ops_hf::op_reindent_internal(core::ptr::from_mut(oap).cast::<c_void>());
                    } else {
                        op_colon(oap);
                    }
                }

                OP_TILDE | OP_UPPER | OP_LOWER | OP_ROT13 => {
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        op_tilde(oap);
                    }
                    crate::cursor::check_cursor_col(crate::cursor::curwin());
                }

                OP_FORMAT => {
                    if !curbuf_live().read_cstr_bytes(buf::FORMATEXPR).is_empty() {
                        ops_hf::op_formatexpr(core::ptr::from_mut(oap).cast::<c_void>()); // use expression
                    } else if !formatprg_is_empty()
                        || !curbuf_live().read_cstr_bytes(BUF_P_FP).is_empty()
                    {
                        op_colon(oap); // use external command
                    } else {
                        ops_hf::op_format(core::ptr::from_mut(oap).cast::<c_void>(), false); // use internal function
                    }
                }

                OP_FORMAT2 => ops_hf::op_format(core::ptr::from_mut(oap).cast::<c_void>(), true), // use internal function

                OP_FUNCTION => {
                    let _save_redo_visual = RedoVisualGuard::save();

                    // Restore linebreak, so that when the user edits it looks as before.
                    restore_lbr(lbr_saved);
                    // call 'operatorfunc'
                    op_function(oap);
                }

                OP_INSERT | OP_APPEND => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        let restart_edit_save = reovim_base::editor_globals::restart_edit();
                        reovim_base::editor_globals::set_restart_edit(0);

                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        // trigger TextChangedI
                        {
                            let mut b = curbuf_live_mut();
                            let tick = b.as_ref().read(buf::CHANGEDTICK);
                            b.write(buf::LAST_INSERT_TICK, tick);
                        }

                        op_insert(oap, cap.count_one);

                        // Reset linebreak, so that formatting works correctly.
                        reset_lbr();

                        // TODO(vim): when inserting in several lines, should format all
                        // the lines.
                        ops_hf::auto_format();

                        if reovim_base::editor_globals::restart_edit() == 0 {
                            reovim_base::editor_globals::set_restart_edit(restart_edit_save);
                        } else {
                            cap.result |= CA_COMMAND_BUSY;
                        }
                    }
                }

                OP_REPLACE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        op_replace(oap, cap.next);
                    }
                }

                OP_FOLD => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::reovim_fold_create(
                        crate::cursor::curwin().as_ptr(),
                        oap.start,
                        oap.end,
                    );
                }

                OP_FOLDOPEN | OP_FOLDOPENREC | OP_FOLDCLOSE | OP_FOLDCLOSEREC => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::retired::entry_opFoldRange(
                        oap.start,
                        oap.end,
                        i32::from(oap.operation == OP_FOLDOPEN || oap.operation == OP_FOLDOPENREC),
                        i32::from(
                            oap.operation == OP_FOLDOPENREC || oap.operation == OP_FOLDCLOSEREC,
                        ),
                        oap.visual,
                    );
                }

                OP_FOLDDEL | OP_FOLDDELREC => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::reovim_fold_delete(
                        crate::cursor::curwin().as_ptr(),
                        oap.start.line,
                        oap.end.line,
                        i32::from(oap.operation == OP_FOLDDELREC),
                        oap.visual,
                    );
                }

                OP_NR_ADD | OP_NR_SUB => {
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        reovim_base::editor_globals::set_visual_active(true);
                        restore_lbr(lbr_saved);
                        op_addsub(oap, cap.count_one, redo_visual_get().rv_arg != 0);
                        reovim_base::editor_globals::set_visual_active(false);
                    }
                    crate::cursor::check_cursor_col(crate::cursor::curwin());
                }
                _ => crate::value::normal_mode::reovim_clearopbeep(oap),
            }
            reovim_base::editor_globals::set_virtual_op(
                reovim_base::editor_globals::VirtualOp::Unset,
            );
            if !gui_yank {
                // if 'sol' not set, go back to old column for some commands
                if !reovim_base::option_values::STARTOFLINE.get()
                    && oap.motion == MT_LINE_WISE
                    && !oap.end_adjusted
                    && (oap.operation == OP_LSHIFT
                        || oap.operation == OP_RSHIFT
                        || oap.operation == OP_DELETE)
                {
                    reset_lbr();
                    curwin_live_mut().write(win::CURSWANT, old_col);
                    let _ = crate::cursor::reovim_coladvance(crate::cursor::curwin(), old_col);
                }
            } else {
                set_cursor_pos(old_cursor);
            }
            crate::value::normal_mode::reovim_clearop(oap);
            reovim_base::editor_globals::set_motion_force(0);
        }
    }
    restore_lbr(lbr_saved);
}
export!(reovim_do_pending_operator,(cap:*mut c_void,old_col:i32,gui_yank:bool) -> () => do_pending_operator(&mut *cap.cast(),old_col,gui_yank));

pub mod direct {
    pub use super::reovim_clear_oparg as clear_oparg;
}

struct AddsubFormatSpec {
    n: u64,
    negative: bool,
    visual: bool,
    was_positive: bool,
    pre: i32,
    firstdigit: i32,
    do_oct: bool,
    hex_upper: bool,
    length: i32,
}

/// Pure Safe Rust formatter for `<C-A>`/`<C-X>` numeric replacement strings (decimal, octal,
/// hex, binary) including sign, prefix, and zero-padding preservation.
fn format_addsub_number(spec: AddsubFormatSpec) -> Vec<u8> {
    let mut length = spec.length;
    let mut out = Vec::with_capacity(
        usize::try_from(length)
            .unwrap_or(0)
            .saturating_add(NUMBUFLEN),
    );
    if spec.negative && (!spec.visual || spec.was_positive) {
        out.push(b'-');
    }
    if spec.pre != 0 {
        out.push(b'0');
        length -= 1;
    }
    let pre_is = |a: u8, b: u8| spec.pre == i32::from(a) || spec.pre == i32::from(b);
    if pre_is(b'b', b'B') || pre_is(b'x', b'X') {
        out.push(spec.pre as u8);
        length -= 1;
    }

    let digits: Vec<u8> = if pre_is(b'b', b'B') {
        let mut bin = Vec::new();
        let mut bits = 64usize;
        while bits > 0 && (spec.n >> (bits - 1)) & 0x1 == 0 {
            bits -= 1;
        }
        while bits > 0 && bin.len() < NUMBUFLEN - 1 {
            bits -= 1;
            bin.push(if (spec.n >> bits) & 0x1 != 0 {
                b'1'
            } else {
                b'0'
            });
        }
        bin
    } else if spec.pre == 0 {
        format!("{}", spec.n).into_bytes()
    } else if spec.pre == i32::from(b'0') {
        format!("{:o}", spec.n).into_bytes()
    } else if spec.hex_upper {
        format!("{:X}", spec.n).into_bytes()
    } else {
        format!("{:x}", spec.n).into_bytes()
    };
    length -= digits.len() as i32;

    if spec.firstdigit == i32::from(b'0') && !(spec.do_oct && spec.pre == 0) {
        while length > 0 {
            length -= 1;
            out.push(b'0');
        }
    }
    out.extend_from_slice(&digits);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_op_type_specials_and_table_lookup() {
        let table: [[u8; 3]; 4] = [
            [0, 0, 0],       // 0: OP_NOP
            [b'd', 0, 3],    // 1: OP_DELETE
            [b'y', 0, 0],    // 2: OP_YANK
            [b'g', b'u', 2], // 3: OP_LOWER
        ];
        assert_eq!(
            resolve_op_type(&table, i32::from(b'r'), 99),
            Some(OP_REPLACE)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'~'), 0), Some(OP_TILDE));
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), CTRL_A),
            Some(OP_NR_ADD)
        );
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), CTRL_X),
            Some(OP_NR_SUB)
        );
        assert_eq!(
            resolve_op_type(&table, i32::from(b'z'), i32::from(b'y')),
            Some(OP_YANK)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'd'), 0), Some(1));
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), i32::from(b'u')),
            Some(3)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'?'), 0), None);
    }

    #[test]
    fn vts_at_and_vts_sum_repeat_last_width() {
        let vts = [4, 2, 8];
        assert_eq!(vts_at(&vts, 0), 0);
        assert_eq!(vts_at(&vts, 1), 4);
        assert_eq!(vts_at(&vts, 2), 2);
        assert_eq!(vts_at(&vts, 3), 8);
        assert_eq!(vts_at(&vts, 5), 8);

        assert_eq!(vts_sum(&vts, 0), 0);
        assert_eq!(vts_sum(&vts, 1), 4);
        assert_eq!(vts_sum(&vts, 2), 6);
        assert_eq!(vts_sum(&vts, 3), 14);
        assert_eq!(vts_sum(&vts, 5), 30);
    }

    #[test]
    fn compute_new_sw_and_vts_indent_shift_and_round() {
        // shiftwidth=4, unrounded
        assert_eq!(compute_new_sw_indent(6, false, false, 1, 4), 10);
        assert_eq!(compute_new_sw_indent(6, true, false, 1, 4), 2);
        assert_eq!(compute_new_sw_indent(2, true, false, 1, 4), 0);
        // shiftwidth=4, rounded
        assert_eq!(compute_new_sw_indent(6, false, true, 1, 4), 8);
        assert_eq!(compute_new_sw_indent(6, true, true, 1, 4), 4);
        assert_eq!(compute_new_sw_indent(8, true, true, 1, 4), 4);

        // vartabstop=[4, 2, 8] -> stops at 0, 4, 6, 14, 22
        let vts = [4, 2, 8];
        assert_eq!(compute_new_vts_indent(5, false, true, 1, &vts), 6);
        assert_eq!(compute_new_vts_indent(5, true, true, 1, &vts), 4);
        assert_eq!(compute_new_vts_indent(5, false, false, 1, &vts), 7);
        assert_eq!(compute_new_vts_indent(5, true, false, 2, &vts), 0);
    }

    #[test]
    fn comment_flags_has_flag_and_leading_blanks() {
        assert!(comment_flags_has_com_end(b"ex:*/"));
        assert!(!comment_flags_has_com_end(b"s1:/*"));
        assert!(!comment_flags_has_com_end(b"mb:*"));
        assert!(!comment_flags_has_com_end(b""));

        assert!(has_flag_bytes(b"hex,octal", b'x'));
        assert!(!has_flag_bytes(b"hex,octal", b'z'));

        assert_eq!(leading_ascii_blanks(b" \t foo"), 3);
        assert_eq!(leading_ascii_blanks(b"foo"), 0);
        assert_eq!(leading_ascii_blanks(b"  \t"), 3);
    }

    #[test]
    fn format_addsub_number_handles_decimal_hex_octal_binary_and_zero_padding() {
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 42,
                negative: true,
                visual: false,
                was_positive: false,
                pre: 0,
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: false,
                length: 4,
            }),
            b"-0042"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 0x0a,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'x'.into(),
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: true,
                length: 4,
            }),
            b"0x0A"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 0b101,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'b'.into(),
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: false,
                length: 6,
            }),
            b"0b0101"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 8,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'0'.into(),
                firstdigit: b'0'.into(),
                do_oct: true,
                hex_upper: false,
                length: 3,
            }),
            b"010"
        );
    }

    #[test]
    fn redo_visual_guard_saves_and_restores_state() {
        let initial = RedoVisual {
            rv_mode: i32::from(b'V'),
            rv_line_count: 3,
            rv_vcol: 12,
            rv_count: 2,
            rv_arg: 1,
        };
        redo_visual_set(initial);
        {
            let _guard = RedoVisualGuard::save();
            redo_visual_set(RedoVisual {
                rv_mode: i32::from(b'v'),
                rv_line_count: 9,
                rv_vcol: 4,
                rv_count: 5,
                rv_arg: 0,
            });
            assert_eq!(redo_visual_get().rv_mode, i32::from(b'v'));
            assert_eq!(redo_visual_get().rv_line_count, 9);
        }
        let restored = redo_visual_get();
        assert_eq!(restored.rv_mode, initial.rv_mode);
        assert_eq!(restored.rv_line_count, initial.rv_line_count);
        assert_eq!(restored.rv_vcol, initial.rv_vcol);
        assert_eq!(restored.rv_count, initial.rv_count);
        assert_eq!(restored.rv_arg, initial.rv_arg);
        redo_visual_set(EMPTY_REDO_VISUAL);
    }

    #[test]
    fn xmalloc_line_builders_handle_shift_insert_change_and_delete() {
        let right = build_shift_right_line(b"  hello", 2, 1, 2, 2);
        assert_eq!(right.as_slice(), b"  \t  hello");

        let left = build_shift_left_line(b"  \thello", 2, 3, 3);
        assert_eq!(left.as_slice(), b"     hello");

        // Block insert without tab split.
        let (ins, end_col, skipped) = build_block_insert_line(b"abcdef", 2, 1, b"XY", Some(4));
        assert_eq!(ins.as_slice(), b"ab XYcdef");
        assert_eq!(end_col, 5);
        assert_eq!(skipped, 0);

        // Block insert splitting a TAB (width 4, 1 space before -> 3 spaces after, TAB skipped).
        let (ins_tab, end_col_tab, skipped_tab) =
            build_block_insert_line(b"a\tz", 1, 1, b"XY", Some(4));
        assert_eq!(ins_tab.as_slice(), b"a XY   z");
        assert_eq!(end_col_tab, 7);
        assert_eq!(skipped_tab, 1);

        let changed = build_block_change_line(b"hello", 2, 3, b"ZZ");
        assert_eq!(changed.as_slice(), b"he   ZZllo");

        let deleted = build_block_delete_line(b"abcdef", 1, 3, 2);
        assert_eq!(deleted.as_slice(), b"a  ef");
    }

    #[test]
    fn join_line_builder_and_block_replace_line_match_c_layout() {
        let mut jb = JoinLineBuilder::with_count(3);
        jb.push_segment(b"hello", 0, 0);
        jb.push_segment(b"world", 1, 4);
        jb.push_segment(b"!", 2, 1);
        assert_eq!(jb.len(), 14);
        let (joined, shifts) = jb.finish();
        assert_eq!(joined.as_slice(), b"hello world  !");
        assert_eq!(shifts, vec![(0, 0), (2, 3), (12, -1)]);

        // Block replace with multibyte char, start/end spaces, non-short line.
        let rep = build_block_replace_line(BlockReplaceSpec {
            old_line: b"abcdef",
            textcol: 1,
            textlen: 3,
            startspaces: 1,
            endspaces: 2,
            is_short: false,
            replace_chars: true,
            replacement_char: "é".as_bytes(),
            num_chars: 2,
        });
        assert_eq!(rep.line.as_slice(), "a éé  ef".as_bytes());
        assert!(rep.split_tail.is_none());
        assert_eq!(rep.newrows, 0);
        assert_eq!(rep.newcols, 1 + 4 + 2);

        // Block replace on a short line omits endspaces and tail.
        let short_rep = build_block_replace_line(BlockReplaceSpec {
            old_line: b"ab",
            textcol: 2,
            textlen: 0,
            startspaces: 2,
            endspaces: 3,
            is_short: true,
            replace_chars: true,
            replacement_char: b"X",
            num_chars: 2,
        });
        assert_eq!(short_rep.line.as_slice(), b"ab  XX");
        assert_eq!(short_rep.newcols, 4);

        // Block replace with CR/NL splits into prefix+startspaces and NUL-terminated tail.
        let split = build_block_replace_line(BlockReplaceSpec {
            old_line: b"abcdef",
            textcol: 2,
            textlen: 2,
            startspaces: 1,
            endspaces: 0,
            is_short: false,
            replace_chars: false,
            replacement_char: b"",
            num_chars: 0,
        });
        assert_eq!(split.line.as_slice(), b"ab ");
        assert_eq!(split.split_tail.as_deref(), Some(b"ef\0".as_slice()));
        assert_eq!(split.newrows, 1);
        assert_eq!(split.newcols, 0);
    }

    #[test]
    fn block_def_default_is_zeroed() {
        let bd = BlockDef::default();
        assert!(bd.textstart.is_null());
        assert_eq!(
            [
                bd.startspaces,
                bd.endspaces,
                bd.textlen,
                bd.textcol,
                bd.start_vcol,
                bd.end_vcol,
                bd.is_short,
                bd.is_max,
                bd.is_one_char,
                bd.pre_whitesp,
                bd.pre_whitesp_c,
                bd.end_char_vcols,
                bd.start_char_vcols,
            ],
            [0; 13]
        );
    }

    #[test]
    fn line_count_info_bytes_counts_words_utf8_and_eol() {
        let mut wc = 0;
        let mut cc = 0;
        let bytes = line_count_info_bytes("hello 세계".as_bytes(), &mut wc, &mut cc, 100, 1, false);
        assert_eq!(bytes, 13); // 5 + 1 + 6 + 1 (eol)
        assert_eq!(wc, 2);
        assert_eq!(cc, 9); // 5 + 1 + 2 + 1 (eol)

        let mut wc2 = 0;
        let mut cc2 = 0;
        let trunc = line_count_info_bytes(b"foo bar baz", &mut wc2, &mut cc2, 7, 1, false);
        assert_eq!(trunc, 7);
        assert_eq!(wc2, 2);
        assert_eq!(cc2, 7);
    }

    #[test]
    fn pos_slice_navigation_and_adjust_opend_match_utf8_boundaries() {
        let mut p = Position {
            line: 1,
            col: 0,
            extra: 3,
        };
        assert_eq!(inc_pos_on_slice(&mut p, b"a\xc3\xa9", 2, false), 0);
        assert_eq!((p.line, p.col), (1, 1));
        assert_eq!(inc_pos_on_slice(&mut p, b"a\xc3\xa9", 2, false), 2);
        assert_eq!((p.line, p.col), (1, 3));
        assert_eq!(inc_pos_on_slice(&mut p, b"a\xc3\xa9", 2, false), 1);
        assert_eq!((p.line, p.col, p.extra), (2, 0, 0));
        assert_eq!(inc_pos_on_slice(&mut p, b"", 2, false), -1);

        let mut d = Position {
            line: 2,
            col: 0,
            extra: 2,
        };
        let step1 = dec_pos_step(&mut d).expect("line 1");
        assert_eq!(dec_pos_finish_on_slice(&mut d, b"a\xc3\xa9", step1), 1);
        assert_eq!((d.line, d.col, d.extra), (1, 3, 0));
        let step2 = dec_pos_step(&mut d).expect("prev char");
        assert_eq!(dec_pos_finish_on_slice(&mut d, b"a\xc3\xa9", step2), 0);
        assert_eq!((d.line, d.col), (1, 1));

        // Multibyte 'é' ends at col 2 when cursor starts on either byte 1 or trail byte 2.
        assert_eq!(adjust_opend_col_on_slice(b"a\xc3\xa9z", 1, false), 2);
        assert_eq!(adjust_opend_col_on_slice(b"a\xc3\xa9z", 2, false), 2);
        assert_eq!(adjust_opend_col_on_slice(b"a\xc3\xa9z", 4, false), 4);
    }

    #[test]
    fn find_addsub_target_and_compute_result_cover_hex_bin_negative_alpha_and_wrap() {
        let base_cfg = |start_col, length, visual| AddsubScanConfig {
            start_col,
            save_coladd: 0,
            length,
            visual,
            do_hex: true,
            do_bin: true,
            do_alpha: false,
            do_unsigned: false,
            do_blank: true,
            arabic_shaping: false,
        };

        assert_eq!(
            find_addsub_target(b"0x1f", base_cfg(3, 0, false)),
            AddsubScanOutcome::Found(AddsubTarget {
                col: 0,
                length: 0,
                firstdigit: b'0'.into(),
                negative: false,
                was_positive: true,
                blank_unsigned: false,
                is_alpha: false,
            })
        );
        assert_eq!(
            find_addsub_target(b"foo -42", base_cfg(0, 0, false)),
            AddsubScanOutcome::Found(AddsubTarget {
                col: 4,
                length: 0,
                firstdigit: b'4'.into(),
                negative: true,
                was_positive: true,
                blank_unsigned: false,
                is_alpha: false,
            })
        );
        assert_eq!(
            find_addsub_target(b"no numbers", base_cfg(0, 0, false)),
            AddsubScanOutcome::Beep
        );

        assert_eq!(
            compute_addsub_result(
                OP_NR_ADD,
                5,
                3,
                0,
                false,
                true,
                AddsubUnsignedMode {
                    do_unsigned: false,
                    blank_unsigned: false,
                },
            ),
            (2, false)
        );
        assert_eq!(
            compute_addsub_result(
                OP_NR_SUB,
                5,
                3,
                0,
                false,
                false,
                AddsubUnsignedMode {
                    do_unsigned: false,
                    blank_unsigned: false,
                },
            ),
            (2, true)
        );
        assert_eq!(
            compute_addsub_result(
                OP_NR_SUB,
                5,
                3,
                0,
                false,
                false,
                AddsubUnsignedMode {
                    do_unsigned: true,
                    blank_unsigned: false,
                },
            ),
            (0, false)
        );
    }

    #[test]
    fn join_and_pending_motion_force_helpers_are_pure_safe_rust() {
        assert_eq!(trailing_two_chars("hi 世界".as_bytes()), (0x754c, 0x4e16));
        assert_eq!(trailing_two_chars(b"a"), (i32::from(b'a'), 0));
        assert_eq!(trailing_two_chars(b""), (0, 0));

        assert_eq!(
            compute_join_spaces(b"next", 5, i32::from(b'.'), 0, false, false, true),
            2
        );
        assert_eq!(
            compute_join_spaces(
                b"next",
                5,
                i32::from(b' '),
                i32::from(b'.'),
                false,
                false,
                true
            ),
            1
        );
        assert_eq!(
            compute_join_spaces(b")", 5, i32::from(b'.'), 0, false, false, true),
            0
        );

        assert_eq!(
            resolve_forced_motion(MT_LINE_WISE, true, i32::from(b'v')),
            (MT_CHAR_WISE, false)
        );
        assert_eq!(
            resolve_forced_motion(MT_CHAR_WISE, false, i32::from(b'v')),
            (MT_CHAR_WISE, true)
        );
        assert_eq!(
            resolve_forced_motion(MT_CHAR_WISE, false, i32::from(b'V')),
            (MT_LINE_WISE, false)
        );
    }
}
