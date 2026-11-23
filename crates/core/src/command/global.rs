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
use core::{mem, ptr};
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
    pub compile: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        *mut *mut u8,
        i32,
        i32,
        i32,
        *mut MultiMatch,
    ) -> i32,
    pub free_regexp: unsafe extern "C" fn(*mut Prog),
    pub string: unsafe extern "C" fn(*const Value) -> *const u8,
    pub substitute: unsafe extern "C-unwind" fn(*mut Exarg, u64, i32, i32) -> i32,
}
unsafe fn id(h: &GlobalHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn global_error(kind: i32) {
    unsafe {
        let msg = match kind {
            0 => c"E147: Cannot do :global recursive with a range",
            1 => c"E10: \\ should be followed by /, ? or &",
            2 => c"E148: Regular expression missing from global",
            _ => c"E476: Invalid command",
        };
        crate::message::emsg(msg.as_ptr().cast());
    }
}
unsafe fn global_message(kind: i32, pattern: *const u8) {
    unsafe {
        let msg_host = (*crate::host_tables::ui()).messages;
        match kind {
            0 => {
                crate::message::reovim_msg(c"Interrupted".as_ptr().cast(), 0, msg_host);
            }
            1 => {
                crate::message::smsg_fmt(
                    0,
                    c"Pattern found in every line: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern)],
                );
            }
            2 => {
                crate::message::smsg_fmt(
                    0,
                    c"Pattern not found: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern)],
                );
            }
            _ => {
                crate::message::reovim_msg(c"No old files".as_ptr().cast(), 0, msg_host);
            }
        }
    }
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
            global_error(0);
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
                global_error(1);
                return;
            }
            which = if *cmd == b'&' { id(h, 1) } else { id(h, 2) };
            cmd = cmd.add(1);
            pat = c"".as_ptr().cast_mut().cast();
            len = 0;
        } else if *cmd == 0 {
            global_error(2);
            return;
        } else if reovim_sub_delimiter(i32::from(*cmd as i8), file.substitution) == 0 {
            return;
        } else {
            let delimiter = *cmd;
            cmd = cmd.add(1);
            pat = cmd;
            cmd = crate::regex::reovim_skip_regexp_ex(
                cmd,
                i32::from(delimiter as i8),
                i32::from(crate::options::magic_isset()),
                ptr::addr_of_mut!((*e).arg),
                ptr::null_mut(),
                ptr::null_mut(),
                crate::host_tables::regex(),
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
            global_error(3);
            return;
        }
        let rx = crate::host_tables::regex();
        if *print.busy != 0 {
            let line = (*cursor(&*print.operations)).line;
            let matched = crate::regex::reovim_vim_regexec_multi(
                regex.as_mut_ptr(),
                *(*h.range).window,
                *(*h.range).buffer,
                line,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                rx,
            );
            if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                reovim_global_execute_one(cmd, line, h.printing);
            }
        } else {
            let ml = crate::host_tables::memline();
            let mut count = 0;
            let mut line = (*e).line1;
            while line <= (*e).line2 && !*print.interrupted {
                let matched = crate::regex::reovim_vim_regexec_multi(
                    regex.as_mut_ptr(),
                    *(*h.range).window,
                    *(*h.range).buffer,
                    line,
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    rx,
                );
                if ptr::addr_of!((*regex.as_ptr()).prog).read().is_null() {
                    break;
                }
                if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                    crate::storage::memline::reovim_ml_mark(line, ml);
                    count += 1;
                }
                crate::input::os::line_breakcheck();
                line += 1;
            }
            if *print.interrupted {
                global_message(0, ptr::null());
            } else if count == 0 {
                global_message(if kind == b'v' { 1 } else { 2 }, used);
            } else {
                reovim_global_execute(cmd, h.printing);
            }
            crate::storage::memline::reovim_ml_clear_marked(ml);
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
        let msg_host = (*crate::host_tables::ui()).messages;
        let list = (file.oldfiles)();
        let mut number = 0;
        if list.is_null() {
            global_message(3, ptr::null());
            return;
        }
        crate::message::reovim_msg_start(msg_host);
        *h.scroll = 1;
        let mut item = (*list).first;
        while !item.is_null() {
            if *print.interrupted {
                break;
            }
            number += 1;
            let name = (h.string)(ptr::addr_of!((*item).value));
            if !crate::message::reovim_message_filtered(name, msg_host) {
                crate::message::reovim_msg_outnum(number, msg_host);
                crate::message::reovim_msg_puts(c": ".as_ptr().cast(), msg_host);
                crate::message::reovim_msg_outtrans(
                    (h.string)(ptr::addr_of!((*item).value)),
                    0,
                    false,
                    msg_host,
                );
                crate::message::reovim_msg_clr_eos(msg_host);
                crate::message::msg_putchar(10);
                ((*print.operations).breakcheck)();
            }
            item = (*item).next;
        }
        *print.interrupted.cast_mut() = false;
        if (*(*h.dispatch).modifiers).flags & id(h, 5) != 0 {
            *h.quit_more = false;
            number = crate::input::prompt::reovim_prompt_for_input(
                ptr::null_mut(),
                0,
                false,
                ptr::null_mut(),
                (*msg_host).prompt_input,
            );
            crate::message::reovim_msg_starthere(msg_host);
            if number > 0 && number <= (*list).len {
                let p = reovim_tv_list_find_str(file.values, list, number - 1);
                if p.is_null() {
                    return;
                }
                let s = (file.expand_environment)(p.cast_mut());
                (*e).arg = s;
                (*e).cmdidx = id(h, 6);
                (*(*h.dispatch).modifiers).flags &= !id(h, 5);
                super::editing::reovim_do_exedit(
                    e,
                    ptr::null_mut(),
                    (*crate::host_tables::file_edit()).editing,
                );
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
        (h.substitute)(e, crate::profile::reovim_profile_zero(), 0, 0);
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
            let result = (h.substitute)(
                e,
                crate::profile::reovim_profile_setlimit(
                    *h.redraw_timeout,
                    crate::os_time::reovim_os_hrtime,
                ),
                namespace,
                buffer,
            );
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
        compile,
        free_regexp,
        string,
        substitute
    }
);
