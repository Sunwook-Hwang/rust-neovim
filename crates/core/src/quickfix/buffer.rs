//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{Entry, List, Stack, properties, render, retired, window_state};
use crate::{
    storage::memline::Lines,
    value::{ListItem, expression::evaluator::AutoCommandSave, mbyte::Position},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
const BUF_RO_LOCKED: usize = 152;
const BUF_MODIFIABLE: usize = 10584;
const BUF_KEEP_FILETYPE: usize = 7743;
const BUF_CHANGED: usize = 208;
const WIN_REDRAW_TOP: usize = 692;
const WIN_REDRAW_BOT: usize = 696;
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn lines(b: *mut c_void) -> *mut Lines {
    unsafe { field(b, crate::storage::memline::LINES_OFFSET) }
}
unsafe fn current_list(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
unsafe fn set_title(l: *const List) {
    unsafe {
        if !(*l).title.is_null() {
            retired::set_internal_string_var(c"w:quickfix_title".as_ptr().cast(), (*l).title);
        }
    }
}
unsafe fn goto(w: *mut c_void, n: i32) {
    unsafe {
        let wh = retired::window_host();
        let old = *wh.current_win();
        *wh.current_win() = w;
        *wh.current_buf() = *field(w, crate::value::window::WIN_BUFFER);
        let pos = field::<Position>(*wh.current_win(), wh.win_cursor());
        (*pos).line = n;
        (*pos).col = 0;
        (*pos).extra = 0;
        *field::<i32>(*wh.current_win(), crate::value::window::WIN_CURSWANT) = 0;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*wh.current_win());
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(*wh.current_win(), 10);
        *field::<bool>(*wh.current_win(), crate::value::window::WIN_REDR_STATUS) = true;
        *wh.current_win() = old;
        *wh.current_buf() = *field(*wh.current_win(), crate::value::window::WIN_BUFFER);
    }
}
unsafe fn position(s: *mut Stack, old: i32) -> bool {
    unsafe {
        let n = (*current_list(s)).index;
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null()
            && n <= (*lines(*field(w, crate::value::window::WIN_BUFFER))).count
            && old != n
        {
            *field::<i32>(w, WIN_REDRAW_TOP) = old.min(n);
            *field::<i32>(w, WIN_REDRAW_BOT) = old.max(n);
            goto(w, n);
        }
        !w.is_null()
    }
}
unsafe fn titles(s: *mut Stack) {
    unsafe {
        let l = current_list(s);
        let wh = retired::window_host();
        let saved = *wh.current_win();
        let mut tab = *wh.first_tab();
        while !tab.is_null() {
            let mut w = if tab == *wh.current_tab() {
                *wh.first_win()
            } else {
                *field(tab, crate::value::window::TAB_FIRST)
            };
            while !w.is_null() {
                if properties::reovim_qf_is_window(w, s) != 0 {
                    *wh.current_win() = w;
                    set_title(l);
                }
                w = *field(w, crate::value::window::WIN_NEXT);
            }
            tab = *field(tab, crate::value::window::TAB_NEXT);
        }
        *wh.current_win() = saved;
    }
}
unsafe fn fill(l: *mut List, b: *mut c_void, old: *mut Entry, win: i32) {
    unsafe {
        let wh = retired::window_host();
        let ml = retired::memline_host() as *const _;
        let key = *retired::key_typed_ptr();
        if old.is_null() {
            if b != *wh.current_buf() {
                retired::internal_error(c"qf_fill_buffer()".as_ptr().cast());
                return;
            }
            if (*lines(*wh.current_buf())).flags & 1 == 0 {
                let total = (*lines(*wh.current_buf())).count;
                if crate::storage::memline::reovim_ml_delete_range(
                    *wh.current_buf(),
                    1,
                    total,
                    0,
                    ml,
                ) < total
                {
                    retired::internal_error(c"qf_fill_buffer()".as_ptr().cast());
                    return;
                }
            }
            let mut tab = *wh.first_tab();
            while !tab.is_null() {
                let mut w = if tab == *wh.current_tab() {
                    *wh.first_win()
                } else {
                    *field(tab, crate::value::window::TAB_FIRST)
                };
                while !w.is_null() {
                    if *field::<*mut c_void>(w, crate::value::window::WIN_BUFFER)
                        == *wh.current_buf()
                    {
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = 0;
                    }
                    w = *field(w, crate::value::window::WIN_NEXT);
                }
                tab = *field(tab, crate::value::window::TAB_NEXT);
            }
            retired::u_clearallandblockfree(*wh.current_buf());
        }
        if !l.is_null() && !(*l).first.is_null() {
            let mut directory = [0u8; 4096];
            let (mut e, mut n) = if old.is_null() {
                ((*l).first, 0)
            } else {
                (
                    if (*old).next.is_null() {
                        old
                    } else {
                        (*old).next
                    },
                    (*lines(b)).count,
                )
            };
            let custom = render::reovim_qf_render_callback(l, win, n + 1, (*l).count);
            let mut item: *mut ListItem = if custom.is_null() {
                ptr::null_mut()
            } else {
                (*custom).first
            };
            let mut previous = -1;
            let mut invalid = false;
            while n < (*l).count {
                let mut text = ptr::null();
                if !item.is_null() && !invalid {
                    text = retired::tv_get_string_chk(&raw const (*item).value);
                    if text.is_null() {
                        invalid = true;
                    }
                }
                if render::reovim_qf_render_line(
                    l,
                    b,
                    n,
                    e,
                    directory.as_mut_ptr(),
                    text,
                    previous != (*e).buffer,
                ) == 0
                {
                    break;
                }
                previous = (*e).buffer;
                n += 1;
                e = (*e).next;
                if e.is_null() {
                    break;
                }
                if !item.is_null() {
                    item = (*item).next;
                }
            }
            if old.is_null() {
                crate::storage::memline::reovim_ml_delete_current(n + 1, 0, ml);
            }
            render::reovim_qf_render_clear();
        }
        retired::check_lnums(true);
        if old.is_null() {
            *field::<i32>(*wh.current_buf(), BUF_RO_LOCKED) += 1;
            retired::reovim_qf_buffer_filetype();
            *field::<i32>(*wh.current_buf(), BUF_MODIFIABLE) = 0;
            *field::<bool>(*wh.current_buf(), BUF_KEEP_FILETYPE) = true;
            retired::reovim_qf_buffer_autocmd(0, *wh.current_buf());
            retired::reovim_qf_buffer_autocmd(1, *wh.current_buf());
            *field::<bool>(*wh.current_buf(), BUF_KEEP_FILETYPE) = false;
            *field::<i32>(*wh.current_buf(), BUF_RO_LOCKED) -= 1;
            retired::redraw_curbuf_later(40);
        }
        *retired::key_typed_ptr() = key;
    }
}
unsafe fn update(s: *mut Stack, old: *mut Entry) {
    unsafe {
        let wh = retired::window_host();
        let b = window_state::reovim_qf_find_buffer(s);
        if b.is_null() {
            return;
        }
        let ml = retired::memline_host() as *const _;
        let old_count = (*lines(b)).count;
        let old_end = crate::storage::memline::reovim_ml_get_length(b, old_count, ml);
        let old_bytes = retired::get_region_bytecount(b, 1, old_count, 0, old_end);
        let mut winid = 0;
        let owner = &retired::reovim_quickfix_host;
        if (*s).kind == 1 {
            let w = if *field::<*mut Stack>(*wh.current_win(), crate::quickfix::OFF_WIN_LL) == s {
                *wh.current_win()
            } else {
                let mut w = properties::reovim_qf_find_file_window(s);
                if w.is_null() {
                    w = properties::reovim_qf_find_window(s);
                }
                if w.is_null() {
                    return;
                }
                w
            };
            winid = *field::<i32>(w, crate::value::window::WIN_HANDLE);
        }
        super::reovim_qf_increment_busy(owner);
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        if old.is_null() {
            crate::autocmd::context::aucmd_prepbuf(save.as_mut_ptr(), b);
        }
        titles(s);
        fill(current_list(s), b, old, winid);
        let new_count = (*lines(b)).count;
        let new_end = crate::storage::memline::reovim_ml_get_length(b, new_count, ml);
        let delta = new_count - old_count;
        if old.is_null() {
            let new_bytes = retired::get_region_bytecount(b, 1, new_count, 0, new_end);
            retired::reovim_qf_buffer_splice(
                b,
                0,
                0,
                old_count - 1,
                0,
                old_bytes,
                new_count - 1,
                new_end,
                new_bytes,
            );
            crate::storage::change::views::changed_lines(
                b,
                1,
                0,
                if old_count > 0 { old_count + 1 } else { 1 },
                delta,
                true,
            );
        } else if delta > 0 {
            let first = old_count + 1;
            let new_bytes = retired::get_region_bytecount(b, first, new_count, 0, new_end);
            retired::reovim_qf_buffer_splice(
                b,
                old_count - 1,
                old_end,
                0,
                0,
                0,
                delta,
                new_end,
                new_bytes,
            );
            crate::storage::change::views::changed_lines(b, first, 0, first, delta, true);
        }
        *field::<i32>(b, BUF_CHANGED) = 0;
        if old.is_null() {
            position(s, 0);
            crate::autocmd::context::aucmd_restbuf(save.as_mut_ptr());
        }
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null() && old_count < *field::<i32>(w, crate::value::window::WIN_BOTLINE) {
            retired::redraw_buf_later(b, 40);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$func:ident)=>{
 /// # Safety
 /// Native supplies live metadata and services; mutable editor fields are reloaded after callbacks.
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$func($($arg),*)}}
};}
export!(reovim_qf_buffer_title,(l:*const List)->(),set_title);
export!(reovim_qf_buffer_goto,(w:*mut c_void,n:i32)->(),goto);
export!(reovim_qf_buffer_position,(s:*mut Stack,old:i32)->bool,position);
export!(reovim_qf_buffer_titles,(s:*mut Stack)->(),titles);
export!(reovim_qf_buffer_fill,(l:*mut List,b:*mut c_void,old:*mut Entry,win:i32)->(),fill);
export!(reovim_qf_buffer_update,(s:*mut Stack,old:*mut Entry)->(),update);
/// # Safety
/// Native supplies a live list and entry with the canonical buffer owner.
pub unsafe extern "C" fn reovim_qf_buffer_update_native(s: *mut Stack, old: *mut Entry) {
    unsafe { update(s, old) }
}
/// # Safety
/// Native supplies a live list with the canonical buffer owner.
pub unsafe extern "C" fn reovim_qf_buffer_titles_native(s: *mut Stack) {
    unsafe { titles(s) }
}
/// # Safety
/// Native supplies a live list and previous index with the canonical buffer owner.
pub unsafe extern "C" fn reovim_qf_buffer_position_native(s: *mut Stack, old: i32) -> bool {
    unsafe { position(s, old) }
}
