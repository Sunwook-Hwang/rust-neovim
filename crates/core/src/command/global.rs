//! Global mark/execute passes, oldfile listing and substitution entry policy.
use super::{
    dispatch::DispatchHost,
    filename::FilenameHost,
    operations::cursor,
    printing::{PrintingHost, reovim_global_execute, reovim_global_execute_one},
    ranges::{Exarg, RangeHost, lines},
    substitution::reovim_sub_delimiter,
};
use crate::{
    allocation::reovim_xfree,
    garray::string_len,
    regex::{MultiMatch, Prog},
    value::{Value, reovim_tv_list_find_str},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct GlobalHost {
    pub range: *const RangeHost,
    pub printing: *const PrintingHost,
    pub filename: *const FilenameHost,
    pub dispatch: *const DispatchHost,
    pub ids: *const i32,
    pub scroll: *mut i32,
    pub quit_more: *mut bool,
    pub redraw_timeout: *const i64,
    pub skip_regexp: unsafe extern "C" fn(*mut u8, i32, i32, *mut *mut u8) -> *mut u8,
    pub compile: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        *mut *mut u8,
        i32,
        i32,
        i32,
        *mut MultiMatch,
    ) -> i32,
    pub execute: unsafe extern "C" fn(*mut MultiMatch, *mut c_void, *mut c_void, i32) -> i32,
    pub mark: unsafe extern "C" fn(i32),
    pub clear_marks: unsafe extern "C" fn(),
    pub breakcheck: unsafe extern "C" fn(),
    pub error: unsafe extern "C-unwind" fn(i32),
    pub message: unsafe extern "C-unwind" fn(i32, *const u8),
    pub free_regexp: unsafe extern "C" fn(*mut Prog),
    pub string: unsafe extern "C" fn(*const Value) -> *const u8,
    pub number: unsafe extern "C" fn(i32),
    pub puts: unsafe extern "C" fn(*const u8),
    pub outtrans: unsafe extern "C" fn(*const u8, i32, bool) -> i32,
    pub clear_eos: unsafe extern "C" fn(),
    pub message_start: unsafe extern "C" fn(),
    pub prompt: unsafe extern "C-unwind" fn(*mut u8, i32, bool, *mut bool) -> i32,
    pub edit: unsafe extern "C-unwind" fn(*mut Exarg, *mut c_void),
    pub substitute: unsafe extern "C-unwind" fn(*mut Exarg, u64, i32, i32) -> i32,
    pub profile_zero: unsafe extern "C" fn() -> u64,
    pub profile_limit: unsafe extern "C" fn(i64) -> u64,
}
unsafe fn id(h: &GlobalHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
/// # Safety
/// Regex storage initializes only active slots; marked-line execution may replace current buffer/window.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_global(e: *mut Exarg, host: *const GlobalHost) {
    unsafe {
        let h = &*host;
        let print = &*h.printing;
        let file = &*h.filename;
        if *print.busy != 0 && ((*e).line1 != 1 || (*e).line2 != lines(&*h.range)) {
            (h.error)(0);
            return;
        }
        let kind = if (*e).forceit != 0 { b'v' } else { *(*e).cmd };
        let mut cmd = (*e).arg;
        let mut which = id(h, 0);
        let pat;
        let len;
        if *cmd == b'\\' {
            cmd = cmd.add(1);
            if !matches!(*cmd, b'/' | b'?' | b'&') {
                (h.error)(1);
                return;
            }
            which = if *cmd == b'&' { id(h, 1) } else { id(h, 2) };
            cmd = cmd.add(1);
            pat = c"".as_ptr().cast_mut().cast();
            len = 0;
        } else if *cmd == 0 {
            (h.error)(2);
            return;
        } else if reovim_sub_delimiter(i32::from(*cmd as i8), file.substitution) == 0 {
            return;
        } else {
            let delimiter = *cmd;
            cmd = cmd.add(1);
            pat = cmd;
            cmd = (h.skip_regexp)(
                cmd,
                i32::from(delimiter as i8),
                i32::from((print.magic)()),
                ptr::addr_of_mut!((*e).arg),
            );
            if *cmd == delimiter {
                *cmd = 0;
                cmd = cmd.add(1);
            }
            len = string_len(pat);
        }
        let mut used = ptr::null_mut();
        let mut regex = mem::MaybeUninit::<MultiMatch>::uninit();
        if (h.compile)(
            pat,
            len,
            &mut used,
            id(h, 3),
            which,
            id(h, 4),
            regex.as_mut_ptr(),
        ) == 0
        {
            (h.error)(3);
            return;
        }
        if *print.busy != 0 {
            let line = (*cursor(&*print.operations)).line;
            let matched = (h.execute)(
                regex.as_mut_ptr(),
                *(*h.range).window,
                *(*h.range).buffer,
                line,
            );
            if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                reovim_global_execute_one(cmd, line, h.printing);
            }
        } else {
            let mut count = 0;
            let mut line = (*e).line1;
            while line <= (*e).line2 && !*print.interrupted {
                let matched = (h.execute)(
                    regex.as_mut_ptr(),
                    *(*h.range).window,
                    *(*h.range).buffer,
                    line,
                );
                if ptr::addr_of!((*regex.as_ptr()).prog).read().is_null() {
                    break;
                }
                if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                    (h.mark)(line);
                    count += 1;
                }
                (h.breakcheck)();
                line += 1;
            }
            if *print.interrupted {
                (h.message)(0, ptr::null());
            } else if count == 0 {
                (h.message)(if kind == b'v' { 1 } else { 2 }, used);
            } else {
                reovim_global_execute(cmd, h.printing);
            }
            (h.clear_marks)();
        }
        (h.free_regexp)(ptr::addr_of!((*regex.as_ptr()).prog).read());
    }
}
/// # Safety
/// Oldfile list remains Native-owned across messages; expansion string is freed after the editor callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_oldfiles(e: *mut Exarg, host: *const GlobalHost) {
    unsafe {
        let h = &*host;
        let print = &*h.printing;
        let file = &*h.filename;
        let list = (file.oldfiles)();
        let mut number = 0;
        if list.is_null() {
            (h.message)(3, ptr::null());
            return;
        }
        (print.start)();
        *h.scroll = 1;
        let mut item = (*list).first;
        while !item.is_null() {
            if *print.interrupted {
                break;
            }
            number += 1;
            let name = (h.string)(ptr::addr_of!((*item).value));
            if !(print.filtered)(name) {
                (h.number)(number);
                (h.puts)(c": ".as_ptr().cast());
                (h.outtrans)((h.string)(ptr::addr_of!((*item).value)), 0, false);
                (h.clear_eos)();
                (print.putchar)(10);
                ((*print.operations).breakcheck)();
            }
            item = (*item).next;
        }
        *print.interrupted.cast_mut() = false;
        if (*(*h.dispatch).modifiers).flags & id(h, 5) != 0 {
            *h.quit_more = false;
            number = (h.prompt)(ptr::null_mut(), 0, false, ptr::null_mut());
            (h.message_start)();
            if number > 0 && number <= (*list).len {
                let p = reovim_tv_list_find_str(file.values, list, number - 1);
                if p.is_null() {
                    return;
                }
                let s = (file.expand_environment)(p.cast_mut());
                (*e).arg = s;
                (*e).cmdidx = id(h, 6);
                (*(*h.dispatch).modifiers).flags &= !id(h, 5);
                (h.edit)(e, ptr::null_mut());
                reovim_xfree(s.cast(), (*(*(*h.range).lookup).arguments).allocation);
            }
        }
    }
}
/// # Safety
/// Exarg is borrowed through synchronous substitution execution; profile callback supplies Native zero time.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_substitute_entry(e: *mut Exarg, host: *const GlobalHost) {
    unsafe {
        let h = &*host;
        (h.substitute)(e, (h.profile_zero)(), 0, 0);
    }
}
/// # Safety
/// Argument pointer is restored after preview substitution; bytes are interpreted with Native ASCII classification.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_substitute_preview_entry(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
    host: *const GlobalHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if *(*e).arg != 0 && !(*(*e).arg).is_ascii_alphanumeric() {
            let saved = (*e).arg;
            let result = (h.substitute)(e, (h.profile_limit)(*h.redraw_timeout), namespace, buffer);
            (*e).arg = saved;
            result
        } else {
            0
        }
    }
}

crate::foundations::layout!(
    reovim_ex_global_globalhost_layout,
    GlobalHost {
        range,
        printing,
        filename,
        dispatch,
        ids,
        scroll,
        quit_more,
        redraw_timeout,
        skip_regexp,
        compile,
        execute,
        mark,
        clear_marks,
        breakcheck,
        error,
        message,
        free_regexp,
        string,
        number,
        puts,
        outtrans,
        clear_eos,
        message_start,
        prompt,
        edit,
        substitute,
        profile_zero,
        profile_limit
    }
);
