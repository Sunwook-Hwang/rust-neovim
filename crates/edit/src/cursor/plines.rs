//! Window text dimensions share cursor, storage, decoration and mark-tree owners.
use super::CharSize;
use crate::{input::edit::text::CharacterSizeContext as Context, value::mbyte::Position};
use core::{cmp::Ordering, ffi::c_void, num::Wrapping, ptr};
use reovim_state::typed_refs::{BufferRef, LiveBuffer, LiveWindow, WindowRef, buf, win};
#[inline]
fn state_ptr() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast()
}
use crate::value::mbyte::retired::reovim_width_options as width_options;
const FILTER: [u32; crate::marktree::META_COUNT] = [u32::MAX, 0, 0, 0, 0];

#[inline]
fn win_buffer(win: LiveWindow<'_>) -> LiveBuffer<'_> {
    win.buffer().expect("live w_buffer")
}

#[inline]
fn win_use_tabstop(win: LiveWindow<'_>) -> bool {
    win.read(win::LIST) == 0 || win.read(win::LIST_CHAR_STATE).tab1 != 0
}

#[inline]
fn win_show_eol(win: LiveWindow<'_>) -> bool {
    win.read(win::LIST) != 0 && win.read(win::LIST_CHAR_STATE).eol != 0
}
// The production `fold` callback is a C relay (`hasFoldingWin`) to this Rust owner.
// Line heights are computed for every window line, so they call it directly.
fn has_fold(
    win: LiveWindow<'_>,
    n: i32,
    first: Option<&mut i32>,
    last: Option<&mut i32>,
    cache: bool,
) -> bool {
    let first_ptr = first.map_or(ptr::null_mut(), |p| p as *mut i32);
    let last_ptr = last.map_or(ptr::null_mut(), |p| p as *mut i32);
    // SAFETY: `win` is a live window; optional out-pointers come from valid `&mut` refs or null.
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
fn line(win: LiveWindow<'_>, n: i32) -> *mut u8 {
    let buf_ptr = win.read(win::BUFFER);
    // SAFETY: `win` is a live window whose `w_buffer` is a live `buf_T`.
    unsafe { crate::storage::memline::reovim_ml_get_buf(buf_ptr, n) }
}
fn tab(b: LiveBuffer<'_>, col: i32) -> i32 {
    // SAFETY: `b` is a live buffer; `TABSTOP_VALUE` and `TABSTOPS` are valid fields.
    unsafe {
        crate::render::reovim_tabstop_padding(
            col,
            b.read(buf::TABSTOP_VALUE),
            b.read(buf::TABSTOPS).cast_const(),
        )
    }
}
unsafe fn cells(ptr: *const u8) -> i32 {
    // SAFETY: Caller supplies a valid NUL-terminated UTF-8 pointer and chartab/width globals are live.
    unsafe {
        let first = *ptr;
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
/// A walk over the characters of a line, with the cells each takes at a screen column.
pub(crate) struct LineCells<'a> {
    line: &'a [u8],
    context: Context,
    fast: bool,
    at: crate::render::StrCharInfo,
}

impl<'a> LineCells<'a> {
    /// Starts at the byte `from` of `line`, a line with its NUL. Inline virtual text of the line
    /// `lnum` counts; 0 is for text without any.
    pub(crate) fn new(win: LiveWindow<'_>, lnum: i32, line: &'a [u8], from: usize) -> Self {
        assert_eq!(line.last(), Some(&0));
        let mut context = crate::input::empty_character_size_context();
        let start = line.as_ptr().cast_mut();
        let fast = init(&mut context, win, lnum, start);
        Self {
            line,
            context,
            fast,
            at: Self::character(line, from),
        }
    }

    fn character(line: &[u8], offset: usize) -> crate::render::StrCharInfo {
        let (len, value) = crate::render::char_info_slice(&line[offset..]);
        crate::render::StrCharInfo {
            ptr: line.as_ptr().wrapping_add(offset).cast_mut(),
            chr: crate::render::CharInfo {
                value,
                len: len as i32,
            },
        }
    }

    /// Goes one byte on, also into the composing characters of a character of one byte.
    pub(crate) fn advance_byte(&mut self) {
        self.at = Self::character(self.line, self.offset() + 1);
    }

    pub(crate) fn offset(&self) -> usize {
        self.at.ptr.addr() - self.line.as_ptr().addr()
    }

    /// The first byte of the character; the NUL at the end of the line.
    pub(crate) fn byte(&self) -> u8 {
        self.line[self.offset()]
    }

    pub(crate) fn is_white(&self) -> bool {
        matches!(self.byte(), b' ' | b'\t')
    }

    /// Cells of the character when it starts at screen column `column`.
    #[inline]
    pub(crate) fn width(&mut self, column: i32) -> i32 {
        // A printable ASCII character is always one cell, whatever 'isprint' says.
        if self.fast && matches!(self.at.chr.value, 0x20..=0x7e) {
            return 1;
        }
        size_decoded(&mut self.context, self.fast, self.at, column).width
    }

    /// Goes to the next character; stays at the end of the line.
    pub(crate) fn advance(&mut self) {
        if self.byte() != 0 {
            self.at = next(self.at);
        }
    }
}
pub(crate) fn init(ctx: &mut Context, win: LiveWindow<'_>, n: i32, text: *mut u8) -> bool {
    let w = win.as_ptr();
    // The iterator remains uninitialized when there is no inline text, as in C.
    ctx.window = w;
    ctx.line = text;
    ctx.maximum_head = 0;
    ctx.left_width = 0;
    ctx.right_width = 0;
    ctx.virtual_row = -1;
    ctx.indent_width = i32::MIN;
    ctx.tabstop = win_use_tabstop(win);
    let buf = win_buffer(win);
    let wrap = win.read(win::WRAP) != 0;
    // SAFETY: `ctx` is a valid mutable `Context`, `win` is a live window, and `buf` is its live buffer.
    unsafe {
        ctx.wrap_indent = wrap
            && (win.read(win::BREAKINDENT) != 0 || reovim_base::option_values::has_showbreak(win));
        if n > 0 {
            let tree = buf.field_ptr(buf::MARKTREE).cast::<crate::marktree::Tree>();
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
        !(ctx.virtual_row >= 0 || ctx.wrap_indent || (wrap && win.read(win::LINEBREAK) != 0))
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

struct BreakindentWrapInput {
    vcol: i32,
    size: i32,
    mb_added: i32,
    view_width: i32,
    col_off: i32,
    col_off2: i32,
    max_head: i32,
}

/// Pure Safe Rust wrap/breakindent/showbreak width and head-offset calculation.
///
/// When the margins leave a continuation row no text columns (`width2 <= 0`), `wcol` keeps the
/// whole column and every character adds that many indents, so the column grows until it wraps
/// around. nvim shows these wrapped columns (`virtcol()`, the cursor), so they wrap here too.
fn compute_breakindent_wrap_adjust(
    input: BreakindentWrapInput,
    mut get_indent: impl FnMut() -> i32,
    cur_off: i32,
) -> CharSize {
    let mut size = Wrapping(input.size);
    let mut head = Wrapping(input.mb_added);
    let vcol = Wrapping(input.vcol);
    let view = Wrapping(input.view_width);
    let mut prev_off = Wrapping(input.col_off);
    let width2 = view - prev_off + Wrapping(input.col_off2);
    let mut wcol = vcol + prev_off;
    let max_head = Wrapping(input.max_head);
    let zero = Wrapping(0);
    let one = Wrapping(1);
    let mut added = zero;
    let mut prev_head = zero;
    if wcol >= view {
        wcol -= view;
        prev_off = view - width2;
        if wcol >= width2 && width2 > zero {
            wcol %= width2;
        }
        prev_head = Wrapping(get_indent());
        if wcol < prev_head {
            prev_head -= wcol;
            wcol += prev_head;
            added += prev_head;
            if max_head <= zero || vcol < max_head {
                head += prev_head;
            }
        } else {
            prev_head = zero;
        }
        wcol += prev_off;
    }
    if wcol + size > view {
        let mid = Wrapping(get_indent());
        if mid > zero {
            let remain = view - wcol;
            let width = (width2 - mid).max(one);
            let count = (size - remain + width - one) / width;
            added += count * mid;
            if max_head == zero || vcol + size + added < max_head {
                head += count * mid;
            } else if width2 > zero && max_head > vcol + prev_head + remain {
                head += (max_head - (vcol + prev_head + remain) + width2 - one) / width2 * mid;
            } else if max_head < zero {
                let off = Wrapping(input.mb_added) + Wrapping(cur_off);
                if off >= remain {
                    head += if size > off {
                        (one + (off - remain) / width) * mid
                    } else {
                        (off - remain + width - one) / width * mid
                    };
                }
            }
        }
    }
    size += added;
    CharSize {
        width: size.0,
        head: head.0,
    }
}

/// Pure Safe Rust `'linebreak'` wrap boundary column limit; wraps around like the columns it limits.
fn compute_linebreak_max(
    view_width: i32,
    col_off: i32,
    vcol: i32,
    adj: i32,
    get_col_off2: impl FnOnce() -> i32,
) -> i32 {
    let (vcol, adj) = (Wrapping(vcol), Wrapping(adj));
    let mut max = Wrapping(view_width) - Wrapping(col_off) - adj;
    if vcol >= max {
        max += adj;
        let n = max + Wrapping(get_col_off2());
        if n > Wrapping(0) {
            max += ((vcol + adj - max) / n + Wrapping(1)) * n - adj;
        }
    }
    max.0
}

fn border(win: LiveWindow<'_>, col: i32) -> bool {
    let view_width = win.read(win::VIEW_WIDTH);
    if view_width == 0 {
        return false;
    }
    let (off, off2) = crate::cursor::viewport::col_offsets(win);
    let (first, second) = compute_wrap_widths(view_width, off, off2);
    crate::render::reovim_in_win_border(col, first, second)
}
unsafe fn fast_impl<const DECODED: bool>(
    win: LiveWindow<'_>,
    raw: *const u8,
    use_tab: bool,
    col: i32,
    ch: i32,
    len: i32,
) -> CharSize {
    if ch == 9 && use_tab {
        return CharSize {
            width: tab(win_buffer(win), col),
            head: 0,
        };
    }
    // SAFETY: `win` is a live window and `raw` is a valid NUL-terminated UTF-8 pointer.
    let width = unsafe {
        if ch < 0 {
            4
        } else if DECODED && *raw >= 128 {
            crate::unicode::decoded_cells(
                raw,
                ch,
                len,
                &width_options(),
                crate::value::mbyte::retired::reovim_unicode_property,
            )
        } else {
            cells(raw)
        }
    };
    let wrap = win.read(win::WRAP) != 0;
    let at_border = width == 2 && ch >= 128 && wrap && border(win, col);
    compute_fast_char_size(width, ch, wrap, at_border)
}
fn cursor_off(ctx: &Context, nul: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; global `State` is initialized.
    let normal = unsafe { *state_ptr() & 1 != 0 };
    compute_cursor_off(ctx.left_width, ctx.right_width, nul, normal)
}
/// Cells in front of every wrapped row of the line, measured once per context.
fn indent(ctx: &mut Context, win: LiveWindow<'_>) -> i32 {
    if ctx.indent_width == i32::MIN {
        // SAFETY: `win` is the live window and `ctx.line` the text that `init` set, `sbr` is NUL-terminated and the width globals are live.
        ctx.indent_width = unsafe {
            let mut width = reovim_base::option_values::with_showbreak(win, |sbr| {
                if sbr.is_empty() {
                    return 0;
                }
                crate::unicode::reovim_string_cells(
                    sbr.as_ptr().cast(),
                    0,
                    false,
                    &width_options(),
                    crate::value::mbyte::retired::reovim_unicode_property,
                    crate::grapheme::utf8proc_grapheme_break_stateful,
                    crate::value::mbyte::arabic_shaping(),
                ) as i32
            });
            if win.read(win::BREAKINDENT) != 0 {
                width += self::retired::get_breakindent_win(win.as_ptr(), ctx.line);
            }
            width
        };
    }
    ctx.indent_width
}
unsafe fn regular_impl<const DECODED: bool>(
    ctx: &mut Context,
    cur: *const u8,
    vcol: i32,
    ch: i32,
    len: i32,
) -> CharSize {
    // SAFETY: `ctx` was initialized by `init` and `cur` points into `ctx.line`.
    unsafe {
        ctx.left_width = 0;
        ctx.right_width = 0;
        let w = ctx.window;
        let win = WindowRef::from_raw_unchecked(w).as_live();
        let b = win_buffer(win);
        let use_tab = ch == 9 && ctx.tabstop;
        let mut size = if use_tab {
            tab(b, vcol)
        } else if *cur == 0 {
            i32::from(win_show_eol(win))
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
            cells(cur)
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
                                tab_size = tab(b, vcol.wrapping_add(size));
                                size += tab_size;
                            }
                        }
                        vt = (*vt).next;
                    }
                }
                crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                    b.field_ptr(buf::MARKTREE).cast(),
                    it,
                    ctx.virtual_row + 1,
                    0,
                    FILTER.as_ptr(),
                );
            }
        }
        let mut mb_added = 0;
        let win_wrap = win.read(win::WRAP) != 0;
        if double && win_wrap && border(win, vcol.wrapping_add(size - 2)) {
            size += 1;
            mb_added = 1;
        }
        let mut head = mb_added;
        if size > 0 && ctx.wrap_indent {
            let view_width = win.read(win::VIEW_WIDTH);
            let (col_off, col_off2) = crate::cursor::viewport::col_offsets(win);
            let cur_off = if ctx.maximum_head < 0 {
                cursor_off(ctx, *cur == 0)
            } else {
                0
            };
            let adjusted = compute_breakindent_wrap_adjust(
                BreakindentWrapInput {
                    vcol,
                    size,
                    mb_added,
                    view_width,
                    col_off,
                    col_off2,
                    max_head: ctx.maximum_head,
                },
                || indent(ctx, win),
                cur_off,
            );
            size = adjusted.width;
            head = adjusted.head;
        }
        let isbreak = reovim_base::editor_globals::is_breakat;
        let view_width = win.read(win::VIEW_WIDTH);
        let mut need = false;
        if win.read(win::LINEBREAK) != 0
            && win_wrap
            && view_width != 0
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
            let extra = crate::cursor::viewport::col_off(win);
            let adj = size.wrapping_sub(1);
            let max = compute_linebreak_max(view_width, extra, vcol, adj, || {
                crate::cursor::viewport::col_off2(win)
            });
            let use_tabstop = win_use_tabstop(win);
            let mut col = vcol;
            loop {
                let prev = ci.ptr;
                ci = next(ci);
                let c = *ci.ptr;
                if !(c != 0 && (isbreak(c) || col == vcol || !isbreak(*prev))) {
                    break;
                }
                let step = if c == 9 && use_tabstop {
                    tab(b, col)
                } else if c < 128 {
                    cells(ci.ptr)
                } else {
                    crate::unicode::decoded_cells(
                        ci.ptr,
                        ci.chr.value,
                        ci.chr.len,
                        &width_options(),
                        crate::value::mbyte::retired::reovim_unicode_property,
                    )
                };
                col = col.wrapping_add(step);
                if col >= max {
                    size = max.wrapping_sub(vcol).wrapping_add(adj);
                    break;
                }
            }
        }
        CharSize { width: size, head }
    }
}
pub(crate) unsafe fn chartabsize(win: LiveWindow<'_>, p: *const u8, col: i32) -> i32 {
    // SAFETY: `win` is a live window and `p` is a valid NUL-terminated UTF-8 pointer.
    unsafe {
        if *p == 9 && win_use_tabstop(win) {
            tab(win_buffer(win), col)
        } else {
            cells(p)
        }
    }
}
pub(crate) unsafe fn size(
    ctx: &mut Context,
    fast_type: bool,
    p: *const u8,
    col: i32,
    ch: i32,
) -> CharSize {
    // SAFETY: `ctx.window` is a live `win_T` installed by `init`, and `p` is NUL-terminated.
    unsafe {
        if fast_type {
            let win = WindowRef::from_raw_unchecked(ctx.window).as_live();
            fast_impl::<false>(win, p, ctx.tabstop, col, ch, 0)
        } else {
            regular_impl::<false>(ctx, p, col, ch, 0)
        }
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
    // SAFETY: `ctx.window` is a live `win_T` and `ci.ptr` points into the NUL-terminated line installed in `ctx`.
    unsafe {
        if fast_type {
            let win = WindowRef::from_raw_unchecked(ctx.window).as_live();
            fast_impl::<true>(win, ci.ptr, ctx.tabstop, col, ci.chr.value, ci.chr.len)
        } else {
            regular_impl::<true>(ctx, ci.ptr, col, ci.chr.value, ci.chr.len)
        }
    }
}
fn linesize(ctx: &mut Context, fast_type: bool, mut column: i32, limit: i32) -> i32 {
    // SAFETY: `ctx` was initialized by `init` with live `window` and NUL-terminated `line`.
    unsafe {
        if fast_type {
            let win = WindowRef::from_raw_unchecked(ctx.window).as_live();
            let view_width = win.read(win::VIEW_WIDTH);
            let wrap = win.read(win::WRAP) != 0 && view_width != 0;
            let (width1, width2) = if wrap {
                let (off, off2) = crate::cursor::viewport::col_offsets(win);
                compute_wrap_widths(view_width, off, off2)
            } else {
                (0, 0)
            };
            // No callback occurs here: keep one invocation-local Native option snapshot.
            let wopts = width_options();
            let b = win_buffer(win);
            let options = crate::render::LineOptions {
                use_tabstop: ctx.tabstop,
                wrap,
                emoji: wopts.emoji,
                width1,
                width2,
                tabstop: b.read(buf::TABSTOP_VALUE),
                vartabs: b.read(buf::TABSTOPS).cast_const(),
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
                regular_impl::<true>(ctx, ci.ptr, column, ci.chr.value, ci.chr.len).width,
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
            let head = regular_impl::<false>(ctx, ci.ptr, column, ci.chr.value, 0).head;
            total += i64::from(ctx.left_width + ctx.right_width + head);
            column = total.min(i64::from(i32::MAX)) as i32;
        }
        column
    }
}
#[inline(never)]
fn tabsize(win: LiveWindow<'_>, n: i32, text: *mut u8, column: i32) -> i32 {
    let mut ctx = crate::input::empty_character_size_context();
    let fast_type = init(&mut ctx, win, n, text);
    linesize(&mut ctx, fast_type, column, i32::MAX)
}
fn tabsize_eol(win: LiveWindow<'_>, n: i32) -> i32 {
    // A line that fills the column range is MAXCOL cells; its eol character wraps, as in nvim.
    tabsize(win, n, line(win, n), 0).wrapping_add(i32::from(win_show_eol(win)))
}
pub(crate) fn linetabsize(win: LiveWindow<'_>, n: i32) -> i32 {
    tabsize(win, n, line(win, n), 0)
}
/// Cells of the text of line `n` by itself, without inline virtual text.
pub(crate) fn line_text_cells(win: LiveWindow<'_>, n: i32) -> i32 {
    tabsize(win, 0, line(win, n), 0)
}
pub fn linetabsize_eol(win: LiveWindow<'_>, n: i32) -> i32 {
    tabsize_eol(win, n)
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

impl VcolCache {
    fn prepare_for_col(&mut self, key: VcolCacheKey, end_col: i32) -> (i32, i32, i32) {
        if self.key == Some(key) {
            let idx = self
                .checkpoints
                .partition_point(|&(byte_off, _)| byte_off <= end_col);
            let (start_byte, col) = if idx > 0 {
                self.checkpoints[idx - 1]
            } else {
                (0, 0)
            };
            let next_cp_byte = self
                .checkpoints
                .last()
                .map_or(VCOL_CHECKPOINT_STRIDE, |&(last_byte, _)| {
                    last_byte.saturating_add(VCOL_CHECKPOINT_STRIDE)
                });
            (start_byte, col, next_cp_byte)
        } else {
            self.key = Some(key);
            self.checkpoints.clear();
            self.checkpoints.push((0, 0));
            (0, 0, VCOL_CHECKPOINT_STRIDE)
        }
    }

    fn append_checkpoints(&mut self, key: VcolCacheKey, checkpoints: &[(i32, i32)]) {
        if self.key == Some(key) {
            self.checkpoints.extend_from_slice(checkpoints);
        }
    }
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
fn compare_position(a: Position, b: Position) -> Ordering {
    a.line
        .cmp(&b.line)
        .then_with(|| a.col.cmp(&b.col))
        .then_with(|| a.extra.cmp(&b.extra))
}

struct VcolCursorInput {
    col: i32,
    char_width: i32,
    char_head: i32,
    ch_value: i32,
    normal_mode: bool,
    win_list: bool,
    virtual_active: bool,
    visual_active: bool,
    sel_exclusive: bool,
    pos: Position,
    visual: Position,
    cursor_offset: i32,
}

fn compute_vcol_cursor(input: VcolCursorInput) -> i32 {
    let before_or_at_visual = compare_position(input.pos, input.visual) != Ordering::Greater;
    if input.ch_value == 9
        && input.normal_mode
        && !input.win_list
        && !input.virtual_active
        && !(input.visual_active && (input.sel_exclusive || before_or_at_visual))
    {
        input.col.wrapping_add(input.char_width).wrapping_sub(1)
    } else {
        let start = input.col.wrapping_add(input.cursor_offset);
        start.wrapping_add(input.char_head)
    }
}

fn compute_vvcol_offsets(extra: i32, char_cells: Option<i32>) -> (i32, i32) {
    let mut add = extra;
    let mut endadd = 0;
    if let Some(cells) = char_cells {
        endadd = cells - 1;
        if add > endadd {
            endadd = 0;
        } else {
            add = 0;
        }
    }
    (add, endadd)
}

#[inline]
fn vcol_cache_key(win: LiveWindow<'_>, lnum: i32, tabstop: bool) -> Option<VcolCacheKey> {
    let b = win_buffer(win);
    let view_width = win.read(win::VIEW_WIDTH);
    let wrap = win.read(win::WRAP) != 0 && view_width != 0;
    let (width1, width2) = if wrap {
        let (off, off2) = crate::cursor::viewport::col_offsets(win);
        compute_wrap_widths(view_width, off, off2)
    } else {
        (0, 0)
    };
    let win_handle = win.read(win::HANDLE);
    let list = win.read(win::LIST);
    // SAFETY: `win`/`b` are live on the main thread; `width_options` are initialized.
    unsafe {
        if !b.read(buf::TABSTOPS).is_null() {
            return None;
        }
        let wopts = width_options();
        let uhex = reovim_base::editor_globals::DY_FLAGS.intersects(crate::unicode::DY_FLAG_UHEX);
        let display_width = crate::unicode::DisplayWidthKey::from_options(
            &wopts,
            crate::value::mbyte::arabic_shaping(),
            uhex,
        );
        Some(VcolCacheKey {
            win: win_handle,
            buf: b.number(),
            changedtick: crate::storage::buffer::buf_changedtick_live(b),
            flush_count: b.read(buf::FLUSH_COUNT),
            memline_gen: crate::storage::memline::edit_generation(),
            lnum,
            line_len: crate::storage::memline::reovim_ml_get_length(b.as_ptr(), lnum),
            tabstop,
            ts: b.read(buf::TABSTOP_VALUE),
            list,
            wrap,
            width1,
            width2,
            display_width,
        })
    }
}

#[inline(never)]
pub fn vcol(
    win: LiveWindow<'_>,
    pos: &mut Position,
    start: Option<&mut i32>,
    cursor: Option<&mut i32>,
    end: Option<&mut i32>,
) {
    let text = line(win, pos.line);
    let end_col = pos.col;
    let mut scratch = crate::input::empty_character_size_context();
    let fast_type = init(&mut scratch, win, pos.line, text);
    let ctx = &mut scratch;
    ctx.maximum_head = -1;
    let mut on_nul = false;
    let mut col = 0;
    let mut ci;
    let mut char_size;

    let mut start_byte: i32 = 0;
    let mut cache_key = None;
    let mut next_cp_byte: i32 = VCOL_CHECKPOINT_STRIDE;
    if fast_type && end_col >= VCOL_CHECKPOINT_STRIDE {
        cache_key = vcol_cache_key(win, pos.line, ctx.tabstop);
        if let Some(key) = cache_key {
            (start_byte, col, next_cp_byte) =
                VCOL_CACHE.with(|cell| cell.borrow_mut().prepare_for_col(key, end_col));
        }
    }

    // SAFETY: `win` is a live window, `text` is NUL-terminated for `pos.line`, and globals are live.
    unsafe {
        if fast_type {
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
                            ci.ptr,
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
                    step_ci.ptr,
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
                col = col.wrapping_add(step_size.width);
            }
            if !new_checkpoints.is_empty()
                && let Some(key) = cache_key
            {
                VCOL_CACHE.with(|cell| {
                    cell.borrow_mut().append_checkpoints(key, &new_checkpoints);
                });
            }
        } else {
            ci = crate::render::char_info(text);
            loop {
                char_size = regular_impl::<true>(ctx, ci.ptr, col, ci.chr.value, ci.chr.len);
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
                col = col.wrapping_add(char_size.width);
            }
        }
        if *ci.ptr == 0 && end_col < i32::MAX && end_col as isize > ci.ptr.offset_from(text) {
            pos.col = ci.ptr.offset_from(text) as i32;
        }
        if let Some(s) = start {
            *s = col.wrapping_add(char_size.head);
        }
        if let Some(e) = end {
            *e = col.wrapping_add(char_size.width).wrapping_sub(1);
        }
        if let Some(c) = cursor {
            let normal_mode = *state_ptr() & 1 != 0;
            let sel_exclusive = reovim_base::option_values::SELECTION.first_byte() == b'e';
            let cursor_offset =
                compute_cursor_off(ctx.left_width, ctx.right_width, on_nul, normal_mode);
            *c = compute_vcol_cursor(VcolCursorInput {
                col,
                char_width: char_size.width,
                char_head: char_size.head,
                ch_value: ci.chr.value,
                normal_mode,
                win_list: win.read(win::LIST) != 0,
                virtual_active: crate::input::state::reovim_virtual_active(win),
                visual_active: reovim_base::editor_globals::visual_active(),
                sel_exclusive,
                pos: *pos,
                visual: reovim_base::editor_globals::VISUAL.get(),
                cursor_offset,
            });
        }
    }
}
pub fn vvcol(
    win: LiveWindow<'_>,
    pos: &mut Position,
    start: Option<&mut i32>,
    cursor: Option<&mut i32>,
    end: Option<&mut i32>,
) {
    if !crate::input::state::reovim_virtual_active(win) {
        vcol(win, pos, start, cursor, end);
        return;
    }
    let mut col = 0;
    vcol(win, pos, Some(&mut col), None, None);
    let text = line(win, pos.line);
    let buf_ptr = win.read(win::BUFFER);
    // SAFETY: `win` is a live window, `text` is NUL-terminated for `pos.line`, and `pos` is valid.
    let char_cells = unsafe {
        if pos.col < crate::storage::memline::reovim_ml_get_length(buf_ptr, pos.line) {
            let p = text.add(pos.col as usize);
            let c = crate::utf8::reovim_utf_ptr2char(p);
            (c != 9 && self::retired::vim_isprintc(c)).then(|| cells(p))
        } else {
            None
        }
    };
    let (add, endadd) = compute_vvcol_offsets(pos.extra, char_cells);
    col = col.wrapping_add(add);
    if let Some(s) = start {
        *s = col;
    }
    if let Some(c) = cursor {
        *c = col;
    }
    if let Some(e) = end {
        *e = col.wrapping_add(endadd);
    }
}
pub fn fill(win: LiveWindow<'_>, n: i32) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live window; decoration and diff filler state are live.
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
pub fn nofill(win: LiveWindow<'_>, n: i32, limit: bool) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live window; decoration state is live on the main thread.
    let concealed =
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(w, n - 1, false) };
    if concealed {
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
fn compute_wrap_col_threshold(width: i32, width2: i32, limit_lines: Option<i32>) -> Option<usize> {
    limit_lines.and_then(|ml| {
        if ml <= 0 || width2 <= 0 {
            None
        } else {
            let threshold = i64::from(width) + i64::from(ml - 1) * i64::from(width2) + 1;
            Some(threshold.min(i64::from(i32::MAX)) as usize)
        }
    })
}

fn compute_wrapped_line_count(col: i64, width: i32, width2: i32) -> i32 {
    if col <= i64::from(width) {
        return 1;
    }
    let rem = col - i64::from(width);
    let lines = (rem + i64::from(width2 - 1)) / i64::from(width2) + 1;
    if lines > 0 && lines <= i64::from(i32::MAX) {
        lines as i32
    } else {
        i32::MAX
    }
}

#[inline(never)]
pub(crate) fn nofold_limited(win: LiveWindow<'_>, n: i32, limit_lines: Option<i32>) -> i32 {
    let text = line(win, n);
    let mut scratch = crate::input::empty_character_size_context();
    let fast_type = init(&mut scratch, win, n, text);
    let ctx = &mut scratch;
    let (off, off2) = crate::cursor::viewport::col_offsets(win);
    let (width, width2) = compute_wrap_widths(win.read(win::VIEW_WIDTH), off, off2);
    let buf_ptr = win.read(win::BUFFER);
    // SAFETY: `win` is a live window; `text` is NUL-terminated for buffer line `n`.
    let mut col = unsafe {
        if *text == 0 && ctx.virtual_row < 0 {
            return 1;
        }
        if width <= 0 {
            return 32000;
        }
        if fast_type {
            let line_len = crate::storage::memline::reovim_ml_get_length(buf_ptr, n) as usize;
            let max_col_opt = compute_wrap_col_threshold(width, width2, limit_lines);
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
                let total = linesize(ctx, true, skipped as i32, i32::MAX);
                ctx.line = text;
                i64::from(total)
            }
        } else {
            i64::from(linesize(ctx, false, 0, i32::MAX))
        }
    };
    if win_show_eol(win) {
        col += 1;
    }
    compute_wrapped_line_count(col, width, width2)
}
pub fn full(
    win: LiveWindow<'_>,
    mut n: i32,
    next: Option<&mut i32>,
    folded: Option<&mut bool>,
    cache: bool,
    limit: bool,
) -> i32 {
    let is_folded = has_fold(win, n, Some(&mut n), next, cache);
    if let Some(f) = folded {
        *f = is_folded;
    }
    let filler = if n == win.read(win::TOPLINE) {
        win.read(win::TOPFILL)
    } else {
        fill(win, n)
    };
    // SAFETY: `win` is a live window; decoration state is live on the main thread.
    let concealed = unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(win.as_ptr(), n - 1, false)
    };
    if concealed {
        return filler;
    }
    (if is_folded { 1 } else { nofill(win, n, limit) }) + filler
}

fn compute_vcol_span(
    from1: i32,
    to1: i32,
    from2: i32,
    to2: i32,
    exclusive_sel: bool,
) -> (i32, i32) {
    let left = from1.min(from2);
    let right = if to2 > to1 {
        if exclusive_sel && from2 > to1 {
            from2.wrapping_sub(1)
        } else {
            to2
        }
    } else {
        to1
    };
    (left, right)
}

fn compute_plines_col_rows(
    base_lines: i32,
    col: i32,
    view_width: i32,
    col_off: i32,
    get_col_off2: impl FnOnce() -> i32,
) -> i32 {
    let width = view_width - col_off;
    if width <= 0 {
        return 9999;
    }
    let mut lines = base_lines + 1;
    if col > width {
        lines += (col - width) / (width + get_col_off2()) + 1;
    }
    lines
}

fn text_height_start_offset(start_col: i64, width1: i64, width2: i64) -> i64 {
    if start_col < width1 || width2 <= 0 {
        0
    } else {
        1 + (start_col - width1) / width2
    }
}

fn text_height_end_offset(last_col: i64, width1: i64, width2: i64) -> i64 {
    if last_col == 0 {
        0
    } else if last_col <= width1 || width2 <= 0 {
        1
    } else {
        1 + (last_col - width1 + width2 - 1) / width2
    }
}

fn text_height_clamp_overflow(last_col: i64, overflow: i64, width1: i64, width2: i64) -> i64 {
    if overflow > 0 && width2 > 0 && last_col > width2 {
        last_col - ((last_col - width1) % width2 + (overflow - 1) * width2)
    } else {
        last_col
    }
}

/// Width of the character `ch` at `p` of a line of buffer `b` that does not wrap.
///
/// # Safety
/// `p` points at a character of a NUL-terminated text.
pub(crate) unsafe fn charsize_nowrap(
    b: LiveBuffer<'_>,
    p: *const u8,
    use_tab: bool,
    col: i32,
    ch: i32,
) -> i32 {
    if ch == 9 && use_tab {
        tab(b, col)
    } else if ch < 0 {
        4
    } else {
        // SAFETY: the caller gives a character of a NUL-terminated text.
        unsafe { cells(p) }
    }
}
/// Column after `text`, which starts at column `col` of the current window.
///
/// # Safety
/// `text` is NUL-terminated.
unsafe fn linetabsize_col(col: i32, text: *mut u8) -> i32 {
    tabsize(super::curwin(), 0, text, col)
}
/// Virtual column of `pos` in the current window with 'list' off. A position past the end of its
/// line moves back to the end.
pub(crate) fn getvcol_nolist(pos: &mut Position) -> i32 {
    let win = super::curwin();
    let save = win.read(win::LIST);
    super::win_write(win, win::LIST, 0);
    let mut column = 0;
    if pos.extra != 0 {
        vvcol(win, pos, None, Some(&mut column), None);
    } else {
        vcol(win, pos, None, Some(&mut column), None);
    }
    super::win_write(win, win::LIST, save);
    column
}
/// The leftmost and the rightmost virtual column of the text from `p1` to `p2`.
pub fn vcols(win: LiveWindow<'_>, p1: &mut Position, p2: &mut Position) -> (i32, i32) {
    let (first, second) = if compare_position(*p1, *p2) == Ordering::Less {
        (p1, p2)
    } else {
        (p2, p1)
    };
    let (mut from1, mut from2, mut to1, mut to2) = (0, 0, 0, 0);
    vvcol(win, first, Some(&mut from1), None, Some(&mut to1));
    vvcol(win, second, Some(&mut from2), None, Some(&mut to2));
    let exclusive_sel = reovim_base::option_values::SELECTION.first_byte() == b'e';
    compute_vcol_span(from1, to1, from2, to2, exclusive_sel)
}
/// Whether a line of `win` can have filler lines above it.
pub fn may_fill(win: LiveWindow<'_>) -> bool {
    (win.read(win::DIFF) != 0 && self::retired::diffopt_filler())
        || win_buffer(win).read(buf::MARKTREE_META_ROOT)[1] != 0
}
/// Screen lines of line `n` with the filler lines above it.
pub fn plines_win(win: LiveWindow<'_>, n: i32, limit: bool) -> i32 {
    nofill(win, n, limit) + fill(win, n)
}
/// Screen lines from line `first` to line `last`, at most `maximum`.
pub fn plines_range(win: LiveWindow<'_>, first: i32, last: i32, maximum: i32) -> i32 {
    let mut first = first;
    let mut count = 0;
    while first <= last && count < maximum {
        let mut next = first;
        count += full(win, first, Some(&mut next), None, false, false);
        first = next + 1;
    }
    if first == super::buf_line_count(win_buffer(win)) + 1 {
        count += fill(win, first);
    }
    count.min(maximum)
}
/// Lines from `first` to `last` with the filler lines among them, folds not looked at.
pub(crate) fn plines_range_fill(win: LiveWindow<'_>, first: i32, last: i32) -> i32 {
    // SAFETY: `win` is a live window; the null out-pointers ask for the count only.
    let virtual_lines = unsafe {
        reovim_display::decoration::reovim_decor_virt_lines(
            win.as_ptr(),
            first - 1,
            last,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
        )
    };
    let mut count = last - first + 1 + virtual_lines;
    if self::retired::diffopt_filler() {
        count += self::retired::diff_fill_between(win, first, last);
    }
    count.max(0)
}
/// Screen lines of line `n` up to the character at byte `column`.
pub fn plines_col(win: LiveWindow<'_>, n: i32, column: isize) -> i32 {
    // SAFETY: `win` is a live window and `text` its NUL-terminated line `n`; `ci` stays in it.
    unsafe {
        let mut column = column;
        let lines = fill(win, n);
        let view_width = win.read(win::VIEW_WIDTH);
        if win.read(win::WRAP) == 0 || view_width == 0 {
            return lines + 1;
        }
        let text = line(win, n);
        let mut scratch = crate::input::empty_character_size_context();
        let fast_type = init(&mut scratch, win, n, text);
        let ctx = &mut scratch;
        let mut col = 0;
        let mut ci = if fast_type && column > 0 {
            let line_len =
                crate::storage::memline::reovim_ml_get_length(win.read(win::BUFFER), n) as usize;
            let max_scan = (column as usize).min(line_len);
            let skipped = crate::render::scan_printable_ascii_swar::<false>(text, max_scan);
            column -= skipped as isize;
            col = skipped as i32;
            crate::render::char_info(text.add(skipped))
        } else {
            crate::render::char_info(text)
        };
        while *ci.ptr != 0 {
            column -= 1;
            if column < 0 {
                break;
            }
            col = col.wrapping_add(size(ctx, fast_type, ci.ptr, col, ci.chr.value).width);
            ci = next(ci);
        }
        if ci.chr.value == 9 && *state_ptr() & 1 != 0 && ctx.tabstop {
            let width = size(ctx, fast_type, ci.ptr, col, ci.chr.value).width;
            col = col.wrapping_add(width).wrapping_sub(1);
        }
        compute_plines_col_rows(
            lines,
            col,
            view_width,
            crate::cursor::viewport::col_off(win),
            || crate::cursor::viewport::col_off2(win),
        )
    }
}
/// What `text_height` measured, and where it stopped.
pub struct TextHeight {
    pub height: i64,
    pub last_line: i32,
    pub last_col: i64,
    pub fill: i64,
}
/// Screen lines of the text from `start` to `last_line`, up to `maximum`.
pub fn text_height(
    win: LiveWindow<'_>,
    start: i32,
    start_col: i64,
    last_line: i32,
    end_col: i64,
    maximum: i64,
) -> TextHeight {
    let raw_width = win.read(win::VIEW_WIDTH) - crate::cursor::viewport::col_off(win);
    let width1 = i64::from(raw_width.max(0));
    let width2 = i64::from((raw_width + crate::cursor::viewport::col_off2(win)).max(0));
    let (mut total_fill, mut current_height, mut total_height) = (0i64, 0i64, 0i64);
    let mut n = start;
    let mut current = n;
    let mut folded = false;
    if start_col >= 0 {
        let mut next = n;
        folded = has_fold(win, n, Some(&mut n), Some(&mut next), true);
        current_height = i64::from(nofill(win, n, false));
        total_height += current_height;
        total_height -= text_height_start_offset(start_col, width1, width2).min(current_height);
        n = next + 1;
    }
    while n <= last_line && total_height + total_fill < maximum {
        let mut next = n;
        folded = has_fold(win, n, Some(&mut n), Some(&mut next), true);
        total_fill += i64::from(fill(win, n));
        current_height = i64::from(nofill(win, n, false));
        total_height += current_height;
        current = n;
        n = next + 1;
    }
    let mut last_col = end_col;
    let use_col = last_col >= 0 && n > last_line;
    if use_col {
        total_height -= current_height;
        total_height += text_height_end_offset(last_col, width1, width2).min(current_height);
    }
    if folded {
        last_col = 0;
    } else {
        last_col =
            (if use_col { last_col } else { i64::MAX }).min(i64::from(tabsize_eol(win, current)));
    }
    let overflow = total_height + total_fill - maximum;
    last_col = text_height_clamp_overflow(last_col, overflow, width1, width2);
    TextHeight {
        height: total_fill + total_height,
        last_line: current,
        last_col,
        fill: total_fill,
    }
}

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

    #[test]
    fn breakindent_wrap_adjust_and_linebreak_max() {
        let mut indent_calls = 0;
        let res = super::compute_breakindent_wrap_adjust(
            super::BreakindentWrapInput {
                vcol: 15,
                size: 10,
                mb_added: 0,
                view_width: 20,
                col_off: 2,
                col_off2: 0,
                max_head: 0,
            },
            || {
                indent_calls += 1;
                4
            },
            0,
        );
        assert_eq!(indent_calls, 1);
        assert_eq!((res.width, res.head), (14, 4));

        let neg_max = super::compute_breakindent_wrap_adjust(
            super::BreakindentWrapInput {
                vcol: 18,
                size: 8,
                mb_added: 1,
                view_width: 20,
                col_off: 2,
                col_off2: 0,
                max_head: -1,
            },
            || 3,
            2,
        );
        assert_eq!((neg_max.width, neg_max.head), (11, 4));

        assert_eq!(super::compute_linebreak_max(80, 4, 10, 0, || 0), 76);
        assert_eq!(super::compute_linebreak_max(80, 4, 78, 2, || 4), 154);
    }

    #[test]
    fn columns_wrap_around_without_text_columns() {
        // Three cells, all of them the number column: each character adds the column times the
        // indent, and the column passes i32::MAX after some twenty characters.
        let mut vcol = 0i32;
        let mut wrapped = false;
        for _ in 0..200 {
            for max_head in [-1, 0, i32::MAX] {
                let size = super::compute_breakindent_wrap_adjust(
                    super::BreakindentWrapInput {
                        vcol,
                        size: 1,
                        mb_added: 0,
                        view_width: 3,
                        col_off: 3,
                        col_off2: 0,
                        max_head,
                    },
                    || 2,
                    1,
                );
                super::compute_linebreak_max(3, 3, vcol, size.width.wrapping_sub(1), || 0);
                if max_head == -1 {
                    let next = vcol.wrapping_add(size.width);
                    wrapped |= next < vcol;
                    vcol = next;
                }
            }
        }
        assert!(wrapped);
    }

    #[test]
    fn vcol_cache_and_cursor_helpers() {
        let key1 = super::VcolCacheKey {
            win: 1,
            buf: 1,
            changedtick: 1,
            flush_count: 0,
            memline_gen: 1,
            lnum: 1,
            line_len: 1000,
            tabstop: true,
            ts: 8,
            list: 0,
            wrap: false,
            width1: 0,
            width2: 0,
            display_width: crate::unicode::DisplayWidthKey {
                emoji: true,
                ambiguous: false,
                arabic_shaping: false,
                uhex: false,
                chartab_gen: 0,
                cellwidths_gen: 0,
            },
        };
        let mut cache = super::VcolCache {
            key: None,
            checkpoints: Vec::new(),
        };
        assert_eq!(cache.prepare_for_col(key1, 300), (0, 0, 256));
        cache.append_checkpoints(key1, &[(256, 260), (512, 520)]);
        assert_eq!(cache.prepare_for_col(key1, 400), (256, 260, 768));

        let p1 = super::Position {
            line: 2,
            col: 5,
            extra: 0,
        };
        let p2 = super::Position {
            line: 2,
            col: 5,
            extra: 1,
        };
        assert_eq!(super::compare_position(p1, p2), core::cmp::Ordering::Less);
        assert_eq!(
            super::compute_vcol_cursor(super::VcolCursorInput {
                col: 8,
                char_width: 8,
                char_head: 0,
                ch_value: 9,
                normal_mode: true,
                win_list: false,
                virtual_active: false,
                visual_active: false,
                sel_exclusive: false,
                pos: p1,
                visual: p2,
                cursor_offset: 0,
            }),
            15
        );
        assert_eq!(super::compute_vvcol_offsets(1, Some(4)), (0, 3));
        assert_eq!(super::compute_vvcol_offsets(5, Some(4)), (5, 0));
        assert_eq!(super::compute_vvcol_offsets(2, None), (2, 0));
    }

    #[test]
    fn wrap_threshold_line_count_vcol_span_and_text_height() {
        assert_eq!(
            super::compute_wrap_col_threshold(76, 80, Some(3)),
            Some(237)
        );
        assert_eq!(super::compute_wrap_col_threshold(76, 80, Some(0)), None);
        assert_eq!(super::compute_wrapped_line_count(76, 76, 80), 1);
        assert_eq!(super::compute_wrapped_line_count(77, 76, 80), 2);
        assert_eq!(super::compute_wrapped_line_count(157, 76, 80), 3);

        assert_eq!(super::compute_vcol_span(2, 5, 8, 12, true), (2, 7));
        assert_eq!(super::compute_vcol_span(2, 5, 8, 12, false), (2, 12));
        assert_eq!(super::compute_vcol_span(2, 10, 4, 8, false), (2, 10));

        assert_eq!(super::compute_plines_col_rows(2, 5, 0, 0, || 0), 9999);
        assert_eq!(super::compute_plines_col_rows(1, 25, 20, 2, || 2), 3);

        assert_eq!(super::text_height_start_offset(10, 20, 20), 0);
        assert_eq!(super::text_height_start_offset(25, 20, 20), 1);
        assert_eq!(super::text_height_end_offset(0, 20, 20), 0);
        assert_eq!(super::text_height_end_offset(20, 20, 20), 1);
        assert_eq!(super::text_height_end_offset(21, 20, 20), 2);
        assert_eq!(super::text_height_clamp_overflow(45, 1, 20, 20), 40);
    }
}
