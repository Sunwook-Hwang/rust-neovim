//! Cursor bounds, visual-column movement, and horizontal scrolling.
pub mod mouse;
pub mod plines;
pub mod retired;
pub mod shape;
pub mod shape_retired;
pub mod upcall_exports;
pub mod viewport;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct CharSize {
    pub width: i32,
    pub head: i32,
}
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub const BUF_LINES: usize = 8;
/// `offsetof(win_T, w_set_curswant)`
pub(crate) const WIN_SET_CURSWANT: usize = 152;
#[inline]
fn current_win() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
#[inline]
fn current_buf() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline]
fn state_ptr() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn restart_ptr() -> *const i32 {
    crate::startup::globals_retired::restart_edit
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
const MAXCOL: i32 = 0x7fffffff;
const W_CURSOR: usize = 136;
const W_BUFFER: usize = 8;
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and stack character-size context satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol($($arg:$ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
}
pub(crate) unsafe fn field<T>(p: *const c_void, offset: usize) -> *mut T {
    // SAFETY: Caller supplies a valid struct pointer and known field byte offset.
    unsafe { p.cast::<u8>().add(offset).cast_mut().cast() }
}
pub(crate) unsafe fn load<T: Copy>(p: *const c_void, offset: usize) -> T {
    // SAFETY: Caller supplies a valid struct pointer and known aligned field byte offset.
    unsafe { ptr::read(field(p, offset)) }
}
unsafe fn cursor(w: *mut c_void) -> *mut Position {
    unsafe { field(w, W_CURSOR) }
}
unsafe fn one_more(w: *mut c_void, wcol: i32, flags: u32) -> bool {
    unsafe {
        let _ = w;
        *state_ptr() & (0x10 | 0x80) != 0
            || *restart_ptr() != 0
            || *visual_active_ptr() && **selection_ptr() != b'o'
            || flags & 8 != 0 && wcol < MAXCOL
    }
}
unsafe fn coladvance2(
    w: *mut c_void,
    pos: *mut Position,
    addspaces: bool,
    finetune: bool,
    wcol_arg: i32,
    context: *mut c_void,
) -> i32 {
    unsafe {
        let mut wcol = wcol_arg;
        let mut col = 0i32;
        let mut head = 0;
        let more = one_more(w, wcol, crate::cursor::retired::get_ve_flags(w));
        let b: *mut c_void = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let line = crate::storage::memline::reovim_ml_get_buf(b, (*pos).line);
        let linelen = crate::storage::memline::reovim_ml_get_length(b, (*pos).line);
        let mut idx;
        if wcol == MAXCOL {
            idx = linelen - 1 + i32::from(more);
            col = wcol;
            if (addspaces || finetune) && !*visual_active_ptr() {
                let want = plines::reovim_linetabsize(w, (*pos).line) + i32::from(more);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CURSWANT) =
                    if want > 0 { want - 1 } else { want };
            }
        } else {
            let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - viewport::reovim_win_col_off(w);
            let mut csize = 0;
            if finetune
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::WRAP)
                    != 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    != 0
                && wcol >= width
                && width > 0
            {
                csize = plines::reovim_linetabsize_eol(w, (*pos).line);
                if csize > 0 {
                    csize -= 1;
                }
                if wcol / width > csize / width && (*state_ptr() & 0x10 == 0 || wcol > csize + 1) {
                    wcol = (csize / width + 1) * width - 1;
                }
            }
            let typ = plines::init(context.cast(), w, (*pos).line, line);
            let mut ci = crate::render::char_info(line);
            while col <= wcol && *ci.ptr != 0 {
                let size = plines::size_decoded(context.cast(), typ, ci, col);
                csize = size.width;
                head = size.head;
                col += size.width;
                let next = ci.ptr.add(ci.chr.len as usize);
                ci = if *next < 0x80 {
                    crate::render::char_info(next)
                } else {
                    crate::render::reovim_utfc_next_direct(
                        ci,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        crate::value::mbyte::arabic_shaping(),
                    )
                };
            }
            idx = ci.ptr.offset_from(line) as i32;
            if col > wcol || (!crate::foundations::state_retired::entry_virtual_active(w) && !more)
            {
                idx -= 1;
                csize -= head;
                col -= csize;
            }
            if crate::foundations::state_retired::entry_virtual_active(w)
                && addspaces
                && wcol >= 0
                && ((col != wcol && col != wcol + 1) || csize > 1)
            {
                if *line.add(idx as usize) == 0 {
                    let correct = wcol - col;
                    let size = (idx as usize) + (correct as usize);
                    let newline = crate::allocation::xcalloc(size + 1, 1).cast::<u8>();
                    ptr::copy_nonoverlapping(line, newline, idx as usize);
                    ptr::write_bytes(newline.add(idx as usize), b' ', correct as usize);
                    crate::storage::memline::native::ml_replace((*pos).line, newline, false);
                    crate::storage::change::retired::inserted_bytes((*pos).line, idx, 0, correct);
                    idx += correct;
                    col = wcol;
                } else {
                    let correct = wcol - col - csize + 1;
                    if -correct > csize {
                        return 0;
                    }
                    let size = (linelen - 1) as usize + csize as usize;
                    let newline = crate::allocation::xcalloc(size + 1, 1).cast::<u8>();
                    ptr::copy_nonoverlapping(line, newline, idx as usize);
                    ptr::write_bytes(newline.add(idx as usize), b' ', csize as usize);
                    ptr::copy_nonoverlapping(
                        line.add(idx as usize + 1),
                        newline.add((idx + csize) as usize),
                        (linelen - idx - 1) as usize,
                    );
                    crate::storage::memline::native::ml_replace((*pos).line, newline, false);
                    crate::storage::change::retired::inserted_bytes((*pos).line, idx, 1, csize);
                    idx += csize - 1 + correct;
                    col += correct;
                }
            }
        }
        (*pos).col = idx.max(0);
        (*pos).extra = 0;
        if finetune {
            if wcol == MAXCOL {
                if !more {
                    let (mut s, mut e) = (0, 0);
                    plines::vcol(w, pos, &mut s, ptr::null_mut(), &mut e);
                    (*pos).extra = e - s;
                }
            } else {
                let diff = wcol - col;
                if diff > 0
                    && diff
                        < MAXCOL
                            - 2 * reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                {
                    (*pos).extra = diff;
                }
                col += diff;
            }
        }
        crate::value::marks::retired::entry_mark_mb_adjustpos(b, pos);
        i32::from(wcol >= 0 && col >= wcol)
    }
}
export!(reovim_coladvance2,coladvance2,(w:*mut c_void,pos:*mut Position,addspaces:bool,finetune:bool,wcol_arg:i32,context:*mut c_void) -> i32);
unsafe fn coladvance_force(wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let w = *current_win();
        let rc = coladvance2(w, cursor(w), true, false, wcol, context);
        if wcol == MAXCOL {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID) &= !4;
        } else {
            viewport::reovim_set_valid_virtcol(w, wcol);
        }
        rc
    }
}
export!(reovim_coladvance_force,coladvance_force,(wcol:i32,context:*mut c_void) -> i32);
unsafe fn coladvance(w: *mut c_void, wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let p = cursor(w);
        let rc = coladvance2(
            w,
            p,
            false,
            crate::foundations::state_retired::entry_virtual_active(w),
            wcol,
            context,
        );
        if wcol == MAXCOL || rc == 0 {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID) &= !4;
        } else if *crate::storage::memline::reovim_ml_get_buf(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            (*p).line,
        )
        .add((*p).col as usize)
            != b'\t'
        {
            viewport::reovim_set_valid_virtcol(*current_win(), wcol);
        }
        rc
    }
}
export!(reovim_coladvance,coladvance,(w:*mut c_void,wcol:i32,context:*mut c_void) -> i32);
unsafe fn get_cursor_rel_lnum(w: *mut c_void, line: i32) -> i32 {
    unsafe {
        let cur = (*cursor(w)).line;
        if line == cur || !crate::cursor::retired::any_fold(w) {
            return line - cur;
        }
        let (mut from, to) = (line.min(cur), line.max(cur));
        let mut result = 0;
        while from < to {
            crate::fold::retired::entry_hasFolding(w, from, ptr::null_mut(), &mut from);
            from += 1;
            result += 1;
        }
        if from > to {
            result -= 1;
        }
        if line < cur { -result } else { result }
    }
}
export!(reovim_get_cursor_rel_lnum,get_cursor_rel_lnum,(w:*mut c_void,line:i32) -> i32);
unsafe fn check_cursor_lnum(w: *mut c_void) {
    unsafe {
        let p = cursor(w);
        let count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(load(w, W_BUFFER))
            .read(reovim_state::typed_refs::buf::LINES);
        if (*p).line > count
            && !crate::fold::retired::entry_hasFolding(
                w,
                count,
                &raw mut (*p).line,
                ptr::null_mut(),
            )
        {
            (*p).line = count;
        }
        if (*p).line <= 0 {
            (*p).line = 1;
        }
    }
}
export!(reovim_check_cursor_lnum,check_cursor_lnum,(w:*mut c_void) -> ());
unsafe fn check_cursor_col(w: *mut c_void) {
    unsafe {
        let p = cursor(w);
        let oldcol = (*p).col;
        let oldadd = (*p).col.wrapping_add((*p).extra);
        let flags = crate::cursor::retired::get_ve_flags(w);
        let b: *mut c_void = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let len = crate::storage::memline::reovim_ml_get_length(b, (*p).line);
        if len == 0 {
            (*p).col = 0;
        } else if (*p).col >= len {
            if one_more(w, 0, flags) || crate::foundations::state_retired::entry_virtual_active(w) {
                (*p).col = len;
            } else {
                (*p).col = len - 1;
                crate::value::marks::retired::entry_mark_mb_adjustpos(b, p);
            }
        } else if (*p).col < 0 {
            (*p).col = 0;
        }
        if oldcol == MAXCOL {
            (*p).extra = 0;
        } else if flags == 4 {
            if oldadd > (*p).col {
                (*p).extra = oldadd - (*p).col;
                if (*p).col + 1 < len {
                    let (mut s, mut e) = (0, 0);
                    plines::vcol(w, p, &mut s, ptr::null_mut(), &mut e);
                    (*p).extra = (*p).extra.min(e - s);
                }
            } else {
                (*p).extra = 0;
            }
        }
    }
}
export!(reovim_check_cursor_col,check_cursor_col,(w:*mut c_void) -> ());
unsafe fn check_visual_pos() {
    unsafe {
        let p = visual_ptr();
        let count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current_buf())
            .read(reovim_state::typed_refs::buf::LINES);
        if (*p).line > count {
            (*p).line = count;
            (*p).col = 0;
            (*p).extra = 0;
        } else {
            let len = crate::storage::memline::reovim_ml_get_length(*current_buf(), (*p).line);
            if (*p).col > len {
                (*p).col = len;
                (*p).extra = 0;
            }
        }
    }
}
export!(reovim_check_visual_pos,check_visual_pos,() -> ());
unsafe fn set_leftcol(left: i32, context: *mut c_void) -> bool {
    unsafe {
        let w = *current_win();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::LEFTCOL)
            == left
        {
            return false;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LEFTCOL) = left;
        viewport::reovim_changed_cline_bef_curs(w);
        let last = i64::from(
            left + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - viewport::reovim_win_col_off(w)
                - 1,
        );
        viewport::reovim_validate_virtcol(w);
        let mut moved = false;
        let siso = self::retired::get_sidescrolloff_value(w);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
            > (last - siso) as i32
        {
            moved = true;
            coladvance(w, (last - siso) as i32, context);
        } else if i64::from(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
        ) < i64::from(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL),
        ) + siso
        {
            moved = true;
            coladvance(
                w,
                (i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::LEFTCOL),
                ) + siso) as i32,
                context,
            );
        }
        let (mut start, mut end) = (0, 0);
        plines::vvcol(w, cursor(w), &mut start, ptr::null_mut(), &mut end);
        if end > last as i32 {
            moved = true;
            coladvance(w, start - 1, context);
        } else if start
            < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL)
        {
            moved = true;
            if coladvance(w, end + 1, context) == 0 {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LEFTCOL) = start;
                viewport::reovim_changed_cline_bef_curs(w);
            }
        }
        if moved {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
        }
        crate::cursor::retired::redraw(w);
        moved
    }
}
export!(reovim_set_leftcol,set_leftcol,(left:i32,context:*mut c_void) -> bool);
unsafe fn char_before_cursor() -> i32 {
    unsafe {
        let p = cursor(*current_win());
        if (*p).col == 0 {
            return -1;
        }
        let s = crate::storage::memline::reovim_ml_get_buf(*current_buf(), (*p).line);
        let text = s.add((*p).col as usize);
        let len = crate::value::mbyte::reovim_utf_head_off(s, text.sub(1)) + 1;
        crate::utf8::reovim_utf_ptr2char(text.sub(len as usize))
    }
}
export!(reovim_char_before_cursor,char_before_cursor,() -> i32);

unsafe fn get_cursor_line_ptr() -> *mut u8 {
    unsafe {
        crate::storage::memline::reovim_ml_get_buf(*current_buf(), (*cursor(*current_win())).line)
    }
}
unsafe fn get_cursor_pos_ptr() -> *mut u8 {
    unsafe { get_cursor_line_ptr().add((*cursor(*current_win())).col as usize) }
}
unsafe fn get_cursor_line_len() -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_get_length(
            *current_buf(),
            (*cursor(*current_win())).line,
        )
    }
}
unsafe fn get_cursor_pos_len() -> i32 {
    unsafe { get_cursor_line_len() - (*cursor(*current_win())).col }
}
unsafe fn gchar_cursor() -> i32 {
    unsafe { crate::utf8::reovim_utf_ptr2char(get_cursor_pos_ptr()) }
}
unsafe fn pchar_cursor(character: u8) {
    unsafe {
        let position = cursor(*current_win());
        let text = crate::storage::memline::reovim_ml_get_mut(*current_buf(), (*position).line);
        *text.add((*position).col as usize) = character;
    }
}
unsafe fn inc_cursor() -> i32 {
    unsafe { crate::storage::memline::reovim_ml_increment(cursor(*current_win())) }
}
unsafe fn dec_cursor() -> i32 {
    unsafe { crate::storage::memline::reovim_ml_decrement(cursor(*current_win())) }
}
unsafe fn check_cursor(window: *mut c_void) {
    unsafe {
        check_cursor_lnum(window);
        check_cursor_col(window);
    }
}
unsafe fn check_pos(buffer: *mut c_void, position: *mut Position) {
    unsafe {
        (*position).line = (*position).line.min(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::LINES),
        );
        if (*position).col > 0 {
            (*position).col = (*position)
                .col
                .min(crate::storage::memline::reovim_ml_get_length(
                    buffer,
                    (*position).line,
                ));
        }
    }
}
unsafe fn adjust_cursor_col() {
    unsafe {
        if (*cursor(*current_win())).col > 0
            && (!*visual_active_ptr() || **selection_ptr() == b'o')
            && gchar_cursor() == 0
        {
            (*cursor(*current_win())).col -= 1;
        }
    }
}
unsafe fn getviscol() -> i32 {
    unsafe {
        let mut column = 0;
        plines::vvcol(
            *current_win(),
            cursor(*current_win()),
            &mut column,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        column
    }
}
unsafe fn getviscol2(column: i32, extra: i32) -> i32 {
    unsafe {
        let mut position = Position {
            line: (*cursor(*current_win())).line,
            col: column,
            extra,
        };
        let mut result = 0;
        plines::vvcol(
            *current_win(),
            &mut position,
            &mut result,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        result
    }
}
unsafe fn getvpos(
    window: *mut c_void,
    position: *mut Position,
    column: i32,
    context: *mut c_void,
) -> i32 {
    unsafe {
        coladvance2(
            window,
            position,
            false,
            crate::foundations::state_retired::entry_virtual_active(window),
            column,
            context,
        )
    }
}
export!(reovim_get_cursor_line_ptr,get_cursor_line_ptr,()->*mut u8);
export!(reovim_get_cursor_pos_ptr,get_cursor_pos_ptr,()->*mut u8);
export!(reovim_get_cursor_line_len,get_cursor_line_len,()->i32);
export!(reovim_get_cursor_pos_len,get_cursor_pos_len,()->i32);
export!(reovim_gchar_cursor,gchar_cursor,()->i32);
export!(reovim_pchar_cursor,pchar_cursor,(character:u8)->());
export!(reovim_inc_cursor,inc_cursor,()->i32);
export!(reovim_dec_cursor,dec_cursor,()->i32);
export!(reovim_check_cursor,check_cursor,(window:*mut c_void)->());
export!(reovim_check_pos,check_pos,(buffer:*mut c_void,position:*mut Position)->());
export!(reovim_adjust_cursor_col,adjust_cursor_col,()->());
export!(reovim_getviscol,getviscol,()->i32);
export!(reovim_getviscol2,getviscol2,(column:i32,extra:i32)->i32);
export!(reovim_getvpos,getvpos,(window:*mut c_void,position:*mut Position,column:i32,context:*mut c_void)->i32);

pub unsafe fn init_size(
    context: *mut c_void,
    window: *mut c_void,
    line: i32,
    text: *mut u8,
) -> bool {
    unsafe { plines::init(context.cast(), window, line, text) }
}
pub unsafe fn char_size(
    fast: bool,
    column: i32,
    text: *mut u8,
    character: i32,
    context: *mut c_void,
) -> CharSize {
    unsafe { plines::size(context.cast(), fast, text, column, character) }
}
