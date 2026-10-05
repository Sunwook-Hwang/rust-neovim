//! Cursor bounds, visual-column movement, and horizontal scrolling.
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct CharSize {
    pub(crate) width: i32,
    pub(crate) head: i32,
}
#[repr(C)]
pub struct CursorHost {
    pub values: *const crate::value::ValueHost,
    pub mbyte: *const crate::value::mbyte::MbyteHost,
    pub current_win: *mut *mut c_void,
    pub current_buf: *mut *mut c_void,
    pub state: *const i32,
    pub restart: *const i32,
    pub visual_active: *const bool,
    pub selection: *const *mut u8,
    pub visual: *mut Position,
    pub win_cursor: usize,
    pub win_buffer: usize,
    pub win_valid: usize,
    pub win_virtcol: usize,
    pub win_curswant: usize,
    pub win_set_curswant: usize,
    pub win_view_width: usize,
    pub win_wrap: usize,
    pub win_leftcol: usize,
    pub buf_lines: usize,
    pub get_line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    pub line_len: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub ve_flags: unsafe extern "C" fn(*mut c_void) -> u32,
    pub virtual_active: unsafe extern "C" fn(*mut c_void) -> bool,
    pub tabsize: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub tabsize_eol: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub col_off: unsafe extern "C" fn(*mut c_void) -> i32,
    pub init_size: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, *mut u8) -> bool,
    pub char_size: unsafe extern "C" fn(bool, i32, *mut u8, i32, *mut c_void) -> CharSize,
    pub breaks: unsafe extern "C" fn(i32, i32, *mut i32) -> bool,
    pub replace: unsafe extern "C" fn(i32, *mut u8, bool) -> i32,
    pub inserted: unsafe extern "C" fn(i32, i32, i32, i32),
    pub adjust: unsafe extern "C" fn(*mut c_void, *mut Position),
    pub vcol: unsafe extern "C" fn(*mut c_void, *mut Position, *mut i32, *mut i32),
    pub vvcol: unsafe extern "C" fn(*mut c_void, *mut Position, *mut i32, *mut i32),
    pub valid_col: unsafe extern "C" fn(*mut c_void, i32),
    pub any_fold: unsafe extern "C" fn(*mut c_void) -> bool,
    pub fold: unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
    pub changed: unsafe extern "C" fn(*mut c_void),
    pub validate: unsafe extern "C" fn(*mut c_void),
    pub sidescroll: unsafe extern "C" fn(*mut c_void) -> i64,
    pub redraw: unsafe extern "C" fn(*mut c_void),
}
const MAXCOL: i32 = 0x7fffffff;
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and stack character-size context satisfy the pinned C contract.
        #[unsafe(no_mangle)]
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
unsafe fn cursor(h: &CursorHost, w: *mut c_void) -> *mut Position {
    unsafe { field(w, h.win_cursor) }
}
unsafe fn one_more(h: &CursorHost, w: *mut c_void, wcol: i32, flags: u32) -> bool {
    unsafe {
        let _ = w;
        *h.state & (0x10 | 0x80) != 0
            || *h.restart != 0
            || *h.visual_active && **h.selection != b'o'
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
        let more = one_more(h, w, wcol, (h.ve_flags)(w));
        let b: *mut c_void = load(w, h.win_buffer);
        let line = (h.get_line)(b, (*pos).line);
        let linelen = (h.line_len)(b, (*pos).line);
        let mut idx;
        if wcol == MAXCOL {
            idx = linelen - 1 + i32::from(more);
            col = wcol;
            if (addspaces || finetune) && !*h.visual_active {
                let want = (h.tabsize)(w, (*pos).line) + i32::from(more);
                *field::<i32>(w, h.win_curswant) = if want > 0 { want - 1 } else { want };
            }
        } else {
            let width = load::<i32>(w, h.win_view_width) - (h.col_off)(w);
            let mut csize = 0;
            if finetune
                && load::<i32>(w, h.win_wrap) != 0
                && load::<i32>(w, h.win_view_width) != 0
                && wcol >= width
                && width > 0
            {
                csize = (h.tabsize_eol)(w, (*pos).line);
                if csize > 0 {
                    csize -= 1;
                }
                if wcol / width > csize / width && (*h.state & 0x10 == 0 || wcol > csize + 1) {
                    wcol = (csize / width + 1) * width - 1;
                }
            }
            let typ = (h.init_size)(context, w, (*pos).line, line);
            let mut ci = crate::render::char_info(line);
            while col <= wcol && *ci.ptr != 0 {
                let size = (h.char_size)(typ, col, ci.ptr, ci.chr.value, context);
                csize = size.width;
                head = size.head;
                col += size.width;
                let next = ci.ptr.add(ci.chr.len as usize);
                ci = if *next < 0x80 {
                    crate::render::char_info(next)
                } else {
                    crate::render::reovim_utfc_next_direct(
                        ci,
                        h.breaks,
                        *(*h.mbyte).arabic != 0 && *(*h.mbyte).bidi == 0,
                    )
                };
            }
            idx = ci.ptr.offset_from(line) as i32;
            if col > wcol || (!(h.virtual_active)(w) && !more) {
                idx -= 1;
                csize -= head;
                col -= csize;
            }
            if (h.virtual_active)(w)
                && addspaces
                && wcol >= 0
                && ((col != wcol && col != wcol + 1) || csize > 1)
            {
                let values = &*h.values;
                if *line.add(idx as usize) == 0 {
                    let correct = wcol - col;
                    let size = (idx as usize) + (correct as usize);
                    let newline = (values.calloc)(size + 1, 1).cast::<u8>();
                    ptr::copy_nonoverlapping(line, newline, idx as usize);
                    ptr::write_bytes(newline.add(idx as usize), b' ', correct as usize);
                    (h.replace)((*pos).line, newline, false);
                    (h.inserted)((*pos).line, idx, 0, correct);
                    idx += correct;
                    col = wcol;
                } else {
                    let correct = wcol - col - csize + 1;
                    if -correct > csize {
                        return 0;
                    }
                    let size = (linelen - 1) as usize + csize as usize;
                    let newline = (values.calloc)(size + 1, 1).cast::<u8>();
                    ptr::copy_nonoverlapping(line, newline, idx as usize);
                    ptr::write_bytes(newline.add(idx as usize), b' ', csize as usize);
                    ptr::copy_nonoverlapping(
                        line.add(idx as usize + 1),
                        newline.add((idx + csize) as usize),
                        (linelen - idx - 1) as usize,
                    );
                    (h.replace)((*pos).line, newline, false);
                    (h.inserted)((*pos).line, idx, 1, csize);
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
                    (h.vcol)(w, pos, &mut s, &mut e);
                    (*pos).extra = e - s;
                }
            } else {
                let diff = wcol - col;
                if diff > 0 && diff < MAXCOL - 2 * load::<i32>(w, h.win_view_width) {
                    (*pos).extra = diff;
                }
                col += diff;
            }
        }
        (h.adjust)(b, pos);
        i32::from(wcol >= 0 && col >= wcol)
    }
}
export!(reovim_coladvance2,coladvance2,(w:*mut c_void,pos:*mut Position,addspaces:bool,finetune:bool,wcol_arg:i32,context:*mut c_void) -> i32);
unsafe fn coladvance_force(h: &CursorHost, wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let w = *h.current_win;
        let rc = coladvance2(h, w, cursor(h, w), true, false, wcol, context);
        if wcol == MAXCOL {
            *field::<i32>(w, h.win_valid) &= !4;
        } else {
            (h.valid_col)(w, wcol);
        }
        rc
    }
}
export!(reovim_coladvance_force,coladvance_force,(wcol:i32,context:*mut c_void) -> i32);
unsafe fn coladvance(h: &CursorHost, w: *mut c_void, wcol: i32, context: *mut c_void) -> i32 {
    unsafe {
        let p = cursor(h, w);
        let rc = coladvance2(h, w, p, false, (h.virtual_active)(w), wcol, context);
        if wcol == MAXCOL || rc == 0 {
            *field::<i32>(w, h.win_valid) &= !4;
        } else if *(h.get_line)(load(w, h.win_buffer), (*p).line).add((*p).col as usize) != b'\t' {
            (h.valid_col)(*h.current_win, wcol);
        }
        rc
    }
}
export!(reovim_coladvance,coladvance,(w:*mut c_void,wcol:i32,context:*mut c_void) -> i32);
unsafe fn get_cursor_rel_lnum(h: &CursorHost, w: *mut c_void, line: i32) -> i32 {
    unsafe {
        let cur = (*cursor(h, w)).line;
        if line == cur || !(h.any_fold)(w) {
            return line - cur;
        }
        let (mut from, to) = (line.min(cur), line.max(cur));
        let mut result = 0;
        while from < to {
            (h.fold)(w, from, ptr::null_mut(), &mut from);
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
        let count = load::<i32>(load(w, h.win_buffer), h.buf_lines);
        if (*p).line > count && !(h.fold)(w, count, &raw mut (*p).line, ptr::null_mut()) {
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
        let flags = (h.ve_flags)(w);
        let b: *mut c_void = load(w, h.win_buffer);
        let len = (h.line_len)(b, (*p).line);
        if len == 0 {
            (*p).col = 0;
        } else if (*p).col >= len {
            if one_more(h, w, 0, flags) || (h.virtual_active)(w) {
                (*p).col = len;
            } else {
                (*p).col = len - 1;
                (h.adjust)(b, p);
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
                    (h.vcol)(w, p, &mut s, &mut e);
                    (*p).extra = (*p).extra.min(e - s);
                }
            } else {
                (*p).extra = 0;
            }
        }
    }
}
export!(reovim_check_cursor_col,check_cursor_col,(w:*mut c_void) -> ());
unsafe fn check_visual_pos(h: &CursorHost) {
    unsafe {
        let p = h.visual;
        let count = load::<i32>(*h.current_buf, h.buf_lines);
        if (*p).line > count {
            (*p).line = count;
            (*p).col = 0;
            (*p).extra = 0;
        } else {
            let len = (h.line_len)(*h.current_buf, (*p).line);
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
        let w = *h.current_win;
        if load::<i32>(w, h.win_leftcol) == left {
            return false;
        }
        *field::<i32>(w, h.win_leftcol) = left;
        (h.changed)(w);
        let last = i64::from(left + load::<i32>(w, h.win_view_width) - (h.col_off)(w) - 1);
        (h.validate)(w);
        let mut moved = false;
        let siso = (h.sidescroll)(w);
        if load::<i32>(w, h.win_virtcol) > (last - siso) as i32 {
            moved = true;
            coladvance(h, w, (last - siso) as i32, context);
        } else if i64::from(load::<i32>(w, h.win_virtcol))
            < i64::from(load::<i32>(w, h.win_leftcol)) + siso
        {
            moved = true;
            coladvance(
                h,
                w,
                (i64::from(load::<i32>(w, h.win_leftcol)) + siso) as i32,
                context,
            );
        }
        let (mut start, mut end) = (0, 0);
        (h.vvcol)(w, cursor(h, w), &mut start, &mut end);
        if end > last as i32 {
            moved = true;
            coladvance(h, w, start - 1, context);
        } else if start < load::<i32>(w, h.win_leftcol) {
            moved = true;
            if coladvance(h, w, end + 1, context) == 0 {
                *field::<i32>(w, h.win_leftcol) = start;
                (h.changed)(w);
            }
        }
        if moved {
            *field::<i32>(w, h.win_set_curswant) = 1;
        }
        (h.redraw)(w);
        moved
    }
}
export!(reovim_set_leftcol,set_leftcol,(left:i32,context:*mut c_void) -> bool);
unsafe fn char_before_cursor(h: &CursorHost) -> i32 {
    unsafe {
        let p = cursor(h, *h.current_win);
        if (*p).col == 0 {
            return -1;
        }
        let s = (h.get_line)(*h.current_buf, (*p).line);
        let text = s.add((*p).col as usize);
        let len = crate::value::mbyte::reovim_utf_head_off(s, text.sub(1), h.mbyte) + 1;
        crate::utf8::reovim_utf_ptr2char(text.sub(len as usize))
    }
}
export!(reovim_char_before_cursor,char_before_cursor,() -> i32);

/// # Safety
/// Output is writable for capacity usize values, or null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cursor_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<CharSize>(),
        core::mem::align_of::<CharSize>(),
        core::mem::offset_of!(CharSize, width),
        core::mem::offset_of!(CharSize, head),
        core::mem::size_of::<CursorHost>(),
        core::mem::align_of::<CursorHost>(),
        core::mem::offset_of!(CursorHost, values),
        core::mem::offset_of!(CursorHost, mbyte),
        core::mem::offset_of!(CursorHost, current_win),
        core::mem::offset_of!(CursorHost, current_buf),
        core::mem::offset_of!(CursorHost, state),
        core::mem::offset_of!(CursorHost, restart),
        core::mem::offset_of!(CursorHost, visual_active),
        core::mem::offset_of!(CursorHost, selection),
        core::mem::offset_of!(CursorHost, visual),
        core::mem::offset_of!(CursorHost, win_cursor),
        core::mem::offset_of!(CursorHost, win_buffer),
        core::mem::offset_of!(CursorHost, win_valid),
        core::mem::offset_of!(CursorHost, win_virtcol),
        core::mem::offset_of!(CursorHost, win_curswant),
        core::mem::offset_of!(CursorHost, win_set_curswant),
        core::mem::offset_of!(CursorHost, win_view_width),
        core::mem::offset_of!(CursorHost, win_wrap),
        core::mem::offset_of!(CursorHost, win_leftcol),
        core::mem::offset_of!(CursorHost, buf_lines),
        core::mem::offset_of!(CursorHost, get_line),
        core::mem::offset_of!(CursorHost, line_len),
        core::mem::offset_of!(CursorHost, ve_flags),
        core::mem::offset_of!(CursorHost, virtual_active),
        core::mem::offset_of!(CursorHost, tabsize),
        core::mem::offset_of!(CursorHost, tabsize_eol),
        core::mem::offset_of!(CursorHost, col_off),
        core::mem::offset_of!(CursorHost, init_size),
        core::mem::offset_of!(CursorHost, char_size),
        core::mem::offset_of!(CursorHost, breaks),
        core::mem::offset_of!(CursorHost, replace),
        core::mem::offset_of!(CursorHost, inserted),
        core::mem::offset_of!(CursorHost, adjust),
        core::mem::offset_of!(CursorHost, vcol),
        core::mem::offset_of!(CursorHost, vvcol),
        core::mem::offset_of!(CursorHost, valid_col),
        core::mem::offset_of!(CursorHost, any_fold),
        core::mem::offset_of!(CursorHost, fold),
        core::mem::offset_of!(CursorHost, changed),
        core::mem::offset_of!(CursorHost, validate),
        core::mem::offset_of!(CursorHost, sidescroll),
        core::mem::offset_of!(CursorHost, redraw),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}
