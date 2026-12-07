//! Phase 5 Final-3 Retirement Prep for `src/nvim/log.c`.
//!
//! Exported symbol inventory of `log.c.o` (8 symbols — 100% backed by `crate::logging`):
//! - `log_init` -> `records::reovim_log_init`
//! - `log_lock` -> `records::reovim_log_lock`
//! - `log_unlock` -> `records::reovim_log_unlock`
//! - `log_uv_handles` -> `super::reovim_log_uv_handles`
//! - `open_log_file` -> `super::reovim_open_log_file`
//! - `log_callstack_to_file` -> `trace::reovim_log_callstack_to_file`
//! - `log_callstack` -> `trace::reovim_log_callstack`
//! - `logmsg` (C-variadic) -> only called by `eval/funcs.c` in C and `logging.rs` in Rust;
//!   once `eval/funcs.c` retires, all Rust callers use `crate::logging::{log_cstr, log_fmt}`
//!   directly via `records::reovim_logmsg` without any C `va_list`.
//!
//! The helpers below stage the non-variadic glue currently static in `log.c` so that
//! removing `log.c` from `CMakeLists.txt` is a drop-in swap (no duplicate C symbols while
//! `log.c` is still compiled).

#![allow(dead_code)]

/// Formats the recursive-log error scheduled by `reovim_log_recursive`:
/// `E5430: <who>:<line>: recursive log!`
pub(crate) fn format_recursive_log_error(buf: &mut [u8; 256], who: &str, line: i32) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("E5430: {who}:{line}: recursive log!"))
}

/// Formats the log-directory creation warning emitted by `reovim_warn_log_dir`:
/// `Failed to create directory <dir> for writing logs: <err>`
pub(crate) fn format_log_dir_warning(buf: &mut [u8; 512], dir: &str, err_str: &str) -> usize {
    crate::message::format_into_stack_buf(
        buf,
        format_args!("Failed to create directory {dir} for writing logs: {err_str}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_recursive_log_error() {
        let mut buf = [0u8; 256];
        let n = format_recursive_log_error(&mut buf, "do_log", 42);
        assert_eq!(&buf[..n], b"E5430: do_log:42: recursive log!");
        assert_eq!(buf[n], 0);
    }

    #[test]
    fn test_format_log_dir_warning() {
        let mut buf = [0u8; 512];
        let n = format_log_dir_warning(&mut buf, "/tmp/nvim", "Permission denied");
        assert_eq!(
            &buf[..n],
            b"Failed to create directory /tmp/nvim for writing logs: Permission denied"
        );
        assert_eq!(buf[n], 0);
    }
}
