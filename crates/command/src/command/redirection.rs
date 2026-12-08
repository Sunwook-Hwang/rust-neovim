//! Ex output redirection and file creation preserve Native resource ownership.
use super::{ranges::Exarg, services::format_single_string};
use crate::runtime_rs::uv::error::UvError;
use crate::{
    environment::expand::expand_env_save,
    filesystem::{descriptors::reovim_os_fopen, os_isdir, os_path_exists},
    message::{FormatArg, semsg_fmt},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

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
// Redirection state lives in Native globals; these accessors keep the former Host field casts.
fn file() -> *mut *mut c_void {
    crate::startup::globals_retired::redir_fd
        .get()
        .cast::<*mut c_void>()
}
fn off() -> *mut bool {
    crate::startup::globals_retired::redir_off
        .get()
        .cast::<bool>()
}
/// # Safety
/// Terminated file/mode strings are borrowed; returned stream is owned by the caller.
pub unsafe extern "C-unwind" fn reovim_cmd_open_output(
    name: *mut u8,
    force: i32,
    mode: *mut u8,
) -> *mut c_void {
    unsafe {
        if cfg!(unix) && os_isdir(name) {
            semsg_fmt(
                c"E17: \"%s\" is a directory".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
            return ptr::null_mut();
        }
        if force == 0 && *mode != b'a' && os_path_exists(name) {
            semsg_fmt(
                c"E189: \"%s\" exists (add ! to override)".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
            return ptr::null_mut();
        }
        let stream = reovim_os_fopen(name, mode);
        if stream.is_null() {
            semsg_fmt(
                c"E190: Cannot open \"%s\" for writing".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
        }
        stream
    }
}
/// # Safety
/// Redirection stream/variable services retain Native close and callback ordering.
pub fn reovim_cmd_close_redirection() {
    // SAFETY: Main-thread redirection file global is initialized.
    unsafe {
        if !(*file()).is_null() {
            super::ex_docmd_retired::fclose(*file());
            *file() = ptr::null_mut();
        }
        reovim_base::editor_globals::set_redir_reg(0);
        if reovim_base::editor_globals::redir_vname() != 0 {
            super::ex_docmd_retired::var_redir_stop();
            reovim_base::editor_globals::set_redir_vname(0);
        }
    }
}
/// # Safety
/// Ex argument remains borrowed; globals are reread after resource and variable callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_redir(e: *mut Exarg) {
    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; redirection globals are reread after callbacks.
    unsafe {
        let arg = (*e).arg;
        let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
        match parse_redir_target(arg_bytes) {
            RedirTarget::End => {
                reovim_cmd_close_redirection();
            }
            RedirTarget::File {
                append,
                path_offset,
            } => {
                let mode = if append {
                    c"a".as_ptr().cast_mut().cast()
                } else {
                    c"w".as_ptr().cast_mut().cast()
                };
                reovim_cmd_close_redirection();
                let name = expand_env_save(arg.add(path_offset));
                if name.is_null() {
                    return;
                }
                *file() = reovim_cmd_open_output(name, (*e).forceit, mode);
                crate::allocation::reovim_xfree(name.cast());
            }
            RedirTarget::RegisterEmpty => {
                reovim_cmd_close_redirection();
            }
            RedirTarget::Register { reg, clear } => {
                reovim_cmd_close_redirection();
                if super::ex_docmd_retired::valid_yank_reg(i32::from(reg as i8), true)
                    && reg != b'_'
                {
                    reovim_base::editor_globals::set_redir_reg(i32::from(reg));
                    if clear {
                        super::ex_docmd_retired::write_reg_contents(
                            reovim_base::editor_globals::redir_reg(),
                            c"".as_ptr().cast(),
                            0,
                            0,
                        );
                    }
                } else {
                    reovim_base::editor_globals::set_redir_reg(0);
                    semsg_fmt(
                        c"E475: Invalid argument: %s".as_ptr().cast(),
                        &[FormatArg::Str((*e).arg)],
                    );
                }
            }
            RedirTarget::RegisterInvalid => {
                reovim_cmd_close_redirection();
                reovim_base::editor_globals::set_redir_reg(0);
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str((*e).arg)],
                );
            }
            RedirTarget::Variable {
                append,
                name_offset,
            } => {
                reovim_cmd_close_redirection();
                if super::ex_docmd_retired::var_redir_start(arg.add(name_offset), append) == 1 {
                    reovim_base::editor_globals::set_redir_vname(1);
                }
            }
            RedirTarget::Invalid => {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str((*e).arg)],
                );
            }
        }
        if !(*file()).is_null()
            || reovim_base::editor_globals::redir_reg() != 0
            || reovim_base::editor_globals::redir_vname() != 0
        {
            *off() = false;
        }
    }
}
/// # Safety
/// Name is terminated; Native mkdir status and strerror are preserved verbatim.
pub unsafe extern "C-unwind" fn reovim_cmd_mkdir(name: *const u8, mode: i32) -> i32 {
    unsafe {
        let result = super::ex_docmd_retired::os_mkdir(name, mode);
        if result != 0 {
            semsg_fmt(
                c"E739: Cannot create directory %s: %s".as_ptr().cast(),
                &[
                    FormatArg::Str(name),
                    FormatArg::Str(UvError(result).message_ptr()),
                ],
            );
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Output has DIALOG_MSG_SIZE bytes; format/name are Native terminated strings.
pub unsafe extern "C" fn reovim_cmd_dialog_message(
    output: *mut u8,
    format: *const u8,
    name: *const u8,
) {
    unsafe {
        format_single_string(
            output,
            1000,
            format,
            if name.is_null() {
                c"Untitled".as_ptr().cast()
            } else {
                name
            },
        );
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
