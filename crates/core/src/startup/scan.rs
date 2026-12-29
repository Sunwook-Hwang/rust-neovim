//! Scan startup options before the editor loads its configuration.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    diagnostics, edit_stdin_params,
    main_retired::{self as host, ScanError},
    params::{MAX_ARG_CMDS, StartupParams},
    parse_number_arg,
};
use crate::filesystem::os_isdir;
use core::ffi::CStr;
use std::{ffi::CString, rc::Rc};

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
    if reovim_base::option_values::SHADAFILE.first_byte() == 0 {
        host::scan_set_string(host::K_OPT_SHADAFILE, Some(c"NONE"));
    }
}

/// `arg` from its byte `start` on, which is not behind its end.
fn rest(arg: &CStr, start: usize) -> CString {
    CString::new(&arg.to_bytes()[start..]).unwrap_or_default()
}

fn file(params: &mut StartupParams, arg: &CStr) {
    if params.edit_type > EDIT_STDIN {
        fail(ScanError::TooManyFiles, Some(arg));
    }
    params.edit_type = EDIT_FILE;
    let use_curbuf = !edit_stdin_params(params);
    let joined = if params.diff_mode && os_isdir(arg) {
        if let Some(first) = super::early::get_fname() {
            if !os_isdir(&first) {
                let tail = crate::paths::native::path_tail_slice(first.to_bytes());
                let base = arg.to_bytes();
                let mut buf = Vec::with_capacity(base.len() + 1 + tail.len());
                buf.extend_from_slice(base);
                if !base.is_empty() && !base.ends_with(b"/") && !tail.starts_with(b"/") {
                    buf.push(b'/');
                }
                buf.extend_from_slice(tail);
                std::ffi::CString::new(buf).ok()
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let candidate = joined.as_deref().unwrap_or(arg);
    let fixed = crate::paths::identity::fix_case(candidate);
    let name = fixed.as_deref().unwrap_or(candidate);
    crate::upcalls_l4_eval::reovim_upcall_l4e_alist_add(name, use_curbuf);
}

/// Adds `value` to the commands of one kind.
fn command(commands: &mut Vec<CString>, value: CString) {
    if commands.len() >= MAX_ARG_CMDS {
        fail(ScanError::ExtraCommand, None);
    }
    commands.push(value);
}

pub(super) fn command_line_scan(p: &mut StartupParams) {
    let args = Rc::clone(&p.args);
    let mut literal = false;
    let mut index = 1;
    'arguments: while index < args.len() {
        let arg_cstr = args[index].as_c_str();
        let bytes = arg_cstr.to_bytes();
        if literal || !matches!(bytes.first(), Some(b'+' | b'-')) {
            file(p, arg_cstr);
        } else if bytes[0] == b'+' {
            let value = if bytes.len() == 1 {
                c"$".to_owned()
            } else {
                rest(arg_cstr, 1)
            };
            command(&mut p.commands, value);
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
                            p.no_swap_file = true;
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
                                p.remote = Some(index);
                            }
                            LongOption::NoPlugin => {
                                reovim_base::option_values::LOADPLUGINS.set(false);
                            }
                            LongOption::Clean => {
                                p.use_vimrc = Some(c"NONE".to_owned());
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
                    b'd' => p.diff_mode = true,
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
                    b'n' => p.no_swap_file = true,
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
                                p.use_ef = Some(rest(arg_cstr, cursor));
                            } else {
                                p.tagname = Some(rest(arg_cstr, cursor));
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
                        p.no_swap_file = true;
                        default_shada();
                    }
                    b'v' => {
                        diagnostics::version();
                        host::os_exit(0);
                    }
                    b'V' => {
                        reovim_base::editor_globals::set_verbose(i64::from(parse_number_arg(
                            bytes,
                            &mut cursor,
                            10,
                        )));
                        if cursor < bytes.len() {
                            host::scan_set_string(
                                host::K_OPT_VERBOSEFILE,
                                Some(&rest(arg_cstr, cursor)),
                            );
                        }
                        break;
                    }
                    b'w' if bytes.get(cursor).is_some_and(u8::is_ascii_digit) => {
                        host::scan_set_height(parse_number_arg(bytes, &mut cursor, 10));
                    }
                    b'c' if cursor < bytes.len() => {
                        command(&mut p.commands, rest(arg_cstr, cursor));
                        break;
                    }
                    b'c' | b'S' | b'i' | b'l' | b's' | b'u' | b'U' | b'w' | b'W' => operand = true,
                    _ => fail(ScanError::Unknown, Some(arg_cstr)),
                }
                if operand {
                    if cursor != bytes.len() {
                        fail(ScanError::Garbage, Some(arg_cstr));
                    }
                    let next = args.get(index + 1).map(CString::as_c_str);
                    if letter == b'S' {
                        let mut line = b"so ".to_vec();
                        if let Some(value) = next.filter(|v| !v.to_bytes().starts_with(b"-")) {
                            index += 1;
                            line.extend_from_slice(value.to_bytes());
                        } else {
                            line.extend_from_slice(b"Session.vim");
                        }
                        command(&mut p.commands, CString::new(line).unwrap_or_default());
                        break;
                    }
                    let value = next.unwrap_or_else(|| fail(ScanError::Missing, Some(arg_cstr)));
                    index += 1;
                    match letter {
                        b'c' => command(&mut p.commands, value.to_owned()),
                        b'-' => match bytes {
                            b"--cmd" => command(&mut p.pre_commands, value.to_owned()),
                            b"--listen" => p.listen_addr = Some(value.to_owned()),
                            b"--server" => p.server_addr = Some(value.to_owned()),
                            _ => (),
                        },
                        b'q' => p.use_ef = Some(value.to_owned()),
                        b't' => p.tagname = Some(value.to_owned()),
                        b'i' => host::scan_set_string(host::K_OPT_SHADAFILE, Some(value)),
                        b'l' => {
                            reovim_base::editor_globals::set_headless_mode(true);
                            reovim_base::editor_globals::set_silent_mode(true);
                            reovim_base::editor_globals::set_verbose(1);
                            p.no_swap_file = true;
                            p.use_vimrc.get_or_insert_with(|| c"NONE".to_owned());
                            default_shada();
                            p.lua_script = Some((value.to_owned(), index));
                            break 'arguments;
                        }
                        b's' => {
                            if p.scriptin.is_some() {
                                host::scan_error(
                                    ScanError::DuplicateScript,
                                    Some(arg_cstr),
                                    Some(value),
                                );
                            }
                            p.scriptin = Some(value.to_owned());
                        }
                        b'u' => p.use_vimrc = Some(value.to_owned()),
                        b'U' => (),
                        b'w' if value.to_bytes().first().is_some_and(u8::is_ascii_digit) => {
                            let mut start = 0;
                            let value_bytes = value.to_bytes();
                            host::scan_set_height(parse_number_arg(value_bytes, &mut start, 10));
                        }
                        b'w' | b'W' => {
                            if p.scriptout.is_some() {
                                host::scan_error(
                                    ScanError::DuplicateScript,
                                    Some(arg_cstr),
                                    Some(value),
                                );
                            }
                            p.scriptout = Some(value.to_owned());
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
        && (reovim_base::editor_globals::silent_mode() || p.lua_script.is_some())
    {
        fail(ScanError::EmbedConflict, None);
    }
    if let Some(first) = p.commands.first() {
        let mut swap = vec![b':'];
        swap.extend_from_slice(first.to_bytes());
        swap.push(b'\r');
        host::scan_swapcommand(&swap);
    }
    host::startup_time_msg(c"parsing arguments");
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
