//! Ex operators, printing, put/join and undo command controllers.
use super::{
    arguments::{reovim_cmd_find_nextcmd, reovim_cmd_get_flags},
    ranges::{Exarg, RangeHost, lines},
};
use crate::{
    message::{FormatArg, emsg, semsg_fmt, smsg_bytes},
    value::{expression::text::reovim_getdigits_int, mbyte::Position},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Operator {
    pub op_type: i32,
    pub regname: i32,
    pub motion_type: i32,
    pub motion_force: i32,
    pub use_reg_one: bool,
    pub inclusive: bool,
    pub end_adjusted: bool,
    pub start: Position,
    pub end: Position,
    pub cursor_start: Position,
    pub line_count: i32,
    pub empty: bool,
    pub visual: bool,
    pub start_vcol: i32,
    pub end_vcol: i32,
    pub prev_opcount: i32,
    pub prev_count0: i32,
    pub excl_tr_ws: bool,
}
#[repr(C)]
pub struct OperationHost {
    pub range: *const RangeHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub virtual_op: *mut i32,
    pub visual_active: *mut bool,
    pub interrupted: *mut bool,
    pub no_reprint: *mut bool,
    pub magic: *mut i32,
    pub mark: unsafe extern "C" fn(),
    pub begin: unsafe extern "C" fn(i32),
    pub breakcheck: unsafe extern "C" fn(),
    pub end_visual: unsafe extern "C" fn(),
    pub delete: unsafe extern "C-unwind" fn(*mut Operator) -> i32,
    pub yank: unsafe extern "C-unwind" fn(*mut Operator, bool) -> bool,
    pub shift: unsafe extern "C-unwind" fn(*mut Operator, bool, i32),
    pub print: unsafe extern "C-unwind" fn(i32, bool, bool, bool),
    pub put: unsafe extern "C-unwind" fn(i32, *mut c_void, i32, i32, i32),
    pub join: unsafe extern "C-unwind" fn(usize, bool, bool, bool, bool) -> i32,
    pub beep: unsafe extern "C" fn(),
    pub address: unsafe extern "C-unwind" fn(
        *mut Exarg,
        *mut *mut u8,
        i32,
        bool,
        bool,
        i32,
        i32,
        *mut *const u8,
    ) -> i32,
    pub move_lines: unsafe extern "C-unwind" fn(i32, i32, i32) -> i32,
    pub copy: unsafe extern "C-unwind" fn(i32, i32, i32),
    pub clear_line: unsafe extern "C" fn(*mut c_void),
    pub substitute: unsafe extern "C-unwind" fn(*mut Exarg),
    pub preview: unsafe extern "C-unwind" fn(*mut Exarg, i32, i32) -> i32,
    pub set_mark: unsafe extern "C-unwind" fn(i32) -> i32,
    pub undo: unsafe extern "C-unwind" fn(i32),
    pub forget: unsafe extern "C-unwind" fn(i32, bool) -> bool,
    pub time: unsafe extern "C-unwind" fn(i32, bool, bool, bool),
    pub hash: unsafe extern "C" fn(*mut c_void, *mut u8),
    pub write: unsafe extern "C-unwind" fn(*const u8, bool, *mut c_void, *mut u8),
    pub read_undo: unsafe extern "C-unwind" fn(*mut u8, *const u8, *const u8),
    pub lua: unsafe extern "C-unwind" fn(*mut Exarg),
}
unsafe fn operation_error(kind: i32, arg: *const u8) {
    unsafe {
        match kind {
            0 => {
                emsg(c"E749: Empty buffer".as_ptr().cast());
            }
            1 => {
                emsg(c"E16: Invalid range".as_ptr().cast());
            }
            2 => {
                emsg(c"E471: Argument required".as_ptr().cast());
            }
            3 => {
                semsg_fmt(
                    c"E488: Trailing characters: %s".as_ptr().cast(),
                    &[FormatArg::Str(arg)],
                );
            }
            4 => {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str(arg)],
                );
            }
            5 => {
                emsg(
                    c"E191: Argument must be a letter or forward/backward quote"
                        .as_ptr()
                        .cast(),
                );
            }
            6 => {
                emsg(
                    c"E5767: Cannot use :undo! to redo or move to a different undo branch"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {
                emsg(arg);
            }
        }
    }
}
fn format_i64(mut value: i64, buf: &mut [u8; 24]) -> &[u8] {
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        pos -= 1;
        buf[pos] = b'-';
    }
    let _ = &mut value;
    &buf[pos..]
}
unsafe fn state<T: Copy>(p: *mut c_void, i: usize, h: &OperationHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets.add(i)).cast::<T>() }
}
pub(super) unsafe fn cursor(h: &OperationHost) -> *mut Position {
    unsafe { (*(*h.range).window).cast::<u8>().add(*h.offsets).cast() }
}
unsafe fn id(h: &OperationHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
/// # Safety
/// Exarg, globals and callbacks follow Native controller lifetime/reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_equal(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg != 0 && *(*e).arg != b'|' {
            (h.lua)(e);
        } else {
            (*e).nextcmd = reovim_cmd_find_nextcmd((*e).arg);
            let mut buf = [0u8; 24];
            smsg_bytes(0, format_i64(i64::from((*e).line2), &mut buf));
        }
    }
}
/// # Safety
/// Exarg and current cursor remain live across Native print callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_may_print(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        if (*e).flags != 0 {
            (h.print)(
                (*cursor(h)).line,
                (*e).flags & 2 != 0,
                (*e).flags & 1 != 0,
                true,
            );
            *h.no_reprint = true;
        }
    }
}
/// # Safety
/// Exarg and current buffer/window obey Native operator reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_operators(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let mut storage = core::mem::MaybeUninit::<Operator>::uninit();
        let oa = storage.as_mut_ptr();
        ptr::write_bytes(oa, 0, 1);
        (*oa).regname = (*e).regname;
        (*oa).start.line = (*e).line1;
        (*oa).end.line = (*e).line2;
        (*oa).line_count = (*e).line2 - (*e).line1 + 1;
        (*oa).motion_type = 1;
        *h.virtual_op = 0;
        if (*e).cmdidx != id(h, 0) {
            (h.mark)();
            (*cursor(h)).line = (*e).line1;
            (h.begin)(id(h, 9));
        }
        if *h.visual_active {
            (h.end_visual)();
        }
        if (*e).cmdidx == id(h, 1) {
            (*oa).op_type = id(h, 11);
            (h.delete)(oa);
        } else if (*e).cmdidx == id(h, 0) {
            (*oa).op_type = id(h, 12);
            (h.yank)(oa, true);
        } else {
            (*oa).op_type =
                if ((*e).cmdidx == id(h, 2)) ^ (state::<i32>(*(*h.range).window, 1, h) != 0) {
                    id(h, 13)
                } else {
                    id(h, 14)
                };
            (h.shift)(oa, false, (*e).amount);
        }
        *h.virtual_op = -1;
        reovim_ex_may_print(e, host);
    }
}
/// # Safety
/// Exarg, buffer line storage and interrupt state remain live across print callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_print(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        if state::<i32>(*(*h.range).buffer, 2, h) & id(h, 17) != 0 {
            operation_error(0, ptr::null());
        } else {
            let mut line = (*e).line1;
            while line <= (*e).line2 && !*h.interrupted {
                (h.print)(
                    line,
                    (*e).cmdidx == id(h, 3) || (*e).cmdidx == id(h, 4) || (*e).flags & 2 != 0,
                    (*e).cmdidx == id(h, 5) || (*e).flags & 1 != 0,
                    line == (*e).line1,
                );
                line += 1;
                (h.breakcheck)();
            }
            (h.mark)();
            (*cursor(h)).line = (*e).line2;
            (h.begin)(id(h, 9));
        }
        *h.no_reprint = true;
    }
}
unsafe fn put(e: *mut Exarg, h: &OperationHost, indent: bool) {
    unsafe {
        if (*e).line2 == 0 {
            (*e).line2 = 1;
            (*e).forceit = 1;
        }
        (*cursor(h)).line = (*e).line2;
        (*crate::host_tables::window()).check_cursor_col(*(*h.range).window);
        (h.put)(
            (*e).regname,
            ptr::null_mut(),
            if (*e).forceit != 0 { -1 } else { 1 },
            1,
            12 | i32::from(indent),
        );
    }
}
/// # Safety
/// Exarg and current cursor obey Native put contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_put(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        put(e, &*host, false);
    }
}
/// # Safety
/// Exarg and current cursor obey Native put contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_iput(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        put(e, &*host, true);
    }
}
/// # Safety
/// Exarg and live buffer/cursor follow Native join contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_join(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        (*cursor(h)).line = (*e).line1;
        if (*e).line1 == (*e).line2 {
            if (*e).addr_count >= 2 {
                return;
            }
            if (*e).line2 == lines(&*h.range) {
                (h.beep)();
                return;
            }
            (*e).line2 += 1;
        }
        (h.join)(
            (i64::from((*e).line2) - i64::from((*e).line1) + 1) as usize,
            (*e).forceit == 0,
            true,
            true,
            true,
        );
        (h.begin)(id(h, 10));
        reovim_ex_may_print(e, host);
    }
}
/// # Safety
/// Address parsing and change callbacks retain original ownership and reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_copymove(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let mut error = ptr::null();
        let n = (h.address)(
            e,
            &raw mut (*e).arg,
            (*e).addr_type,
            false,
            false,
            0,
            1,
            &raw mut error,
        );
        if (*e).arg.is_null() {
            if !error.is_null() {
                operation_error(7, error);
            }
            (*e).nextcmd = ptr::null_mut();
            return;
        }
        reovim_cmd_get_flags(e.cast(), (*(*h.range).lookup).arguments);
        if n == i32::MAX || n < 0 || n > lines(&*h.range) {
            operation_error(1, ptr::null());
            return;
        }
        if (*e).cmdidx == id(h, 6) {
            if (h.move_lines)((*e).line1, (*e).line2, n) == 0 {
                return;
            }
        } else {
            (h.copy)((*e).line1, (*e).line2, n);
        }
        (h.clear_line)(*(*h.range).buffer);
        (h.begin)(id(h, 9));
        reovim_ex_may_print(e, host);
    }
}
/// # Safety
/// Magic override remains live and is restored after the original substitute callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_submagic(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let saved = *h.magic;
        *h.magic = if (*e).cmdidx == id(h, 7) {
            id(h, 15)
        } else {
            id(h, 16)
        };
        (h.substitute)(e);
        *h.magic = saved;
    }
}
/// # Safety
/// Magic override and preview callbacks retain Native lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_submagic_preview(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
    host: *const OperationHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let saved = *h.magic;
        *h.magic = if (*e).cmdidx == id(h, 7) {
            id(h, 15)
        } else {
            id(h, 16)
        };
        let result = (h.preview)(e, namespace, buffer);
        *h.magic = saved;
        result
    }
}
/// # Safety
/// Exarg and current cursor remain valid across beginline/setmark callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_mark(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            operation_error(2, ptr::null());
            return;
        }
        if *(*e).arg.add(1) != 0 {
            operation_error(3, (*e).arg);
            return;
        }
        let saved = *cursor(h);
        (*cursor(h)).line = (*e).line2;
        (h.begin)(id(h, 10));
        if (h.set_mark)(i32::from(*(*e).arg as i8)) == 0 {
            operation_error(5, ptr::null());
        }
        *cursor(h) = saved;
    }
}
/// # Safety
/// Undo chain remains live; branch traversal and Native undo callbacks keep original ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_undo(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        if (*e).addr_count != 1 {
            if (*e).forceit != 0 {
                (h.forget)(1, true);
            } else {
                (h.undo)(1);
            }
            return;
        }
        let step = (*e).line2;
        if (*e).forceit != 0 {
            let buf = *(*h.range).buffer;
            if step >= state::<i32>(buf, 3, h) {
                operation_error(6, ptr::null());
                return;
            }
            let current = state::<*mut c_void>(buf, 4, h);
            let mut p = if !current.is_null() {
                current
            } else {
                state(buf, 5, h)
            };
            let mut count = 0;
            while !p.is_null() && state::<i32>(p, 7, h) > step {
                p = state(p, 6, h);
                count += 1;
            }
            if step != 0 && (p.is_null() || state::<i32>(p, 7, h) < step) {
                operation_error(6, ptr::null());
                return;
            }
            (h.forget)(count, true);
        } else {
            (h.time)(step, false, false, true);
        }
    }
}
/// # Safety
/// Argument is terminated and numeric overflow follows Native parser contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_later(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let mut count = 0;
        let mut sec = false;
        let mut file = false;
        let mut p = (*e).arg;
        if *p == 0 {
            count = 1;
        } else if (*p).is_ascii_digit() {
            count = reovim_getdigits_int((*h.range).text, &raw mut p, false, 0);
            match *p {
                b's' => {
                    p = p.add(1);
                    sec = true;
                }
                b'm' | b'h' | b'd' => {
                    let factor = if *p == b'm' {
                        60
                    } else if *p == b'h' {
                        3600
                    } else {
                        86400
                    };
                    p = p.add(1);
                    sec = true;
                    count = count.wrapping_mul(factor);
                }
                b'f' => {
                    p = p.add(1);
                    file = true;
                }
                _ => {}
            }
        }
        if *p != 0 {
            operation_error(4, (*e).arg);
        } else {
            (h.time)(
                if (*e).cmdidx == id(h, 8) {
                    count.wrapping_neg()
                } else {
                    count
                },
                sec,
                file,
                false,
            );
        }
    }
}
/// # Safety
/// Undo hash/output callbacks retain borrowed-buffer and hash lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_wundo(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let mut hash = [0u8; 32];
        (h.hash)(*(*h.range).buffer, hash.as_mut_ptr());
        (h.write)(
            (*e).arg,
            (*e).forceit != 0,
            *(*h.range).buffer,
            hash.as_mut_ptr(),
        );
    }
}
/// # Safety
/// Undo hash/input callbacks retain borrowed-buffer and hash lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_rundo(e: *mut Exarg, host: *const OperationHost) {
    unsafe {
        let h = &*host;
        let mut hash = [0u8; 32];
        (h.hash)(*(*h.range).buffer, hash.as_mut_ptr());
        (h.read_undo)((*e).arg, hash.as_ptr(), ptr::null());
    }
}

crate::foundations::layout!(
    reovim_ex_operator_structure_layout,
    Operator {
        op_type,
        regname,
        motion_type,
        motion_force,
        use_reg_one,
        inclusive,
        end_adjusted,
        start,
        end,
        cursor_start,
        line_count,
        empty,
        visual,
        start_vcol,
        end_vcol,
        prev_opcount,
        prev_count0,
        excl_tr_ws
    }
);

crate::foundations::layout!(
    reovim_ex_operations_host_layout,
    OperationHost {
        range,
        offsets,
        ids,
        virtual_op,
        visual_active,
        interrupted,
        no_reprint,
        magic,
        mark,
        begin,
        breakcheck,
        end_visual,
        delete,
        yank,
        shift,
        print,
        put,
        join,
        beep,
        address,
        move_lines,
        copy,
        clear_line,
        substitute,
        preview,
        set_mark,
        undo,
        forget,
        time,
        hash,
        write,
        read_undo,
        lua
    }
);
