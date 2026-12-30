//! The options of the command line: first read without any effect, then applied before the editor loads its
//! configuration.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    diagnostics, edit_stdin_params,
    main_retired::{self as host, ScanError},
    params::{MAX_ARG_CMDS, StartupParams},
    parse_number_arg,
};
use crate::filesystem::os_isdir;
use core::ffi::CStr;
use std::ffi::CString;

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

/// What one option or name asks for.
#[derive(Debug, PartialEq, Eq)]
enum Action<'a> {
    File(&'a CStr),
    Stdin,
    /// `-` or `-s` after `-e`.
    Silent,
    Command(CString),
    PreCommand(&'a CStr),
    Headless,
    Embed,
    /// Which argument starts with `--remote`.
    Remote(usize),
    Listen(&'a CStr),
    Server(&'a CStr),
    NoPlugin,
    Clean,
    LuaModDev,
    Arabic,
    Binary,
    DebugBreak,
    Diff,
    Ex {
        input_is_text: bool,
    },
    Hebrew,
    NoWrite,
    NoModifiable,
    NoSwapFile,
    Windows {
        count: i32,
        layout: i32,
    },
    EditType(i32),
    ErrorFile(CString),
    Tag(CString),
    ReadOnly,
    Recovery,
    Shada(&'a CStr),
    /// No shada file, if none was named.
    DefaultShada,
    Verbose(i32),
    VerboseFile(CString),
    Height(i32),
    /// The script of `-l`, and which argument it is.
    LuaScript(&'a CStr, usize),
    ScriptIn(&'a CStr),
    ScriptOut {
        name: &'a CStr,
        is_appended: bool,
    },
    Vimrc(&'a CStr),
}

/// Why the program ends with its command line.
#[derive(Debug, PartialEq, Eq)]
enum Stop<'a> {
    Usage,
    Version,
    ApiInfo,
    Error(ScanError, Option<&'a CStr>, Option<&'a CStr>),
}

fn error<'a>(kind: ScanError, option: &'a CStr) -> Stop<'a> {
    Stop::Error(kind, Some(option), None)
}

/// The command line as it was read, not yet applied.
pub(super) struct CommandLine<'a> {
    actions: Vec<Action<'a>>,
    stop: Option<Stop<'a>>,
}

impl CommandLine<'_> {
    /// Whether this process will do nothing but show a server of its own in the terminal, and applies the
    /// command line without a message. The server can start before that then.
    pub(super) fn is_plain_tui_client(&self) -> bool {
        let has = |test: fn(&Action) -> bool| self.actions.iter().any(test);
        self.stop.is_none()
            && !has(|action| {
                matches!(
                    action,
                    Action::Headless
                        | Action::Embed
                        | Action::Silent
                        | Action::LuaScript(..)
                        | Action::Remote(_)
                        // These two can fail.
                        | Action::VerboseFile(_)
                        | Action::Hebrew
                )
            })
            // Without a file, recovery lists the swap files and ends.
            && (!has(|action| *action == Action::Recovery)
                || has(|action| matches!(action, Action::File(_))))
    }
}

/// `arg` from its byte `start` on, which is not behind its end.
fn rest(arg: &CStr, start: usize) -> CString {
    CString::new(&arg.to_bytes()[start..]).unwrap_or_default()
}

/// Reads `args`, the first of which is the name of the program. Changes nothing and tells nothing.
pub(super) fn parse(args: &[CString]) -> CommandLine<'_> {
    let mut parser = Parser {
        args,
        ..Parser::default()
    };
    let stop = parser.run().err();
    CommandLine {
        actions: parser.actions,
        stop,
    }
}

#[derive(Default)]
struct Parser<'a> {
    args: &'a [CString],
    actions: Vec<Action<'a>>,
    edit_type: i32,
    num_commands: usize,
    num_pre_commands: usize,
    is_ex: bool,
    is_silent: bool,
    is_embedded: bool,
    has_script_in: bool,
    has_script_out: bool,
}

impl<'a> Parser<'a> {
    fn file(&mut self, arg: &'a CStr) -> Result<(), Stop<'a>> {
        if self.edit_type > EDIT_STDIN {
            return Err(error(ScanError::TooManyFiles, arg));
        }
        self.edit_type = EDIT_FILE;
        self.actions.push(Action::File(arg));
        Ok(())
    }

    fn command(&mut self, value: CString) -> Result<(), Stop<'a>> {
        if self.num_commands >= MAX_ARG_CMDS {
            return Err(Stop::Error(ScanError::ExtraCommand, None, None));
        }
        self.num_commands += 1;
        self.actions.push(Action::Command(value));
        Ok(())
    }

    fn silent(&mut self) {
        self.is_silent = true;
        self.actions.push(Action::Silent);
    }

    fn run(&mut self) -> Result<(), Stop<'a>> {
        let args = self.args;
        let mut literal = false;
        let mut index = 1;
        'arguments: while index < args.len() {
            let arg = args[index].as_c_str();
            let bytes = arg.to_bytes();
            if literal || !matches!(bytes.first(), Some(b'+' | b'-')) {
                self.file(arg)?;
            } else if bytes[0] == b'+' {
                self.command(if bytes.len() == 1 {
                    c"$".to_owned()
                } else {
                    rest(arg, 1)
                })?;
            } else {
                let mut cursor = 1;
                loop {
                    let letter = bytes.get(cursor).copied().unwrap_or(0);
                    cursor += 1;
                    let mut operand = false;
                    match letter {
                        0 if self.is_ex => self.silent(),
                        0 => {
                            if self.edit_type > EDIT_STDIN {
                                return Err(error(ScanError::TooManyFiles, arg));
                            }
                            self.edit_type = EDIT_STDIN;
                            self.actions.push(Action::Stdin);
                        }
                        b'-' => {
                            let long = bytes.get(cursor..).unwrap_or(&[]);
                            match LongOption::parse(long) {
                                LongOption::Help => return Err(Stop::Usage),
                                LongOption::Version => return Err(Stop::Version),
                                LongOption::ApiInfo => return Err(Stop::ApiInfo),
                                LongOption::Headless => self.actions.push(Action::Headless),
                                LongOption::Embed => {
                                    self.is_embedded = true;
                                    self.actions.push(Action::Embed);
                                }
                                LongOption::Operand(len) => {
                                    operand = true;
                                    cursor += len;
                                }
                                LongOption::Literal => {
                                    // All filename arguments are already literal.
                                }
                                LongOption::Remote => self.actions.push(Action::Remote(index)),
                                LongOption::NoPlugin => self.actions.push(Action::NoPlugin),
                                LongOption::Clean => self.actions.push(Action::Clean),
                                LongOption::LuaModDev => self.actions.push(Action::LuaModDev),
                                LongOption::EndOfOptions => literal = true,
                                LongOption::Unknown => {
                                    return Err(error(ScanError::Unknown, arg));
                                }
                            }
                            if !operand {
                                break;
                            }
                        }
                        b'A' => self.actions.push(Action::Arabic),
                        b'b' => self.actions.push(Action::Binary),
                        b'D' => self.actions.push(Action::DebugBreak),
                        b'd' => self.actions.push(Action::Diff),
                        b'e' | b'E' => {
                            self.is_ex = true;
                            self.actions.push(Action::Ex {
                                input_is_text: letter == b'E',
                            });
                        }
                        b'f' | b'N' | b'X' => (),
                        b'?' | b'h' => return Err(Stop::Usage),
                        b'H' => self.actions.push(Action::Hebrew),
                        b'M' => self.actions.push(Action::NoModifiable),
                        b'm' => self.actions.push(Action::NoWrite),
                        b'n' => self.actions.push(Action::NoSwapFile),
                        b'p' | b'o' | b'O' => {
                            let count = parse_number_arg(bytes, &mut cursor, 0);
                            let layout = match letter {
                                b'o' => 1,
                                b'O' => 2,
                                _ => 3,
                            };
                            self.actions.push(Action::Windows { count, layout });
                        }
                        b'q' | b't' => {
                            if self.edit_type != 0 {
                                return Err(error(ScanError::TooManyFiles, arg));
                            }
                            self.edit_type = if letter == b'q' { EDIT_QF } else { EDIT_TAG };
                            self.actions.push(Action::EditType(self.edit_type));
                            if cursor < bytes.len() {
                                let name = rest(arg, cursor);
                                self.actions.push(if letter == b'q' {
                                    Action::ErrorFile(name)
                                } else {
                                    Action::Tag(name)
                                });
                                break;
                            }
                            operand = letter == b't' || index + 1 < args.len();
                        }
                        b'R' => self.actions.push(Action::ReadOnly),
                        b'r' | b'L' => self.actions.push(Action::Recovery),
                        b's' if self.is_ex => {
                            self.silent();
                            self.actions.push(Action::DefaultShada);
                        }
                        b'v' => return Err(Stop::Version),
                        b'V' => {
                            let level = parse_number_arg(bytes, &mut cursor, 10);
                            self.actions.push(Action::Verbose(level));
                            if cursor < bytes.len() {
                                self.actions.push(Action::VerboseFile(rest(arg, cursor)));
                            }
                            break;
                        }
                        b'w' if bytes.get(cursor).is_some_and(u8::is_ascii_digit) => {
                            let height = parse_number_arg(bytes, &mut cursor, 10);
                            self.actions.push(Action::Height(height));
                        }
                        b'c' if cursor < bytes.len() => {
                            self.command(rest(arg, cursor))?;
                            break;
                        }
                        b'c' | b'S' | b'i' | b'l' | b's' | b'u' | b'U' | b'w' | b'W' => {
                            operand = true;
                        }
                        _ => return Err(error(ScanError::Unknown, arg)),
                    }
                    if operand {
                        if cursor != bytes.len() {
                            return Err(error(ScanError::Garbage, arg));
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
                            self.command(CString::new(line).unwrap_or_default())?;
                            break;
                        }
                        let Some(value) = next else {
                            return Err(error(ScanError::Missing, arg));
                        };
                        index += 1;
                        self.operand(arg, letter, value, index)?;
                        if letter == b'l' {
                            break 'arguments;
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
        if self.is_embedded && self.is_silent {
            return Err(Stop::Error(ScanError::EmbedConflict, None, None));
        }
        Ok(())
    }

    /// `value`, the argument number `index`, belongs to the option `letter` of `arg`.
    fn operand(
        &mut self,
        arg: &'a CStr,
        letter: u8,
        value: &'a CStr,
        index: usize,
    ) -> Result<(), Stop<'a>> {
        let value_bytes = value.to_bytes();
        let again = Stop::Error(ScanError::DuplicateScript, Some(arg), Some(value));
        self.actions.push(match letter {
            b'c' => return self.command(value.to_owned()),
            b'-' => match arg.to_bytes() {
                b"--cmd" => {
                    if self.num_pre_commands >= MAX_ARG_CMDS {
                        return Err(Stop::Error(ScanError::ExtraCommand, None, None));
                    }
                    self.num_pre_commands += 1;
                    Action::PreCommand(value)
                }
                b"--listen" => Action::Listen(value),
                b"--server" => Action::Server(value),
                _ => return Ok(()),
            },
            b'q' => Action::ErrorFile(value.to_owned()),
            b't' => Action::Tag(value.to_owned()),
            b'i' => Action::Shada(value),
            b'l' => {
                self.is_silent = true;
                Action::LuaScript(value, index)
            }
            b's' => {
                if core::mem::replace(&mut self.has_script_in, true) {
                    return Err(again);
                }
                Action::ScriptIn(value)
            }
            b'u' => Action::Vimrc(value),
            b'U' => return Ok(()),
            b'w' if value_bytes.first().is_some_and(u8::is_ascii_digit) => {
                Action::Height(parse_number_arg(value_bytes, &mut 0, 10))
            }
            b'w' | b'W' => {
                if core::mem::replace(&mut self.has_script_out, true) {
                    return Err(again);
                }
                Action::ScriptOut {
                    name: value,
                    is_appended: letter == b'w',
                }
            }
            _ => unreachable!(),
        });
        Ok(())
    }
}

fn default_shada() {
    if reovim_base::option_values::SHADAFILE.first_byte() == 0 {
        host::scan_set_string(host::K_OPT_SHADAFILE, Some(c"NONE"));
    }
}

fn add_file(params: &mut StartupParams, arg: &CStr) {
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

fn apply(p: &mut StartupParams, action: Action) {
    use reovim_base::{editor_globals, option_values};
    match action {
        Action::File(name) => add_file(p, name),
        Action::Stdin => {
            p.had_stdin_file = true;
            p.edit_type = EDIT_STDIN;
        }
        Action::Silent => {
            editor_globals::set_silent_mode(true);
            p.no_swap_file = true;
        }
        Action::Command(line) => p.commands.push(line),
        Action::PreCommand(line) => p.pre_commands.push(line.to_owned()),
        Action::Headless => editor_globals::set_headless_mode(true),
        Action::Embed => editor_globals::set_embedded_mode(true),
        Action::Remote(index) => p.remote = Some(index),
        Action::Listen(address) => p.listen_addr = Some(address.to_owned()),
        Action::Server(address) => p.server_addr = Some(address.to_owned()),
        Action::NoPlugin => option_values::LOADPLUGINS.set(false),
        Action::Clean => {
            p.use_vimrc = Some(c"NONE".to_owned());
            p.clean = true;
            host::scan_set_string(host::K_OPT_SHADAFILE, Some(c"NONE"));
        }
        Action::LuaModDev => editor_globals::set_nlua_disable_preload(true),
        Action::Arabic => host::scan_set_bool(host::K_OPT_ARABIC, true),
        Action::Binary => host::scan_binary(),
        Action::DebugBreak => p.use_debug_break_level = 9999,
        Action::Diff => p.diff_mode = true,
        Action::Ex { input_is_text } => {
            editor_globals::set_exmode_active(true);
            p.input_istext |= input_is_text;
        }
        Action::Hebrew => {
            host::scan_set_string(host::K_OPT_KEYMAP, Some(c"hebrew"));
            host::scan_set_bool(host::K_OPT_RIGHTLEFT, true);
        }
        Action::NoWrite => option_values::WRITE.set(false),
        Action::NoModifiable => {
            host::reset_modifiable();
            option_values::WRITE.set(false);
        }
        Action::NoSwapFile => p.no_swap_file = true,
        Action::Windows { count, layout } => {
            p.window_count = count;
            p.window_layout = layout;
        }
        Action::EditType(kind) => p.edit_type = kind,
        Action::ErrorFile(name) => p.use_ef = Some(name),
        Action::Tag(name) => p.tagname = Some(name),
        Action::ReadOnly => {
            editor_globals::set_readonlymode(true);
            host::scan_buffer_readonly();
            option_values::UPDATECOUNT.set(10000);
        }
        Action::Recovery => editor_globals::set_recoverymode(true),
        Action::Shada(name) => host::scan_set_string(host::K_OPT_SHADAFILE, Some(name)),
        Action::DefaultShada => default_shada(),
        Action::Verbose(level) => editor_globals::set_verbose(i64::from(level)),
        Action::VerboseFile(name) => {
            host::scan_set_string(host::K_OPT_VERBOSEFILE, Some(&name));
        }
        Action::Height(height) => host::scan_set_height(height),
        Action::LuaScript(script, index) => {
            editor_globals::set_headless_mode(true);
            editor_globals::set_silent_mode(true);
            editor_globals::set_verbose(1);
            p.no_swap_file = true;
            p.use_vimrc.get_or_insert_with(|| c"NONE".to_owned());
            default_shada();
            p.lua_script = Some((script.to_owned(), index));
        }
        Action::ScriptIn(name) => p.scriptin = Some(name.to_owned()),
        Action::ScriptOut { name, is_appended } => {
            p.scriptout = Some(name.to_owned());
            p.scriptout_append = is_appended;
        }
        Action::Vimrc(name) => p.use_vimrc = Some(name.to_owned()),
    }
}

/// Does what `line` asks for. Does not return if the program ends with it.
pub(super) fn command_line_scan(p: &mut StartupParams, line: CommandLine) {
    for action in line.actions {
        apply(p, action);
    }
    match line.stop {
        None => (),
        Some(Stop::Usage) => {
            diagnostics::usage();
            host::os_exit(0);
        }
        Some(Stop::Version) => {
            diagnostics::version();
            host::os_exit(0);
        }
        Some(Stop::ApiInfo) => {
            host::scan_api_info();
            host::os_exit(0);
        }
        Some(Stop::Error(kind, option, value)) => host::scan_error(kind, option, value),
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
    use super::{LongOption, ScanError, Stop, parse};
    use std::ffi::CString;

    fn line(args: &[&str]) -> Vec<CString> {
        ["rvim"]
            .iter()
            .chain(args)
            .map(|arg| CString::new(*arg).expect("no NUL"))
            .collect()
    }

    #[test]
    fn a_plain_tui_client_starts_its_server_early() {
        for args in [
            &[][..],
            &["--clean", "+qa!"],
            &["--clean", "--startuptime", "/tmp/st.log", "foo.rs"],
            &["-u", "NONE", "-i", "NONE", "-nR", "-o2", "a.txt"],
            &["--", "--headless"],
            &["-"],
            &["-r", "a.txt"],
            &["-e"],
        ] {
            assert!(parse(&line(args)).is_plain_tui_client(), "{args:?}");
        }
    }

    #[test]
    fn another_process_or_one_with_an_error_starts_no_server_early() {
        for args in [
            &["--headless"][..],
            &["--embed"],
            &["--version"],
            &["--help"],
            &["--api-info"],
            &["--server", "/tmp/sock", "--remote", "foo.txt"],
            &["--remote-ui"],
            &["-es"],
            &["-Es"],
            &["-l", "script.lua"],
            &["-v"],
            &["-h"],
            &["-r"],
            &["--unknown-flag"],
            &["-u"],
            &["--startuptime"],
            &["--cmd=x"],
            &["-t", "a", "file"],
            &["-w", "a", "-w", "b"],
            &["-V3/no/such/file"],
        ] {
            assert!(!parse(&line(args)).is_plain_tui_client(), "{args:?}");
        }
    }

    #[test]
    fn the_first_error_ends_the_command_line() {
        let args = line(&["-c", "1", "-s", "a", "-s", "b", "--none"]);
        let read = parse(&args);
        assert_eq!(read.actions.len(), 2);
        let again = Stop::Error(ScanError::DuplicateScript, Some(c"-s"), Some(c"b"));
        assert_eq!(read.stop, Some(again));
        let args = line(&["-c"; 22]);
        let too_many = Stop::Error(ScanError::ExtraCommand, None, None);
        assert_eq!(parse(&args).stop, Some(too_many));
        let args = line(&["--embed", "-es"]);
        let conflict = Stop::Error(ScanError::EmbedConflict, None, None);
        assert_eq!(parse(&args).stop, Some(conflict));
    }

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
