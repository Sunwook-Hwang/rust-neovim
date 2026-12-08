//! Window text dimensions share cursor, storage, decoration and mark-tree owners.
use super::{CharSize, field, load};
use crate::{input::edit::text::CharacterSizeContext as Context, value::mbyte::Position};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};
#[inline]
fn current_win() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
#[inline]
fn state_ptr() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn visual_active_ptr() -> *const bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn selection_ptr() -> *const *mut u8 {
    crate::startup::globals_retired::p_sel
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn visual_ptr() -> *mut Position {
    crate::startup::globals_retired::VIsual.get().cast()
}
#[inline]
fn breakat_ptr() -> *const bool {
    crate::startup::globals_retired::breakat_flags
        .get()
        .cast_const()
        .cast()
}
use crate::value::mbyte::retired::reovim_width_options as width_options;
const W_P_LCS_TAB1: usize = 220;
const W_P_LCS_EOL: usize = 200;
const B_P_VTS_ARRAY: usize = 10784;
const FILTER: [u32; crate::marktree::META_COUNT] = [u32::MAX, 0, 0, 0, 0];
// The production `fold` callback is a C relay (`hasFoldingWin`) to this Rust owner.
// Line heights are computed for every window line, so they call it directly.
fn has_fold(
    win: WindowRef,
    n: i32,
    first: Option<&mut i32>,
    last: Option<&mut i32>,
    cache: bool,
) -> bool {
    let first_ptr = first.map_or(ptr::null_mut(), |p| p as *mut i32);
    let last_ptr = last.map_or(ptr::null_mut(), |p| p as *mut i32);
    // SAFETY: `win` is a live `WindowRef`; optional out-pointers come from valid `&mut` refs or null.
    unsafe {
        crate::fold::reovim_fold_has_window(
            win.as_ptr(),
            n,
            first_ptr,
            last_ptr,
            cache,
            ptr::null_mut(),
        )
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native window/buffer/storage layouts obey the pinned C contract.
        pub unsafe fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid live editor pointers per the plines contract.
            unsafe { $body }
        }
    };
}
fn line(win: WindowRef, n: i32) -> *mut u8 {
    // SAFETY: `win` is a live `WindowRef` whose `w_buffer` is a live `buf_T`.
    unsafe { crate::storage::memline::reovim_ml_get_buf(win.read(win::BUFFER).cast(), n) }
}
fn tab(b: BufferRef, col: i32) -> i32 {
    // SAFETY: `b` is a live `BufferRef`; `tabstop` and `b_p_vts_array` are valid fields.
    unsafe {
        crate::render::reovim_tabstop_padding(
            col,
            b.read(buf::TABSTOP_VALUE),
            load(b.as_ptr(), B_P_VTS_ARRAY),
        )
    }
}
fn cells(p: &core::ffi::CStr) -> i32 {
    let ptr = p.as_ptr().cast::<u8>();
    let first = p.to_bytes().first().copied().unwrap_or(0);
    // SAFETY: `p` is a valid NUL-terminated UTF-8 string and chartab/width globals are live.
    unsafe {
        if first < 128 {
            i32::from(*crate::value::expression::text::host::chartab().add(first as usize) & 7)
        } else {
            crate::unicode::reovim_unicode_ptr2cells(
                ptr,
                &width_options(),
                crate::value::mbyte::retired::reovim_unicode_property,
            )
        }
    }
}
pub(crate) fn next(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    // SAFETY: `ci` holds a live grapheme cursor within a NUL-terminated UTF-8 line.
    unsafe {
        let following = ci.ptr.add(ci.chr.len as usize);
        if *following < 0x80 {
            return crate::render::char_info(following);
        }
        crate::render::reovim_utfc_next_direct(
            ci,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}
pub(crate) fn init(ctx: &mut Context, win: WindowRef, n: i32, text: &core::ffi::CStr) -> bool {
    let w = win.as_ptr();
    // SAFETY: `ctx` is a valid mutable `Context`, `win` is a live `WindowRef`, and `text` is NUL-terminated.
    unsafe {
        // The iterator remains uninitialized when there is no inline text, as in C.
        ctx.window = w;
        ctx.line = text.as_ptr().cast_mut().cast();
        ctx.maximum_head = 0;
        ctx.left_width = 0;
        ctx.right_width = 0;
        ctx.virtual_row = -1;
        ctx.indent_width = i32::MIN;
        ctx.tabstop = win.read(win::LIST) == 0 || load::<i32>(w, W_P_LCS_TAB1) != 0;
        if n > 0 {
            let tree = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast())
                .field(buf::MARKTREE)
                .cast::<crate::marktree::Tree>();
            if crate::marktree::abi::reovim_mt_marktree_itr_get_filter(
                tree,
                n - 1,
                0,
                n,
                0,
                FILTER.as_ptr(),
                ptr::addr_of_mut!(ctx.iterator).cast(),
            ) {
                ctx.virtual_row = n - 1;
            }
        }
        !(ctx.virtual_row >= 0
            || (win.read(win::WRAP) != 0
                && (win.read(win::LINEBREAK) != 0
                    || win.read(win::BREAKINDENT) != 0
                    || *self::retired::get_showbreak_value(w) != 0)))
    }
}
fn compute_wrap_widths(view_width: i32, col_off: i32, col_off2: i32) -> (i32, i32) {
    let first = view_width - col_off;
    (first, first + col_off2)
}

fn compute_fast_char_size(width: i32, ch: i32, wrap: bool, at_border: bool) -> CharSize {
    if width == 2 && ch >= 128 && wrap && at_border {
        CharSize { width: 3, head: 1 }
    } else {
        CharSize { width, head: 0 }
    }
}

fn compute_cursor_off(left_width: i32, right_width: i32, nul: bool, normal: bool) -> i32 {
    (if !nul || !normal { left_width } else { 0 }) + (if !nul && normal { right_width } else { 0 })
}

fn border(win: WindowRef, col: i32) -> bool {
    // SAFETY: `win` is a live `WindowRef`; `w_width` and `col_offsets` are valid.
    unsafe {
        let view_width = win.read(win::VIEW_WIDTH);
        if view_width == 0 {
            return false;
        }
        let (off, off2) = crate::cursor::viewport::col_offsets(win);
        let (first, second) = compute_wrap_widths(view_width, off, off2);
        crate::render::reovim_in_win_border(col, first, second)
    }
}
fn fast(win: WindowRef, p: &core::ffi::CStr, use_tab: bool, col: i32, ch: i32) -> CharSize {
    fast_impl::<false>(win, p, use_tab, col, ch, 0)
}
fn fast_impl<const DECODED: bool>(
    win: WindowRef,
    p: &core::ffi::CStr,
    use_tab: bool,
    col: i32,
    ch: i32,
    len: i32,
) -> CharSize {
    let raw = p.as_ptr().cast::<u8>();
    // SAFETY: `win` is a live `WindowRef` and `p` is a valid NUL-terminated UTF-8 string.
    unsafe {
        if ch == 9 && use_tab {
            return CharSize {
                width: tab(
                    BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()),
                    col,
                ),
                head: 0,
            };
        }
        let width = if ch < 0 {
            4
        } else if DECODED && p.to_bytes().first().copied().unwrap_or(0) >= 128 {
            crate::unicode::decoded_cells(
                raw,
                ch,
                len,
                &width_options(),
                crate::value::mbyte::retired::reovim_unicode_property,
            )
        } else {
            cells(p)
        };
        let wrap = win.read(win::WRAP) != 0;
        let at_border = width == 2 && ch >= 128 && wrap && border(win, col);
        compute_fast_char_size(width, ch, wrap, at_border)
    }
}
fn cursor_off(ctx: &Context, nul: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; global `State` is initialized.
    unsafe {
        let normal = *state_ptr() & 1 != 0;
        compute_cursor_off(ctx.left_width, ctx.right_width, nul, normal)
    }
}
fn indent(ctx: &mut Context, sbr: &core::ffi::CStr) -> i32 {
    if ctx.indent_width == i32::MIN {
        // SAFETY: `ctx.window`/`ctx.line` are initialized by `init` and `sbr` is NUL-terminated.
        unsafe {
            let w = ctx.window;
            let mut width = 0;
            if !sbr.to_bytes().is_empty() {
                width = crate::unicode::reovim_string_cells(
                    sbr.as_ptr().cast(),
                    0,
                    false,
                    &width_options(),
                    crate::value::mbyte::retired::reovim_unicode_property,
                    crate::grapheme::utf8proc_grapheme_break_stateful,
                    crate::value::mbyte::arabic_shaping(),
                ) as i32;
            }
            if WindowRef::from_raw_unchecked(w).read(win::BREAKINDENT) != 0 {
                width += self::retired::get_breakindent_win(w, ctx.line);
            }
            ctx.indent_width = width;
        }
    }
    ctx.indent_width
}
fn regular(ctx: &mut Context, cur: &core::ffi::CStr, vcol: i32, ch: i32) -> CharSize {
    regular_impl::<false>(ctx, cur, vcol, ch, 0)
}
fn regular_impl<const DECODED: bool>(
    ctx: &mut Context,
    cur_cstr: &core::ffi::CStr,
    vcol: i32,
    ch: i32,
    len: i32,
) -> CharSize {
    let cur = cur_cstr.as_ptr().cast::<u8>();
    // SAFETY: `ctx` was initialized by `init` and `cur_cstr` points into `ctx.line`.
    unsafe {
        ctx.left_width = 0;
        ctx.right_width = 0;
        let w = ctx.window;
        let win = WindowRef::from_raw_unchecked(w);
        let b = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast());
        let use_tab = ch == 9 && ctx.tabstop;
        let mut size = if use_tab {
            tab(b, vcol)
        } else if *cur == 0 {
            i32::from(win.read(win::LIST) != 0 && load::<i32>(w, W_P_LCS_EOL) != 0)
        } else if ch < 0 {
            4
        } else if DECODED && *cur >= 128 {
            crate::unicode::decoded_cells(
                cur,
                ch,
                len,
                &width_options(),
                crate::value::mbyte::retired::reovim_unicode_property,
            )
        } else {
            cells(cur_cstr)
        };
        let double = !use_tab && *cur != 0 && ch >= 128 && size == 2;
        // Exhausted iterators have no remaining inline marks. Avoid returning a full
        // invalid MarkKey for every subsequent character; the context is unchanged.
        if ctx.virtual_row >= 0 && !ctx.iterator[0].node.is_null() {
            let mut tab_size = size;
            let col = cur.offset_from(ctx.line) as i32;
            let it = ptr::addr_of_mut!(ctx.iterator).cast::<crate::marktree::Iter>();
            loop {
                if (*it).node.is_null() {
                    break;
                }
                // Most characters precede the next inline mark. Read its position
                // before copying the decoration-bearing key.
                let pos = crate::marktree::iterator::marktree_itr_pos(it);
                if pos.row != ctx.virtual_row || pos.col > col {
                    break;
                }
                let mark = crate::marktree::abi::reovim_mt_marktree_itr_current(it);
                if mark.pos.col == col
                    && mark.flags & crate::marktree::INVALID == 0
                    && reovim_display::decoration_retired::visible_namespace(mark.namespace, w)
                {
                    // Native MT_FLAG_DECOR_EXT is bit 7; the union layout is checked with MarkKey.
                    let decor = ptr::read(
                        ptr::addr_of!(mark.decor).cast::<crate::decoration::InlineData>(),
                    );
                    let mut vt = if mark.flags & 128 != 0 {
                        decor.ext.virtual_text
                    } else {
                        ptr::null_mut()
                    };
                    while !vt.is_null() {
                        if (*vt).flags & 1 == 0 && (*vt).position == 2 {
                            if mark.flags & crate::marktree::RIGHT != 0 {
                                ctx.right_width += (*vt).width;
                            } else {
                                ctx.left_width += (*vt).width;
                            }
                            size += (*vt).width;
                            if use_tab {
                                size -= tab_size;
                                tab_size = tab(b, vcol + size);
                                size += tab_size;
                            }
                        }
                        vt = (*vt).next;
                    }
                }
                crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                    b.field(buf::MARKTREE).cast(),
                    it,
                    ctx.virtual_row + 1,
                    0,
                    FILTER.as_ptr(),
                );
            }
        }
        let mut mb_added = 0;
        if double && win.read(win::WRAP) != 0 && border(win, vcol + size - 2) {
            size += 1;
            mb_added = 1;
        }
        let mut head = mb_added;
        if size > 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WRAP)
                != 0
        {
            let sbr = self::retired::get_showbreak_value(w);
            if *sbr != 0
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BREAKINDENT)
                    != 0
            {
                let view = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH);
                let (mut prev_off, off2) = crate::cursor::viewport::col_offsets(win);
                let width2 = view - prev_off + off2;
                let mut wcol = vcol + prev_off;
                let max_head = ctx.maximum_head;
                let mut added = 0;
                let mut prev_head = 0;
                if wcol >= view {
                    wcol -= view;
                    prev_off = view - width2;
                    if wcol >= width2 && width2 > 0 {
                        wcol %= width2;
                    }
                    prev_head = indent(&mut *ctx, core::ffi::CStr::from_ptr(sbr.cast()));
                    if wcol < prev_head {
                        prev_head -= wcol;
                        wcol += prev_head;
                        added += prev_head;
                        if max_head <= 0 || vcol < max_head {
                            head += prev_head;
                        }
                    } else {
                        prev_head = 0;
                    }
                    wcol += prev_off;
                }
                if wcol + size > view {
                    let mid = indent(&mut *ctx, core::ffi::CStr::from_ptr(sbr.cast()));
                    if mid > 0 {
                        let remain = view - wcol;
                        let width = (width2 - mid).max(1);
                        let count = (size - remain + width - 1) / width;
                        added += count * mid;
                        if max_head == 0 || vcol + size + added < max_head {
                            head += count * mid;
                        } else if width2 > 0 && max_head > vcol + prev_head + remain {
                            head += (max_head - (vcol + prev_head + remain) + width2 - 1) / width2
                                * mid;
                        } else if max_head < 0 {
                            let off = mb_added + cursor_off(&*ctx, *cur == 0);
                            if off >= remain {
                                head += if size > off {
                                    (1 + (off - remain) / width) * mid
                                } else {
                                    (off - remain + width - 1) / width * mid
                                };
                            }
                        }
                    }
                }
                size += added;
            }
        }
        let isbreak = |ch: u8| *breakat_ptr().add(ch as usize);
        let mut need = false;
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::LINEBREAK)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WRAP)
                != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
            && isbreak(*cur)
            && !isbreak(*cur.add(1))
        {
            let mut t = ctx.line;
            while isbreak(*t) {
                t = t.add(1);
            }
            need = cur >= t;
        }
        if need {
            let mut ci = crate::render::char_info(cur.cast_mut());
            let extra = crate::cursor::viewport::reovim_win_col_off(w);
            let adj = size - 1;
            let mut max = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - extra
                - adj;
            if vcol >= max {
                max += adj;
                let n = max + crate::cursor::viewport::reovim_win_col_off2(w);
                if n > 0 {
                    max += ((vcol + adj - max) / n + 1) * n - adj;
                }
            }
            let mut col = vcol;
            loop {
                let prev = ci.ptr;
                ci = next(ci);
                let c = *ci.ptr;
                if !(c != 0 && (isbreak(c) || col == vcol || !isbreak(*prev))) {
                    break;
                }
                col += if c == 9
                    && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::LIST)
                        == 0
                        || load::<i32>(w, W_P_LCS_TAB1) != 0)
                {
                    tab(b, col)
                } else if c < 128 {
                    cells(core::ffi::CStr::from_ptr(ci.ptr.cast()))
                } else {
                    crate::unicode::decoded_cells(
                        ci.ptr,
                        ci.chr.value,
                        ci.chr.len,
                        &width_options(),
                        crate::value::mbyte::retired::reovim_unicode_property,
                    )
                };
                if col >= max {
                    size = max - vcol + adj;
                    break;
                }
            }
        }
        CharSize { width: size, head }
    }
}
fn chartabsize(win: WindowRef, p: &core::ffi::CStr, col: i32) -> i32 {
    // SAFETY: `win` is a live `WindowRef` and `p` is a valid NUL-terminated UTF-8 string.
    unsafe {
        if p.to_bytes().first() == Some(&9)
            && (win.read(win::LIST) == 0 || load::<i32>(win.as_ptr(), W_P_LCS_TAB1) != 0)
        {
            tab(
                BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()),
                col,
            )
        } else {
            cells(p)
        }
    }
}
pub(crate) fn size(
    ctx: &mut Context,
    fast_type: bool,
    p: &core::ffi::CStr,
    col: i32,
    ch: i32,
) -> CharSize {
    if fast_type {
        // SAFETY: `ctx.window` is a live `win_T` installed by `init`.
        let win = unsafe { WindowRef::from_raw_unchecked(ctx.window) };
        fast(win, p, ctx.tabstop, col, ch)
    } else {
        regular(ctx, p, col, ch)
    }
}
// Internal callers already decoded this character while advancing the cluster.
// Preserve public charsize entry points, whose character argument may differ
// from the bytes and therefore cannot use this shortcut.
#[inline]
pub(crate) fn size_decoded(
    ctx: &mut Context,
    fast_type: bool,
    ci: crate::render::StrCharInfo,
    col: i32,
) -> CharSize {
    // SAFETY: `ci.ptr` points into the NUL-terminated line installed in `ctx`.
    let p = unsafe { core::ffi::CStr::from_ptr(ci.ptr.cast()) };
    if fast_type {
        // SAFETY: `ctx.window` is a live `win_T` installed by `init`.
        let win = unsafe { WindowRef::from_raw_unchecked(ctx.window) };
        fast_impl::<true>(win, p, ctx.tabstop, col, ci.chr.value, ci.chr.len)
    } else {
        regular_impl::<true>(ctx, p, col, ci.chr.value, ci.chr.len)
    }
}
fn linesize(ctx: &mut Context, fast_type: bool, mut column: i32, limit: i32) -> i32 {
    // SAFETY: `ctx` was initialized by `init` with live `window` and NUL-terminated `line`.
    unsafe {
        if fast_type {
            let win = WindowRef::from_raw_unchecked(ctx.window);
            let wrap = win.read(win::WRAP) != 0 && win.read(win::VIEW_WIDTH) != 0;
            let (width1, width2) = if wrap {
                let (off, off2) = crate::cursor::viewport::col_offsets(win);
                let first = win.read(win::VIEW_WIDTH) - off;
                (first, first + off2)
            } else {
                (0, 0)
            };
            // No callback occurs here: keep one invocation-local Native option snapshot.
            let wopts = width_options();
            let b = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast());
            let options = crate::render::LineOptions {
                use_tabstop: ctx.tabstop,
                wrap,
                emoji: wopts.emoji,
                width1,
                width2,
                tabstop: b.read(buf::TABSTOP_VALUE),
                vartabs: load(b.as_ptr(), B_P_VTS_ARRAY),
                chartab: crate::value::expression::text::host::chartab(),
            };
            return crate::render::reovim_linesize_unicode(
                ctx.line,
                column,
                limit,
                &options,
                &wopts,
                crate::value::mbyte::retired::reovim_unicode_property,
                crate::grapheme::utf8proc_grapheme_break_stateful,
                crate::value::mbyte::arabic_shaping(),
            );
        }
        let text = ctx.line;
        let mut ci = crate::render::char_info(text);
        let mut total = i64::from(column);
        while ci.ptr.offset_from(text) < limit as isize && *ci.ptr != 0 {
            total += i64::from(
                regular_impl::<true>(
                    ctx,
                    core::ffi::CStr::from_ptr(ci.ptr.cast()),
                    column,
                    ci.chr.value,
                    ci.chr.len,
                )
                .width,
            );
            ci = next(ci);
            if total > i64::from(i32::MAX) {
                column = i32::MAX;
                break;
            } else {
                column = total as i32;
            }
        }
        if !fast_type && limit == i32::MAX && ctx.virtual_row >= 0 && *ci.ptr == 0 {
            let head = regular(
                ctx,
                core::ffi::CStr::from_ptr(ci.ptr.cast()),
                column,
                ci.chr.value,
            )
            .head;
            total += i64::from(ctx.left_width + ctx.right_width + head);
            column = total.min(i64::from(i32::MAX)) as i32;
        }
        column
    }
}
#[inline(never)]
fn tabsize(win: WindowRef, n: i32, text: &core::ffi::CStr, column: i32) -> i32 {
    let mut ctx = crate::input::empty_character_size_context();
    let fast_type = init(&mut ctx, win, n, text);
    linesize(&mut ctx, fast_type, column, i32::MAX)
}
fn tabsize_eol(win: WindowRef, n: i32) -> i32 {
    // SAFETY: `win` is a live `WindowRef`; buffer line `n` is valid and NUL-terminated.
    unsafe {
        tabsize(win, n, core::ffi::CStr::from_ptr(line(win, n).cast()), 0)
            + i32::from(win.read(win::LIST) != 0 && load::<i32>(win.as_ptr(), W_P_LCS_EOL) != 0)
    }
}
/// Checkpoint spacing (in bytes) for `vcol` on long lines (`RS-141`).
const VCOL_CHECKPOINT_STRIDE: i32 = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
struct VcolCacheKey {
    /// Window and buffer handles, never reused in a session (unlike pointers).
    win: i32,
    buf: i32,
    changedtick: i64,
    flush_count: i32,
    memline_gen: u64,
    lnum: i32,
    line_len: i32,
    tabstop: bool,
    ts: i64,
    list: i32,
    wrap: bool,
    width1: i32,
    width2: i32,
    display_width: crate::unicode::DisplayWidthKey,
}

struct VcolCache {
    key: Option<VcolCacheKey>,
    /// Monotonically increasing `(byte_offset, vcol)` checkpoints on character boundaries.
    checkpoints: Vec<(i32, i32)>,
}

thread_local! {
    static VCOL_CACHE: core::cell::RefCell<VcolCache> = const {
        core::cell::RefCell::new(VcolCache {
            key: None,
            checkpoints: Vec::new(),
        })
    };
}

#[inline]
fn vcol_cache_key(win: WindowRef, lnum: i32, tabstop: bool) -> Option<VcolCacheKey> {
    // SAFETY: `win` is a live `WindowRef` on the main thread.
    unsafe {
        let b = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast());
        let vts: *const c_void = load(b.as_ptr(), B_P_VTS_ARRAY);
        if !vts.is_null() {
            return None;
        }
        let wrap = win.read(win::WRAP) != 0 && win.read(win::VIEW_WIDTH) != 0;
        let (width1, width2) = if wrap {
            let (off, off2) = crate::cursor::viewport::col_offsets(win);
            let view_width = win.read(win::VIEW_WIDTH);
            compute_wrap_widths(view_width, off, off2)
        } else {
            (0, 0)
        };
        let wopts = width_options();
        let uhex = (*crate::startup::globals_retired::dy_flags
            .get()
            .cast_const()
            .cast::<u32>()
            & crate::unicode::DY_FLAG_UHEX)
            != 0;
        let display_width = crate::unicode::DisplayWidthKey::from_options(
            &wopts,
            crate::value::mbyte::arabic_shaping(),
            uhex,
        );
        Some(VcolCacheKey {
            win: win.read(win::HANDLE),
            buf: b.read(buf::NUMBER),
            changedtick: crate::storage::buffer::buf_changedtick(b.as_ptr()),
            flush_count: b.read(buf::FLUSH_COUNT),
            memline_gen: crate::storage::memline::edit_generation(),
            lnum,
            line_len: crate::storage::memline::reovim_ml_get_length(b.as_ptr(), lnum),
            tabstop,
            ts: b.read(buf::TABSTOP_VALUE),
            list: win.read(win::LIST),
            wrap,
            width1,
            width2,
            display_width,
        })
    }
}

#[inline(never)]
pub(crate) fn vcol(
    win: WindowRef,
    pos: &mut Position,
    start: Option<&mut i32>,
    cursor: Option<&mut i32>,
    end: Option<&mut i32>,
) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; `pos` is a valid position on the editor thread.
    unsafe {
        let text = line(win, pos.line);
        let end_col = pos.col;
        let mut scratch = crate::input::empty_character_size_context();
        let fast_type = init(
            &mut scratch,
            win,
            pos.line,
            core::ffi::CStr::from_ptr(text.cast()),
        );
        let ctx = &mut scratch;
        ctx.maximum_head = -1;
        let mut on_nul = false;
        let mut col = 0;
        let mut ci;
        let mut char_size;

        if fast_type {
            let mut start_byte: i32 = 0;
            let cache_key = if end_col >= VCOL_CHECKPOINT_STRIDE {
                vcol_cache_key(win, pos.line, ctx.tabstop)
            } else {
                None
            };
            let mut next_cp_byte: i32 = VCOL_CHECKPOINT_STRIDE;
            if let Some(key) = cache_key {
                VCOL_CACHE.with(|cell| {
                    let mut cache = cell.borrow_mut();
                    if cache.key == Some(key) {
                        let idx = cache
                            .checkpoints
                            .partition_point(|&(byte_off, _)| byte_off <= end_col);
                        if idx > 0 {
                            let (cp_byte, cp_vcol) = cache.checkpoints[idx - 1];
                            start_byte = cp_byte;
                            col = cp_vcol;
                        }
                        if let Some(&(last_byte, _)) = cache.checkpoints.last() {
                            next_cp_byte = last_byte.saturating_add(VCOL_CHECKPOINT_STRIDE);
                        }
                    } else {
                        cache.key = Some(key);
                        cache.checkpoints.clear();
                        cache.checkpoints.push((0, 0));
                        next_cp_byte = VCOL_CHECKPOINT_STRIDE;
                    }
                });
            }

            let mut p = text.add(start_byte as usize);
            let mut new_checkpoints: Vec<(i32, i32)> = Vec::new();

            loop {
                let cur_byte = p.offset_from(text) as i32;
                if cache_key.is_some() && cur_byte >= next_cp_byte {
                    new_checkpoints.push((cur_byte, col));
                    next_cp_byte = cur_byte.saturating_add(VCOL_CHECKPOINT_STRIDE);
                }
                let b = *p;
                if b == 0 {
                    ci = crate::render::char_info(p);
                    char_size = CharSize { width: 1, head: 0 };
                    break;
                }
                if cur_byte >= end_col {
                    // Fast exit for printable ASCII not followed by UTF-8 continuation/combining byte.
                    if (0x20..0x7f).contains(&b) && *p.add(1) < 0x80 {
                        ci = crate::render::StrCharInfo {
                            ptr: p,
                            chr: crate::render::CharInfo {
                                value: i32::from(b),
                                len: 1,
                            },
                        };
                        char_size = CharSize { width: 1, head: 0 };
                    } else {
                        ci = crate::render::char_info(p);
                        char_size = fast_impl::<true>(
                            win,
                            core::ffi::CStr::from_ptr(ci.ptr.cast()),
                            ctx.tabstop,
                            col,
                            ci.chr.value,
                            ci.chr.len,
                        );
                    }
                    break;
                }
                // ASCII run fast path: skip `fast_impl` and grapheme clustering for printable ASCII.
                if (0x20..0x7f).contains(&b) && *p.add(1) < 0x80 {
                    p = p.add(1);
                    col += 1;
                    continue;
                }
                let step_ci = crate::render::char_info(p);
                let step_size = fast_impl::<true>(
                    win,
                    core::ffi::CStr::from_ptr(step_ci.ptr.cast()),
                    ctx.tabstop,
                    col,
                    step_ci.chr.value,
                    step_ci.chr.len,
                );
                let next_ci = next(step_ci);
                if next_ci.ptr.offset_from(text) > end_col as isize {
                    ci = step_ci;
                    char_size = step_size;
                    break;
                }
                p = next_ci.ptr;
                col += step_size.width;
            }
            if !new_checkpoints.is_empty()
                && let Some(key) = cache_key
            {
                VCOL_CACHE.with(|cell| {
                    let mut cache = cell.borrow_mut();
                    if cache.key == Some(key) {
                        cache.checkpoints.extend_from_slice(&new_checkpoints);
                    }
                });
            }
        } else {
            ci = crate::render::char_info(text);
            loop {
                char_size = regular_impl::<true>(
                    ctx,
                    core::ffi::CStr::from_ptr(ci.ptr.cast()),
                    col,
                    ci.chr.value,
                    ci.chr.len,
                );
                if *ci.ptr == 0 {
                    char_size.width = 1 + ctx.left_width + ctx.right_width;
                    on_nul = true;
                    break;
                }
                let next_ci = next(ci);
                if next_ci.ptr.offset_from(text) > end_col as isize {
                    break;
                }
                ci = next_ci;
                col += char_size.width;
            }
        }
        if *ci.ptr == 0 && end_col < i32::MAX && end_col as isize > ci.ptr.offset_from(text) {
            pos.col = ci.ptr.offset_from(text) as i32;
        }
        if let Some(s) = start {
            *s = col + char_size.head;
        }
        if let Some(e) = end {
            *e = col + char_size.width - 1;
        }
        if let Some(c) = cursor {
            let p = *pos;
            let visual = *visual_ptr();
            let before_visual = p.line < visual.line
                || (p.line == visual.line
                    && (p.col < visual.col || (p.col == visual.col && p.extra <= visual.extra)));
            if ci.chr.value == 9
                && *state_ptr() & 1 != 0
                && win.read(win::LIST) == 0
                && !crate::foundations::state_retired::entry_virtual_active(w)
                && !(*visual_active_ptr() && (**selection_ptr() == b'e' || before_visual))
            {
                *c = col + char_size.width - 1;
            } else {
                *c = col + cursor_off(&*ctx, on_nul) + char_size.head;
            }
        }
    }
}
pub(crate) fn vvcol(
    win: WindowRef,
    pos: &mut Position,
    start: Option<&mut i32>,
    cursor: Option<&mut i32>,
    end: Option<&mut i32>,
) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; `pos` is a valid position on the editor thread.
    unsafe {
        if !crate::foundations::state_retired::entry_virtual_active(w) {
            vcol(win, pos, start, cursor, end);
            return;
        }
        let mut col = 0;
        vcol(win, pos, Some(&mut col), None, None);
        let mut add = pos.extra;
        let mut endadd = 0;
        let text = line(win, pos.line);
        if pos.col
            < crate::storage::memline::reovim_ml_get_length(win.read(win::BUFFER).cast(), pos.line)
        {
            let p = text.add(pos.col as usize);
            let c = crate::utf8::reovim_utf_ptr2char(p);
            if c != 9 && self::retired::vim_isprintc(c) {
                endadd = cells(core::ffi::CStr::from_ptr(p.cast())) - 1;
                if add > endadd {
                    endadd = 0;
                } else {
                    add = 0;
                }
            }
        }
        col += add;
        if let Some(s) = start {
            *s = col;
        }
        if let Some(c) = cursor {
            *c = col;
        }
        if let Some(e) = end {
            *e = col + endadd;
        }
    }
}
fn fill(win: WindowRef, n: i32) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; decoration and diff filler state are live.
    unsafe {
        let count = reovim_display::decoration::reovim_decor_virt_lines(
            w,
            n - 1,
            n,
            ptr::null_mut(),
            ptr::null_mut(),
            true,
        );
        if self::retired::diffopt_filler() {
            let diff = self::retired::diff_check_fill(w, n);
            if diff > 0 {
                return count + diff;
            }
        }
        count
    }
}
fn nofill(win: WindowRef, n: i32, limit: bool) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; decor, fold, and wrap fields are live.
    unsafe {
        if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(w, n - 1, false) {
            return 0;
        }
        if win.read(win::WRAP) == 0
            || win.read(win::VIEW_WIDTH) == 0
            || has_fold(win, n, None, None, false)
        {
            return 1;
        }
        let limit_lines = if limit {
            Some(win.read(win::VIEW_HEIGHT))
        } else {
            None
        };
        let lines = nofold_limited(win, n, limit_lines);
        if let Some(max_lines) = limit_lines {
            lines.min(max_lines)
        } else {
            lines
        }
    }
}
#[inline(never)]
fn nofold_limited(win: WindowRef, n: i32, limit_lines: Option<i32>) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; buffer line `n` and wrap options are live.
    unsafe {
        let text = line(win, n);
        let mut scratch = crate::input::empty_character_size_context();
        let fast_type = init(&mut scratch, win, n, core::ffi::CStr::from_ptr(text.cast()));
        let ctx = &mut scratch;
        if *text == 0 && ctx.virtual_row < 0 {
            return 1;
        }
        let mut width = win.read(win::VIEW_WIDTH) - crate::cursor::viewport::col_off(win);
        if width <= 0 {
            return 32000;
        }
        let width2 = width + crate::cursor::viewport::col_off2(win);
        let mut col = if fast_type {
            let line_len =
                crate::storage::memline::reovim_ml_get_length(win.read(win::BUFFER).cast(), n)
                    as usize;
            let max_col_opt = limit_lines.and_then(|ml| {
                if ml <= 0 || width2 <= 0 {
                    None
                } else {
                    let threshold = i64::from(width) + i64::from(ml - 1) * i64::from(width2) + 1;
                    Some(threshold.min(i64::from(i32::MAX)) as usize)
                }
            });
            let max_scan = max_col_opt.map_or(line_len, |m| line_len.min(m));
            let skipped = crate::render::scan_printable_ascii_swar::<false>(text, max_scan);
            if let Some(threshold) = max_col_opt
                && skipped >= threshold
            {
                return limit_lines.unwrap();
            }
            if skipped == line_len {
                skipped as i64
            } else {
                ctx.line = text.add(skipped);
                let total = linesize(&mut *ctx, true, skipped as i32, i32::MAX);
                ctx.line = text;
                i64::from(total)
            }
        } else {
            i64::from(linesize(&mut *ctx, false, 0, i32::MAX))
        };
        if win.read(win::LIST) != 0 && load::<i32>(w, W_P_LCS_EOL) != 0 {
            col += 1;
        }
        if col <= i64::from(width) {
            return 1;
        }
        col -= i64::from(width);
        width = width2;
        let lines = (col + i64::from(width - 1)) / i64::from(width) + 1;
        if lines > 0 && lines <= i64::from(i32::MAX) {
            lines as i32
        } else {
            i32::MAX
        }
    }
}
fn full(
    win: WindowRef,
    mut n: i32,
    next: Option<&mut i32>,
    folded: Option<&mut bool>,
    cache: bool,
    limit: bool,
) -> i32 {
    // SAFETY: `win` is a live `WindowRef`; fold, filler, and conceal state are live.
    unsafe {
        let is_folded = has_fold(win, n, Some(&mut n), next, cache);
        if let Some(f) = folded {
            *f = is_folded;
        }
        let filler = if n == win.read(win::TOPLINE) {
            win.read(win::TOPFILL)
        } else {
            fill(win, n)
        };
        if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
            win.as_ptr(),
            n - 1,
            false,
        ) {
            return filler;
        }
        (if is_folded { 1 } else { nofill(win, n, limit) }) + filler
    }
}
export!(reovim_init_charsize_arg,(ctx:*mut Context,w:*mut c_void,n:i32,text:*mut u8)->bool,{init(&mut *ctx,WindowRef::from_raw_unchecked(w),n,core::ffi::CStr::from_ptr(text.cast()))});
export!(reovim_charsize_regular,(ctx:*mut Context,p:*const u8,col:i32,ch:i32)->CharSize,{regular(&mut *ctx,core::ffi::CStr::from_ptr(p.cast()),col,ch)});
export!(reovim_charsize_fast,(ctx:*mut Context,p:*const u8,col:i32,ch:i32)->CharSize,{fast(WindowRef::from_raw_unchecked((*ctx).window),core::ffi::CStr::from_ptr(p.cast()),(*ctx).tabstop,col,ch)});
export!(reovim_charsize_nowrap,(b:*mut c_void,p:*const u8,use_tab:bool,col:i32,ch:i32)->i32,{if ch==9&&use_tab {tab(BufferRef::from_raw_unchecked(b),col)} else if ch<0 {4} else {cells(core::ffi::CStr::from_ptr(p.cast()))}});
export!(reovim_win_chartabsize,(w:*mut c_void,p:*const u8,col:i32)->i32,{chartabsize(WindowRef::from_raw_unchecked(w),core::ffi::CStr::from_ptr(p.cast()),col)});
export!(reovim_linesize_regular,(ctx:*mut Context,col:i32,limit:i32)->i32,{linesize(&mut *ctx,false,col,limit)});
export!(reovim_linesize_fast_full,(ctx:*mut Context,col:i32,limit:i32)->i32,{linesize(&mut *ctx,true,col,limit)});
export!(reovim_linetabsize_col,(col:i32,text:*mut u8)->i32,{tabsize(WindowRef::from_raw_unchecked(*current_win()),0,core::ffi::CStr::from_ptr(text.cast()),col)});
export!(reovim_linetabsize,(w:*mut c_void,n:i32)->i32,{let win=WindowRef::from_raw_unchecked(w);tabsize(win,n,core::ffi::CStr::from_ptr(line(win,n).cast()),0)});
export!(reovim_linetabsize_eol,(w:*mut c_void,n:i32)->i32,{tabsize_eol(WindowRef::from_raw_unchecked(w),n)});
export!(reovim_getvcol,(w:*mut c_void,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),{vcol(WindowRef::from_raw_unchecked(w),&mut *pos,start.as_mut(),cursor.as_mut(),end.as_mut())});
export!(reovim_getvvcol,(w:*mut c_void,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),{vvcol(WindowRef::from_raw_unchecked(w),&mut *pos,start.as_mut(),cursor.as_mut(),end.as_mut())});
export!(reovim_getvcol_nolist,(pos:*mut Position)->i32,{
    let win=WindowRef::from_raw_unchecked(*current_win());let save=win.read(win::LIST);*win.field(win::LIST)=0;
    let mut column=0;let cur=WindowRef::from_raw_unchecked(*current_win());
    if (*pos).extra!=0 {vvcol(cur,&mut *pos,None,Some(&mut column),None);}
    else {vcol(cur,&mut *pos,None,Some(&mut column),None);}
    *WindowRef::from_raw_unchecked(*current_win()).field(win::LIST)=save;column
});
export!(reovim_getvcols,(w:*mut c_void,p1:*mut Position,p2:*mut Position,left:*mut i32,right:*mut i32)->(),{
    let win=WindowRef::from_raw_unchecked(w);
    let before=(*p1).line<(*p2).line||((*p1).line==(*p2).line&&((*p1).col<(*p2).col||((*p1).col==(*p2).col&&(*p1).extra<(*p2).extra)));
    let (first,second)=if before {(p1,p2)} else {(p2,p1)};
    let (mut from1,mut from2,mut to1,mut to2)=(0,0,0,0);
    vvcol(win,&mut *first,Some(&mut from1),None,Some(&mut to1));vvcol(win,&mut *second,Some(&mut from2),None,Some(&mut to2));
    *left=from1.min(from2);*right=if to2>to1 {if **selection_ptr()==b'e'&&from2>to1 {from2-1} else {to2}} else {to1};
});
export!(reovim_win_may_fill,(w:*mut c_void)->bool,{
    let win=WindowRef::from_raw_unchecked(w);
    (win.read(win::DIFF)!=0&&self::retired::diffopt_filler())||(*BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).field(buf::MARKTREE).cast::<crate::marktree::Tree>()).meta[1]!=0
});
export!(reovim_win_get_fill,(w:*mut c_void,n:i32)->i32,{fill(WindowRef::from_raw_unchecked(w),n)});
export!(reovim_plines_win,(w:*mut c_void,n:i32,limit:bool)->i32,{let win=WindowRef::from_raw_unchecked(w);nofill(win,n,limit)+fill(win,n)});
export!(reovim_plines_win_nofill,(w:*mut c_void,n:i32,limit:bool)->i32,{nofill(WindowRef::from_raw_unchecked(w),n,limit)});
export!(reovim_plines_win_nofold,(w:*mut c_void,n:i32)->i32,{nofold_limited(WindowRef::from_raw_unchecked(w),n,None)});
export!(reovim_plines_win_full,(w:*mut c_void,n:i32,next:*mut i32,folded:*mut bool,cache:bool,limit:bool)->i32,{full(WindowRef::from_raw_unchecked(w),n,next.as_mut(),folded.as_mut(),cache,limit)});
export!(reovim_plines_m_win,(w:*mut c_void,first:i32,last:i32,maximum:i32)->i32,{
    let win=WindowRef::from_raw_unchecked(w);let mut first=first;let mut count=0;
    while first<=last&&count<maximum {let mut next=first;count+=full(win,first,Some(&mut next),None,false,false);first=next+1;}
    if first==BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)+1 {count+=fill(win,first);}count.min(maximum)
});
export!(reovim_plines_m_win_fill,(w:*mut c_void,first:i32,last:i32)->i32,{
    let mut count=last-first+1+reovim_display::decoration::reovim_decor_virt_lines(w, first-1, last, ptr::null_mut(), ptr::null_mut(), false);
    if self::retired::diffopt_filler() {for n in first..=last {count+=self::retired::diff_check_fill(w,n).max(0);}}count.max(0)
});
export!(reovim_plines_win_col,(w:*mut c_void,n:i32,column:isize)->i32,{
    let win=WindowRef::from_raw_unchecked(w);let mut column=column;let mut lines=fill(win,n);
    if win.read(win::WRAP)==0||win.read(win::VIEW_WIDTH)==0 {return lines+1;}
    let text=line(win,n);let mut scratch=crate::input::empty_character_size_context();let fast_type=init(&mut scratch,win,n,core::ffi::CStr::from_ptr(text.cast()));let ctx=&mut scratch;
    let mut col=0;
    let mut ci = if fast_type && column > 0 {
        let line_len = crate::storage::memline::reovim_ml_get_length(win.read(win::BUFFER).cast(), n) as usize;
        let max_scan = (column as usize).min(line_len);
        let skipped = crate::render::scan_printable_ascii_swar::<false>(text, max_scan);
        column -= skipped as isize;
        col = skipped as i32;
        crate::render::char_info(text.add(skipped))
    } else {
        crate::render::char_info(text)
    };
    while *ci.ptr!=0 {column-=1;if column<0 {break;}col+=size(ctx,fast_type,core::ffi::CStr::from_ptr(ci.ptr.cast()),col,ci.chr.value).width;ci=next(ci);}
    if ci.chr.value==9&&*state_ptr()&1!=0&&ctx.tabstop {col+=size(ctx,fast_type,core::ffi::CStr::from_ptr(ci.ptr.cast()),col,ci.chr.value).width-1;}
    let width=win.read(win::VIEW_WIDTH)-crate::cursor::viewport::col_off(win);if width<=0 {return 9999;}
    lines+=1;if col>width {lines+=(col-width)/(width+crate::cursor::viewport::col_off2(win))+1;}lines
});
export!(reovim_win_text_height,(w:*mut c_void,start:i32,start_col:i64,end:*mut i32,end_col:*mut i64,fill_out:*mut i64,maximum:i64)->i64,{
    let win=WindowRef::from_raw_unchecked(w);
    let raw_width=win.read(win::VIEW_WIDTH)-crate::cursor::viewport::col_off(win);
    let width1=i64::from(raw_width.max(0));let width2=i64::from((raw_width+crate::cursor::viewport::col_off2(win)).max(0));
    let (mut total_fill,mut current_height,mut total_height)=(0i64,0i64,0i64);let mut n=start;let mut current=n;let mut folded=false;
    if start_col>=0 {
        let mut next=n;folded=has_fold(win,n,Some(&mut n),Some(&mut next),true);current_height=i64::from(nofill(win,n,false));total_height+=current_height;
        let offset=if start_col<width1||width2<=0 {0} else {1+(start_col-width1)/width2};total_height-=offset.min(current_height);n=next+1;
    }
    while n<=*end&&total_height+total_fill<maximum {
        let mut next=n;folded=has_fold(win,n,Some(&mut n),Some(&mut next),true);total_fill+=i64::from(fill(win,n));current_height=i64::from(nofill(win,n,false));total_height+=current_height;current=n;n=next+1;
    }
    let mut last_col=*end_col;let use_col=last_col>=0&&n>*end;
    if use_col {total_height-=current_height;let offset=if last_col==0 {0} else if last_col<=width1||width2<=0 {1} else {1+(last_col-width1+width2-1)/width2};total_height+=offset.min(current_height);}
    if folded {last_col=0;} else {last_col=(if use_col {last_col} else {i64::MAX}).min(i64::from(tabsize_eol(win,current)));}
    let overflow=total_height+total_fill-maximum;
    if overflow>0&&width2>0&&last_col>width2 {last_col-=(last_col-width1)%width2+(overflow-1)*width2;}
    *end=current;*end_col=last_col;if !fill_out.is_null() {*fill_out=total_fill;}total_fill+total_height
});

pub mod retired;

#[cfg(test)]
mod tests {
    #[test]
    fn rs_141_vcol_has_ascii_fast_path_and_checkpoint_cache() {
        let src = include_str!("plines.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("VCOL_CHECKPOINT_STRIDE") && src.contains("VCOL_CACHE"),
            "RS-141: plines::vcol must use an ASCII run fast path and 256-byte checkpoint cache"
        );
    }

    #[test]
    fn wrap_widths_fast_char_size_and_cursor_off() {
        assert_eq!(super::compute_wrap_widths(80, 6, 4), (74, 78));
        assert_eq!(super::compute_wrap_widths(80, 6, 0), (74, 74));

        let wrapped = super::compute_fast_char_size(2, 0x3042, true, true);
        assert_eq!((wrapped.width, wrapped.head), (3, 1));
        let ascii = super::compute_fast_char_size(2, b'a' as i32, true, true);
        assert_eq!((ascii.width, ascii.head), (2, 0));
        let nowrap = super::compute_fast_char_size(2, 0x3042, false, true);
        assert_eq!((nowrap.width, nowrap.head), (2, 0));

        assert_eq!(super::compute_cursor_off(3, 5, false, true), 8);
        assert_eq!(super::compute_cursor_off(3, 5, true, true), 0);
        assert_eq!(super::compute_cursor_off(3, 5, true, false), 3);
        assert_eq!(super::compute_cursor_off(3, 5, false, false), 3);
    }
}
