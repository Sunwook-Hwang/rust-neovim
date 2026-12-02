//! Scan startup options before the editor loads its configuration.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    diagnostics, edit_stdin_params, get_number_arg, globals_retired, main_retired as host,
    params::StartupParams,
};
use crate::{
    allocation::{xfree, xmalloc},
    filesystem::os_isdir,
};
use core::ffi::{CStr, c_char, c_int};
use core::sync::atomic::Ordering;
use core::{ptr, slice};

type Arg = *mut c_char;
type Str = *const c_char;
const NONE: Arg = c"NONE".as_ptr().cast_mut();
const EDIT_FILE: i32 = 1;
const EDIT_STDIN: i32 = 2;
const EDIT_TAG: i32 = 3;
const EDIT_QF: i32 = 4;

#[repr(i32)]
enum Error {
    Missing,
    Garbage,
    Unknown,
    TooManyFiles,
    ExtraCommand,
    EmbedConflict,
    DuplicateScript,
}

unsafe fn number(arg: Arg, cursor: &mut usize, default: i32) -> i32 {
    let mut index = *cursor as i32;
    let value = unsafe { get_number_arg(arg, &mut index, default) };
    *cursor = index as usize;
    value
}

unsafe fn fail(kind: Error, opt: Str) -> ! {
    unsafe { host::scan_error(kind as c_int, opt, ptr::null()) }
}

unsafe fn default_shada() {
    unsafe {
        let p_shadafile = *(&raw const globals_retired::p_shadafile).cast::<*mut c_char>();
        if p_shadafile.is_null() || *p_shadafile == 0 {
            host::scan_set_string(host::K_OPT_SHADAFILE, NONE);
        }
    }
}

// Session commands and argument-list names outlive this call. Allocate
// their NUL-terminated strings with the editor's allocator.
unsafe fn owned(first: &[u8], second: &[u8]) -> Arg {
    unsafe {
        let len = first.len() + second.len();
        let result = xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(first.as_ptr(), result, first.len());
        ptr::copy_nonoverlapping(second.as_ptr(), result.add(first.len()), second.len());
        *result.add(len) = 0;
        result.cast()
    }
}

unsafe fn file(params: &mut StartupParams, arg: Arg) {
    unsafe {
        if params.edit_type > EDIT_STDIN {
            fail(Error::TooManyFiles, arg);
        }
        params.edit_type = EDIT_FILE;
        host::scan_reserve_argument();
        let bytes = CStr::from_ptr(arg).to_bytes();
        let mut name = owned(bytes, &[]);
        if params.diff_mode != 0 && os_isdir(name.cast()) {
            let first = host::scan_first_argument();
            if !first.is_null() && !os_isdir(first.cast()) {
                let joined = host::concat_fnames(name, host::path_tail(first), true);
                xfree(name.cast());
                name = joined;
            }
        }
        host::path_fix_case(name);
        let flag = if edit_stdin_params(params) { 1 } else { 2 };
        host::scan_add_argument(name, flag);
    }
}

unsafe fn command(p: &mut StartupParams, value: Arg, is_owned: bool) {
    let slot = p.n_commands as usize;
    if slot >= p.commands.len() {
        unsafe { fail(Error::ExtraCommand, ptr::null()) }
    }
    p.commands[slot] = value;
    if is_owned {
        p.cmds_tofree[slot] = 1;
    }
    p.n_commands += 1;
}

pub(super) unsafe fn command_line_scan(params: *mut StartupParams) {
    unsafe {
        let p = &mut *params;
        let args = slice::from_raw_parts(p.argv, p.argc as usize);
        let mut literal = false;
        let mut index = 1;
        'arguments: while index < args.len() {
            let arg = args[index];
            let bytes = CStr::from_ptr(arg).to_bytes();
            if literal || !matches!(bytes.first(), Some(b'+' | b'-')) {
                file(p, arg);
            } else if bytes[0] == b'+' {
                command(
                    p,
                    if bytes.len() == 1 {
                        c"$".as_ptr().cast_mut()
                    } else {
                        arg.add(1)
                    },
                    false,
                );
            } else {
                let mut cursor = 1;
                loop {
                    let letter = bytes.get(cursor).copied().unwrap_or(0);
                    cursor += 1;
                    let mut operand = false;
                    match letter {
                        0 => {
                            if *(&raw const globals_retired::exmode_active).cast::<bool>() {
                                *(&raw mut globals_retired::silent_mode).cast::<bool>() = true;
                                p.no_swap_file = 1;
                            } else {
                                if p.edit_type > EDIT_STDIN {
                                    fail(Error::TooManyFiles, arg);
                                }
                                p.had_stdin_file = true;
                                p.edit_type = EDIT_STDIN;
                            }
                        }
                        b'-' => {
                            let long = arg.add(cursor);
                            let exact = |name: &CStr| {
                                host::scan_compare(long, name.as_ptr(), name.count_bytes() + 1) == 0
                            };
                            let prefix = |name: &CStr| {
                                host::scan_compare(long, name.as_ptr(), name.count_bytes()) == 0
                            };
                            if exact(c"help") {
                                diagnostics::usage();
                                host::os_exit(0);
                            } else if exact(c"version") {
                                diagnostics::version();
                                host::os_exit(0);
                            } else if exact(c"api-info") {
                                host::scan_api_info();
                                host::os_exit(0);
                            } else if exact(c"headless") {
                                *(&raw mut globals_retired::headless_mode).cast::<bool>() = true;
                            } else if exact(c"build-cache") {
                                super::BUILD_CACHE.store(true, Ordering::Relaxed);
                                *(&raw mut globals_retired::headless_mode).cast::<bool>() = true;
                                host::scan_set_string(host::K_OPT_SHADAFILE, NONE);
                            } else if exact(c"embed") {
                                *(&raw mut globals_retired::embedded_mode).cast::<bool>() = true;
                            } else if let Some(name) =
                                [c"listen", c"server", c"cmd", c"startuptime"]
                                    .into_iter()
                                    .find(|n| prefix(n))
                            {
                                operand = true;
                                cursor += name.count_bytes();
                            } else if prefix(c"literal") {
                                // All filename arguments are already literal.
                            } else if prefix(c"remote") {
                                p.remote = index as i32;
                            } else if prefix(c"noplugin") {
                                *(&raw mut globals_retired::p_lpl).cast::<c_int>() = 0;
                            } else if prefix(c"clean") {
                                p.use_vimrc = NONE;
                                p.clean = true;
                                host::scan_set_string(host::K_OPT_SHADAFILE, NONE);
                            } else if prefix(c"luamod-de") {
                                // The native option accepts a nine-byte prefix of "luamod-dev".
                                *(&raw mut globals_retired::nlua_disable_preload).cast::<bool>() =
                                    true;
                            } else if *long == 0 {
                                literal = true;
                            } else {
                                fail(Error::Unknown, arg);
                            }
                            if !operand {
                                break;
                            }
                        }
                        b'A' => host::scan_set_bool(host::K_OPT_ARABIC, true),
                        b'b' => host::scan_binary(),
                        b'D' => p.use_debug_break_level = 9999,
                        b'd' => p.diff_mode = 1,
                        b'e' | b'E' => {
                            *(&raw mut globals_retired::exmode_active).cast::<bool>() = true;
                            if letter == b'E' {
                                p.input_istext = true;
                            }
                        }
                        b'f' | b'N' | b'X' => (),
                        b'?' | b'h' => {
                            diagnostics::usage();
                            host::os_exit(0);
                        }
                        b'H' => {
                            host::scan_set_string(host::K_OPT_KEYMAP, c"hebrew".as_ptr());
                            host::scan_set_bool(host::K_OPT_RIGHTLEFT, true);
                        }
                        b'M' | b'm' => {
                            if letter == b'M' {
                                host::reset_modifiable();
                            }
                            *(&raw mut globals_retired::p_write).cast::<c_int>() = 0;
                        }
                        b'n' => p.no_swap_file = 1,
                        b'p' | b'o' | b'O' => {
                            p.window_count = number(arg, &mut cursor, 0);
                            p.window_layout = match letter {
                                b'o' => 1,
                                b'O' => 2,
                                _ => 3,
                            };
                        }
                        b'q' | b't' => {
                            if p.edit_type != 0 {
                                fail(Error::TooManyFiles, arg);
                            }
                            p.edit_type = if letter == b'q' { EDIT_QF } else { EDIT_TAG };
                            if cursor < bytes.len() {
                                if letter == b'q' {
                                    p.use_ef = arg.add(cursor);
                                } else {
                                    p.tagname = arg.add(cursor);
                                }
                                break;
                            }
                            operand = letter == b't' || index + 1 < args.len();
                        }
                        b'R' => {
                            *(&raw mut globals_retired::readonlymode).cast::<bool>() = true;
                            host::scan_buffer_readonly();
                            *(&raw mut globals_retired::p_uc).cast::<i64>() = 10000;
                        }
                        b'r' | b'L' => {
                            *(&raw mut globals_retired::recoverymode).cast::<bool>() = true;
                        }
                        b's' if *(&raw const globals_retired::exmode_active).cast::<bool>() => {
                            *(&raw mut globals_retired::silent_mode).cast::<bool>() = true;
                            p.no_swap_file = 1;
                            default_shada();
                        }
                        b'v' => {
                            diagnostics::version();
                            host::os_exit(0);
                        }
                        b'V' => {
                            *(&raw mut globals_retired::p_verbose).cast::<i64>() =
                                i64::from(number(arg, &mut cursor, 10));
                            if cursor < bytes.len() {
                                host::scan_set_string(host::K_OPT_VERBOSEFILE, arg.add(cursor));
                            }
                            break;
                        }
                        b'w' if bytes.get(cursor).is_some_and(u8::is_ascii_digit) => {
                            host::scan_set_height(number(arg, &mut cursor, 10));
                        }
                        b'c' if cursor < bytes.len() => {
                            command(p, arg.add(cursor), false);
                            break;
                        }
                        b'c' | b'S' | b'i' | b'l' | b's' | b'u' | b'U' | b'w' | b'W' => {
                            operand = true
                        }
                        _ => fail(Error::Unknown, arg),
                    }
                    if operand {
                        if cursor != bytes.len() {
                            fail(Error::Garbage, arg);
                        }
                        let next = args.get(index + 1).copied();
                        if letter == b'S' {
                            if p.n_commands as usize >= p.commands.len() {
                                fail(Error::ExtraCommand, ptr::null());
                            }
                            let file = if let Some(value) = next.filter(|v| **v as u8 != b'-') {
                                index += 1;
                                CStr::from_ptr(value)
                            } else {
                                c"Session.vim"
                            };
                            let cmd = owned(b"so ", file.to_bytes());
                            command(p, cmd, true);
                            break;
                        }
                        let value = next.unwrap_or_else(|| fail(Error::Missing, arg));
                        index += 1;
                        match letter {
                            b'c' => command(p, value, false),
                            b'-' => match bytes {
                                b"--cmd" => {
                                    if p.n_pre_commands as usize >= p.pre_commands.len() {
                                        fail(Error::ExtraCommand, ptr::null());
                                    }
                                    p.pre_commands[p.n_pre_commands as usize] = value;
                                    p.n_pre_commands += 1;
                                }
                                b"--listen" => p.listen_addr = value,
                                b"--server" => p.server_addr = value,
                                _ => (),
                            },
                            b'q' => p.use_ef = value,
                            b't' => p.tagname = value,
                            b'i' => host::scan_set_string(host::K_OPT_SHADAFILE, value),
                            b'l' => {
                                *(&raw mut globals_retired::headless_mode).cast::<bool>() = true;
                                *(&raw mut globals_retired::silent_mode).cast::<bool>() = true;
                                *(&raw mut globals_retired::p_verbose).cast::<i64>() = 1;
                                p.no_swap_file = 1;
                                if p.use_vimrc.is_null() {
                                    p.use_vimrc = NONE;
                                }
                                default_shada();
                                p.luaf = value;
                                p.lua_arg0 = (index + 1) as i32;
                                break 'arguments;
                            }
                            b's' => {
                                if !p.scriptin.is_null() {
                                    host::scan_error(Error::DuplicateScript as c_int, arg, value);
                                }
                                p.scriptin = value;
                            }
                            b'u' => p.use_vimrc = value,
                            b'U' => (),
                            b'w' if (*value as u8).is_ascii_digit() => {
                                let mut start = 0;
                                host::scan_set_height(number(value, &mut start, 10));
                            }
                            b'w' | b'W' => {
                                if !p.scriptout.is_null() {
                                    host::scan_error(Error::DuplicateScript as c_int, arg, value);
                                }
                                p.scriptout = value;
                                p.scriptout_append = letter == b'w';
                            }
                            _ => unreachable!(),
                        }
                        break;
                    }
                    if cursor >= bytes.len() {
                        break;
                    }
                }
            }
            index += 1;
        }
        if *(&raw const globals_retired::embedded_mode).cast::<bool>()
            && (*(&raw const globals_retired::silent_mode).cast::<bool>() || !p.luaf.is_null())
        {
            fail(Error::EmbedConflict, ptr::null());
        }
        if p.n_commands > 0 {
            let mut swap = vec![b':'];
            swap.extend_from_slice(CStr::from_ptr(p.commands[0]).to_bytes());
            swap.extend_from_slice(b"\r\0");
            host::scan_swapcommand(swap.as_ptr().cast(), (swap.len() - 1) as isize);
        }
        host::startup_time_msg(c"parsing arguments".as_ptr());
    }
}
