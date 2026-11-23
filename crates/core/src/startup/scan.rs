//! Scan startup options before the editor loads its configuration.
use super::{params::StartupParams, reovim_get_number_arg};
use core::ffi::{CStr, c_char, c_int, c_void};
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

#[repr(C)]
struct ScanHost {
    headless: *mut bool,
    embedded: *mut bool,
    exmode: *mut bool,
    silent: *mut bool,
    disable_preload: *mut bool,
    readonly: *mut bool,
    recovery: *mut bool,
    loadplugins: *mut c_int,
    write: *mut c_int,
    verbose: *mut i64,
    updatecount: *mut i64,
    shadafile: *const Arg,
    arabic: c_int,
    rightleft: c_int,
    keymap: c_int,
    shada: c_int,
    verbosefile: c_int,
    set_bool: unsafe extern "C-unwind" fn(c_int, bool),
    set_string: unsafe extern "C-unwind" fn(c_int, Str),
    set_height: unsafe extern "C-unwind" fn(c_int),
    set_binary: unsafe extern "C-unwind" fn(),
    set_buffer_readonly: unsafe extern "C" fn(),
    reset_modifiable: unsafe extern "C" fn(),
    usage: unsafe extern "C" fn(),
    version: unsafe extern "C" fn(),
    api_info: unsafe extern "C-unwind" fn(),
    exit: unsafe extern "C" fn(c_int) -> !,
    error: unsafe extern "C" fn(Error, Str, Str) -> !,
    alloc: unsafe extern "C" fn(usize) -> *mut c_void,
    release: unsafe extern "C" fn(*mut c_void),
    reserve_argument: unsafe extern "C" fn(),
    first_argument: unsafe extern "C" fn() -> Str,
    isdir: unsafe extern "C" fn(Str) -> bool,
    path_tail: unsafe extern "C" fn(Str) -> Arg,
    concat: unsafe extern "C" fn(Str, Str, bool) -> Arg,
    home: Option<unsafe extern "C" fn() -> Str>,
    fix_case: Option<unsafe extern "C" fn(Arg)>,
    edit_stdin: unsafe extern "C" fn(*mut StartupParams) -> bool,
    add_argument: unsafe extern "C-unwind" fn(Arg, c_int),
    swapcommand: unsafe extern "C" fn(Str, isize),
    time_msg: unsafe extern "C" fn(Str),
    compare: unsafe extern "C" fn(Str, Str, usize) -> c_int,
}

unsafe fn number(arg: Arg, cursor: &mut usize, default: i32) -> i32 {
    let mut index = *cursor as i32;
    let value = unsafe { reovim_get_number_arg(arg, &mut index, default) };
    *cursor = index as usize;
    value
}

impl ScanHost {
    unsafe fn fail(&self, kind: Error, opt: Str) -> ! {
        unsafe { (self.error)(kind, opt, ptr::null()) }
    }

    unsafe fn default_shada(&self) {
        unsafe {
            if (*self.shadafile).is_null() || **self.shadafile == 0 {
                (self.set_string)(self.shada, NONE);
            }
        }
    }

    // Session commands and argument-list names outlive this call. Allocate
    // their NUL-terminated strings with the editor's allocator.
    unsafe fn owned(&self, first: &[u8], second: &[u8]) -> Arg {
        unsafe {
            let len = first.len() + second.len();
            let result = (self.alloc)(len + 1).cast::<u8>();
            ptr::copy_nonoverlapping(first.as_ptr(), result, first.len());
            ptr::copy_nonoverlapping(second.as_ptr(), result.add(first.len()), second.len());
            *result.add(len) = 0;
            result.cast()
        }
    }

    unsafe fn file(&self, params: &mut StartupParams, arg: Arg) {
        unsafe {
            if params.edit_type > EDIT_STDIN {
                self.fail(Error::TooManyFiles, arg);
            }
            params.edit_type = EDIT_FILE;
            (self.reserve_argument)();
            let bytes = CStr::from_ptr(arg).to_bytes();
            let mut name = match self.home {
                Some(home) if bytes.starts_with(b"~/") || bytes.starts_with(b"~\\") => {
                    self.owned(CStr::from_ptr(home()).to_bytes(), &bytes[1..])
                }
                _ => self.owned(bytes, &[]),
            };
            if params.diff_mode != 0 && (self.isdir)(name) {
                let first = (self.first_argument)();
                if !first.is_null() && !(self.isdir)(first) {
                    let joined = (self.concat)(name, (self.path_tail)(first), true);
                    (self.release)(name.cast());
                    name = joined;
                }
            }
            if let Some(fix) = self.fix_case {
                fix(name);
            }
            let flag = if (self.edit_stdin)(params) { 1 } else { 2 };
            (self.add_argument)(name, flag);
        }
    }

    unsafe fn command(&self, p: &mut StartupParams, value: Arg, owned: bool) {
        let slot = p.n_commands as usize;
        if slot >= p.commands.len() {
            unsafe { self.fail(Error::ExtraCommand, ptr::null()) }
        }
        p.commands[slot] = value;
        if owned {
            p.cmds_tofree[slot] = 1;
        }
        p.n_commands += 1;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_command_line_scan(
    params: *mut StartupParams,
    host: *const ScanHost,
) {
    unsafe {
        let p = &mut *params;
        let h = &*host;
        let args = slice::from_raw_parts(p.argv, p.argc as usize);
        let mut literal = false;
        let mut index = 1;
        'arguments: while index < args.len() {
            let arg = args[index];
            let bytes = CStr::from_ptr(arg).to_bytes();
            if literal || !matches!(bytes.first(), Some(b'+' | b'-')) {
                h.file(p, arg);
            } else if bytes[0] == b'+' {
                h.command(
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
                            if *h.exmode {
                                *h.silent = true;
                                p.no_swap_file = 1;
                            } else {
                                if p.edit_type > EDIT_STDIN {
                                    h.fail(Error::TooManyFiles, arg);
                                }
                                p.had_stdin_file = true;
                                p.edit_type = EDIT_STDIN;
                            }
                        }
                        b'-' => {
                            let long = arg.add(cursor);
                            let exact = |name: &CStr| {
                                (h.compare)(long, name.as_ptr(), name.count_bytes() + 1) == 0
                            };
                            let prefix = |name: &CStr| {
                                (h.compare)(long, name.as_ptr(), name.count_bytes()) == 0
                            };
                            if exact(c"help") {
                                (h.usage)();
                                (h.exit)(0);
                            } else if exact(c"version") {
                                (h.version)();
                                (h.exit)(0);
                            } else if exact(c"api-info") {
                                (h.api_info)();
                                (h.exit)(0);
                            } else if exact(c"headless") {
                                *h.headless = true;
                            } else if exact(c"embed") {
                                *h.embedded = true;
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
                                *h.loadplugins = 0;
                            } else if prefix(c"clean") {
                                p.use_vimrc = NONE;
                                p.clean = true;
                                (h.set_string)(h.shada, NONE);
                            } else if prefix(c"luamod-de") {
                                // The native option accepts a nine-byte prefix of "luamod-dev".
                                *h.disable_preload = true;
                            } else if *long == 0 {
                                literal = true;
                            } else {
                                h.fail(Error::Unknown, arg);
                            }
                            if !operand {
                                break;
                            }
                        }
                        b'A' => (h.set_bool)(h.arabic, true),
                        b'b' => (h.set_binary)(),
                        b'D' => p.use_debug_break_level = 9999,
                        b'd' => p.diff_mode = 1,
                        b'e' | b'E' => {
                            *h.exmode = true;
                            if letter == b'E' {
                                p.input_istext = true;
                            }
                        }
                        b'f' | b'N' | b'X' => (),
                        b'?' | b'h' => {
                            (h.usage)();
                            (h.exit)(0);
                        }
                        b'H' => {
                            (h.set_string)(h.keymap, c"hebrew".as_ptr());
                            (h.set_bool)(h.rightleft, true);
                        }
                        b'M' | b'm' => {
                            if letter == b'M' {
                                (h.reset_modifiable)();
                            }
                            *h.write = 0;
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
                                h.fail(Error::TooManyFiles, arg);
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
                            *h.readonly = true;
                            (h.set_buffer_readonly)();
                            *h.updatecount = 10000;
                        }
                        b'r' | b'L' => *h.recovery = true,
                        b's' if *h.exmode => {
                            *h.silent = true;
                            p.no_swap_file = 1;
                            h.default_shada();
                        }
                        b'v' => {
                            (h.version)();
                            (h.exit)(0);
                        }
                        b'V' => {
                            *h.verbose = i64::from(number(arg, &mut cursor, 10));
                            if cursor < bytes.len() {
                                (h.set_string)(h.verbosefile, arg.add(cursor));
                            }
                            break;
                        }
                        b'w' if bytes.get(cursor).is_some_and(u8::is_ascii_digit) => {
                            (h.set_height)(number(arg, &mut cursor, 10));
                        }
                        b'c' if cursor < bytes.len() => {
                            h.command(p, arg.add(cursor), false);
                            break;
                        }
                        b'c' | b'S' | b'i' | b'l' | b's' | b'u' | b'U' | b'w' | b'W' => {
                            operand = true
                        }
                        _ => h.fail(Error::Unknown, arg),
                    }
                    if operand {
                        if cursor != bytes.len() {
                            h.fail(Error::Garbage, arg);
                        }
                        let next = args.get(index + 1).copied();
                        if letter == b'S' {
                            if p.n_commands as usize >= p.commands.len() {
                                h.fail(Error::ExtraCommand, ptr::null());
                            }
                            let file = if let Some(value) = next.filter(|v| **v as u8 != b'-') {
                                index += 1;
                                CStr::from_ptr(value)
                            } else {
                                c"Session.vim"
                            };
                            let command = h.owned(b"so ", file.to_bytes());
                            h.command(p, command, true);
                            break;
                        }
                        let value = next.unwrap_or_else(|| h.fail(Error::Missing, arg));
                        index += 1;
                        match letter {
                            b'c' => h.command(p, value, false),
                            b'-' => match bytes {
                                b"--cmd" => {
                                    if p.n_pre_commands as usize >= p.pre_commands.len() {
                                        h.fail(Error::ExtraCommand, ptr::null());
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
                            b'i' => (h.set_string)(h.shada, value),
                            b'l' => {
                                *h.headless = true;
                                *h.silent = true;
                                *h.verbose = 1;
                                p.no_swap_file = 1;
                                if p.use_vimrc.is_null() {
                                    p.use_vimrc = NONE;
                                }
                                h.default_shada();
                                p.luaf = value;
                                p.lua_arg0 = (index + 1) as i32;
                                break 'arguments;
                            }
                            b's' => {
                                if !p.scriptin.is_null() {
                                    (h.error)(Error::DuplicateScript, arg, value);
                                }
                                p.scriptin = value;
                            }
                            b'u' => p.use_vimrc = value,
                            b'U' => (),
                            b'w' if (*value as u8).is_ascii_digit() => {
                                let mut start = 0;
                                (h.set_height)(number(value, &mut start, 10));
                            }
                            b'w' | b'W' => {
                                if !p.scriptout.is_null() {
                                    (h.error)(Error::DuplicateScript, arg, value);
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
        if *h.embedded && (*h.silent || !p.luaf.is_null()) {
            h.fail(Error::EmbedConflict, ptr::null());
        }
        if p.n_commands > 0 {
            let mut swap = vec![b':'];
            swap.extend_from_slice(CStr::from_ptr(p.commands[0]).to_bytes());
            swap.extend_from_slice(b"\r\0");
            (h.swapcommand)(swap.as_ptr().cast(), (swap.len() - 1) as isize);
        }
        (h.time_msg)(c"parsing arguments".as_ptr());
    }
}
