//! Scan startup options before the editor loads its configuration.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    diagnostics, edit_stdin_params, globals_retired,
    main_retired::{self as host, ScanError},
    params::StartupParams,
    parse_number_arg,
};
use crate::{
    allocation::{xfree, xmalloc},
    filesystem::os_isdir,
};
use core::ffi::{CStr, c_char};
use core::{ptr, slice};

type Arg = *mut c_char;
const NONE: Arg = c"NONE".as_ptr().cast_mut();
const EDIT_FILE: i32 = 1;
const EDIT_STDIN: i32 = 2;
const EDIT_TAG: i32 = 3;
const EDIT_QF: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LongOption {
    Help,
    Version,
    ApiInfo,
    Headless,
    Embed,
    Operand(usize),
    Literal,
    Remote,
    NoPlugin,
    Clean,
    LuaModDev,
    EndOfOptions,
    Unknown,
}

#[inline]
fn starts_with_ignore_ascii_case(haystack: &[u8], prefix: &[u8]) -> bool {
    haystack.len() >= prefix.len() && haystack[..prefix.len()].eq_ignore_ascii_case(prefix)
}

impl LongOption {
    fn parse(long: &[u8]) -> Self {
        if long.is_empty() {
            return Self::EndOfOptions;
        }
        if long.eq_ignore_ascii_case(b"help") {
            Self::Help
        } else if long.eq_ignore_ascii_case(b"version") {
            Self::Version
        } else if long.eq_ignore_ascii_case(b"api-info") {
            Self::ApiInfo
        } else if long.eq_ignore_ascii_case(b"headless") {
            Self::Headless
        } else if long.eq_ignore_ascii_case(b"embed") {
            Self::Embed
        } else if let Some(name) = [b"listen".as_slice(), b"server", b"cmd", b"startuptime"]
            .into_iter()
            .find(|prefix| starts_with_ignore_ascii_case(long, prefix))
        {
            Self::Operand(name.len())
        } else if starts_with_ignore_ascii_case(long, b"literal") {
            Self::Literal
        } else if starts_with_ignore_ascii_case(long, b"remote") {
            Self::Remote
        } else if starts_with_ignore_ascii_case(long, b"noplugin") {
            Self::NoPlugin
        } else if starts_with_ignore_ascii_case(long, b"clean") {
            Self::Clean
        } else if starts_with_ignore_ascii_case(long, b"luamod-de") {
            // The native option accepts a nine-byte prefix of "luamod-dev".
            Self::LuaModDev
        } else {
            Self::Unknown
        }
    }
}

fn fail(kind: ScanError, opt: Option<&CStr>) -> ! {
    host::scan_error(kind, opt, None)
}

fn default_shada() {
    // SAFETY: Main-thread startup access to `p_shadafile` option pointer.
    unsafe {
        let p_shadafile = *globals_retired::p_shadafile
            .get()
            .cast_const()
            .cast::<*mut c_char>();
        if p_shadafile.is_null() || *p_shadafile == 0 {
            host::scan_set_string(host::K_OPT_SHADAFILE, Some(c"NONE"));
        }
    }
}

// Session commands and argument-list names outlive this call. Allocate
// their NUL-terminated strings with the editor's allocator.
fn owned(first: &[u8], second: &[u8]) -> Arg {
    // SAFETY: `xmalloc(len + 1)` returns a writable buffer of `len + 1` bytes.
    unsafe {
        let len = first.len() + second.len();
        let result = xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(first.as_ptr(), result, first.len());
        ptr::copy_nonoverlapping(second.as_ptr(), result.add(first.len()), second.len());
        *result.add(len) = 0;
        result.cast()
    }
}

fn file(params: &mut StartupParams, arg: &CStr) {
    if params.edit_type > EDIT_STDIN {
        fail(ScanError::TooManyFiles, Some(arg));
    }
    params.edit_type = EDIT_FILE;
    host::scan_reserve_argument();
    let mut name = owned(arg.to_bytes(), &[]);
    let flag = if edit_stdin_params(params) { 1 } else { 2 };
    // SAFETY: `name` is a freshly allocated NUL-terminated path string registered into the arglist.
    unsafe {
        if params.diff_mode != 0 && os_isdir(name.cast()) {
            let first = host::scan_first_argument();
            if !first.is_null() && !os_isdir(first.cast()) {
                let tail = crate::paths::native::path_tail_slice(CStr::from_ptr(first).to_bytes());
                let base = CStr::from_ptr(name).to_bytes();
                let mut buf = Vec::with_capacity(base.len() + 1 + tail.len());
                buf.extend_from_slice(base);
                if !base.is_empty() && !base.ends_with(b"/") && !tail.starts_with(b"/") {
                    buf.push(b'/');
                }
                buf.extend_from_slice(tail);
                let joined = owned(&buf, &[]);
                xfree(name.cast());
                name = joined;
            }
        }
        host::path_fix_case(name);
        host::scan_add_argument(name, flag);
    }
}

fn command(p: &mut StartupParams, value: Arg, is_owned: bool) {
    let slot = p.n_commands as usize;
    if slot >= p.commands.len() {
        fail(ScanError::ExtraCommand, None);
    }
    p.commands[slot] = value;
    if is_owned {
        p.cmds_tofree[slot] = 1;
    }
    p.n_commands += 1;
}

pub(super) unsafe fn command_line_scan(p: &mut StartupParams) {
    // SAFETY: Caller passes a `StartupParams` with valid `argv[0..argc]` NUL-terminated C strings.
    unsafe {
        let args = slice::from_raw_parts(p.argv, p.argc as usize);
        let mut literal = false;
        let mut index = 1;
        'arguments: while index < args.len() {
            let arg = args[index];
            let arg_cstr = CStr::from_ptr(arg);
            let bytes = arg_cstr.to_bytes();
            if literal || !matches!(bytes.first(), Some(b'+' | b'-')) {
                file(p, arg_cstr);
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
                            if reovim_base::editor_globals::exmode_active() {
                                reovim_base::editor_globals::set_silent_mode(true);
                                p.no_swap_file = 1;
                            } else {
                                if p.edit_type > EDIT_STDIN {
                                    fail(ScanError::TooManyFiles, Some(arg_cstr));
                                }
                                p.had_stdin_file = true;
                                p.edit_type = EDIT_STDIN;
                            }
                        }
                        b'-' => {
                            let long = bytes.get(cursor..).unwrap_or(&[]);
                            match LongOption::parse(long) {
                                LongOption::Help => {
                                    diagnostics::usage();
                                    host::os_exit(0);
                                }
                                LongOption::Version => {
                                    diagnostics::version();
                                    host::os_exit(0);
                                }
                                LongOption::ApiInfo => {
                                    host::scan_api_info();
                                    host::os_exit(0);
                                }
                                LongOption::Headless => {
                                    reovim_base::editor_globals::set_headless_mode(true);
                                }
                                LongOption::Embed => {
                                    reovim_base::editor_globals::set_embedded_mode(true);
                                }
                                LongOption::Operand(len) => {
                                    operand = true;
                                    cursor += len;
                                }
                                LongOption::Literal => {
                                    // All filename arguments are already literal.
                                }
                                LongOption::Remote => {
                                    p.remote = index as i32;
                                }
                                LongOption::NoPlugin => {
                                    reovim_base::option_values::LOADPLUGINS.set(false);
                                }
                                LongOption::Clean => {
                                    p.use_vimrc = NONE;
                                    p.clean = true;
                                    host::scan_set_string(host::K_OPT_SHADAFILE, Some(c"NONE"));
                                }
                                LongOption::LuaModDev => {
                                    reovim_base::editor_globals::set_nlua_disable_preload(true);
                                }
                                LongOption::EndOfOptions => {
                                    literal = true;
                                }
                                LongOption::Unknown => {
                                    fail(ScanError::Unknown, Some(arg_cstr));
                                }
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
                            reovim_base::editor_globals::set_exmode_active(true);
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
                            host::scan_set_string(host::K_OPT_KEYMAP, Some(c"hebrew"));
                            host::scan_set_bool(host::K_OPT_RIGHTLEFT, true);
                        }
                        b'M' | b'm' => {
                            if letter == b'M' {
                                host::reset_modifiable();
                            }
                            reovim_base::option_values::WRITE.set(false);
                        }
                        b'n' => p.no_swap_file = 1,
                        b'p' | b'o' | b'O' => {
                            p.window_count = parse_number_arg(bytes, &mut cursor, 0);
                            p.window_layout = match letter {
                                b'o' => 1,
                                b'O' => 2,
                                _ => 3,
                            };
                        }
                        b'q' | b't' => {
                            if p.edit_type != 0 {
                                fail(ScanError::TooManyFiles, Some(arg_cstr));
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
                            reovim_base::editor_globals::set_readonlymode(true);
                            host::scan_buffer_readonly();
                            reovim_base::option_values::UPDATECOUNT.set(10000);
                        }
                        b'r' | b'L' => {
                            reovim_base::editor_globals::set_recoverymode(true);
                        }
                        b's' if reovim_base::editor_globals::exmode_active() => {
                            reovim_base::editor_globals::set_silent_mode(true);
                            p.no_swap_file = 1;
                            default_shada();
                        }
                        b'v' => {
                            diagnostics::version();
                            host::os_exit(0);
                        }
                        b'V' => {
                            reovim_base::option_values::VERBOSE.set(i64::from(parse_number_arg(
                                bytes,
                                &mut cursor,
                                10,
                            )));
                            if cursor < bytes.len() {
                                host::scan_set_string(
                                    host::K_OPT_VERBOSEFILE,
                                    Some(CStr::from_ptr(arg.add(cursor))),
                                );
                            }
                            break;
                        }
                        b'w' if bytes.get(cursor).is_some_and(u8::is_ascii_digit) => {
                            host::scan_set_height(parse_number_arg(bytes, &mut cursor, 10));
                        }
                        b'c' if cursor < bytes.len() => {
                            command(p, arg.add(cursor), false);
                            break;
                        }
                        b'c' | b'S' | b'i' | b'l' | b's' | b'u' | b'U' | b'w' | b'W' => {
                            operand = true
                        }
                        _ => fail(ScanError::Unknown, Some(arg_cstr)),
                    }
                    if operand {
                        if cursor != bytes.len() {
                            fail(ScanError::Garbage, Some(arg_cstr));
                        }
                        let next = args.get(index + 1).copied();
                        if letter == b'S' {
                            if p.n_commands as usize >= p.commands.len() {
                                fail(ScanError::ExtraCommand, None);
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
                        let value =
                            next.unwrap_or_else(|| fail(ScanError::Missing, Some(arg_cstr)));
                        index += 1;
                        match letter {
                            b'c' => command(p, value, false),
                            b'-' => match bytes {
                                b"--cmd" => {
                                    if p.n_pre_commands as usize >= p.pre_commands.len() {
                                        fail(ScanError::ExtraCommand, None);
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
                            b'i' => host::scan_set_string(
                                host::K_OPT_SHADAFILE,
                                (!value.is_null()).then(|| CStr::from_ptr(value)),
                            ),
                            b'l' => {
                                reovim_base::editor_globals::set_headless_mode(true);
                                reovim_base::editor_globals::set_silent_mode(true);
                                reovim_base::option_values::VERBOSE.set(1);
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
                                    host::scan_error(
                                        ScanError::DuplicateScript,
                                        Some(arg_cstr),
                                        Some(CStr::from_ptr(value)),
                                    );
                                }
                                p.scriptin = value;
                            }
                            b'u' => p.use_vimrc = value,
                            b'U' => (),
                            b'w' if (*value as u8).is_ascii_digit() => {
                                let mut start = 0;
                                let value_bytes = CStr::from_ptr(value).to_bytes();
                                host::scan_set_height(parse_number_arg(
                                    value_bytes,
                                    &mut start,
                                    10,
                                ));
                            }
                            b'w' | b'W' => {
                                if !p.scriptout.is_null() {
                                    host::scan_error(
                                        ScanError::DuplicateScript,
                                        Some(arg_cstr),
                                        Some(CStr::from_ptr(value)),
                                    );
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
        if reovim_base::editor_globals::embedded_mode()
            && (reovim_base::editor_globals::silent_mode() || !p.luaf.is_null())
        {
            fail(ScanError::EmbedConflict, None);
        }
        if p.n_commands > 0 {
            let mut swap = vec![b':'];
            swap.extend_from_slice(CStr::from_ptr(p.commands[0]).to_bytes());
            swap.push(b'\r');
            host::scan_swapcommand(&swap);
        }
        host::startup_time_msg(c"parsing arguments");
    }
}

#[cfg(test)]
mod tests {
    use super::LongOption;

    #[test]
    fn long_option_parser_matches_case_insensitively_and_by_prefix() {
        assert_eq!(LongOption::parse(b""), LongOption::EndOfOptions);
        assert_eq!(LongOption::parse(b"help"), LongOption::Help);
        assert_eq!(LongOption::parse(b"HELP"), LongOption::Help);
        assert_eq!(LongOption::parse(b"version"), LongOption::Version);
        assert_eq!(LongOption::parse(b"api-info"), LongOption::ApiInfo);
        assert_eq!(LongOption::parse(b"headless"), LongOption::Headless);
        assert_eq!(LongOption::parse(b"embed"), LongOption::Embed);
        assert_eq!(LongOption::parse(b"listen"), LongOption::Operand(6));
        assert_eq!(LongOption::parse(b"server"), LongOption::Operand(6));
        assert_eq!(LongOption::parse(b"cmd"), LongOption::Operand(3));
        assert_eq!(LongOption::parse(b"startuptime"), LongOption::Operand(11));
        assert_eq!(LongOption::parse(b"literal"), LongOption::Literal);
        assert_eq!(LongOption::parse(b"remote-send"), LongOption::Remote);
        assert_eq!(LongOption::parse(b"NoPlugin"), LongOption::NoPlugin);
        assert_eq!(LongOption::parse(b"CLEAN"), LongOption::Clean);
        assert_eq!(LongOption::parse(b"luamod-dev"), LongOption::LuaModDev);
        assert_eq!(LongOption::parse(b"luamod-de"), LongOption::LuaModDev);
        assert_eq!(LongOption::parse(b"luamod-d"), LongOption::Unknown);
        assert_eq!(LongOption::parse(b"help-extra"), LongOption::Unknown);
        assert_eq!(LongOption::parse(b"unknown"), LongOption::Unknown);
    }
}
