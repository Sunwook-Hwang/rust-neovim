//! Ex output redirection and file creation preserve Native resource ownership.
use super::ranges::Exarg;
use crate::runtime_rs::uv::error::UvError;
use crate::{
    environment::expand::expand_env_owned,
    filesystem::{descriptors::reovim_os_fopen, os_isdir, os_path_exists},
    message::{FormatArg, semsg_fmt},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::output_files::{self, REDIRECTION};
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RedirTarget {
    End,
    File { append: bool, path_offset: usize },
    RegisterEmpty,
    Register { reg: u8, clear: bool },
    RegisterInvalid,
    Variable { append: bool, name_offset: usize },
    Invalid,
}

fn skip_ascii_white(bytes: &[u8], mut idx: usize) -> usize {
    while matches!(bytes.get(idx), Some(b' ' | b'\t')) {
        idx += 1;
    }
    idx
}

fn parse_redir_target(arg: &[u8]) -> RedirTarget {
    if arg.eq_ignore_ascii_case(b"END") {
        return RedirTarget::End;
    }
    if let Some(after_gt) = arg.strip_prefix(b">") {
        let (append, start) = if after_gt.starts_with(b">") {
            (true, 2)
        } else {
            (false, 1)
        };
        return RedirTarget::File {
            append,
            path_offset: skip_ascii_white(arg, start),
        };
    }
    if let Some(rest) = arg.strip_prefix(b"@") {
        let Some((&reg, tail)) = rest.split_first() else {
            return RedirTarget::RegisterEmpty;
        };
        return if tail == b">>" {
            RedirTarget::Register { reg, clear: false }
        } else if tail.is_empty() || tail == b">" {
            RedirTarget::Register {
                reg,
                clear: !reg.is_ascii_uppercase(),
            }
        } else {
            RedirTarget::RegisterInvalid
        };
    }
    if let Some(after_eq_gt) = arg.strip_prefix(b"=>") {
        let (append, start) = if after_eq_gt.starts_with(b">") {
            (true, 3)
        } else {
            (false, 2)
        };
        return RedirTarget::Variable {
            append,
            name_offset: skip_ascii_white(arg, start),
        };
    }
    RedirTarget::Invalid
}
/// Whether a command may write the output file `name`, which `force` lets overwrite another one.
/// When not, the user knows why.
fn may_write(name: &CStr, force: bool, append: bool) -> bool {
    let refusal = if cfg!(unix) && os_isdir(name) {
        c"E17: \"%s\" is a directory"
    } else if !force && !append && os_path_exists(name) {
        c"E189: \"%s\" exists (add ! to override)"
    } else {
        return true;
    };
    semsg_fmt(refusal, &[FormatArg::Str(name)]);
    false
}
const CANNOT_OPEN: &CStr = c"E190: Cannot open \"%s\" for writing";
/// Opens the output file `name` of a command, which `force` lets overwrite another one; null, and the
/// user knows why, when that fails. The stream is the caller's.
pub fn reovim_cmd_open_output(name: &CStr, force: bool, mode: &CStr) -> *mut c_void {
    if !may_write(name, force, mode.to_bytes().starts_with(b"a")) {
        return ptr::null_mut();
    }
    // SAFETY: Both are NUL-terminated.
    let stream = unsafe { reovim_os_fopen(name.as_ptr().cast(), mode.as_ptr().cast()) };
    if stream.is_null() {
        semsg_fmt(CANNOT_OPEN, &[FormatArg::Str(name)]);
    }
    stream
}
pub fn reovim_cmd_close_redirection() {
    REDIRECTION.close();
    reovim_base::editor_globals::set_redir_reg(0);
    if reovim_base::editor_globals::redir_vname() != 0 {
        super::ex_docmd_retired::var_redir_stop();
        reovim_base::editor_globals::set_redir_vname(0);
    }
}
/// `:redir`.
pub(crate) fn reovim_ex_redir(e: &mut ExCommand<'_>) {
    let arg = e.arg_cstr();
    let from = |offset: usize| {
        CStr::from_bytes_with_nul(&arg.to_bytes_with_nul()[offset..]).unwrap_or(c"")
    };
    let invalid = || {
        semsg_fmt(c"E475: Invalid argument: %s", &[FormatArg::Str(arg)]);
    };
    match parse_redir_target(arg.to_bytes()) {
        RedirTarget::End | RedirTarget::RegisterEmpty => reovim_cmd_close_redirection(),
        RedirTarget::File {
            append,
            path_offset,
        } => {
            reovim_cmd_close_redirection();
            let name = CString::new(expand_env_owned(from(path_offset))).unwrap_or_default();
            if may_write(&name, e.forceit != 0, append) {
                let file = output_files::open(&name, append).ok();
                if file.is_none() {
                    semsg_fmt(CANNOT_OPEN, &[FormatArg::Str(&name)]);
                }
                REDIRECTION.replace(file);
            }
        }
        RedirTarget::Register { reg, clear } => {
            reovim_cmd_close_redirection();
            if super::ex_docmd_retired::valid_yank_reg(i32::from(reg as i8), true) && reg != b'_' {
                reovim_base::editor_globals::set_redir_reg(i32::from(reg));
                if clear {
                    super::ex_docmd_retired::write_reg_contents(i32::from(reg), b"", false);
                }
            } else {
                reovim_base::editor_globals::set_redir_reg(0);
                invalid();
            }
        }
        RedirTarget::RegisterInvalid => {
            reovim_cmd_close_redirection();
            reovim_base::editor_globals::set_redir_reg(0);
            invalid();
        }
        RedirTarget::Variable {
            append,
            name_offset,
        } => {
            reovim_cmd_close_redirection();
            if super::ex_docmd_retired::var_redir_start(from(name_offset), append) {
                reovim_base::editor_globals::set_redir_vname(1);
            }
        }
        RedirTarget::Invalid => invalid(),
    }
    if REDIRECTION.is_open()
        || reovim_base::editor_globals::redir_reg() != 0
        || reovim_base::editor_globals::redir_vname() != 0
    {
        reovim_base::editor_globals::set_redir_off(false);
    }
}
/// # Safety
/// Name is terminated; Native mkdir status and strerror are preserved verbatim.
pub unsafe extern "C-unwind" fn reovim_cmd_mkdir(name: *const u8, mode: i32) -> i32 {
    unsafe {
        let result = super::ex_docmd_retired::os_mkdir(CStr::from_ptr(name.cast()), mode);
        if result != 0 {
            semsg_fmt(
                c"E739: Cannot create directory %s: %s",
                &[
                    FormatArg::from_ptr(name),
                    FormatArg::from_ptr(UvError(result).message_ptr()),
                ],
            );
            0
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_redir_target_recognizes_end_case_insensitively() {
        assert_eq!(parse_redir_target(b"END"), RedirTarget::End);
        assert_eq!(parse_redir_target(b"end"), RedirTarget::End);
        assert_eq!(parse_redir_target(b"EnD"), RedirTarget::End);
        assert_eq!(parse_redir_target(b"END!"), RedirTarget::Invalid);
    }

    #[test]
    fn parse_redir_target_parses_file_and_variable_modes() {
        assert_eq!(
            parse_redir_target(b"> out.txt"),
            RedirTarget::File {
                append: false,
                path_offset: 2,
            }
        );
        assert_eq!(
            parse_redir_target(b">>\t out.txt"),
            RedirTarget::File {
                append: true,
                path_offset: 4,
            }
        );
        assert_eq!(
            parse_redir_target(b"=> g:var"),
            RedirTarget::Variable {
                append: false,
                name_offset: 3,
            }
        );
        assert_eq!(
            parse_redir_target(b"=>>g:var"),
            RedirTarget::Variable {
                append: true,
                name_offset: 3,
            }
        );
    }

    #[test]
    fn parse_redir_target_parses_register_clear_and_append_rules() {
        assert_eq!(parse_redir_target(b"@"), RedirTarget::RegisterEmpty);
        assert_eq!(
            parse_redir_target(b"@a"),
            RedirTarget::Register {
                reg: b'a',
                clear: true,
            }
        );
        assert_eq!(
            parse_redir_target(b"@a>"),
            RedirTarget::Register {
                reg: b'a',
                clear: true,
            }
        );
        assert_eq!(
            parse_redir_target(b"@a>>"),
            RedirTarget::Register {
                reg: b'a',
                clear: false,
            }
        );
        assert_eq!(
            parse_redir_target(b"@A"),
            RedirTarget::Register {
                reg: b'A',
                clear: false,
            }
        );
        assert_eq!(
            parse_redir_target(b"@A>"),
            RedirTarget::Register {
                reg: b'A',
                clear: false,
            }
        );
        assert_eq!(
            parse_redir_target(b"@a extra"),
            RedirTarget::RegisterInvalid
        );
        assert_eq!(parse_redir_target(b"@a>>>"), RedirTarget::RegisterInvalid);
    }

    #[test]
    fn parse_redir_target_rejects_unknown_prefixes() {
        assert_eq!(parse_redir_target(b""), RedirTarget::Invalid);
        assert_eq!(parse_redir_target(b"="), RedirTarget::Invalid);
        assert_eq!(parse_redir_target(b"foo"), RedirTarget::Invalid);
    }
}
