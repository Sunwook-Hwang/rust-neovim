//! Retired `eval/fs.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_fs_host` table live here.
#![allow(non_upper_case_globals)]
use super::*;

pub(super) use crate::fileio::retired::{
    remove_recursive_cstr as delete_recursive, vim_copyfile_cstr as vim_copyfile,
};
pub(super) use crate::filesystem::operations::os_rmdir;
#[cfg(windows)]
pub(super) use crate::filesystem::windows_links::{
    reovim_os_is_reparse_point_include as os_is_reparse_point_include,
    reovim_os_resolve_shortcut as os_resolve_shortcut,
};
pub(super) use crate::paths::file_search::{PLATFORM_FLAGS, PathSearch, Wanted};
use crate::runtime_rs::uv::error::UvError;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_cmd_changedir_func as changedir_func,
    reovim_upcall_l4e_cmd_vim_mkdir_emsg as vim_mkdir_emsg,
};
use crate::value::script_table::is_lua as script_is_lua;

pub(super) use crate::environment::expand::expand_env_owned;

pub(super) fn fs_lstat(path: &core::ffi::CStr) -> Option<FileData> {
    crate::runtime_rs::uv::fs::lstat(path)
        .ok()
        .map(|info| FileData::from_stat(&info))
}

fn format_scope_error<'a>(scope: &[u8], out: &'a mut [u8; 1025]) -> &'a core::ffi::CStr {
    const PREFIX: &[u8] = b"E475: Invalid value for argument scope: ";
    let prefix_len = PREFIX.len();
    out[..prefix_len].copy_from_slice(PREFIX);
    let copy_len = scope.len().min(out.len() - 1 - prefix_len);
    out[prefix_len..prefix_len + copy_len].copy_from_slice(&scope[..copy_len]);
    let nul_pos = prefix_len + copy_len;
    out[nul_pos] = 0;
    core::ffi::CStr::from_bytes_until_nul(&out[..=nul_pos]).unwrap_or(c"")
}

pub(super) fn fs_scope_error(scope: &core::ffi::CStr) {
    let mut buf = [0u8; 1025];
    crate::message::emsg_cstr(format_scope_error(scope.to_bytes(), &mut buf));
}

pub(super) fn fs_io_error(format: &core::ffi::CStr, error: i32, name: Option<&core::ffi::CStr>) {
    // SAFETY: `format` and `name` (if present) are valid NUL-terminated `CStr`s on the main thread.
    unsafe {
        let err = UvError(error).message_ptr();
        match name {
            None => crate::message::semsg_fmt(format, &[crate::message::FormatArg::from_ptr(err)]),
            Some(name) => crate::message::semsg_fmt(
                format,
                &[
                    crate::message::FormatArg::Str(name),
                    crate::message::FormatArg::from_ptr(err),
                ],
            ),
        };
    }
}

pub(super) fn fs_lua_script() -> bool {
    script_is_lua(reovim_base::editor_globals::CURRENT_SCRIPT.id())
}

pub(super) fn fs_wild_ignorecase() -> bool {
    reovim_base::option_values::WILDIGNORECASE.get()
}

/// The file that the shortcut `path` stands for.
pub(super) fn fs_shortcut(path: &core::ffi::CStr) -> Option<std::ffi::CString> {
    #[cfg(windows)]
    {
        // SAFETY: the target is null or a text that the caller frees.
        unsafe {
            let target = os_resolve_shortcut(path.as_ptr().cast());
            if target.is_null() {
                return None;
            }
            let text = core::ffi::CStr::from_ptr(target.cast()).to_owned();
            crate::allocation::xfree(target.cast());
            Some(text)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

pub(super) fn fs_reparse(path: &core::ffi::CStr) -> bool {
    #[cfg(windows)]
    {
        // SAFETY: `path` is a valid NUL-terminated `CStr` on the main thread.
        unsafe { os_is_reparse_point_include(path.as_ptr().cast()) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::format_scope_error;

    #[test]
    fn format_scope_error_formats_and_truncates_to_iosize() {
        let mut buf = [0u8; 1025];
        assert_eq!(
            format_scope_error(b"bad", &mut buf),
            c"E475: Invalid value for argument scope: bad"
        );

        let long = [b'x'; 2000];
        let truncated = format_scope_error(&long, &mut buf);
        assert_eq!(truncated.to_bytes().len(), 1024);
        assert!(
            truncated
                .to_bytes()
                .starts_with(b"E475: Invalid value for argument scope: ")
        );
    }
}
