//! File, buffer and expression intake preserves autocommand and list lifetimes.
use super::{List, Stack, command, control, jump, properties, render, retired, window_state};
use crate::{
    autocmd::dispatch,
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
const IDS: [i32; 18] = [
    65, 68, 51, 233, 236, 218, 55, 69, 49, 221, 237, 217, 64, 70, 50, 232, 238, 216,
];
pub(super) const EVENTS: [i32; 2] = [90, 89];
pub(super) const BUFFER_ENCODING: usize = 10560;
const ERRORFILE_OPTION: i32 = 86;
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
unsafe fn current(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
fn name(cmd: i32, group: usize) -> *mut u8 {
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
    IDS[group * 6..group * 6 + 6]
        .iter()
        .position(|&i| i == cmd)
        .map_or(ptr::null_mut(), |i| {
            NAMES[group][i].as_ptr().cast_mut().cast()
        })
}
unsafe fn apply(cmd: i32, group: usize, post: bool, file: bool) -> bool {
    unsafe {
        let n = name(cmd, group);
        if n.is_null() {
            return false;
        }
        let b = *retired::window_host().current_buf;
        dispatch::reovim_autocmd_apply(
            EVENTS[usize::from(post)],
            n,
            if file {
                *field(b, render::BUFFER_NAME)
            } else {
                ptr::null_mut()
            },
            file,
            b,
            &raw const retired::reovim_autocmd_dispatch_host,
        )
    }
}
unsafe fn pre(cmd: i32, group: usize, file: bool) -> bool {
    unsafe {
        !(apply(cmd, group, false, file) && (retired::reovim_autocmd_dispatch_host.aborting)())
    }
}
fn new_list(cmd: i32, group: usize) -> bool {
    cmd != IDS[group * 6 + 2] && cmd != IDS[group * 6 + 5]
}
fn jumps(cmd: i32, group: usize) -> bool {
    cmd == IDS[group * 6] || cmd == IDS[group * 6 + 3]
}
unsafe fn file(e: *mut Exarg) {
    unsafe {
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let mut s = *owner.global();
        assert!(!s.is_null());
        if !pre((*e).cmdidx, 0, false) {
            return;
        }
        if *(*e).arg != 0 {
            options::reovim_set_option_direct(
                ERRORFILE_OPTION,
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
                retired::option_host() as *const _,
            );
        }
        let local = *field::<*mut u8>(*w.current_buf, BUFFER_ENCODING);
        let encoding = if *local != 0 {
            local
        } else {
            *retired::p_menc_ptr()
        };
        let win = if lookup::reovim_cmd_is_loclist(
            (*e).cmdidx,
            &raw const retired::reovim_ex_lookup_host,
        ) {
            *w.current_win
        } else {
            ptr::null_mut()
        };
        super::reovim_qf_increment_busy(owner);
        let result = command::reovim_qf_command_initialize(
            win,
            *retired::p_ef_ptr(),
            *retired::p_efm_ptr(),
            i32::from(new_list((*e).cmdidx, 0)),
            command::reovim_qf_command_title(*(*e).cmdlinep),
            encoding,
        );
        if !win.is_null() {
            s = *field(
                win,
                if properties::ll_window(win) {
                    crate::quickfix::OFF_WIN_LL_REF
                } else {
                    crate::quickfix::OFF_WIN_LL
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
        apply((*e).cmdidx, 0, true, false);
        if result > 0 && jumps((*e).cmdidx, 0) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
unsafe fn buffer_args(
    e: *mut Exarg,
    out: *mut *mut c_void,
    first: *mut i32,
    last: *mut i32,
) -> i32 {
    unsafe {
        let w = retired::window_host();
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
        let lines = &*field::<Lines>(b, retired::memline_host().lines_offset);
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
unsafe fn buffer(e: *mut Exarg) {
    unsafe {
        if !pre((*e).cmdidx, 1, true) {
            return;
        }
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
        let mut b = ptr::null_mut();
        let (mut first, mut last) = (0, 0);
        if buffer_args(e, &mut b, &mut first, &mut last) == 0 {
            return;
        }
        let mut title = command::reovim_qf_command_title(*(*e).cmdlinep);
        let short = *field::<*mut u8>(b, render::BUFFER_SHORT_NAME);
        if !short.is_null() {
            let io = retired::iobuff_ptr();
            snprintf(
                io,
                retired::IOSIZE,
                c"%s (%s)".as_ptr().cast(),
                title,
                short,
            );
            title = io;
        }
        super::reovim_qf_increment_busy(owner);
        let mut result = control::reovim_qf_initialize(
            s,
            (*s).current,
            ptr::null(),
            b,
            ptr::null_mut(),
            *retired::p_efm_ptr(),
            new_list((*e).cmdidx, 1),
            (*e).line1,
            (*e).line2,
            title,
            ptr::null_mut(),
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
        if !name((*e).cmdidx, 1).is_null() {
            apply((*e).cmdidx, 1, true, true);
            if *w.current_buf != previous {
                result = 0;
            }
        }
        if result > 0 && jumps((*e).cmdidx, 1) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit);
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
unsafe fn expr_pre(cmd: i32) -> i32 {
    unsafe { i32::from(pre(cmd, 2, true)) }
}
unsafe fn expr_core(e: *const Exarg, tv: *mut Value) -> i32 {
    unsafe {
        let owner = &retired::reovim_quickfix_host;
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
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
            *retired::p_efm_ptr(),
            new_list((*e).cmdidx, 2),
            0,
            0,
            command::reovim_qf_command_title(*(*e).cmdlinep),
            ptr::null_mut(),
        );
        if (*s).count <= 0 {
            super::reovim_qf_decrement_busy(owner);
            return 0;
        }
        if result >= 0 {
            super::reovim_qf_changed(current(s));
        }
        let id = (*current(s)).id;
        apply((*e).cmdidx, 2, true, true);
        if result > 0 && jumps((*e).cmdidx, 2) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit);
        }
        super::reovim_qf_decrement_busy(owner);
        1
    }
}
unsafe fn expr(e: *mut Exarg) {
    unsafe {
        if expr_pre((*e).cmdidx) == 0 {
            return;
        }
        let tv = retired::eval_expr((*e).arg, e);
        if tv.is_null() {
            return;
        }
        expr_core(e, tv);
        value::reovim_tv_free(&raw const retired::reovim_value_host, tv);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native Ex arguments, buffer/list lifetime and autocommand/evaluator state follow their original contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
/// # Safety
/// Returns a static NUL-terminated command name or null.
pub unsafe extern "C" fn reovim_qf_intake_name(cmd: i32, group: usize) -> *mut u8 {
    name(cmd, group)
}
export!(reovim_qf_intake_file,file,(e:*mut Exarg)->());
export!(reovim_qf_intake_buffer_args,buffer_args,(e:*mut Exarg,out:*mut *mut c_void,first:*mut i32,last:*mut i32)->i32);
export!(reovim_qf_intake_buffer,buffer,(e:*mut Exarg)->());
export!(reovim_qf_intake_expr_pre,expr_pre,(cmd:i32)->i32);
export!(reovim_qf_intake_expr_core,expr_core,(e:*const Exarg,tv:*mut Value)->i32);
export!(reovim_qf_intake_expr,expr,(e:*mut Exarg)->());
