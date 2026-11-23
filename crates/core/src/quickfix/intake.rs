//! File, buffer and expression intake preserves autocommand and list lifetimes.
use super::{
    List, Stack, command, control,
    jump::{self, JumpHost},
    open, properties, window_state,
};
use crate::{
    autocmd::dispatch::{self, DispatchHost},
    command::{lookup, ranges::Exarg},
    options::{self, OptionData, OptionString, OptionValue},
    storage::memline::Lines,
    text,
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn atoi(s: *const u8) -> i32;
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
#[repr(C)]
pub struct IntakeHost {
    pub jumps: *const JumpHost,
    pub autocmd: *const DispatchHost,
    pub ids: [i32; 18],
    pub events: [i32; 2],
    pub errorfile: *const *mut u8,
    pub encoding: *const *mut u8,
    pub buffer_encoding: usize,
    pub errorfile_option: i32,
    pub evaluate: unsafe extern "C-unwind" fn(*mut u8, *mut Exarg) -> *mut Value,
}
unsafe fn intake_error(code: i32) {
    let msg = match code {
        0 => c"E474: Invalid argument",
        1 => c"E681: Buffer is not loaded",
        2 => c"E16: Invalid range",
        3 => c"E777: String or List expected",
        _ => return,
    };
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn opens(h: &IntakeHost) -> &open::OpenHost {
    unsafe { &*(*h.jumps).opens }
}
unsafe fn current(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
fn name(h: &IntakeHost, cmd: i32, group: usize) -> *mut u8 {
    const NAMES: [[&core::ffi::CStr; 6]; 3] = [
        [
            c"cfile",
            c"cgetfile",
            c"caddfile",
            c"lfile",
            c"lgetfile",
            c"laddfile",
        ],
        [
            c"cbuffer",
            c"cgetbuffer",
            c"caddbuffer",
            c"lbuffer",
            c"lgetbuffer",
            c"laddbuffer",
        ],
        [
            c"cexpr",
            c"cgetexpr",
            c"caddexpr",
            c"lexpr",
            c"lgetexpr",
            c"laddexpr",
        ],
    ];
    h.ids[group * 6..group * 6 + 6]
        .iter()
        .position(|&i| i == cmd)
        .map_or(ptr::null_mut(), |i| {
            NAMES[group][i].as_ptr().cast_mut().cast()
        })
}
unsafe fn apply(h: &IntakeHost, cmd: i32, group: usize, post: bool, file: bool) -> bool {
    unsafe {
        let n = name(h, cmd, group);
        if n.is_null() {
            return false;
        }
        let o = opens(h);
        let w = open::windows(o);
        let b = *w.current_buf;
        dispatch::reovim_autocmd_apply(
            h.events[usize::from(post)],
            n,
            if file {
                *field(b, (*(*(*o.commands).buffer).render).buffer_name)
            } else {
                ptr::null_mut()
            },
            file,
            b,
            h.autocmd,
        )
    }
}
unsafe fn pre(h: &IntakeHost, cmd: i32, group: usize, file: bool) -> bool {
    unsafe { !(apply(h, cmd, group, false, file) && ((*h.autocmd).aborting)()) }
}
fn new_list(h: &IntakeHost, cmd: i32, group: usize) -> bool {
    cmd != h.ids[group * 6 + 2] && cmd != h.ids[group * 6 + 5]
}
fn jumps(h: &IntakeHost, cmd: i32, group: usize) -> bool {
    cmd == h.ids[group * 6] || cmd == h.ids[group * 6 + 3]
}
unsafe fn file(h: &IntakeHost, e: *mut Exarg) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let c = open::control(o);
        let owner = open::owner(o);
        let mut s = *owner.global;
        assert!(!s.is_null());
        if !pre(h, (*e).cmdidx, 0, false) {
            return;
        }
        if *(*e).arg != 0 {
            options::reovim_set_option_direct(
                h.errorfile_option,
                OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: (*e).arg,
                            size: crate::garray::string_len((*e).arg),
                        },
                    },
                },
                0,
                0,
                (*(*c.flow).parser).options,
            );
        }
        let local = *field::<*mut u8>(*w.current_buf, h.buffer_encoding);
        let encoding = if *local != 0 { local } else { *h.encoding };
        let win = if lookup::reovim_cmd_is_loclist((*e).cmdidx, (*o.commands).lookup) {
            *w.current_win
        } else {
            ptr::null_mut()
        };
        super::reovim_qf_increment_busy(owner);
        let result = command::reovim_qf_command_initialize(
            win,
            *h.errorfile,
            *c.global_format,
            i32::from(new_list(h, (*e).cmdidx, 0)),
            command::reovim_qf_command_title(*(*e).cmdlinep, o.commands),
            encoding,
            o.commands,
        );
        if !win.is_null() {
            s = *field(
                win,
                if properties::ll_window(c, win) {
                    owner.window_reference
                } else {
                    owner.window_list
                },
            );
            if s.is_null() {
                super::reovim_qf_decrement_busy(owner);
                return;
            }
        }
        if result >= 0 {
            super::reovim_qf_changed(current(s));
        }
        let id = (*current(s)).id;
        apply(h, (*e).cmdidx, 0, true, false);
        if result > 0 && jumps(h, (*e).cmdidx, 0) && window_state::reovim_qf_valid_id(win, id, c) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit, h.jumps);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
unsafe fn buffer_args(
    h: &IntakeHost,
    e: *mut Exarg,
    out: *mut *mut c_void,
    first: *mut i32,
    last: *mut i32,
) -> i32 {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let mut b = ptr::null_mut();
        if *(*e).arg == 0 {
            b = *w.current_buf;
        } else if *text::reovim_text_skipwhite(text::reovim_text_skipdigits((*e).arg)) == 0 {
            b = window::reovim_buflist_findnr(atoi((*e).arg), w);
        }
        if b.is_null() {
            intake_error(0);
            return 0;
        }
        let lines = &*field::<Lines>(b, (*(*(*open::control(o).flow).input).memline).lines_offset);
        if lines.file.is_null() {
            intake_error(1);
            return 0;
        }
        if (*e).addr_count == 0 {
            (*e).line1 = 1;
            (*e).line2 = lines.count;
        }
        if (*e).line1 < 1 || (*e).line1 > lines.count || (*e).line2 < 1 || (*e).line2 > lines.count
        {
            intake_error(2);
            return 0;
        }
        *first = (*e).line1;
        *last = (*e).line2;
        *out = b;
        1
    }
}
unsafe fn buffer(h: &IntakeHost, e: *mut Exarg) {
    unsafe {
        if !pre(h, (*e).cmdidx, 1, true) {
            return;
        }
        let o = opens(h);
        let c = open::control(o);
        let w = open::windows(o);
        let owner = open::owner(o);
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win, o.commands);
        let mut b = ptr::null_mut();
        let (mut first, mut last) = (0, 0);
        if buffer_args(h, e, &mut b, &mut first, &mut last) == 0 {
            return;
        }
        let mut title = command::reovim_qf_command_title(*(*e).cmdlinep, o.commands);
        let r = (*(*o.commands).buffer).render;
        let short = *field::<*mut u8>(b, (*r).buffer_short_name);
        if !short.is_null() {
            let input = &*(*c.flow).input;
            snprintf(
                input.io,
                input.io_size,
                c"%s (%s)".as_ptr().cast(),
                title,
                short,
            );
            title = input.io;
        }
        super::reovim_qf_increment_busy(owner);
        let mut result = control::reovim_qf_initialize(
            s,
            (*s).current,
            ptr::null(),
            b,
            ptr::null_mut(),
            *c.global_format,
            new_list(h, (*e).cmdidx, 1),
            (*e).line1,
            (*e).line2,
            title,
            ptr::null_mut(),
            c,
        );
        if (*s).count <= 0 {
            super::reovim_qf_decrement_busy(owner);
            return;
        }
        if result >= 0 {
            super::reovim_qf_changed(current(s));
        }
        let id = (*current(s)).id;
        let previous = *w.current_buf;
        if !name(h, (*e).cmdidx, 1).is_null() {
            apply(h, (*e).cmdidx, 1, true, true);
            if *w.current_buf != previous {
                result = 0;
            }
        }
        if result > 0 && jumps(h, (*e).cmdidx, 1) && window_state::reovim_qf_valid_id(win, id, c) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit, h.jumps);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
unsafe fn expr_pre(h: &IntakeHost, cmd: i32) -> i32 {
    unsafe { i32::from(pre(h, cmd, 2, true)) }
}
unsafe fn expr_core(h: &IntakeHost, e: *const Exarg, tv: *mut Value) -> i32 {
    unsafe {
        let o = opens(h);
        let c = open::control(o);
        let owner = open::owner(o);
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win, o.commands);
        if !(((*tv).kind == 2 && !(*tv).data.string.is_null()) || (*tv).kind == 4) {
            intake_error(3);
            return 0;
        }
        super::reovim_qf_increment_busy(owner);
        let result = control::reovim_qf_initialize(
            s,
            (*s).current,
            ptr::null(),
            ptr::null_mut(),
            tv,
            *c.global_format,
            new_list(h, (*e).cmdidx, 2),
            0,
            0,
            command::reovim_qf_command_title(*(*e).cmdlinep, o.commands),
            ptr::null_mut(),
            c,
        );
        if (*s).count <= 0 {
            super::reovim_qf_decrement_busy(owner);
            return 0;
        }
        if result >= 0 {
            super::reovim_qf_changed(current(s));
        }
        let id = (*current(s)).id;
        apply(h, (*e).cmdidx, 2, true, true);
        if result > 0 && jumps(h, (*e).cmdidx, 2) && window_state::reovim_qf_valid_id(win, id, c) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit, h.jumps);
        }
        super::reovim_qf_decrement_busy(owner);
        1
    }
}
unsafe fn expr(h: &IntakeHost, e: *mut Exarg) {
    unsafe {
        if expr_pre(h, (*e).cmdidx) == 0 {
            return;
        }
        let tv = (h.evaluate)((*e).arg, e);
        if tv.is_null() {
            return;
        }
        expr_core(h, e, tv);
        value::reovim_tv_free(open::owner(opens(h)).values, tv);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native Ex arguments, buffer/list lifetime and autocommand/evaluator state follow their original contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const IntakeHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
/// # Safety
/// Host contains the actual Native command identities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_intake_name(
    cmd: i32,
    group: usize,
    host: *const IntakeHost,
) -> *mut u8 {
    unsafe { name(&*host, cmd, group) }
}
export!(reovim_qf_intake_file,file,(e:*mut Exarg)->());
export!(reovim_qf_intake_buffer_args,buffer_args,(e:*mut Exarg,out:*mut *mut c_void,first:*mut i32,last:*mut i32)->i32);
export!(reovim_qf_intake_buffer,buffer,(e:*mut Exarg)->());
export!(reovim_qf_intake_expr_pre,expr_pre,(cmd:i32)->i32);
export!(reovim_qf_intake_expr_core,expr_core,(e:*const Exarg,tv:*mut Value)->i32);
export!(reovim_qf_intake_expr,expr,(e:*mut Exarg)->());
/// # Safety
/// Output has capacity writable usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_intake_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let a = [
        size_of::<IntakeHost>(),
        align_of::<IntakeHost>(),
        offset_of!(IntakeHost, jumps),
        offset_of!(IntakeHost, autocmd),
        offset_of!(IntakeHost, ids),
        offset_of!(IntakeHost, events),
        offset_of!(IntakeHost, errorfile),
        offset_of!(IntakeHost, encoding),
        offset_of!(IntakeHost, buffer_encoding),
        offset_of!(IntakeHost, errorfile_option),
        offset_of!(IntakeHost, evaluate),
    ];
    if capacity >= a.len() {
        unsafe {
            ptr::copy_nonoverlapping(a.as_ptr(), out, a.len());
        }
    }
    a.len()
}
