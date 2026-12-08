//! Ex operators, printing, put/join and undo command controllers.
use super::{
    arguments::{reovim_cmd_find_nextcmd, reovim_cmd_get_flags},
    ranges::{Exarg, lines},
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

impl Default for Operator {
    fn default() -> Self {
        const ZERO_POS: Position = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        Self {
            op_type: 0,
            regname: 0,
            motion_type: 0,
            motion_force: 0,
            use_reg_one: false,
            inclusive: false,
            end_adjusted: false,
            start: ZERO_POS,
            end: ZERO_POS,
            cursor_start: ZERO_POS,
            line_count: 0,
            empty: false,
            visual: false,
            start_vcol: 0,
            end_vcol: 0,
            prev_opcount: 0,
            prev_count0: 0,
            excl_tr_ws: false,
        }
    }
}
#[inline(always)]
fn virtual_op() -> *mut i32 {
    crate::startup::globals_retired::virtual_op
        .get()
        .cast::<i32>()
}
#[inline(always)]
fn visual_active() -> *mut bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn interrupted() -> *mut bool {
    crate::startup::globals_retired::got_int
        .get()
        .cast::<bool>()
}
use crate::storage::undo::retired::entry_u_write_undo as write;
fn operation_error(kind: i32, arg: *const u8) {
    // SAFETY: Static error strings are NUL-terminated; `arg` is valid when required by `kind`.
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
const U_HEADER_NEXT_OFFSET: usize = 0;
const U_HEADER_SEQ_OFFSET: usize = 32;
pub(super) fn cursor() -> *mut Position {
    // SAFETY: Main-thread `curwin` is initialized.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(*super::ranges::window())
            .field(reovim_state::typed_refs::win::CURSOR)
            .cast()
    }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_operation_ids[i]
}
pub(crate) extern "C-unwind" fn reovim_ex_equal(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if *(*e).arg != 0 && *(*e).arg != b'|' {
            super::ex_docmd_retired::ex_lua(e.cast());
        } else {
            (*e).nextcmd = reovim_cmd_find_nextcmd((*e).arg);
            let mut buf = [0u8; 24];
            smsg_bytes(0, format_i64(i64::from((*e).line2), &mut buf));
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_may_print(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if (*e).flags != 0 {
            super::ex_docmd_retired::print_line(
                (*cursor()).line,
                (*e).flags & 2 != 0,
                (*e).flags & 1 != 0,
                true,
            );
            reovim_base::editor_globals::set_ex_no_reprint(true);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_operators(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut storage = Operator::default();
        let oa = &raw mut storage;
        (*oa).regname = (*e).regname;
        (*oa).start.line = (*e).line1;
        (*oa).end.line = (*e).line2;
        (*oa).line_count = (*e).line2 - (*e).line1 + 1;
        (*oa).motion_type = 1;
        *virtual_op() = 0;
        if (*e).cmdidx != id(0) {
            super::ex_docmd_retired::setpcmark();
            (*cursor()).line = (*e).line1;
            super::ex_docmd_retired::beginline(id(9));
        }
        if *visual_active() {
            super::ex_docmd_retired::end_visual_mode();
        }
        if (*e).cmdidx == id(1) {
            (*oa).op_type = id(11);
            super::ex_docmd_retired::op_delete(oa.cast());
        } else if (*e).cmdidx == id(0) {
            (*oa).op_type = id(12);
            super::ex_docmd_retired::op_yank(oa.cast(), true);
        } else {
            (*oa).op_type = if ((*e).cmdidx == id(2))
                ^ (reovim_state::typed_refs::WindowRef::from_raw_unchecked(*super::ranges::window())
                    .read(reovim_state::typed_refs::win::RIGHTLEFT) != 0)
            {
                id(13)
            } else {
                id(14)
            };
            super::ex_docmd_retired::op_shift(oa.cast(), false, (*e).amount);
        }
        *virtual_op() = -1;
        reovim_ex_may_print(e);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_print(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
            .read(reovim_state::typed_refs::buf::MLFLAGS)
            & id(17)
            != 0
        {
            operation_error(0, ptr::null());
        } else {
            let mut line = (*e).line1;
            while line <= (*e).line2 && !*interrupted() {
                super::ex_docmd_retired::print_line(
                    line,
                    (*e).cmdidx == id(3) || (*e).cmdidx == id(4) || (*e).flags & 2 != 0,
                    (*e).cmdidx == id(5) || (*e).flags & 1 != 0,
                    line == (*e).line1,
                );
                line += 1;
                super::ex_docmd_retired::os_breakcheck();
            }
            super::ex_docmd_retired::setpcmark();
            (*cursor()).line = (*e).line2;
            super::ex_docmd_retired::beginline(id(9));
        }
        reovim_base::editor_globals::set_ex_no_reprint(true);
    }
}
fn put(e: &mut Exarg, indent: bool) {
    // SAFETY: `curwin` and cursor state are live on the editor main thread; `do_put` does not alias `e`.
    unsafe {
        if e.line2 == 0 {
            e.line2 = 1;
            e.forceit = 1;
        }
        (*cursor()).line = e.line2;
        crate::value::window::host::check_cursor_col(*super::ranges::window());
        super::ex_docmd_retired::do_put(
            e.regname,
            ptr::null_mut(),
            if e.forceit != 0 { -1 } else { 1 },
            1,
            12 | i32::from(indent),
        );
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_put(e: *mut Exarg) {
    // SAFETY: Caller supplies a live `Exarg*` on the editor main thread.
    unsafe {
        put(&mut *e, false);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_iput(e: *mut Exarg) {
    // SAFETY: Caller supplies a live `Exarg*` on the editor main thread.
    unsafe {
        put(&mut *e, true);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_join(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        (*cursor()).line = (*e).line1;
        if (*e).line1 == (*e).line2 {
            if (*e).addr_count >= 2 {
                return;
            }
            if (*e).line2 == lines() {
                super::ex_docmd_retired::beep_flush();
                return;
            }
            (*e).line2 += 1;
        }
        super::ex_docmd_retired::do_join(
            (i64::from((*e).line2) - i64::from((*e).line1) + 1) as usize,
            (*e).forceit == 0,
            true,
            true,
            true,
        );
        super::ex_docmd_retired::beginline(id(10));
        reovim_ex_may_print(e);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_copymove(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut error = ptr::null();
        let n = super::ex_docmd_retired::get_address(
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
        reovim_cmd_get_flags(e.cast());
        if n == i32::MAX || n < 0 || n > lines() {
            operation_error(1, ptr::null());
            return;
        }
        if (*e).cmdidx == id(6) {
            if super::ex_docmd_retired::do_move((*e).line1, (*e).line2, n) == 0 {
                return;
            }
        } else {
            super::ex_docmd_retired::ex_copy((*e).line1, (*e).line2, n);
        }
        super::ex_docmd_retired::u_clearline(*super::ranges::buffer());
        super::ex_docmd_retired::beginline(id(9));
        reovim_ex_may_print(e);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_submagic(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let saved = reovim_base::editor_globals::magic_overruled();
        reovim_base::editor_globals::set_magic_overruled(if (*e).cmdidx == id(7) {
            id(15)
        } else {
            id(16)
        });
        super::ex_docmd_retired::ex_substitute(e);
        reovim_base::editor_globals::set_magic_overruled(saved);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_submagic_preview(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
) -> i32 {
    // SAFETY: Ex preview dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let saved = reovim_base::editor_globals::magic_overruled();
        reovim_base::editor_globals::set_magic_overruled(if (*e).cmdidx == id(7) {
            id(15)
        } else {
            id(16)
        });
        let result = super::ex_docmd_retired::ex_substitute_preview(e, namespace, buffer);
        reovim_base::editor_globals::set_magic_overruled(saved);
        result
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_mark(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if *(*e).arg == 0 {
            operation_error(2, ptr::null());
            return;
        }
        if *(*e).arg.add(1) != 0 {
            operation_error(3, (*e).arg);
            return;
        }
        let saved = *cursor();
        (*cursor()).line = (*e).line2;
        super::ex_docmd_retired::beginline(id(10));
        if super::ex_docmd_retired::setmark(i32::from(*(*e).arg as i8)) == 0 {
            operation_error(5, ptr::null());
        }
        *cursor() = saved;
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_undo(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if (*e).addr_count != 1 {
            if (*e).forceit != 0 {
                super::ex_docmd_retired::u_undo_and_forget(1, true);
            } else {
                super::ex_docmd_retired::u_undo(1);
            }
            return;
        }
        let step = (*e).line2;
        if (*e).forceit != 0 {
            let buf =
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer());
            if step >= buf.read(reovim_state::typed_refs::buf::U_SEQ_CUR) {
                operation_error(6, ptr::null());
                return;
            }
            let current = buf.read(reovim_state::typed_refs::buf::U_CURHEAD);
            let mut p = if !current.is_null() {
                current
            } else {
                buf.read(reovim_state::typed_refs::buf::U_NEWHEAD)
            };
            let mut count = 0;
            while !p.is_null() && *p.cast::<u8>().add(U_HEADER_SEQ_OFFSET).cast::<i32>() > step {
                p = *p
                    .cast::<u8>()
                    .add(U_HEADER_NEXT_OFFSET)
                    .cast::<*mut c_void>();
                count += 1;
            }
            if step != 0
                && (p.is_null() || *p.cast::<u8>().add(U_HEADER_SEQ_OFFSET).cast::<i32>() < step)
            {
                operation_error(6, ptr::null());
                return;
            }
            super::ex_docmd_retired::u_undo_and_forget(count, true);
        } else {
            super::ex_docmd_retired::undo_time(step, false, false, true);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_later(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut count = 0;
        let mut sec = false;
        let mut file = false;
        let mut p = (*e).arg;
        if *p == 0 {
            count = 1;
        } else if (*p).is_ascii_digit() {
            count = reovim_getdigits_int(&raw mut p, false, 0);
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
            super::ex_docmd_retired::undo_time(
                if (*e).cmdidx == id(8) {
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
pub(crate) extern "C-unwind" fn reovim_ex_wundo(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut hash = [0u8; 32];
        super::ex_docmd_retired::u_compute_hash(*super::ranges::buffer(), hash.as_mut_ptr());
        write(
            (*e).arg,
            (*e).forceit != 0,
            *super::ranges::buffer(),
            hash.as_mut_ptr(),
        );
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_rundo(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut hash = [0u8; 32];
        super::ex_docmd_retired::u_compute_hash(*super::ranges::buffer(), hash.as_mut_ptr());
        super::ex_docmd_retired::u_read_undo((*e).arg, hash.as_ptr(), ptr::null());
    }
}
