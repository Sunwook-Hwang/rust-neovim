//! Cursor bounds, visual-column movement, and horizontal scrolling.
pub mod mouse;
pub mod plines;
pub mod retired;
pub(crate) mod upcall_exports;
pub(crate) mod hosts {
    #[inline(always)]
    pub(crate) fn cursor() -> *const super::CursorHost {
        &raw const super::retired::reovim_cursor_host
    }
    #[inline(always)]
    pub(crate) fn cursor_shape() -> *const super::shape::Host {
        &raw const super::shape_retired::reovim_cursor_shape_host
    }
    #[inline(always)]
    pub(crate) fn plines() -> *const super::plines::Host {
        &raw const super::plines::retired::reovim_plines_host
    }
    #[inline(always)]
    pub(crate) fn scroll() -> *const super::viewport::scroll::ScrollHost {
        &raw const super::viewport::retired::reovim_scroll_host
    }
    #[inline(always)]
    pub(crate) unsafe fn mouse() -> *const super::mouse::Host {
        &raw const super::mouse::retired::reovim_mouse_host
    }
    #[inline(always)]
    pub(crate) unsafe fn mouse_control() -> *const super::mouse::control::Host {
        &raw const super::mouse::retired::reovim_mouse_control_host
    }
    #[inline(always)]
    pub(crate) unsafe fn viewport() -> *const super::viewport::Host {
        &raw const super::viewport::retired::reovim_viewport_host
    }
}
pub mod shape;
pub(crate) mod shape_retired;
pub mod viewport;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct CharSize {
    pub(crate) width: i32,
    pub(crate) head: i32,
}
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub const BUF_LINES: usize = 8;
/// `offsetof(win_T, w_virtcol)`
pub(crate) const WIN_VIRTCOL: usize = 596;
/// `offsetof(win_T, w_set_curswant)`
pub(crate) const WIN_SET_CURSWANT: usize = 152;
#[repr(C)]
pub struct CursorHost(pub u8);
#[inline]
fn values_host() -> *const crate::value::ValueHost {
    (&raw const crate::value::typval_retired::reovim_value_host).cast()
}
#[inline]
fn memline_host() -> *const crate::storage::memline::Host {
    (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST).cast()
}
#[inline]
fn plines_host() -> *const plines::Host {
    &raw const plines::retired::reovim_plines_host
}
#[inline]
fn mbyte_host() -> *const crate::value::mbyte::MbyteHost {
    (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
}
#[inline]
fn viewport_host() -> *const viewport::Host {
    &raw const viewport::retired::reovim_viewport_host
}
#[inline]
fn current_win() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline]
fn current_buf() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
#[inline]
fn state_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::State).cast()
}
#[inline]
fn restart_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::restart_edit).cast()
}
#[inline]
fn visual_active_ptr() -> *const bool {
    (&raw const crate::startup::globals_retired::VIsual_active).cast()
}
#[inline]
fn selection_ptr() -> *const *mut u8 {
    (&raw const crate::startup::globals_retired::p_sel).cast()
}
#[inline]
fn visual_ptr() -> *mut Position {
    (&raw mut crate::startup::globals_retired::VIsual).cast()
}
const MAXCOL: i32 = 0x7fffffff;
const W_CURSOR: usize = 136;
const W_BUFFER: usize = 8;
const W_VALID: usize = 540;
const W_CURSWANT: usize = 148;
const W_VIEW_WIDTH: usize = 504;
const W_P_WRAP: usize = 1108;
const W_LEFTCOL: usize = 384;
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and stack character-size context satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const CursorHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}
unsafe fn cursor(_h: &CursorHost, w: *mut c_void) -> *mut Position {
    unsafe { field(w, W_CURSOR) }
}
unsafe fn one_more(_h: &CursorHost, w: *mut c_void, wcol: i32, flags: u32) -> bool {
    unsafe {
        let _ = w;
        *state_ptr() & (0x10 | 0x80) != 0
            || *restart_ptr() != 0
            || *visual_active_ptr() && **selection_ptr() != b'o'
            || flags & 8 != 0 && wcol < MAXCOL
    }
}
unsafe fn coladvance2(
    h: &CursorHost,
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
        let more = one_more(h, w, wcol, crate::cursor::retired::get_ve_flags(w));
        let b: *mut c_void = load(w, W_BUFFER);
        let line = crate::storage::memline::reovim_ml_get_buf(b, (*pos).line, memline_host());
        let linelen = crate::storage::memline::reovim_ml_get_length(b, (*pos).line, memline_host());
        let mut idx;
        if wcol == MAXCOL {
            idx = linelen - 1 + i32::from(more);
            col = wcol;
            if (addspaces || finetune) && !*visual_active_ptr() {
                let want =
                    plines::reovim_linetabsize(w, (*pos).line, plines_host()) + i32::from(more);
                *field::<i32>(w, W_CURSWANT) = if want > 0 { want - 1 } else { want };
            }
        } else {
            let width =
                load::<i32>(w, W_VIEW_WIDTH) - viewport::reovim_win_col_off(w, viewport_host());
            let mut csize = 0;
            if finetune
                && load::<i32>(w, W_P_WRAP) != 0
                && load::<i32>(w, W_VIEW_WIDTH) != 0
                && wcol >= width
                && width > 0
            {
                csize = plines::reovim_linetabsize_eol(w, (*pos).line, plines_host());
                if csize > 0 {
                    csize -= 1;
                }
                if wcol / width > csize / width && (*state_ptr() & 0x10 == 0 || wcol > csize + 1) {
                    wcol = (csize / width + 1) * width - 1;
                }
            }
            let typ = plines::init(&*plines_host(), context.cast(), w, (*pos).line, line);
            let mut ci = crate::render::char_info(line);
            while col <= wcol && *ci.ptr != 0 {
                let size = plines::size_decoded(&*plines_host(), context.cast(), typ, ci, col);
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
                        crate::value::mbyte::MbyteHost::arabic_shaping(),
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
                let _values = &*values_host();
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
                    plines::vcol(&*plines_host(), w, pos, &mut s, ptr::null_mut(), &mut e);
                    (*pos).extra = e - s;
                }
            } else {
                let diff = wcol - col;
                if diff > 0 && diff < MAXCOL - 2 * load::<i32>(w, W_VIEW_WIDTH) {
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
unsafe fn coladvance_force(h: &CursorHost, wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let w = *current_win();
        let rc = coladvance2(h, w, cursor(h, w), true, false, wcol, context);
        if wcol == MAXCOL {
            *field::<i32>(w, W_VALID) &= !4;
        } else {
            viewport::reovim_set_valid_virtcol(w, wcol, viewport_host());
        }
        rc
    }
}
export!(reovim_coladvance_force,coladvance_force,(wcol:i32,context:*mut c_void) -> i32);
unsafe fn coladvance(h: &CursorHost, w: *mut c_void, wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let p = cursor(h, w);
        let rc = coladvance2(
            h,
            w,
            p,
            false,
            crate::foundations::state_retired::entry_virtual_active(w),
            wcol,
            context,
        );
        if wcol == MAXCOL || rc == 0 {
            *field::<i32>(w, W_VALID) &= !4;
        } else if *crate::storage::memline::reovim_ml_get_buf(
            load(w, W_BUFFER),
            (*p).line,
            memline_host(),
        )
        .add((*p).col as usize)
            != b'\t'
        {
            viewport::reovim_set_valid_virtcol(*current_win(), wcol, viewport_host());
        }
        rc
    }
}
export!(reovim_coladvance,coladvance,(w:*mut c_void,wcol:i32,context:*mut c_void) -> i32);
unsafe fn get_cursor_rel_lnum(h: &CursorHost, w: *mut c_void, line: i32) -> i32 {
    unsafe {
        let cur = (*cursor(h, w)).line;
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
unsafe fn check_cursor_lnum(h: &CursorHost, w: *mut c_void) {
    unsafe {
        let p = cursor(h, w);
        let count = load::<i32>(load(w, W_BUFFER), crate::cursor::BUF_LINES);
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
unsafe fn check_cursor_col(h: &CursorHost, w: *mut c_void) {
    unsafe {
        let p = cursor(h, w);
        let oldcol = (*p).col;
        let oldadd = (*p).col.wrapping_add((*p).extra);
        let flags = crate::cursor::retired::get_ve_flags(w);
        let b: *mut c_void = load(w, W_BUFFER);
        let len = crate::storage::memline::reovim_ml_get_length(b, (*p).line, memline_host());
        if len == 0 {
            (*p).col = 0;
        } else if (*p).col >= len {
            if one_more(h, w, 0, flags)
                || crate::foundations::state_retired::entry_virtual_active(w)
            {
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
                    plines::vcol(&*plines_host(), w, p, &mut s, ptr::null_mut(), &mut e);
                    (*p).extra = (*p).extra.min(e - s);
                }
            } else {
                (*p).extra = 0;
            }
        }
    }
}
export!(reovim_check_cursor_col,check_cursor_col,(w:*mut c_void) -> ());
unsafe fn check_visual_pos(_h: &CursorHost) {
    unsafe {
        let p = visual_ptr();
        let count = load::<i32>(*current_buf(), crate::cursor::BUF_LINES);
        if (*p).line > count {
            (*p).line = count;
            (*p).col = 0;
            (*p).extra = 0;
        } else {
            let len = crate::storage::memline::reovim_ml_get_length(
                *current_buf(),
                (*p).line,
                memline_host(),
            );
            if (*p).col > len {
                (*p).col = len;
                (*p).extra = 0;
            }
        }
    }
}
export!(reovim_check_visual_pos,check_visual_pos,() -> ());
unsafe fn set_leftcol(h: &CursorHost, left: i32, context: *mut c_void) -> bool {
    unsafe {
        let w = *current_win();
        if load::<i32>(w, W_LEFTCOL) == left {
            return false;
        }
        *field::<i32>(w, W_LEFTCOL) = left;
        viewport::reovim_changed_cline_bef_curs(w, viewport_host());
        let last = i64::from(
            left + load::<i32>(w, W_VIEW_WIDTH)
                - viewport::reovim_win_col_off(w, viewport_host())
                - 1,
        );
        viewport::reovim_validate_virtcol(w, viewport_host());
        let mut moved = false;
        let siso = self::retired::get_sidescrolloff_value(w);
        if load::<i32>(w, WIN_VIRTCOL) > (last - siso) as i32 {
            moved = true;
            coladvance(h, w, (last - siso) as i32, context);
        } else if i64::from(load::<i32>(w, WIN_VIRTCOL))
            < i64::from(load::<i32>(w, W_LEFTCOL)) + siso
        {
            moved = true;
            coladvance(
                h,
                w,
                (i64::from(load::<i32>(w, W_LEFTCOL)) + siso) as i32,
                context,
            );
        }
        let (mut start, mut end) = (0, 0);
        plines::vvcol(
            &*plines_host(),
            w,
            cursor(h, w),
            &mut start,
            ptr::null_mut(),
            &mut end,
        );
        if end > last as i32 {
            moved = true;
            coladvance(h, w, start - 1, context);
        } else if start < load::<i32>(w, W_LEFTCOL) {
            moved = true;
            if coladvance(h, w, end + 1, context) == 0 {
                *field::<i32>(w, W_LEFTCOL) = start;
                viewport::reovim_changed_cline_bef_curs(w, viewport_host());
            }
        }
        if moved {
            *field::<i32>(w, WIN_SET_CURSWANT) = 1;
        }
        crate::cursor::retired::redraw(w);
        moved
    }
}
export!(reovim_set_leftcol,set_leftcol,(left:i32,context:*mut c_void) -> bool);
unsafe fn char_before_cursor(h: &CursorHost) -> i32 {
    unsafe {
        let p = cursor(h, *current_win());
        if (*p).col == 0 {
            return -1;
        }
        let s =
            crate::storage::memline::reovim_ml_get_buf(*current_buf(), (*p).line, memline_host());
        let text = s.add((*p).col as usize);
        let len = crate::value::mbyte::reovim_utf_head_off(s, text.sub(1), mbyte_host()) + 1;
        crate::utf8::reovim_utf_ptr2char(text.sub(len as usize))
    }
}
export!(reovim_char_before_cursor,char_before_cursor,() -> i32);

/// # Safety
/// Output is writable for capacity usize values, or null for a size query.
pub unsafe extern "C" fn reovim_cursor_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<CharSize>(),
        core::mem::align_of::<CharSize>(),
        core::mem::offset_of!(CharSize, width),
        core::mem::offset_of!(CharSize, head),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}

unsafe fn get_cursor_line_ptr(h: &CursorHost) -> *mut u8 {
    unsafe {
        crate::storage::memline::reovim_ml_get_buf(
            *current_buf(),
            (*cursor(h, *current_win())).line,
            memline_host(),
        )
    }
}
unsafe fn get_cursor_pos_ptr(h: &CursorHost) -> *mut u8 {
    unsafe { get_cursor_line_ptr(h).add((*cursor(h, *current_win())).col as usize) }
}
unsafe fn get_cursor_line_len(h: &CursorHost) -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_get_length(
            *current_buf(),
            (*cursor(h, *current_win())).line,
            memline_host(),
        )
    }
}
unsafe fn get_cursor_pos_len(h: &CursorHost) -> i32 {
    unsafe { get_cursor_line_len(h) - (*cursor(h, *current_win())).col }
}
unsafe fn gchar_cursor(h: &CursorHost) -> i32 {
    unsafe { crate::utf8::reovim_utf_ptr2char(get_cursor_pos_ptr(h)) }
}
unsafe fn pchar_cursor(h: &CursorHost, character: u8) {
    unsafe {
        let position = cursor(h, *current_win());
        let text = crate::storage::memline::reovim_ml_get_mut(
            *current_buf(),
            (*position).line,
            memline_host(),
        );
        *text.add((*position).col as usize) = character;
    }
}
unsafe fn inc_cursor(h: &CursorHost) -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_increment(cursor(h, *current_win()), memline_host())
    }
}
unsafe fn dec_cursor(h: &CursorHost) -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_decrement(cursor(h, *current_win()), memline_host())
    }
}
unsafe fn check_cursor(h: &CursorHost, window: *mut c_void) {
    unsafe {
        check_cursor_lnum(h, window);
        check_cursor_col(h, window);
    }
}
unsafe fn check_pos(_h: &CursorHost, buffer: *mut c_void, position: *mut Position) {
    unsafe {
        (*position).line = (*position).line.min(load(buffer, crate::cursor::BUF_LINES));
        if (*position).col > 0 {
            (*position).col = (*position)
                .col
                .min(crate::storage::memline::reovim_ml_get_length(
                    buffer,
                    (*position).line,
                    memline_host(),
                ));
        }
    }
}
unsafe fn adjust_cursor_col(h: &CursorHost) {
    unsafe {
        if (*cursor(h, *current_win())).col > 0
            && (!*visual_active_ptr() || **selection_ptr() == b'o')
            && gchar_cursor(h) == 0
        {
            (*cursor(h, *current_win())).col -= 1;
        }
    }
}
unsafe fn getviscol(h: &CursorHost) -> i32 {
    unsafe {
        let mut column = 0;
        plines::vvcol(
            &*plines_host(),
            *current_win(),
            cursor(h, *current_win()),
            &mut column,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        column
    }
}
unsafe fn getviscol2(h: &CursorHost, column: i32, extra: i32) -> i32 {
    unsafe {
        let mut position = Position {
            line: (*cursor(h, *current_win())).line,
            col: column,
            extra,
        };
        let mut result = 0;
        plines::vvcol(
            &*plines_host(),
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
    h: &CursorHost,
    window: *mut c_void,
    position: *mut Position,
    column: i32,
    context: *mut c_void,
) -> i32 {
    unsafe {
        coladvance2(
            h,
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

impl CursorHost {
    pub(crate) unsafe fn init_size(
        &self,
        context: *mut c_void,
        window: *mut c_void,
        line: i32,
        text: *mut u8,
    ) -> bool {
        unsafe { plines::init(&*plines_host(), context.cast(), window, line, text) }
    }
    pub(crate) unsafe fn char_size(
        &self,
        fast: bool,
        column: i32,
        text: *mut u8,
        character: i32,
        context: *mut c_void,
    ) -> CharSize {
        unsafe {
            plines::size(
                &*plines_host(),
                context.cast(),
                fast,
                text,
                column,
                character,
            )
        }
    }
}
