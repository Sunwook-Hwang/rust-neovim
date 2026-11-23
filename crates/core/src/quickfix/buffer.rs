//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{
    Entry, List, Stack, properties,
    render::{self, RenderHost},
    window_state,
};
use crate::{
    storage::memline::Lines,
    value::{ListItem, Value, expression::evaluator::AutoCommandSave, mbyte::Position},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct BufferHost {
    pub render: *const RenderHost,
    pub key_typed: *mut bool,
    pub buffer: [usize; 4], // ro_locked,modifiable,keep_filetype,changed
    pub redraw: [usize; 2], // redraw_top,redraw_bot
    pub topline: unsafe extern "C" fn(*mut c_void),
    pub redraw_window: unsafe extern "C" fn(*mut c_void, i32),
    pub redraw_buffer: unsafe extern "C" fn(*mut c_void, i32),
    pub redraw_current: unsafe extern "C" fn(i32),
    pub title: unsafe extern "C" fn(*mut u8),
    pub undo: unsafe extern "C" fn(*mut c_void),
    pub internal_error: unsafe extern "C" fn(),
    pub check_lines: unsafe extern "C" fn(bool),
    pub filetype: unsafe extern "C" fn(),
    pub autocmd: unsafe extern "C" fn(i32, *mut c_void),
    pub string: unsafe extern "C" fn(*const Value) -> *const u8,
    pub prepare: unsafe extern "C" fn(*mut AutoCommandSave, *mut c_void),
    pub restore: unsafe extern "C" fn(*mut AutoCommandSave),
    pub byte_count: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32) -> isize,
    pub splice: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, isize, i32, i32, isize),
    pub changed: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, bool),
}
unsafe fn control(h: &BufferHost) -> &super::control::ControlHost {
    unsafe { &*(*(*(*h.render).lifecycle).setters).control }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn lines(h: &BufferHost, b: *mut c_void) -> *mut Lines {
    unsafe { field(b, (*(*(*control(h).flow).input).memline).lines_offset) }
}
unsafe fn current_list(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
unsafe fn set_title(h: &BufferHost, l: *const List) {
    unsafe {
        if !(*l).title.is_null() {
            (h.title)((*l).title);
        }
    }
}
unsafe fn goto(h: &BufferHost, w: *mut c_void, n: i32) {
    unsafe {
        let wh = &*(*control(h).flow).windows;
        let old = *wh.current_win;
        *wh.current_win = w;
        *wh.current_buf = *field(w, wh.win_buffer);
        let pos = field::<Position>(*wh.current_win, wh.win_cursor);
        (*pos).line = n;
        (*pos).col = 0;
        (*pos).extra = 0;
        *field::<i32>(*wh.current_win, wh.win_curswant) = 0;
        (h.topline)(*wh.current_win);
        (h.redraw_window)(*wh.current_win, 10);
        *field::<bool>(*wh.current_win, wh.win_redr_status) = true;
        *wh.current_win = old;
        *wh.current_buf = *field(*wh.current_win, wh.win_buffer);
    }
}
unsafe fn position(h: &BufferHost, s: *mut Stack, old: i32) -> bool {
    unsafe {
        let n = (*current_list(s)).index;
        let w = properties::reovim_qf_find_window(s, control(h));
        if !w.is_null() {
            let wh = &*(*control(h).flow).windows;
            if n <= (*lines(h, *field(w, wh.win_buffer))).count && old != n {
                *field::<i32>(w, h.redraw[0]) = old.min(n);
                *field::<i32>(w, h.redraw[1]) = old.max(n);
                goto(h, w, n);
            }
        }
        !w.is_null()
    }
}
unsafe fn titles(h: &BufferHost, s: *mut Stack) {
    unsafe {
        let l = current_list(s);
        let wh = &*(*control(h).flow).windows;
        let saved = *wh.current_win;
        let mut tab = *wh.first_tab;
        while !tab.is_null() {
            let mut w = if tab == *wh.current_tab {
                *wh.first_win
            } else {
                *field(tab, wh.tab_first)
            };
            while !w.is_null() {
                if properties::reovim_qf_is_window(w, s, control(h)) != 0 {
                    *wh.current_win = w;
                    set_title(h, l);
                }
                w = *field(w, wh.win_next);
            }
            tab = *field(tab, wh.tab_next);
        }
        *wh.current_win = saved;
    }
}
unsafe fn fill(h: &BufferHost, l: *mut List, b: *mut c_void, old: *mut Entry, win: i32) {
    unsafe {
        let wh = &*(*control(h).flow).windows;
        let key = *h.key_typed;
        if old.is_null() {
            if b != *wh.current_buf {
                (h.internal_error)();
                return;
            }
            let ml = (*(*control(h).flow).input).memline;
            while (*lines(h, *wh.current_buf)).flags & 1 == 0 {
                if crate::storage::memline::reovim_ml_delete_current(1, 0, ml) == 0 {
                    (h.internal_error)();
                    return;
                }
            }
            let mut tab = *wh.first_tab;
            while !tab.is_null() {
                let mut w = if tab == *wh.current_tab {
                    *wh.first_win
                } else {
                    *field(tab, wh.tab_first)
                };
                while !w.is_null() {
                    if *field::<*mut c_void>(w, wh.win_buffer) == *wh.current_buf {
                        *field::<i32>(w, wh.win_skipcol) = 0;
                    }
                    w = *field(w, wh.win_next);
                }
                tab = *field(tab, wh.tab_next);
            }
            (h.undo)(*wh.current_buf);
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
                    (*lines(h, b)).count,
                )
            };
            let custom = render::reovim_qf_render_callback(l, win, n + 1, (*l).count, h.render);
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
                    text = (h.string)(&raw const (*item).value);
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
                    h.render,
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
                crate::storage::memline::reovim_ml_delete_current(
                    n + 1,
                    0,
                    (*(*control(h).flow).input).memline,
                );
            }
            render::reovim_qf_render_clear(h.render);
        }
        (h.check_lines)(true);
        if old.is_null() {
            *field::<i32>(*wh.current_buf, h.buffer[0]) += 1;
            (h.filetype)();
            *field::<i32>(*wh.current_buf, h.buffer[1]) = 0;
            *field::<bool>(*wh.current_buf, h.buffer[2]) = true;
            (h.autocmd)(0, *wh.current_buf);
            (h.autocmd)(1, *wh.current_buf);
            *field::<bool>(*wh.current_buf, h.buffer[2]) = false;
            *field::<i32>(*wh.current_buf, h.buffer[0]) -= 1;
            (h.redraw_current)(40);
        }
        *h.key_typed = key;
    }
}
unsafe fn update(h: &BufferHost, s: *mut Stack, old: *mut Entry) {
    unsafe {
        let c = control(h);
        let wh = &*(*c.flow).windows;
        let b = window_state::reovim_qf_find_buffer(s, c);
        if b.is_null() {
            return;
        }
        let ml = (*(*c.flow).input).memline;
        let old_count = (*lines(h, b)).count;
        let old_end = crate::storage::memline::reovim_ml_get_length(b, old_count, ml);
        let old_bytes = (h.byte_count)(b, 1, old_count, 0, old_end);
        let mut winid = 0;
        if (*s).kind == 1 {
            let owner = &*(*(*c.flow).parser).ownership;
            let w = if *field::<*mut Stack>(*wh.current_win, owner.window_list) == s {
                *wh.current_win
            } else {
                let mut w = properties::reovim_qf_find_file_window(s, c);
                if w.is_null() {
                    w = properties::reovim_qf_find_window(s, c);
                }
                if w.is_null() {
                    return;
                }
                w
            };
            winid = *field::<i32>(w, wh.win_handle);
        }
        let owner = (*(*c.flow).parser).ownership;
        super::reovim_qf_increment_busy(owner);
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        if old.is_null() {
            (h.prepare)(save.as_mut_ptr(), b);
        }
        titles(h, s);
        fill(h, current_list(s), b, old, winid);
        let new_count = (*lines(h, b)).count;
        let new_end = crate::storage::memline::reovim_ml_get_length(b, new_count, ml);
        let delta = new_count - old_count;
        if old.is_null() {
            let new_bytes = (h.byte_count)(b, 1, new_count, 0, new_end);
            (h.splice)(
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
            (h.changed)(
                b,
                1,
                0,
                if old_count > 0 { old_count + 1 } else { 1 },
                delta,
                true,
            );
        } else if delta > 0 {
            let first = old_count + 1;
            let new_bytes = (h.byte_count)(b, first, new_count, 0, new_end);
            (h.splice)(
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
            (h.changed)(b, first, 0, first, delta, true);
        }
        *field::<i32>(b, h.buffer[3]) = 0;
        if old.is_null() {
            position(h, s, 0);
            (h.restore)(save.as_mut_ptr());
        }
        let w = properties::reovim_qf_find_window(s, c);
        if !w.is_null() && old_count < *field::<i32>(w, wh.win_botline) {
            (h.redraw_buffer)(b, 40);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$func:ident)=>{
 /// # Safety
 /// Native supplies live metadata and services; mutable editor fields are reloaded after callbacks.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const BufferHost)->$ret{unsafe{$func(&*host,$($arg),*)}}
};}
export!(reovim_qf_buffer_title,(l:*const List)->(),set_title);
export!(reovim_qf_buffer_goto,(w:*mut c_void,n:i32)->(),goto);
export!(reovim_qf_buffer_position,(s:*mut Stack,old:i32)->bool,position);
export!(reovim_qf_buffer_titles,(s:*mut Stack)->(),titles);
export!(reovim_qf_buffer_fill,(l:*mut List,b:*mut c_void,old:*mut Entry,win:i32)->(),fill);
export!(reovim_qf_buffer_update,(s:*mut Stack,old:*mut Entry)->(),update);
unsafe extern "C" {
    static reovim_quickfix_buffer_host: BufferHost;
}
/// # Safety
/// Native supplies a live list and entry with the canonical buffer owner.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_buffer_update_native(s: *mut Stack, old: *mut Entry) {
    unsafe { update(&reovim_quickfix_buffer_host, s, old) }
}
/// # Safety
/// Native supplies a live list with the canonical buffer owner.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_buffer_titles_native(s: *mut Stack) {
    unsafe { titles(&reovim_quickfix_buffer_host, s) }
}
/// # Safety
/// Native supplies a live list and previous index with the canonical buffer owner.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_buffer_position_native(s: *mut Stack, old: i32) -> bool {
    unsafe { position(&reovim_quickfix_buffer_host, s, old) }
}
/// # Safety
/// Output contains capacity usize slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_buffer_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let result = [
        size_of::<BufferHost>(),
        align_of::<BufferHost>(),
        offset_of!(BufferHost, render),
        offset_of!(BufferHost, key_typed),
        offset_of!(BufferHost, buffer),
        offset_of!(BufferHost, redraw),
        offset_of!(BufferHost, topline),
        offset_of!(BufferHost, redraw_window),
        offset_of!(BufferHost, redraw_buffer),
        offset_of!(BufferHost, redraw_current),
        offset_of!(BufferHost, title),
        offset_of!(BufferHost, undo),
        offset_of!(BufferHost, internal_error),
        offset_of!(BufferHost, check_lines),
        offset_of!(BufferHost, filetype),
        offset_of!(BufferHost, autocmd),
        offset_of!(BufferHost, string),
        offset_of!(BufferHost, prepare),
        offset_of!(BufferHost, restore),
        offset_of!(BufferHost, byte_count),
        offset_of!(BufferHost, splice),
        offset_of!(BufferHost, changed),
        size_of::<AutoCommandSave>(),
        align_of::<AutoCommandSave>(),
        offset_of!(AutoCommandSave, window_index),
        offset_of!(AutoCommandSave, window_handle),
        offset_of!(AutoCommandSave, new_window),
        offset_of!(AutoCommandSave, previous_window),
        offset_of!(AutoCommandSave, buffer),
        offset_of!(AutoCommandSave, tab_dir),
        offset_of!(AutoCommandSave, global_dir),
        offset_of!(AutoCommandSave, visual),
        offset_of!(AutoCommandSave, prompt),
    ];
    if capacity >= result.len() {
        unsafe {
            ptr::copy_nonoverlapping(result.as_ptr(), out, result.len());
        }
    }
    result.len()
}
