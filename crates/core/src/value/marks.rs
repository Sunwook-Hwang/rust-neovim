//! Mark lookup, jump-list maintenance, and cursor context share host-owned slots.
use super::*;
use crate::value::mbyte::Position;
unsafe extern "C" {
    static reovim_autocmd_context_host: crate::autocmd::context::ContextHost;
    static reovim_autocmd_dispatch_host: crate::autocmd::dispatch::DispatchHost;
    static reovim_extmark_host: crate::extmark::Host;
    static reovim_fold_host: crate::fold::Host;
    static reovim_fold_query_host: crate::fold::QueryHost;
    static reovim_insert_motion_host: crate::input::edit::motion::MotionHost;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_message_core_host: crate::message::Host;
    static reovim_os_input_host: crate::input::os::OsHost;
    static reovim_storage_buffer_host: crate::storage::buffer::Host;
    static reovim_window_host: crate::value::window::WindowHost;
}
#[inline]
unsafe fn is_prompt_buf(b: *mut c_void) -> bool {
    unsafe {
        crate::storage::buffer::reovim_buffer_type(b, 4, &raw const reovim_storage_buffer_host)
    }
}
#[inline]
fn is_pathsep_nocolon(c: i32) -> bool {
    #[cfg(windows)]
    {
        c == b'/' as i32 || c == b'\\' as i32
    }
    #[cfg(not(windows))]
    {
        c == b'/' as i32
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct View {
    pub(crate) top_offset: i32,
    pub(crate) skipcol: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Mark {
    pub(crate) position: Position,
    pub(crate) number: i32,
    pub(crate) timestamp: u64,
    pub(crate) view: View,
    pub(crate) additional: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ExtendedMark {
    pub(crate) mark: Mark,
    pub(crate) name: *mut u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiString {
    data: *mut u8,
    size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiDict {
    size: usize,
    capacity: usize,
    items: *mut Pair,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union ObjectData {
    integer: i64,
    string: ApiString,
    dict: ApiDict,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Object {
    kind: i32,
    data: ObjectData,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pair {
    key: ApiString,
    value: Object,
}
#[repr(C)]
pub struct MarkHost {
    pub values: *const ValueHost,
    pub mbyte: *const crate::value::mbyte::MbyteHost,
    pub cursor: *const crate::cursor::CursorHost,
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub current_tab: *mut *mut c_void,
    pub global_marks: *mut ExtendedMark,
    pub scratch_mark: *mut Mark,
    pub move_copy: *mut Mark,
    pub global_busy: *const i32,
    pub listcmd_busy: *mut bool,
    pub command_flags: *const i32,
    pub jump_flags: *const u32,
    pub win_cursor: usize,
    pub win_pcmark: usize,
    pub win_prevmark: usize,
    pub win_jump: usize,
    pub win_jump_len: usize,
    pub win_jump_idx: usize,
    pub win_tag: usize,
    pub win_tag_len: usize,
    pub win_tag_idx: usize,
    pub win_change_idx: usize,
    pub win_next: usize,
    pub win_skipcol: usize,
    pub win_topline: usize,
    pub buf_named: usize,
    pub buf_last_cursor: usize,
    pub buf_last_insert: usize,
    pub buf_last_change: usize,
    pub buf_prompt: usize,
    pub buf_op_start: usize,
    pub buf_op_end: usize,
    pub buf_visual_start: usize,
    pub buf_visual_end: usize,
    pub buf_visual_mode: usize,
    pub buf_number: usize,
    pub buf_handle: usize,
    pub buf_lines: usize,
    pub buf_fullname: usize,
    pub buf_changes: usize,
    pub buf_changes_len: usize,
    pub tab_firstwin: usize,
    pub first_win: *mut *mut c_void,
    pub tag_fnum: usize,
    pub tag_size: usize,
    pub time: unsafe extern "C" fn() -> u64,
    pub tag_clear: unsafe extern "C" fn(*mut c_void),
    pub paragraph: unsafe extern "C" fn(i32) -> bool,
    pub sentence: unsafe extern "C" fn(i32) -> bool,

    pub name_cmp: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub error: unsafe extern "C" fn(i32) -> *const u8,
    pub first_tab: *const *mut c_void,
    pub saved_cursor: *mut Position,
    pub columns: *const i32,
    pub name_buffer: *mut u8,
    pub name_capacity: usize,
    pub did_title: *mut bool,
    pub win_buffer: usize,
    pub win_old_cursor: usize,
    pub win_old_visual: usize,
    pub win_topfill: usize,
    pub buf_qf: usize,
    pub buf_wininfo_len: usize,
    pub buf_wininfo_data: usize,
    pub info_mark: usize,
    pub tab_next: usize,
    pub tag_pos: usize,
    pub ex_arg: usize,
    pub ex_force: usize,
    pub directory: unsafe extern "C" fn(*mut u8, usize) -> bool,
    pub shorten: unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8,
    pub row: unsafe extern "C" fn(i32, i32, i32, *mut Position),
    pub ui_error: unsafe extern "C" fn(i32, *const u8),
    pub qf_adjust: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, i32, i32, i32) -> bool,
}
const MAXCOL: i32 = 0x7fffffff;
#[path = "marks_retired.rs"]
pub(crate) mod retired;

macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and arguments satisfy the corresponding pinned C contract.
        pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const MarkHost) -> $ret {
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
fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn same(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
fn empty_mark(timestamp: u64) -> Mark {
    Mark {
        position: Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        number: 0,
        timestamp,
        view: View {
            top_offset: MAXCOL,
            skipcol: 0,
        },
        additional: ptr::null_mut(),
    }
}
unsafe fn free_mark(h: &MarkHost, m: Mark) {
    unsafe {
        ((*h.values).free)(m.additional);
    }
}
unsafe fn free_extended(h: &MarkHost, m: ExtendedMark) {
    unsafe {
        ((*h.values).free)(m.name.cast());
        free_mark(h, m.mark);
    }
}
unsafe fn clear_mark(h: &MarkHost, m: *mut Mark, time: u64) {
    unsafe {
        free_mark(h, ptr::read(m));
        ptr::write(m, empty_mark(time));
    }
}
unsafe fn set_mark(_h: &MarkHost, m: *mut Mark, p: Position, num: i32, view: View) {
    unsafe {
        ptr::write(
            m,
            Mark {
                position: p,
                number: num,
                timestamp: crate::os_time::reovim_os_time(),
                view,
                additional: ptr::null_mut(),
            },
        );
    }
}
unsafe fn pos_to_mark(h: &MarkHost, b: *mut c_void, m: *mut Mark, p: Position) -> *mut Mark {
    unsafe {
        let target = if m.is_null() { h.scratch_mark } else { m };
        (*target).number = load(b, h.buf_handle);
        (*target).position = p;
        target
    }
}
export!(reovim_pos_to_mark,pos_to_mark,(b:*mut c_void,m:*mut Mark,p:Position) -> *mut Mark);
unsafe fn api_string(s: &[u8]) -> ApiString {
    ApiString {
        data: s.as_ptr().cast_mut(),
        size: s.len(),
    }
}
unsafe fn do_markset_autocmd(_h: &MarkHost, c: i8, pos: *mut Position, b: *mut c_void) {
    unsafe {
        if !crate::autocmd::dispatch::reovim_autocmd_has_event(
            82,
            &raw const reovim_autocmd_dispatch_host,
        ) {
            return;
        }
        let mut name = [c as u8, 0];
        let mut data = [
            Pair {
                key: api_string(b"name"),
                value: Object {
                    kind: 4,
                    data: ObjectData {
                        string: ApiString {
                            data: name.as_mut_ptr(),
                            size: 1,
                        },
                    },
                },
            },
            Pair {
                key: api_string(b"line"),
                value: Object {
                    kind: 2,
                    data: ObjectData {
                        integer: i64::from((*pos).line),
                    },
                },
            },
            Pair {
                key: api_string(b"col"),
                value: Object {
                    kind: 2,
                    data: ObjectData {
                        integer: i64::from((*pos).col),
                    },
                },
            },
        ];
        let mut obj = Object {
            kind: 6,
            data: ObjectData {
                dict: ApiDict {
                    size: 3,
                    capacity: 3,
                    items: data.as_mut_ptr(),
                },
            },
        };
        crate::autocmd::context::reovim_autocmd_defer(
            82,
            name.as_mut_ptr(),
            ptr::null_mut(),
            -3,
            b,
            ptr::null_mut(),
            (&raw mut obj).cast(),
            &raw const reovim_autocmd_context_host,
        );
    }
}
export!(reovim_do_markset_autocmd,do_markset_autocmd,(c:i8,pos:*mut Position,b:*mut c_void) -> ());
unsafe fn setmark_pos(h: &MarkHost, c: i32, p: *mut Position, num: i32, view: *mut View) -> i32 {
    unsafe {
        let view = if view.is_null() {
            View {
                top_offset: MAXCOL,
                skipcol: 0,
            }
        } else {
            *view
        };
        if c < 0 {
            return 0;
        }
        let w = *h.current_win;
        if c == i32::from(b'\'') || c == i32::from(b'`') {
            if p == field::<Position>(w, h.win_cursor) {
                setpcmark(h);
                *field::<Position>(w, h.win_prevmark) = load(w, h.win_pcmark);
            } else {
                *field::<Position>(w, h.win_pcmark) = *p;
            }
            return 1;
        }
        let b = crate::value::window::reovim_buflist_findnr(num, &raw const reovim_window_host);
        if b.is_null() {
            return 0;
        }
        match c {
            34 => {
                let m = field::<Mark>(b, h.buf_last_cursor);
                free_mark(h, *m);
                set_mark(h, m, *p, load(b, h.buf_number), view);
            }
            91 => *field::<Position>(b, h.buf_op_start) = *p,
            93 => *field::<Position>(b, h.buf_op_end) = *p,
            60 | 62 => {
                *field::<Position>(
                    b,
                    if c == 60 {
                        h.buf_visual_start
                    } else {
                        h.buf_visual_end
                    },
                ) = *p;
                if load::<i32>(b, h.buf_visual_mode) == 0 {
                    *field::<i32>(b, h.buf_visual_mode) = i32::from(b'v');
                }
            }
            58 if is_prompt_buf(b) => {
                let m = field::<Mark>(b, h.buf_prompt);
                free_mark(h, *m);
                set_mark(h, m, *p, load(b, h.buf_number), view);
                return 1;
            }
            97..=122 => {
                let m = field::<Mark>(b, h.buf_named).add((c - 97) as usize);
                free_mark(h, *m);
                set_mark(h, m, *p, num, view);
            }
            65..=90 | 48..=57 => {
                let index = if c <= 57 { c - 48 + 26 } else { c - 65 };
                let m = h.global_marks.add(index as usize);
                free_extended(h, *m);
                (*m).name = ptr::null_mut();
                set_mark(h, &raw mut (*m).mark, *p, num, view);
            }
            _ => return 0,
        }
        do_markset_autocmd(h, c as i8, p, b);
        1
    }
}
export!(reovim_setmark_pos,setmark_pos,(c:i32,p:*mut Position,num:i32,view:*mut View) -> i32);
unsafe fn mark_jumplist_forget_file(h: &MarkHost, w: *mut c_void, num: i32) {
    unsafe {
        let items = field::<ExtendedMark>(w, h.win_jump);
        let len = field::<i32>(w, h.win_jump_len);
        let idx = field::<i32>(w, h.win_jump_idx);
        for i in (0..*len).rev() {
            if (*items.add(i as usize)).mark.number == num {
                free_extended(h, *items.add(i as usize));
                if *idx > i {
                    *idx -= 1;
                }
                *len -= 1;
                ptr::copy(
                    items.add(i as usize + 1),
                    items.add(i as usize),
                    (*len - i) as usize,
                );
            }
        }
    }
}
export!(reovim_mark_jumplist_forget_file,mark_jumplist_forget_file,(w:*mut c_void,num:i32) -> ());
unsafe fn mark_forget_file(h: &MarkHost, w: *mut c_void, num: i32) {
    unsafe {
        mark_jumplist_forget_file(h, w, num);
        let items = field::<u8>(w, h.win_tag);
        let len = field::<i32>(w, h.win_tag_len);
        let idx = field::<i32>(w, h.win_tag_idx);
        for i in (0..*len).rev() {
            let item = items.add(i as usize * h.tag_size).cast::<c_void>();
            if load::<i32>(item, h.tag_fnum) == num {
                (h.tag_clear)(item);
                if *idx > i {
                    *idx -= 1;
                }
                *len -= 1;
                ptr::copy(
                    items.add((i as usize + 1) * h.tag_size),
                    items.add(i as usize * h.tag_size),
                    (*len - i) as usize * h.tag_size,
                );
            }
        }
    }
}
export!(reovim_mark_forget_file,mark_forget_file,(w:*mut c_void,num:i32) -> ());
unsafe fn setpcmark(h: &MarkHost) {
    unsafe {
        if *h.global_busy != 0 || *h.listcmd_busy || *h.command_flags & 0x400 != 0 {
            return;
        }
        let w = *h.current_win;
        *field::<Position>(w, h.win_prevmark) = load(w, h.win_pcmark);
        *field::<Position>(w, h.win_pcmark) = load(w, h.win_cursor);
        let p = field::<Position>(w, h.win_pcmark);
        if (*p).line == 0 {
            (*p).line = 1;
        }
        let len = field::<i32>(w, h.win_jump_len);
        let idx = field::<i32>(w, h.win_jump_idx);
        if *h.jump_flags & 1 != 0 && *idx < *len - 1 {
            *len = *idx + 1;
        }
        let items = field::<ExtendedMark>(w, h.win_jump);
        *len += 1;
        if *len > 100 {
            *len = 100;
            free_extended(h, *items);
            ptr::copy(items.add(1), items, 99);
        }
        *idx = *len;
        let m = items.add((*len - 1) as usize);
        let view = View {
            top_offset: (*p).line - load::<i32>(w, h.win_topline),
            skipcol: load(w, h.win_skipcol),
        };
        (*m).name = ptr::null_mut();
        set_mark(
            h,
            &raw mut (*m).mark,
            *p,
            load(*h.current_buf, h.buf_number),
            view,
        );
    }
}
export!(reovim_setpcmark,setpcmark,() -> ());
unsafe fn checkpcmark(h: &MarkHost) {
    unsafe {
        let w = *h.current_win;
        let prev = field::<Position>(w, h.win_prevmark);
        let p = field::<Position>(w, h.win_pcmark);
        if (*prev).line != 0 && (same(*p, load(w, h.win_cursor)) || (*p).line == 0) {
            *p = *prev;
        }
        (*prev).line = 0;
    }
}
export!(reovim_checkpcmark,checkpcmark,() -> ());
unsafe fn get_changelist(h: &MarkHost, b: *mut c_void, w: *mut c_void, count: i32) -> *mut Mark {
    unsafe {
        let len = load::<i32>(b, h.buf_changes_len);
        if len == 0 {
            return ptr::null_mut();
        }
        let idx = field::<i32>(w, h.win_change_idx);
        let n = *idx;
        let new = if n.wrapping_add(count) < 0 {
            if n == 0 {
                return ptr::null_mut();
            }
            0
        } else if n.wrapping_add(count) >= len {
            if n == len - 1 {
                return ptr::null_mut();
            }
            len - 1
        } else {
            n + count
        };
        *idx = new;
        let m = field::<Mark>(b, h.buf_changes).add(new as usize);
        (*m).number = load(*h.current_buf, h.buf_handle);
        m
    }
}
export!(reovim_get_changelist,get_changelist,(b:*mut c_void,w:*mut c_void,count:i32) -> *mut Mark);
unsafe fn cleanup_jumplist(h: &MarkHost, w: *mut c_void, loadfiles: bool) {
    unsafe {
        let items = field::<ExtendedMark>(w, h.win_jump);
        let len = field::<i32>(w, h.win_jump_len);
        let idx = field::<i32>(w, h.win_jump_idx);
        if loadfiles {
            for i in 0..*len {
                let m = items.add(i as usize);
                if (*m).mark.number == 0 && (*m).mark.position.line != 0 {
                    fname2fnum(h, m);
                }
            }
        }
        let mut to = 0;
        for from in 0..*len {
            if *idx == from {
                *idx = to;
            }
            let m = items.add(from as usize);
            let mut i = from + 1;
            while i < *len {
                let next = items.add(i as usize);
                if (*next).mark.number == (*m).mark.number
                    && (*m).mark.number != 0
                    && (*next).mark.position.line == (*m).mark.position.line
                {
                    break;
                }
                i += 1;
            }
            let mustfree = i < *len && (i == from + 1 || *h.jump_flags & 1 == 0);
            if mustfree {
                ((*h.values).free)((*m).name.cast());
            } else {
                if to != from {
                    ptr::copy_nonoverlapping(m, items.add(to as usize), 1);
                }
                to += 1;
            }
        }
        if *idx == *len {
            *idx = to;
        }
        *len = to;
        if loadfiles && *len != 0 && *idx == *len {
            let m = items.add((*len - 1) as usize);
            if (*m).mark.number == load::<i32>(*h.current_buf, h.buf_number)
                && (*m).mark.position.line == load::<Position>(w, h.win_cursor).line
            {
                ((*h.values).free)((*m).name.cast());
                *len -= 1;
                *idx -= 1;
            }
        }
    }
}
export!(reovim_cleanup_jumplist,cleanup_jumplist,(w:*mut c_void,loadfiles:bool) -> ());
unsafe fn get_jumplist(h: &MarkHost, w: *mut c_void, mut count: i32) -> *mut Mark {
    unsafe {
        cleanup_jumplist(h, w, true);
        let len = field::<i32>(w, h.win_jump_len);
        let idx = field::<i32>(w, h.win_jump_idx);
        if *len == 0 {
            return ptr::null_mut();
        }
        loop {
            if (*idx).wrapping_add(count) < 0 || (*idx).wrapping_add(count) >= *len {
                return ptr::null_mut();
            }
            if *idx == *len {
                setpcmark(h);
                *idx -= 1;
                if (*idx).wrapping_add(count) < 0 {
                    return ptr::null_mut();
                }
            }
            *idx += count;
            let m = field::<ExtendedMark>(w, h.win_jump).add(*idx as usize);
            if (*m).mark.number == 0 {
                fname2fnum(h, m);
            }
            if (*m).mark.number != load::<i32>(*h.current_buf, h.buf_number)
                && crate::value::window::reovim_buflist_findnr(
                    (*m).mark.number,
                    &raw const reovim_window_host,
                )
                .is_null()
            {
                count += if count < 0 { -1 } else { 1 };
                continue;
            }
            return &raw mut (*m).mark;
        }
    }
}
export!(reovim_get_jumplist,get_jumplist,(w:*mut c_void,count:i32) -> *mut Mark);
unsafe fn mark_get_global(h: &MarkHost, resolve: bool, name: i32) -> *mut ExtendedMark {
    unsafe {
        let index = if (48..=57).contains(&name) {
            name - 48 + 26
        } else {
            name - 65
        };
        let m = h.global_marks.add(index as usize);
        if resolve && (*m).mark.number == 0 {
            fname2fnum(h, m);
        }
        m
    }
}
export!(reovim_mark_get_global,mark_get_global,(resolve:bool,name:i32) -> *mut ExtendedMark);
unsafe fn mark_get_visual(h: &MarkHost, b: *mut c_void, name: i32) -> *mut Mark {
    unsafe {
        if name != 60 && name != 62 {
            return ptr::null_mut();
        }
        let start = load::<Position>(b, h.buf_visual_start);
        let end = load::<Position>(b, h.buf_visual_end);
        let p = if ((name == 60) == less(start, end) || end.line == 0) && start.line != 0 {
            start
        } else {
            end
        };
        let m = pos_to_mark(h, b, ptr::null_mut(), p);
        if load::<i32>(b, h.buf_visual_mode) == i32::from(b'V') {
            (*m).position.col = if name == 60 { 0 } else { MAXCOL };
            (*m).position.extra = 0;
        }
        m
    }
}
export!(reovim_mark_get_visual,mark_get_visual,(b:*mut c_void,name:i32) -> *mut Mark);
unsafe fn mark_get_motion(h: &MarkHost, b: *mut c_void, w: *mut c_void, name: i32) -> *mut Mark {
    unsafe {
        let current = *h.current_win;
        let saved = load::<Position>(current, h.win_cursor);
        let busy = *h.listcmd_busy;
        *h.listcmd_busy = true;
        let found = match name {
            123 | 125 => (h.paragraph)(if name == 125 { 1 } else { -1 }),
            40 | 41 => (h.sentence)(if name == 41 { 1 } else { -1 }),
            _ => false,
        };
        let m = if found {
            pos_to_mark(h, b, ptr::null_mut(), load(w, h.win_cursor))
        } else {
            ptr::null_mut()
        };
        *field::<Position>(*h.current_win, h.win_cursor) = saved;
        *h.listcmd_busy = busy;
        m
    }
}
export!(reovim_mark_get_motion,mark_get_motion,(b:*mut c_void,w:*mut c_void,name:i32) -> *mut Mark);
unsafe fn mark_get_local(h: &MarkHost, b: *mut c_void, w: *mut c_void, name: i32) -> *mut Mark {
    unsafe {
        let m = match name {
            97..=122 => field::<Mark>(b, h.buf_named).add((name - 97) as usize),
            91 | 93 => pos_to_mark(
                h,
                b,
                ptr::null_mut(),
                load(
                    b,
                    if name == 91 {
                        h.buf_op_start
                    } else {
                        h.buf_op_end
                    },
                ),
            ),
            60 | 62 => mark_get_visual(h, b, name),
            39 | 96 => pos_to_mark(h, *h.current_buf, ptr::null_mut(), load(w, h.win_pcmark)),
            34 => field(b, h.buf_last_cursor),
            94 => field(b, h.buf_last_insert),
            46 => field(b, h.buf_last_change),
            58 if is_prompt_buf(b) => field(b, h.buf_prompt),
            _ => mark_get_motion(h, b, w, name),
        };
        if !m.is_null() {
            (*m).number = load(b, h.buf_number);
        }
        m
    }
}
export!(reovim_mark_get_local,mark_get_local,(b:*mut c_void,w:*mut c_void,name:i32) -> *mut Mark);
unsafe fn mark_get(
    h: &MarkHost,
    b: *mut c_void,
    w: *mut c_void,
    out: *mut Mark,
    flags: i32,
    name: i32,
) -> *mut Mark {
    unsafe {
        let m = if (65..=90).contains(&name) || (48..=57).contains(&name) {
            let x = mark_get_global(h, flags != 2, name);
            if flags == 0 && (*x).mark.number != load::<i32>(b, h.buf_handle) {
                return pos_to_mark(
                    h,
                    b,
                    ptr::null_mut(),
                    Position {
                        line: 0,
                        col: 0,
                        extra: 0,
                    },
                );
            }
            &raw mut (*x).mark
        } else if name > 0 && name < 126 {
            mark_get_local(h, b, w, name)
        } else {
            ptr::null_mut()
        };
        if !out.is_null() && !m.is_null() {
            ptr::copy(m, out, 1);
            out
        } else {
            m
        }
    }
}
export!(reovim_mark_get,mark_get,(b:*mut c_void,w:*mut c_void,out:*mut Mark,flags:i32,name:i32) -> *mut Mark);
unsafe fn check_bounds(h: &MarkHost, b: *mut c_void, m: *mut Mark, error: *mut *const u8) -> bool {
    unsafe {
        if !b.is_null() && (*m).position.line > load::<i32>(b, h.buf_lines) {
            *error = (h.error)(2);
            return false;
        }
        true
    }
}
unsafe fn mark_check(h: &MarkHost, m: *mut Mark, error: *mut *const u8) -> bool {
    unsafe {
        if m.is_null() {
            *error = (h.error)(0);
            return false;
        }
        if (*m).position.line <= 0 {
            if (*m).position.line == 0 {
                *error = (h.error)(1);
            }
            return false;
        }
        (*m).number != load::<i32>(*h.current_buf, h.buf_handle)
            || check_bounds(h, *h.current_buf, m, error)
    }
}
export!(reovim_mark_check,mark_check,(m:*mut Mark,error:*mut *const u8) -> bool);
unsafe fn switch_to_mark_buf(h: &MarkHost, m: *mut Mark, pcmark: bool) -> i32 {
    unsafe {
        if (*m).number != load::<i32>(*h.current_buf, h.buf_number) {
            if crate::value::window::reovim_buflist_getfile(
                (*m).number,
                (*m).position.line,
                i32::from(pcmark),
                0,
                &raw const reovim_window_host,
            ) == 1
            {
                4
            } else {
                2
            }
        } else {
            0
        }
    }
}
export!(reovim_switch_to_mark_buf,switch_to_mark_buf,(m:*mut Mark,pcmark:bool) -> i32);
unsafe fn mark_view_restore(h: &MarkHost, m: *mut Mark) {
    unsafe {
        if !m.is_null() && (*m).view.top_offset >= 0 {
            let top = (*m).position.line - (*m).view.top_offset;
            if top >= 1 {
                h.topline(*h.current_win, top);
                let skip = if (*m).view.skipcol > 0
                    && !crate::fold::reovim_fold_has(
                        *h.current_win,
                        top,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        &raw const reovim_fold_query_host,
                    )
                    && (*m).view.skipcol < h.tabsize(*h.current_win, top)
                {
                    (*m).view.skipcol
                } else {
                    0
                };
                *field::<i32>(*h.current_win, h.win_skipcol) = skip;
            }
        }
    }
}
export!(reovim_mark_view_restore,mark_view_restore,(m:*mut Mark) -> ());
unsafe fn mark_move_to(h: &MarkHost, mut m: *mut Mark, flags: i32) -> i32 {
    unsafe {
        let mut error = ptr::null();
        if !mark_check(h, m, &mut error) {
            if !error.is_null() {
                ((*h.values).message)(error);
            }
            return 2;
        }
        let mut result = 1;
        if (*m).number != load::<i32>(*h.current_buf, h.buf_handle) {
            ptr::copy_nonoverlapping(m, h.move_copy, 1);
            m = h.move_copy;
            result |= switch_to_mark_buf(h, m, flags & 16 == 0);
            if result & 2 != 0 {
                return result;
            }
            if !check_bounds(h, *h.current_buf, m, &mut error) {
                if !error.is_null() {
                    ((*h.values).message)(error);
                }
                return result | 2;
            }
        } else if flags & 2 != 0 {
            setpcmark(h);
        }
        let prev = load::<Position>(*h.current_win, h.win_cursor);
        let pos = (*m).position;
        *field::<Position>(*h.current_win, h.win_cursor) = pos;
        if flags & 1 != 0 {
            crate::input::edit::motion::reovim_beginline(5, &raw const reovim_insert_motion_host);
        }
        if prev.line != pos.line {
            result |= 16 | 32;
        }
        if prev.col != pos.col {
            result |= 8 | 32;
        }
        if flags & 8 != 0 {
            mark_view_restore(h, m);
        }
        if result & (4 | 32) != 0 {
            crate::cursor::reovim_check_cursor_lnum(*h.current_win, h.cursor);
            crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
        }
        result
    }
}
export!(reovim_mark_move_to,mark_move_to,(m:*mut Mark,flags:i32) -> i32);
unsafe fn getnextmark(h: &MarkHost, start: *mut Position, dir: i32, begin: i32) -> *mut Mark {
    unsafe {
        let mut pos = *start;
        if begin != 0 {
            pos.col = if dir == -1 {
                0
            } else if dir == 1 {
                MAXCOL
            } else {
                pos.col
            };
        }
        let mut result: *mut Mark = ptr::null_mut();
        let marks = field::<Mark>(*h.current_buf, h.buf_named);
        for i in 0..26 {
            let m = marks.add(i);
            if (*m).position.line > 0 {
                let take = if dir == 1 {
                    (result.is_null() || less((*m).position, (*result).position))
                        && less(pos, (*m).position)
                } else {
                    (result.is_null() || less((*result).position, (*m).position))
                        && less((*m).position, pos)
                };
                if take {
                    result = m;
                }
            }
        }
        result
    }
}
export!(reovim_getnextmark,getnextmark,(start:*mut Position,dir:i32,begin:i32) -> *mut Mark);
unsafe fn fmarks_check_one(h: &MarkHost, m: *mut ExtendedMark, name: *mut u8, b: *mut c_void) {
    unsafe {
        if (*m).mark.number == 0 && !(*m).name.is_null() && (h.name_cmp)(name, (*m).name) == 0 {
            (*m).mark.number = load(b, h.buf_number);
            ((*h.values).free)((*m).name.cast());
            (*m).name = ptr::null_mut();
        }
    }
}
export!(reovim_fmarks_check_one,fmarks_check_one,(m:*mut ExtendedMark,name:*mut u8,b:*mut c_void) -> ());
unsafe fn fmarks_check_names(h: &MarkHost, b: *mut c_void) {
    unsafe {
        let name = load::<*mut u8>(b, h.buf_fullname);
        if name.is_null() {
            return;
        }
        for i in 0..36 {
            fmarks_check_one(h, h.global_marks.add(i), name, b);
        }
        let mut w = *h.first_win;
        while !w.is_null() {
            let items = field::<ExtendedMark>(w, h.win_jump);
            for i in 0..load::<i32>(w, h.win_jump_len) {
                fmarks_check_one(h, items.add(i as usize), name, b);
            }
            w = load(w, h.win_next);
        }
    }
}
export!(reovim_fmarks_check_names,fmarks_check_names,(b:*mut c_void) -> ());
unsafe fn clrallmarks(h: &MarkHost, b: *mut c_void, time: u64) {
    unsafe {
        for i in 0..26 {
            clear_mark(h, field::<Mark>(b, h.buf_named).add(i), time);
        }
        clear_mark(h, field(b, h.buf_last_cursor), time);
        (*field::<Mark>(b, h.buf_last_cursor)).position.line = 1;
        clear_mark(h, field(b, h.buf_last_insert), time);
        clear_mark(h, field(b, h.buf_last_change), time);
        (*field::<Position>(b, h.buf_op_start)).line = 0;
        (*field::<Position>(b, h.buf_op_end)).line = 0;
        for i in 0..load::<i32>(b, h.buf_changes_len) {
            clear_mark(h, field::<Mark>(b, h.buf_changes).add(i as usize), time);
        }
        *field::<i32>(b, h.buf_changes_len) = 0;
    }
}
export!(reovim_clrallmarks,clrallmarks,(b:*mut c_void,time:u64) -> ());
unsafe fn copy_jumplist(h: &MarkHost, from: *mut c_void, to: *mut c_void) {
    unsafe {
        let source = field::<ExtendedMark>(from, h.win_jump);
        let target = field::<ExtendedMark>(to, h.win_jump);
        for i in 0..load::<i32>(from, h.win_jump_len) {
            let src = source.add(i as usize);
            let dest = target.add(i as usize);
            ptr::copy_nonoverlapping(src, dest, 1);
            if !(*src).name.is_null() {
                (*dest).name = duplicate(&*h.values, (*src).name, garray::string_len((*src).name));
            }
        }
        *field::<i32>(to, h.win_jump_len) = load(from, h.win_jump_len);
        *field::<i32>(to, h.win_jump_idx) = load(from, h.win_jump_idx);
    }
}
export!(reovim_copy_jumplist,copy_jumplist,(from:*mut c_void,to:*mut c_void) -> ());
unsafe fn mark_jumplist_iter(
    h: &MarkHost,
    iter: *const c_void,
    w: *mut c_void,
    out: *mut ExtendedMark,
) -> *const c_void {
    unsafe {
        let len = load::<i32>(w, h.win_jump_len);
        if iter.is_null() && len == 0 {
            *out = ExtendedMark {
                mark: empty_mark(0),
                name: ptr::null_mut(),
            };
            return ptr::null();
        }
        let items = field::<ExtendedMark>(w, h.win_jump);
        let m = if iter.is_null() {
            items.cast_const()
        } else {
            iter.cast::<ExtendedMark>()
        };
        ptr::copy_nonoverlapping(m, out, 1);
        if m == items.add((len - 1) as usize) {
            ptr::null()
        } else {
            m.add(1).cast()
        }
    }
}
export!(reovim_mark_jumplist_iter,mark_jumplist_iter,(iter:*const c_void,w:*mut c_void,out:*mut ExtendedMark) -> *const c_void);
unsafe fn mark_global_iter(
    h: &MarkHost,
    iter: *const c_void,
    name: *mut i8,
    out: *mut ExtendedMark,
) -> *const c_void {
    unsafe {
        *name = 0;
        let mut index = if iter.is_null() {
            0
        } else {
            iter.cast::<ExtendedMark>().offset_from(h.global_marks) as usize
        };
        while index < 36 && (*h.global_marks.add(index)).mark.position.line == 0 {
            index += 1;
        }
        if index == 36 {
            return ptr::null();
        }
        *name = if index < 26 {
            (b'A' + index as u8) as i8
        } else {
            (b'0' + (index - 26) as u8) as i8
        };
        ptr::copy_nonoverlapping(h.global_marks.add(index), out, 1);
        index += 1;
        while index < 36 {
            if (*h.global_marks.add(index)).mark.position.line != 0 {
                return h.global_marks.add(index).cast();
            }
            index += 1;
        }
        ptr::null()
    }
}
export!(reovim_mark_global_iter,mark_global_iter,(iter:*const c_void,name:*mut i8,out:*mut ExtendedMark) -> *const c_void);
unsafe fn next_buffer_mark(h: &MarkHost, b: *mut c_void, name: *mut i8) -> *const Mark {
    unsafe {
        let offset = match *name as u8 {
            0 => {
                *name = b'"' as i8;
                h.buf_last_cursor
            }
            b'"' => {
                *name = b'^' as i8;
                h.buf_last_insert
            }
            b'^' => {
                *name = b'.' as i8;
                h.buf_last_change
            }
            b'.' => {
                *name = b'a' as i8;
                return field::<Mark>(b, h.buf_named);
            }
            b'z' => return ptr::null(),
            _ => {
                *name += 1;
                return field::<Mark>(b, h.buf_named).add((*name as u8 - b'a') as usize);
            }
        };
        field(b, offset)
    }
}
export!(reovim_next_buffer_mark,next_buffer_mark,(b:*mut c_void,name:*mut i8) -> *const Mark);
unsafe fn mark_buffer_iter(
    h: &MarkHost,
    iter: *const c_void,
    b: *mut c_void,
    name: *mut i8,
    out: *mut Mark,
) -> *const c_void {
    unsafe {
        *name = 0;
        let mut current = if iter.is_null() {
            0
        } else if iter == field::<Mark>(b, h.buf_last_cursor).cast_const().cast() {
            b'"' as i8
        } else if iter == field::<Mark>(b, h.buf_last_insert).cast_const().cast() {
            b'^' as i8
        } else if iter == field::<Mark>(b, h.buf_last_change).cast_const().cast() {
            b'.' as i8
        } else {
            (i32::from(b'a')
                + iter
                    .cast::<Mark>()
                    .offset_from(field::<Mark>(b, h.buf_named)) as i32) as i8
        };
        let mut m = next_buffer_mark(h, b, &mut current);
        while !m.is_null() && (*m).position.line == 0 {
            m = next_buffer_mark(h, b, &mut current);
        }
        if m.is_null() {
            return ptr::null();
        }
        *name = current;
        ptr::copy_nonoverlapping(m, out, 1);
        m.cast()
    }
}
export!(reovim_mark_buffer_iter,mark_buffer_iter,(iter:*const c_void,b:*mut c_void,name:*mut i8,out:*mut Mark) -> *const c_void);
unsafe fn mark_set_global(h: &MarkHost, name: i8, m: ExtendedMark, update: bool) -> bool {
    unsafe {
        let index = match name as u8 {
            b'A'..=b'Z' => name as u8 - b'A',
            b'0'..=b'9' => name as u8 - b'0' + 26,
            _ => return false,
        };
        let target = h.global_marks.add(index as usize);
        if update && m.mark.timestamp <= (*target).mark.timestamp {
            return false;
        }
        if (*target).mark.position.line != 0 {
            free_extended(h, *target);
        }
        *target = m;
        true
    }
}
export!(reovim_mark_set_global,mark_set_global,(name:i8,m:ExtendedMark,update:bool) -> bool);
unsafe fn mark_set_local(h: &MarkHost, name: i8, b: *mut c_void, m: Mark, update: bool) -> bool {
    unsafe {
        let target = match name as u8 {
            b'a'..=b'z' => field::<Mark>(b, h.buf_named).add((name as u8 - b'a') as usize),
            b'"' => field(b, h.buf_last_cursor),
            b'^' => field(b, h.buf_last_insert),
            b':' => field(b, h.buf_prompt),
            b'.' => field(b, h.buf_last_change),
            _ => return false,
        };
        if update && m.timestamp <= (*target).timestamp {
            return false;
        }
        if (*target).position.line != 0 {
            free_mark(h, *target);
        }
        *target = m;
        true
    }
}
export!(reovim_mark_set_local,mark_set_local,(name:i8,b:*mut c_void,m:Mark,update:bool) -> bool);
unsafe fn free_all_marks(h: &MarkHost) {
    unsafe {
        for i in 0..36 {
            let m = h.global_marks.add(i);
            if (*m).mark.position.line != 0 {
                free_extended(h, *m);
            }
        }
        ptr::write_bytes(h.global_marks, 0, 36);
    }
}
export!(reovim_free_all_marks,free_all_marks,() -> ());
unsafe fn mark_mb_adjustpos(h: &MarkHost, b: *mut c_void, p: *mut Position) {
    unsafe {
        if (*p).col > 0 || (*p).extra > 1 {
            let s = crate::storage::memline::reovim_ml_get_buf(
                b,
                (*p).line,
                &raw const reovim_memline_host,
            );
            if *s == 0
                || crate::storage::memline::reovim_ml_get_length(
                    b,
                    (*p).line,
                    &raw const reovim_memline_host,
                ) < (*p).col
            {
                (*p).col = 0;
            } else {
                (*p).col -=
                    crate::value::mbyte::reovim_utf_head_off(s, s.add((*p).col as usize), h.mbyte);
            }
            let text = s.add((*p).col as usize);
            if (*p).extra == 1
                && *text != b'\t'
                && crate::value::mbyte::isprintc_direct(crate::utf8::reovim_utf_ptr2char(text))
                && crate::value::mbyte::ptr2cells_direct(text) > 1
            {
                (*p).extra = 0;
            }
        }
    }
}
/// # Safety
/// Borrowed editor objects and arguments satisfy the corresponding pinned C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mark_mb_adjustpos(
    b: *mut c_void,
    p: *mut Position,
    host: *const MarkHost,
) {
    unsafe { mark_mb_adjustpos(&*host, b, p) }
}
unsafe fn add_mark(
    h: &MarkHost,
    l: *mut List,
    name: *const u8,
    p: *const Position,
    num: i32,
    fname: *const u8,
) -> i32 {
    unsafe {
        if (*p).line <= 0 {
            return 1;
        }
        let v = &*h.values;
        let d = dict_alloc(v);
        list_append_dict(v, l, d);
        let pos = list_alloc(v, -3);
        for n in [
            i64::from(num),
            i64::from((*p).line),
            i64::from(if (*p).col < MAXCOL {
                (*p).col + 1
            } else {
                MAXCOL
            }),
            i64::from((*p).extra),
        ] {
            list_append_number(v, pos, n);
        }
        if dict_add_str_len(v, d, b"mark".as_ptr(), 4, name, -1) == 0
            || dict_add_list(v, d, b"pos".as_ptr(), 3, pos) == 0
            || !fname.is_null() && dict_add_str_len(v, d, b"file".as_ptr(), 4, fname, -1) == 0
        {
            return 0;
        }
        1
    }
}
export!(reovim_add_mark,add_mark,(l:*mut List,name:*const u8,p:*const Position,num:i32,fname:*const u8) -> i32);
unsafe fn get_buf_local_marks(h: &MarkHost, b: *mut c_void, l: *mut List) {
    unsafe {
        let num = load::<i32>(b, h.buf_number);
        let mut name = [b'\'', b' ', 0];
        for i in 0..26 {
            name[1] = b'a' + i as u8;
            add_mark(
                h,
                l,
                name.as_ptr(),
                &raw const (*field::<Mark>(b, h.buf_named).add(i)).position,
                num,
                ptr::null(),
            );
        }
        add_mark(
            h,
            l,
            c"''".as_ptr().cast(),
            field(*h.current_win, h.win_pcmark),
            load(*h.current_buf, h.buf_number),
            ptr::null(),
        );
        for (key, offset) in [
            (b'"', h.buf_last_cursor),
            (b'[', h.buf_op_start),
            (b']', h.buf_op_end),
            (b'^', h.buf_last_insert),
            (b'.', h.buf_last_change),
            (b'<', h.buf_visual_start),
            (b'>', h.buf_visual_end),
        ] {
            name[1] = key;
            add_mark(h, l, name.as_ptr(), field(b, offset), num, ptr::null());
        }
    }
}
export!(reovim_get_buf_local_marks,get_buf_local_marks,(b:*mut c_void,l:*mut List) -> ());
unsafe fn get_global_marks(h: &MarkHost, l: *mut List) {
    unsafe {
        let mut name = [b'\'', b' ', 0];
        for i in 0..36 {
            let m = h.global_marks.add(i);
            let fname = if (*m).mark.number != 0 {
                crate::value::window::reovim_buflist_nr2name(
                    (*m).mark.number,
                    1,
                    1,
                    &raw const reovim_window_host,
                )
            } else {
                (*m).name
            };
            if !fname.is_null() {
                name[1] = if i >= 26 {
                    b'0' + (i - 26) as u8
                } else {
                    b'A' + i as u8
                };
                add_mark(
                    h,
                    l,
                    name.as_ptr(),
                    &raw const (*m).mark.position,
                    (*m).mark.number,
                    fname,
                );
                if (*m).mark.number != 0 {
                    ((*h.values).free)(fname.cast());
                }
            }
        }
    }
}
export!(reovim_get_global_marks,get_global_marks,(l:*mut List) -> ());
unsafe fn bounded_copy(dest: *mut u8, source: *const u8, size: usize) {
    unsafe {
        let mut len = 0;
        while len + 1 < size && *source.add(len) != 0 {
            len += 1;
        }
        ptr::copy_nonoverlapping(source, dest, len);
        *dest.add(len) = 0;
    }
}
unsafe fn fname2fnum(h: &MarkHost, m: *mut ExtendedMark) {
    unsafe {
        let name = (*m).name;
        if name.is_null() {
            return;
        }
        if *name == b'~' && is_pathsep_nocolon(i32::from(*name.add(1))) {
            let len = crate::environment::reovim_expand_env(
                c"~/".as_ptr().cast(),
                h.name_buffer,
                h.name_capacity as i32,
            );
            bounded_copy(h.name_buffer.add(len), name.add(2), h.name_capacity - len);
        } else {
            bounded_copy(h.name_buffer, name, h.name_capacity);
        }
        let io = (*h.mbyte).io;
        (h.directory)(io, (*h.mbyte).io_size);
        let short = (h.shorten)(h.name_buffer, io);
        let _ = crate::value::window::reovim_buflist_new(
            h.name_buffer,
            short,
            1,
            0,
            &raw const reovim_window_host,
        );
    }
}
export!(reovim_fname2fnum,fname2fnum,(m:*mut ExtendedMark) -> ());
unsafe fn mark_line(h: &MarkHost, p: *mut Position, lead: i32) -> *mut u8 {
    unsafe {
        let v = &*h.values;
        if (*p).line == 0 || (*p).line > load::<i32>(*h.current_buf, h.buf_lines) {
            return duplicate(v, c"-invalid-".as_ptr().cast(), 9);
        }
        let mut text = crate::storage::memline::reovim_ml_get_buf(
            *h.current_buf,
            (*p).line,
            &raw const reovim_memline_host,
        );
        while matches!(*text, b' ' | b'\t') {
            text = text.add(1);
        }
        let cap = *h.columns as usize * 5;
        let mut n = 0;
        while n < cap && *text.add(n) != 0 {
            n += 1;
        }
        let s = duplicate(v, text, n);
        let mut p = s;
        let mut width = 0;
        while *p != 0 {
            width += crate::value::mbyte::ptr2cells_direct(p);
            if width >= *h.columns - lead {
                break;
            }
            p = p.add(crate::grapheme::reovim_utfc_ptr2len(p, (*h.mbyte).compose) as usize);
        }
        *p = 0;
        s
    }
}
export!(reovim_mark_line,mark_line,(p:*mut Position,lead:i32) -> *mut u8);
unsafe fn contains(mut s: *const u8, c: i32) -> bool {
    unsafe {
        while *s != 0 {
            if i32::from(*s) == c {
                return true;
            }
            s = s.add(1);
        }
        false
    }
}
unsafe fn show_one_mark(
    h: &MarkHost,
    c: i32,
    arg: *mut u8,
    p: *mut Position,
    name_arg: *mut u8,
    current: i32,
) {
    unsafe {
        if c == -1 {
            if *h.did_title {
                *h.did_title = false;
            } else {
                (h.ui_error)(if arg.is_null() { 0 } else { 1 }, arg);
            }
            return;
        }
        if *(*h.values).got_int || (!arg.is_null() && !contains(arg, c)) || (*p).line == 0 {
            return;
        }
        let mustfree = name_arg.is_null() && current != 0;
        let name = if mustfree {
            mark_line(h, p, 15)
        } else {
            name_arg
        };
        if !crate::message::reovim_message_filtered(name, &raw const reovim_message_core_host) {
            if !*h.did_title {
                crate::message::reovim_msg_puts_title(
                    ((*reovim_message_core_host.prompt_input).translate)(
                        c"\nmark line  col file/text".as_ptr().cast(),
                    ),
                    &raw const reovim_message_core_host,
                );
                *h.did_title = true;
            }
            crate::message::reovim_msg_putchar(10, &raw const reovim_message_core_host);
            if !*(*h.values).got_int {
                (h.row)(0, c, 0, p);
                if !name.is_null() {
                    crate::message::reovim_msg_outtrans(
                        name,
                        if current != 0 { 4 } else { 0 },
                        false,
                        &raw const reovim_message_core_host,
                    );
                }
            }
        }
        if mustfree {
            ((*h.values).free)(name.cast());
        }
    }
}
export!(reovim_show_one_mark,show_one_mark,(c:i32,arg:*mut u8,p:*mut Position,name_arg:*mut u8,current:i32) -> ());
unsafe fn ex_marks(h: &MarkHost, eap: *mut c_void) {
    unsafe {
        let mut arg = load::<*mut u8>(eap, h.ex_arg);
        if !arg.is_null() && *arg == 0 {
            arg = ptr::null_mut();
        }
        crate::message::reovim_msg_ext_set_kind(
            c"list_cmd".as_ptr().cast(),
            &raw const reovim_message_core_host,
        );
        show_one_mark(
            h,
            39,
            arg,
            field(*h.current_win, h.win_pcmark),
            ptr::null_mut(),
            1,
        );
        for i in 0..26 {
            show_one_mark(
                h,
                i as i32 + 97,
                arg,
                &raw mut (*field::<Mark>(*h.current_buf, h.buf_named).add(i)).position,
                ptr::null_mut(),
                1,
            );
        }
        for i in 0..36 {
            let m = h.global_marks.add(i);
            let name = if (*m).mark.number != 0 {
                fm_getname(h, &raw mut (*m).mark, 15)
            } else {
                (*m).name
            };
            if !name.is_null() {
                show_one_mark(
                    h,
                    if i >= 26 {
                        i as i32 - 26 + 48
                    } else {
                        i as i32 + 65
                    },
                    arg,
                    &raw mut (*m).mark.position,
                    name,
                    i32::from((*m).mark.number == load::<i32>(*h.current_buf, h.buf_number)),
                );
                if (*m).mark.number != 0 {
                    ((*h.values).free)(name.cast());
                }
            }
        }
        for (key, off) in [
            (34, h.buf_last_cursor),
            (91, h.buf_op_start),
            (93, h.buf_op_end),
            (94, h.buf_last_insert),
            (46, h.buf_last_change),
        ] {
            show_one_mark(h, key, arg, field(*h.current_buf, off), ptr::null_mut(), 1);
        }
        if is_prompt_buf(*h.current_buf) {
            show_one_mark(
                h,
                58,
                arg,
                field(*h.current_buf, h.buf_prompt),
                ptr::null_mut(),
                1,
            );
        }
        let start = field::<Position>(*h.current_buf, h.buf_visual_start);
        let end = field::<Position>(*h.current_buf, h.buf_visual_end);
        let pos = if (less(*start, *end) || (*end).line == 0) && (*start).line != 0 {
            start
        } else {
            end
        };
        show_one_mark(h, 60, arg, pos, ptr::null_mut(), 1);
        show_one_mark(
            h,
            62,
            arg,
            if pos == start { end } else { start },
            ptr::null_mut(),
            1,
        );
        show_one_mark(h, -1, arg, ptr::null_mut(), ptr::null_mut(), 0);
    }
}
export!(reovim_ex_marks,ex_marks,(eap:*mut c_void) -> ());
unsafe fn ex_delmarks(h: &MarkHost, eap: *mut c_void) {
    unsafe {
        let arg = load::<*mut u8>(eap, h.ex_arg);
        let force = load::<i32>(eap, h.ex_force) != 0;
        let mut pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        if *arg == 0 && force {
            for i in 0..26 {
                if (*field::<Mark>(*h.current_buf, h.buf_named).add(i))
                    .position
                    .line
                    != 0
                {
                    do_markset_autocmd(h, (i as u8 + b'a') as i8, &mut pos, *h.current_buf);
                }
            }
            for (key, off) in [
                (b'"', h.buf_last_cursor),
                (b'^', h.buf_last_insert),
                (b'.', h.buf_last_change),
                (b'[', h.buf_op_start),
                (b']', h.buf_op_end),
            ] {
                if (*field::<Position>(*h.current_buf, off)).line != 0 {
                    do_markset_autocmd(h, key as i8, &mut pos, *h.current_buf);
                }
            }
            clrallmarks(h, *h.current_buf, crate::os_time::reovim_os_time());
            return;
        }
        if force {
            (h.ui_error)(2, ptr::null());
            return;
        }
        if *arg == 0 {
            (h.ui_error)(3, ptr::null());
            return;
        }
        let time = crate::os_time::reovim_os_time();
        let mut p = arg;
        while *p != 0 {
            let c = *p;
            let lower = c.is_ascii_lowercase();
            let digit = c.is_ascii_digit();
            if lower || digit || c.is_ascii_uppercase() {
                let from = c;
                let to;
                if *p.add(1) == b'-' {
                    to = *p.add(2);
                    if !(if lower {
                        to.is_ascii_lowercase()
                    } else if digit {
                        to.is_ascii_digit()
                    } else {
                        to.is_ascii_uppercase()
                    }) || to < from
                    {
                        (h.ui_error)(4, p);
                        return;
                    }
                    p = p.add(2);
                } else {
                    to = from;
                }
                for key in from..=to {
                    if lower {
                        let m =
                            field::<Mark>(*h.current_buf, h.buf_named).add((key - b'a') as usize);
                        if (*m).position.line != 0 {
                            do_markset_autocmd(h, key as i8, &mut pos, *h.current_buf);
                        }
                        (*m).position.line = 0;
                        (*m).timestamp = time;
                    } else {
                        let index = if digit { key - b'0' + 26 } else { key - b'A' };
                        let m = h.global_marks.add(index as usize);
                        if (*m).mark.position.line != 0 {
                            let b = crate::value::window::reovim_buflist_findnr(
                                (*m).mark.number,
                                &raw const reovim_window_host,
                            );
                            do_markset_autocmd(
                                h,
                                key as i8,
                                &mut pos,
                                if b.is_null() { *h.current_buf } else { b },
                            );
                        }
                        (*m).mark.position.line = 0;
                        (*m).mark.number = 0;
                        (*m).mark.timestamp = time;
                        ((*h.values).free)((*m).name.cast());
                        (*m).name = ptr::null_mut();
                    }
                }
            } else {
                let (off, full) = match c {
                    b'"' => (h.buf_last_cursor, true),
                    b'^' => (h.buf_last_insert, true),
                    b'.' => (h.buf_last_change, true),
                    b'[' => (h.buf_op_start, false),
                    b']' => (h.buf_op_end, false),
                    b'<' => (h.buf_visual_start, false),
                    b'>' => (h.buf_visual_end, false),
                    b':' | b' ' => {
                        p = p.add(1);
                        continue;
                    }
                    _ => {
                        (h.ui_error)(4, p);
                        return;
                    }
                };
                let target = field::<Position>(*h.current_buf, off);
                if (*target).line != 0 {
                    do_markset_autocmd(h, c as i8, &mut pos, *h.current_buf);
                }
                if full {
                    clear_mark(h, target.cast(), time);
                } else {
                    (*target).line = 0;
                }
            }
            p = p.add(1);
        }
    }
}
export!(reovim_ex_delmarks,ex_delmarks,(eap:*mut c_void) -> ());
unsafe fn ex_jumps(h: &MarkHost, _eap: *mut c_void) {
    unsafe {
        cleanup_jumplist(h, *h.current_win, true);
        crate::message::reovim_msg_ext_set_kind(
            c"list_cmd".as_ptr().cast(),
            &raw const reovim_message_core_host,
        );
        crate::message::reovim_msg_puts_title(
            ((*reovim_message_core_host.prompt_input).translate)(
                c"\n jump line  col file/text".as_ptr().cast(),
            ),
            &raw const reovim_message_core_host,
        );
        let mut i = 0;
        while i < load::<i32>(*h.current_win, h.win_jump_len) && !*(*h.values).got_int {
            let m = field::<ExtendedMark>(*h.current_win, h.win_jump).add(i as usize);
            if (*m).mark.position.line != 0 {
                let mut name = fm_getname(h, &raw mut (*m).mark, 16);
                if name.is_null() && i == load::<i32>(*h.current_win, h.win_jump_idx) {
                    name = duplicate(&*h.values, c"-invalid-".as_ptr().cast(), 9);
                }
                if name.is_null()
                    || crate::message::reovim_message_filtered(
                        name,
                        &raw const reovim_message_core_host,
                    )
                {
                    ((*h.values).free)(name.cast());
                    i += 1;
                    continue;
                }
                crate::message::reovim_msg_putchar(10, &raw const reovim_message_core_host);
                if *(*h.values).got_int {
                    ((*h.values).free)(name.cast());
                    break;
                }
                let idx = load::<i32>(*h.current_win, h.win_jump_idx);
                (h.row)(
                    1,
                    if i == idx { 62 } else { 32 },
                    (i - idx).abs(),
                    &raw mut (*m).mark.position,
                );
                crate::message::reovim_msg_outtrans(
                    name,
                    if (*m).mark.number == load::<i32>(*h.current_buf, h.buf_number) {
                        4
                    } else {
                        0
                    },
                    false,
                    &raw const reovim_message_core_host,
                );
                ((*h.values).free)(name.cast());
                crate::input::os::reovim_os_breakcheck(&raw const reovim_os_input_host);
            }
            i += 1;
        }
        if load::<i32>(*h.current_win, h.win_jump_idx)
            == load::<i32>(*h.current_win, h.win_jump_len)
        {
            crate::message::reovim_msg_puts(
                c"\n>".as_ptr().cast(),
                &raw const reovim_message_core_host,
            );
        }
    }
}
export!(reovim_ex_jumps,ex_jumps,(eap:*mut c_void) -> ());
unsafe fn ex_changes(h: &MarkHost, _eap: *mut c_void) {
    unsafe {
        crate::message::reovim_msg_ext_set_kind(
            c"list_cmd".as_ptr().cast(),
            &raw const reovim_message_core_host,
        );
        crate::message::reovim_msg_puts_title(
            ((*reovim_message_core_host.prompt_input).translate)(
                c"\nchange line  col text".as_ptr().cast(),
            ),
            &raw const reovim_message_core_host,
        );
        let mut i = 0;
        while i < load::<i32>(*h.current_buf, h.buf_changes_len) && !*(*h.values).got_int {
            let p =
                &raw mut (*field::<Mark>(*h.current_buf, h.buf_changes).add(i as usize)).position;
            if (*p).line != 0 {
                crate::message::reovim_msg_putchar(10, &raw const reovim_message_core_host);
                if *(*h.values).got_int {
                    break;
                }
                let idx = load::<i32>(*h.current_win, h.win_change_idx);
                (h.row)(2, if i == idx { 62 } else { 32 }, (i - idx).abs(), p);
                let name = mark_line(h, p, 17);
                crate::message::reovim_msg_outtrans(
                    name,
                    4,
                    false,
                    &raw const reovim_message_core_host,
                );
                ((*h.values).free)(name.cast());
                crate::input::os::reovim_os_breakcheck(&raw const reovim_os_input_host);
            }
            i += 1;
        }
        if load::<i32>(*h.current_win, h.win_change_idx)
            == load::<i32>(*h.current_buf, h.buf_changes_len)
        {
            crate::message::reovim_msg_puts(
                c"\n>".as_ptr().cast(),
                &raw const reovim_message_core_host,
            );
        }
    }
}
export!(reovim_ex_changes,ex_changes,(eap:*mut c_void) -> ());
#[derive(Clone, Copy)]
struct LineShift {
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
}
impl LineShift {
    unsafe fn line<const NODEL: bool>(self, p: *mut i32) {
        unsafe {
            if *p >= self.first && *p <= self.last {
                *p = if self.amount == MAXCOL {
                    if NODEL { self.first } else { 0 }
                } else {
                    (*p).wrapping_add(self.amount)
                };
            } else if self.after != 0 && *p > self.last {
                *p = (*p).wrapping_add(self.after);
            }
        }
    }
    unsafe fn cursor(self, p: *mut Position) {
        unsafe {
            if (*p).line >= self.first && (*p).line <= self.last {
                if self.amount == MAXCOL {
                    (*p).line = (self.first - 1).max(1);
                    (*p).col = 0;
                } else {
                    (*p).line = (*p).line.wrapping_add(self.amount);
                }
            } else if self.after != 0 && (*p).line > self.last {
                (*p).line = (*p).line.wrapping_add(self.after);
            }
        }
    }
}
unsafe fn all_windows(h: &MarkHost, mut visit: impl FnMut(*mut c_void)) {
    unsafe {
        let mut tab = *h.first_tab;
        while !tab.is_null() {
            let mut win = if tab == *h.current_tab {
                *h.first_win
            } else {
                load::<*mut c_void>(tab, h.tab_firstwin)
            };
            while !win.is_null() {
                visit(win);
                win = load(win, h.win_next);
            }
            tab = load(tab, h.tab_next);
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn mark_adjust_buf(
    h: &MarkHost,
    b: *mut c_void,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    adjust_folds: bool,
    mode: i32,
    op: i32,
) {
    unsafe {
        let num = load::<i32>(b, h.buf_number);
        if last < first && after == 0 {
            return;
        }
        let shift = LineShift {
            first,
            last,
            amount,
            after,
        };
        let api = mode == 1;
        let term = mode == 2;
        if *h.command_flags & 0x800 == 0 {
            for i in 0..26 {
                shift.line::<false>(&raw mut (*field::<Mark>(b, h.buf_named).add(i)).position.line);
                let m = h.global_marks.add(i);
                if (*m).mark.number == num {
                    shift.line::<true>(&raw mut (*m).mark.position.line);
                }
            }
            for i in 26..36 {
                let m = h.global_marks.add(i);
                if (*m).mark.number == num {
                    shift.line::<true>(&raw mut (*m).mark.position.line);
                }
            }
            shift.line::<false>(&raw mut (*field::<Mark>(b, h.buf_last_insert)).position.line);
            shift.line::<false>(&raw mut (*field::<Mark>(b, h.buf_last_change)).position.line);
            let p = &raw mut (*field::<Mark>(b, h.buf_last_cursor)).position;
            if !same(
                *p,
                Position {
                    line: 1,
                    col: 0,
                    extra: 0,
                },
            ) && (!term || (*p).line < load::<i32>(b, h.buf_lines))
            {
                shift.line::<false>(&raw mut (*p).line);
            }
            if is_prompt_buf(b) {
                shift.line::<true>(&raw mut (*field::<Mark>(b, h.buf_prompt)).position.line);
            }
            for i in 0..load::<i32>(b, h.buf_changes_len) {
                shift.line::<true>(
                    &raw mut (*field::<Mark>(b, h.buf_changes).add(i as usize))
                        .position
                        .line,
                );
            }
            for off in [h.buf_visual_start, h.buf_visual_end] {
                shift.line::<true>(&raw mut (*field::<Position>(b, off)).line);
            }
            if !(h.qf_adjust)(b, ptr::null_mut(), first, last, amount, after) {
                *field::<i32>(b, h.buf_qf) &= !1;
            }
            let mut found = false;
            all_windows(h, |w| {
                found |= (h.qf_adjust)(b, w, first, last, amount, after);
            });
            if !found {
                *field::<i32>(b, h.buf_qf) &= !2;
            }
        }
        if op != 0 {
            crate::extmark::abi::reovim_em_extmark_adjust(
                b,
                first,
                last,
                amount,
                after,
                op,
                &raw const reovim_extmark_host,
            );
        }
        if load::<*mut c_void>(*h.current_win, h.win_buffer) == b {
            for off in [h.win_pcmark, h.win_prevmark] {
                shift.line::<false>(&raw mut (*field::<Position>(*h.current_win, off)).line);
            }
            if (*h.saved_cursor).line != 0 {
                shift.line::<true>(&raw mut (*h.saved_cursor).line);
            }
        }
        all_windows(h, |w| {
            if *h.command_flags & 0x800 == 0 {
                for i in 0..load::<i32>(w, h.win_jump_len) {
                    let m = field::<ExtendedMark>(w, h.win_jump).add(i as usize);
                    if (*m).mark.number == num {
                        shift.line::<true>(&raw mut (*m).mark.position.line);
                    }
                }
            }
            if load::<*mut c_void>(w, h.win_buffer) == b {
                if *h.command_flags & 0x800 == 0 {
                    let tags = field::<u8>(w, h.win_tag);
                    for i in 0..load::<i32>(w, h.win_tag_len) {
                        let t = tags.add(i as usize * h.tag_size).cast();
                        if load::<i32>(t, h.tag_fnum) == num {
                            shift.line::<true>(&raw mut (*field::<Position>(t, h.tag_pos)).line);
                        }
                    }
                }
                if load::<i32>(w, h.win_old_cursor) != 0 {
                    shift.line::<true>(field(w, h.win_old_cursor));
                    shift.line::<true>(field(w, h.win_old_visual));
                }
                let cursor = field::<Position>(w, h.win_cursor);
                if api
                    || (if term {
                        (*cursor).line < load::<i32>(b, h.buf_lines)
                    } else {
                        w != *h.current_win
                    })
                {
                    let top = field::<i32>(w, h.win_topline);
                    if *top >= first && *top <= last {
                        if amount == MAXCOL {
                            if !(api && after > first - last - 1) {
                                *top = (first - 1).max(1);
                            }
                        } else if *top > first {
                            *top = (*top).wrapping_add(amount);
                        }
                        *field::<i32>(w, h.win_topfill) = 0;
                    } else if after != 0 && *top > last + i32::from(api && last < first) {
                        *top = (*top).wrapping_add(after);
                        *field::<i32>(w, h.win_topfill) = 0;
                    }
                }
                if !api
                    && (if term {
                        (*cursor).line < load::<i32>(b, h.buf_lines)
                    } else {
                        w != *h.current_win
                    })
                {
                    shift.cursor(cursor);
                }
                if adjust_folds {
                    crate::fold::reovim_fold_adjust(
                        w,
                        first,
                        last,
                        amount,
                        after,
                        &raw const reovim_fold_host,
                    );
                }
            }
        });
        crate::diff::reovim_diff_mark_adjust(b, first, last, amount, after);
        let items = load::<*mut *mut c_void>(b, h.buf_wininfo_data);
        for i in 0..load::<usize>(b, h.buf_wininfo_len) {
            let p = field::<Position>(*items.add(i), h.info_mark);
            if !term || (*p).line < load::<i32>(b, h.buf_lines) {
                shift.cursor(p);
            }
        }
    }
}
export!(reovim_mark_adjust_buf,mark_adjust_buf,(b:*mut c_void,first:i32,last:i32,amount:i32,after:i32,adjust_folds:bool,mode:i32,op:i32) -> ());
#[derive(Clone, Copy)]
struct ColumnShift {
    line: i32,
    mincol: i32,
    line_amount: i32,
    col_amount: i32,
    spaces: i32,
}
impl ColumnShift {
    unsafe fn adjust(self, p: *mut Position) {
        unsafe {
            if (*p).line == self.line && (*p).col >= self.mincol {
                (*p).line = (*p).line.wrapping_add(self.line_amount);
                (*p).col = if self.col_amount < 0 && (*p).col <= -self.col_amount {
                    0
                } else if (*p).col < self.spaces {
                    self.col_amount + self.spaces
                } else {
                    (*p).col.wrapping_add(self.col_amount)
                };
            }
        }
    }
}
unsafe fn mark_col_adjust(
    h: &MarkHost,
    line: i32,
    mincol: i32,
    line_amount: i32,
    col_amount: i32,
    spaces: i32,
) {
    unsafe {
        let b = *h.current_buf;
        let num = load::<i32>(b, h.buf_number);
        if col_amount == 0 && line_amount == 0 || *h.command_flags & 0x800 != 0 {
            return;
        }
        let shift = ColumnShift {
            line,
            mincol,
            line_amount,
            col_amount,
            spaces,
        };
        for i in 0..26 {
            shift.adjust(&raw mut (*field::<Mark>(b, h.buf_named).add(i)).position);
            let m = h.global_marks.add(i);
            if (*m).mark.number == num {
                shift.adjust(&raw mut (*m).mark.position);
            }
        }
        for i in 26..36 {
            let m = h.global_marks.add(i);
            if (*m).mark.number == num {
                shift.adjust(&raw mut (*m).mark.position);
            }
        }
        for off in [h.buf_last_insert, h.buf_last_change] {
            shift.adjust(&raw mut (*field::<Mark>(b, off)).position);
        }
        if is_prompt_buf(b) {
            shift.adjust(&raw mut (*field::<Mark>(b, h.buf_prompt)).position);
        }
        for i in 0..load::<i32>(b, h.buf_changes_len) {
            shift.adjust(&raw mut (*field::<Mark>(b, h.buf_changes).add(i as usize)).position);
        }
        for off in [h.buf_visual_start, h.buf_visual_end] {
            shift.adjust(field(b, off));
        }
        for off in [h.win_pcmark, h.win_prevmark] {
            shift.adjust(field(*h.current_win, off));
        }
        shift.adjust(h.saved_cursor);
        let mut w = *h.first_win;
        while !w.is_null() {
            for i in 0..load::<i32>(w, h.win_jump_len) {
                let m = field::<ExtendedMark>(w, h.win_jump).add(i as usize);
                if (*m).mark.number == num {
                    shift.adjust(&raw mut (*m).mark.position);
                }
            }
            if load::<*mut c_void>(w, h.win_buffer) == *h.current_buf {
                let tags = field::<u8>(w, h.win_tag);
                for i in 0..load::<i32>(w, h.win_tag_len) {
                    let t = tags.add(i as usize * h.tag_size).cast();
                    if load::<i32>(t, h.tag_fnum) == num {
                        shift.adjust(field(t, h.tag_pos));
                    }
                }
                if w != *h.current_win {
                    shift.adjust(field(w, h.win_cursor));
                }
            }
            w = load(w, h.win_next);
        }
    }
}
export!(reovim_mark_col_adjust,mark_col_adjust,(line:i32,mincol:i32,line_amount:i32,col_amount:i32,spaces:i32) -> ());
unsafe fn mark_view_make(h: &MarkHost, w: *const c_void, p: Position) -> View {
    unsafe {
        let w = w.cast_mut();
        View {
            top_offset: p.line.wrapping_sub(load::<i32>(w, h.win_topline)),
            skipcol: load(w, h.win_skipcol),
        }
    }
}
export!(reovim_mark_view_make,mark_view_make,(w:*const c_void,p:Position) -> View);
unsafe fn setmark(h: &MarkHost, c: i32) -> i32 {
    unsafe {
        let w = *h.current_win;
        let cursor = field::<Position>(w, h.win_cursor);
        let mut view = mark_view_make(h, w, *cursor);
        setmark_pos(
            h,
            c,
            cursor,
            load(*h.current_buf, h.buf_number),
            &raw mut view,
        )
    }
}
export!(reovim_setmark,setmark,(c:i32) -> i32);
export!(reovim_free_fmark,free_mark,(m:Mark) -> ());
export!(reovim_free_xfmark,free_extended,(m:ExtendedMark) -> ());
export!(reovim_clear_fmark,clear_mark,(m:*mut Mark,time:u64) -> ());
export!(reovim_mark_check_line_bounds,check_bounds,(b:*mut c_void,m:*mut Mark,error:*mut *const u8) -> bool);
/// Name of the file a mark is in: the line text for the current buffer,
/// otherwise the host's buffer-list name.
unsafe fn fm_getname(h: &MarkHost, m: *mut Mark, lead: i32) -> *mut u8 {
    unsafe {
        if (*m).number == load::<i32>(*h.current_buf, h.buf_number) {
            return mark_line(h, &raw mut (*m).position, lead);
        }
        crate::value::window::reovim_buflist_nr2name(
            (*m).number,
            0,
            1,
            &raw const reovim_window_host,
        )
    }
}
export!(reovim_fm_getname,fm_getname,(m:*mut Mark,lead:i32) -> *mut u8);
unsafe fn free_jumplist(h: &MarkHost, w: *mut c_void) {
    unsafe {
        for i in 0..load::<i32>(w, h.win_jump_len) {
            free_extended(
                h,
                ptr::read(field::<ExtendedMark>(w, h.win_jump).add(i as usize)),
            );
        }
        *field::<i32>(w, h.win_jump_len) = 0;
    }
}
export!(reovim_free_jumplist,free_jumplist,(w:*mut c_void) -> ());
unsafe fn ex_clearjumps(h: &MarkHost, _eap: *mut c_void) {
    unsafe {
        let w = *h.current_win;
        free_jumplist(h, w);
        *field::<i32>(w, h.win_jump_len) = 0;
        *field::<i32>(w, h.win_jump_idx) = 0;
    }
}
export!(reovim_ex_clearjumps,ex_clearjumps,(eap:*mut c_void) -> ());
unsafe fn mark_adjust(h: &MarkHost, first: i32, last: i32, amount: i32, after: i32, op: i32) {
    unsafe { mark_adjust_buf(h, *h.current_buf, first, last, amount, after, true, 0, op) }
}
export!(reovim_mark_adjust,mark_adjust,(first:i32,last:i32,amount:i32,after:i32,op:i32) -> ());
unsafe fn mark_adjust_nofold(
    h: &MarkHost,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    op: i32,
) {
    unsafe { mark_adjust_buf(h, *h.current_buf, first, last, amount, after, false, 0, op) }
}
export!(reovim_mark_adjust_nofold,mark_adjust_nofold,(first:i32,last:i32,amount:i32,after:i32,op:i32) -> ());
unsafe fn set_last_cursor(h: &MarkHost, w: *mut c_void) {
    unsafe {
        let b = load::<*mut c_void>(w, h.win_buffer);
        if !b.is_null() {
            let m = field::<Mark>(b, h.buf_last_cursor);
            free_mark(h, ptr::read(m));
            set_mark(
                h,
                m,
                load(w, h.win_cursor),
                0,
                View {
                    top_offset: MAXCOL,
                    skipcol: 0,
                },
            );
        }
    }
}
export!(reovim_set_last_cursor,set_last_cursor,(w:*mut c_void) -> ());
unsafe fn get_raw_global_mark(h: &MarkHost, name: i8) -> ExtendedMark {
    unsafe { ptr::read(mark_get_global(h, false, i32::from(name))) }
}
export!(reovim_get_raw_global_mark,get_raw_global_mark,(name:i8) -> ExtendedMark);

/// # Safety
/// Output is writable for capacity usize values, or null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mark_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<View>(),
        core::mem::align_of::<View>(),
        core::mem::offset_of!(View, top_offset),
        core::mem::offset_of!(View, skipcol),
        core::mem::size_of::<Mark>(),
        core::mem::align_of::<Mark>(),
        core::mem::offset_of!(Mark, position),
        core::mem::offset_of!(Mark, number),
        core::mem::offset_of!(Mark, timestamp),
        core::mem::offset_of!(Mark, view),
        core::mem::offset_of!(Mark, additional),
        core::mem::size_of::<ExtendedMark>(),
        core::mem::align_of::<ExtendedMark>(),
        core::mem::offset_of!(ExtendedMark, mark),
        core::mem::offset_of!(ExtendedMark, name),
        core::mem::size_of::<ApiString>(),
        core::mem::align_of::<ApiString>(),
        core::mem::offset_of!(ApiString, data),
        core::mem::offset_of!(ApiString, size),
        core::mem::size_of::<ApiDict>(),
        core::mem::align_of::<ApiDict>(),
        core::mem::offset_of!(ApiDict, size),
        core::mem::offset_of!(ApiDict, capacity),
        core::mem::offset_of!(ApiDict, items),
        core::mem::size_of::<ObjectData>(),
        core::mem::align_of::<ObjectData>(),
        core::mem::offset_of!(ObjectData, integer),
        core::mem::offset_of!(ObjectData, string),
        core::mem::offset_of!(ObjectData, dict),
        core::mem::size_of::<Object>(),
        core::mem::align_of::<Object>(),
        core::mem::offset_of!(Object, kind),
        core::mem::offset_of!(Object, data),
        core::mem::size_of::<Pair>(),
        core::mem::align_of::<Pair>(),
        core::mem::offset_of!(Pair, key),
        core::mem::offset_of!(Pair, value),
        core::mem::size_of::<MarkHost>(),
        core::mem::align_of::<MarkHost>(),
        core::mem::offset_of!(MarkHost, values),
        core::mem::offset_of!(MarkHost, mbyte),
        core::mem::offset_of!(MarkHost, cursor),
        core::mem::offset_of!(MarkHost, current_buf),
        core::mem::offset_of!(MarkHost, current_win),
        core::mem::offset_of!(MarkHost, current_tab),
        core::mem::offset_of!(MarkHost, global_marks),
        core::mem::offset_of!(MarkHost, scratch_mark),
        core::mem::offset_of!(MarkHost, move_copy),
        core::mem::offset_of!(MarkHost, global_busy),
        core::mem::offset_of!(MarkHost, listcmd_busy),
        core::mem::offset_of!(MarkHost, command_flags),
        core::mem::offset_of!(MarkHost, jump_flags),
        core::mem::offset_of!(MarkHost, win_cursor),
        core::mem::offset_of!(MarkHost, win_pcmark),
        core::mem::offset_of!(MarkHost, win_prevmark),
        core::mem::offset_of!(MarkHost, win_jump),
        core::mem::offset_of!(MarkHost, win_jump_len),
        core::mem::offset_of!(MarkHost, win_jump_idx),
        core::mem::offset_of!(MarkHost, win_tag),
        core::mem::offset_of!(MarkHost, win_tag_len),
        core::mem::offset_of!(MarkHost, win_tag_idx),
        core::mem::offset_of!(MarkHost, win_change_idx),
        core::mem::offset_of!(MarkHost, win_next),
        core::mem::offset_of!(MarkHost, win_skipcol),
        core::mem::offset_of!(MarkHost, win_topline),
        core::mem::offset_of!(MarkHost, buf_named),
        core::mem::offset_of!(MarkHost, buf_last_cursor),
        core::mem::offset_of!(MarkHost, buf_last_insert),
        core::mem::offset_of!(MarkHost, buf_last_change),
        core::mem::offset_of!(MarkHost, buf_prompt),
        core::mem::offset_of!(MarkHost, buf_op_start),
        core::mem::offset_of!(MarkHost, buf_op_end),
        core::mem::offset_of!(MarkHost, buf_visual_start),
        core::mem::offset_of!(MarkHost, buf_visual_end),
        core::mem::offset_of!(MarkHost, buf_visual_mode),
        core::mem::offset_of!(MarkHost, buf_number),
        core::mem::offset_of!(MarkHost, buf_handle),
        core::mem::offset_of!(MarkHost, buf_lines),
        core::mem::offset_of!(MarkHost, buf_fullname),
        core::mem::offset_of!(MarkHost, buf_changes),
        core::mem::offset_of!(MarkHost, buf_changes_len),
        core::mem::offset_of!(MarkHost, tab_firstwin),
        core::mem::offset_of!(MarkHost, first_win),
        core::mem::offset_of!(MarkHost, tag_fnum),
        core::mem::offset_of!(MarkHost, tag_size),
        core::mem::offset_of!(MarkHost, time),
        core::mem::offset_of!(MarkHost, tag_clear),
        core::mem::offset_of!(MarkHost, paragraph),
        core::mem::offset_of!(MarkHost, sentence),
        core::mem::offset_of!(MarkHost, name_cmp),
        core::mem::offset_of!(MarkHost, error),
        core::mem::offset_of!(MarkHost, first_tab),
        core::mem::offset_of!(MarkHost, saved_cursor),
        core::mem::offset_of!(MarkHost, columns),
        core::mem::offset_of!(MarkHost, name_buffer),
        core::mem::offset_of!(MarkHost, name_capacity),
        core::mem::offset_of!(MarkHost, did_title),
        core::mem::offset_of!(MarkHost, win_buffer),
        core::mem::offset_of!(MarkHost, win_old_cursor),
        core::mem::offset_of!(MarkHost, win_old_visual),
        core::mem::offset_of!(MarkHost, win_topfill),
        core::mem::offset_of!(MarkHost, buf_qf),
        core::mem::offset_of!(MarkHost, buf_wininfo_len),
        core::mem::offset_of!(MarkHost, buf_wininfo_data),
        core::mem::offset_of!(MarkHost, info_mark),
        core::mem::offset_of!(MarkHost, tab_next),
        core::mem::offset_of!(MarkHost, tag_pos),
        core::mem::offset_of!(MarkHost, ex_arg),
        core::mem::offset_of!(MarkHost, ex_force),
        core::mem::offset_of!(MarkHost, directory),
        core::mem::offset_of!(MarkHost, shorten),
        core::mem::offset_of!(MarkHost, row),
        core::mem::offset_of!(MarkHost, ui_error),
        core::mem::offset_of!(MarkHost, qf_adjust),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}

impl MarkHost {
    #[inline]
    pub(crate) unsafe fn topline(&self, a0: *mut c_void, a1: i32) {
        unsafe { crate::cursor::viewport::reovim_set_topline(a0, a1, (*self.mbyte).viewport) }
    }
    #[inline]
    pub(crate) unsafe fn tabsize(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            crate::cursor::plines::reovim_linetabsize_eol(a0, a1, (*(*self.mbyte).viewport).text)
        }
    }
}

pub(crate) mod direct {
    use super::*;

    pub(crate) unsafe fn cleanup_jumplist(w: *mut c_void, loadfiles: bool) {
        unsafe { reovim_cleanup_jumplist(w, loadfiles, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn free_fmark(m: Mark) {
        unsafe { reovim_free_fmark(m, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn free_xfmark(m: ExtendedMark) {
        unsafe { reovim_free_xfmark(m, crate::host_tables::mark()) }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn mark_adjust_buf(
        b: *mut c_void,
        first: i32,
        last: i32,
        amount: i32,
        after: i32,
        adjust_folds: bool,
        mode: i32,
        op: i32,
    ) {
        unsafe {
            reovim_mark_adjust_buf(
                b,
                first,
                last,
                amount,
                after,
                adjust_folds,
                mode,
                op,
                crate::host_tables::mark(),
            )
        }
    }

    pub(crate) unsafe fn mark_buffer_iter(
        iter: *const c_void,
        b: *mut c_void,
        name: *mut i8,
        out: *mut Mark,
    ) -> *const c_void {
        unsafe { reovim_mark_buffer_iter(iter, b, name, out, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn mark_get(
        b: *mut c_void,
        w: *mut c_void,
        out: *mut Mark,
        flags: i32,
        name: i32,
    ) -> *mut Mark {
        unsafe { reovim_mark_get(b, w, out, flags, name, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn mark_global_iter(
        iter: *const c_void,
        name: *mut i8,
        out: *mut ExtendedMark,
    ) -> *const c_void {
        unsafe { reovim_mark_global_iter(iter, name, out, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn mark_jumplist_iter(
        iter: *const c_void,
        w: *mut c_void,
        out: *mut ExtendedMark,
    ) -> *const c_void {
        unsafe { reovim_mark_jumplist_iter(iter, w, out, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn mark_set_global(name: i8, m: ExtendedMark, update: bool) -> bool {
        unsafe { reovim_mark_set_global(name, m, update, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn mark_set_local(name: i8, b: *mut c_void, m: Mark, update: bool) -> bool {
        unsafe { reovim_mark_set_local(name, b, m, update, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn set_last_cursor(w: *mut c_void) {
        unsafe { reovim_set_last_cursor(w, crate::host_tables::mark()) }
    }

    pub(crate) unsafe fn setpcmark() {
        unsafe { reovim_setpcmark(crate::host_tables::mark()) }
    }
}
