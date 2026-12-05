//! L2 `reovim-storage::paths`: core path comparison, resolution, expansion, and wildcard matching.
pub use reovim_base::paths::*;

pub mod compare;
pub mod expand;
pub mod file_search;
pub mod generate;
pub mod identity;
pub mod resolve;
pub mod search;
pub mod tree;
pub mod unique;
pub mod wildcard;

#[allow(non_upper_case_globals)]
pub(crate) mod retired {
    use super::compare;
    use super::identity::FileId;
    use super::*;
    use crate::fileio_patterns::PatternHost;
    use crate::upcalls::{
        reovim_upcall_l2_ml_curbuf_ptr, reovim_upcall_l2_path_link_id,
        reovim_upcall_l2_path_os_closedir, reovim_upcall_l2_path_os_fileid,
        reovim_upcall_l2_path_os_scandir, reovim_upcall_l2_path_os_scandir_next,
        reovim_upcall_l4e_e_eval_to_string, reovim_upcall_l5i_os_breakcheck,
    };
    use core::ffi::c_void;
    pub(super) use reovim_base::array_host::reovim_array_host;
    pub(super) use reovim_base::grapheme::utf8proc_grapheme_break_stateful;
    #[cfg(windows)]
    pub(super) use reovim_base::libc_ext::_getdrive;
    pub(super) use reovim_base::libc_ext::isalpha;
    pub(super) use reovim_base::memory_retired::reovim_allocation_host;
    pub(super) use reovim_base::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

    pub(super) const reovim_file_pattern_host: PatternHost = PatternHost(0);

    #[cfg(not(unix))]
    #[repr(C, align(8))]
    pub(super) struct DirectoryStorage([u8; 456]);

    pub(super) const MAXPATHL: usize = 4096;
    const BUF_B_P_PATH: usize = 10840;
    const BUF_B_FFNAME: usize = 160;
    pub(super) const UTF8PROC_CASEFOLD: i32 = 1024;
    pub(super) const K_SHELL_OPT_SILENT: i32 = 8;

    #[cfg(unix)]
    pub(crate) const PLATFORM: u32 = UNIX;
    #[cfg(windows)]
    pub(crate) const PLATFORM: u32 = BACKSLASH | WINDOWS;

    #[cfg(unix)]
    pub(super) const PATHSEP_STR: *const u8 = c"/".as_ptr().cast();
    #[cfg(windows)]
    pub(super) const PATHSEP_STR: *const u8 = c"\\".as_ptr().cast();

    pub(super) use crate::upcalls::reovim_upcall_l2_path_expand_env as expand_env;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_expand_env_save_opt as expand_env_save_opt;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_fix_case as entry_path_fix_case;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_get_cmd_output as get_cmd_output;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_link_exists as path_link_exists;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_can_exe as os_can_exe;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_dirname as os_dirname;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_expand_wildcards as os_expand_wildcards;
    #[cfg(not(unix))]
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_file_is_readable as os_file_is_readable;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_isdir as os_isdir;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_path_exists as os_path_exists;
    pub(super) use crate::upcalls::reovim_upcall_l2_path_os_realpath as os_realpath;
    pub(super) use crate::upcalls::reovim_upcall_l4e_globpath as globpath;

    #[inline]
    pub(super) unsafe extern "C" fn os_fileid(path: *const u8, id: *mut FileId) -> bool {
        // SAFETY: Caller passes valid path and `FileId` out pointer.
        unsafe { reovim_upcall_l2_path_os_fileid(path, id.cast()) }
    }

    #[inline]
    pub(super) unsafe extern "C" fn path_link_id(name: *const u8, id: *mut FileId) -> bool {
        // SAFETY: Caller passes valid path and `FileId` out pointer.
        unsafe { reovim_upcall_l2_path_link_id(name, id.cast()) }
    }

    #[inline]
    pub(super) unsafe fn os_scandir(dir: *mut c_void, path: *const u8) -> bool {
        // SAFETY: Caller passes valid `DirectoryStorage` and path pointer.
        unsafe { reovim_upcall_l2_path_os_scandir(dir, path) }
    }

    #[inline]
    pub(super) unsafe fn os_scandir_next(dir: *mut c_void) -> *const u8 {
        // SAFETY: Caller passes valid open `DirectoryStorage`.
        unsafe { reovim_upcall_l2_path_os_scandir_next(dir) }
    }

    #[inline]
    pub(super) unsafe fn os_closedir(dir: *mut c_void) {
        // SAFETY: Caller passes valid open `DirectoryStorage`.
        unsafe { reovim_upcall_l2_path_os_closedir(dir) }
    }

    #[inline]
    pub(super) unsafe fn eval_to_string(arg: *mut u8, convert: bool, use_sandbox: bool) -> *mut u8 {
        // SAFETY: Caller passes valid NUL-terminated expression string.
        unsafe { reovim_upcall_l4e_e_eval_to_string(arg.cast(), convert, use_sandbox).cast() }
    }

    pub(super) unsafe extern "C-unwind" fn path_breakcheck() {
        // SAFETY: Invokes L5 breakcheck upcall.
        unsafe { reovim_upcall_l5i_os_breakcheck() }
    }

    unsafe extern "C" fn path_pstrcmp(a: *const c_void, b: *const c_void) -> i32 {
        // SAFETY: `qsort` passes valid pointers to `*mut u8` slots.
        unsafe { compare::reovim_path_compare_slots(a.cast(), b.cast(), PLATFORM) }
    }

    pub(super) unsafe extern "C" fn path_sort(names: *mut *mut u8, count: usize) {
        // SAFETY: Caller passes valid array of `count` string pointers.
        unsafe {
            reovim_base::libc_ext::qsort(
                names.cast(),
                count,
                core::mem::size_of::<*mut u8>(),
                path_pstrcmp,
            );
        }
    }

    pub(super) unsafe extern "C" fn path_local_option() -> *mut u8 {
        // SAFETY: `curbuf` is live and `BUF_B_P_PATH` is the verified offset of `b_p_path`.
        unsafe {
            *((*reovim_upcall_l2_ml_curbuf_ptr())
                .cast::<u8>()
                .add(BUF_B_P_PATH)
                .cast::<*mut u8>())
        }
    }

    pub(super) unsafe extern "C" fn path_buffer_file() -> *const u8 {
        // SAFETY: `curbuf` is live and `BUF_B_FFNAME` is the verified offset of `b_ffname`.
        unsafe {
            *((*reovim_upcall_l2_ml_curbuf_ptr())
                .cast::<u8>()
                .add(BUF_B_FFNAME)
                .cast::<*const u8>())
        }
    }

    pub(super) unsafe extern "C" fn entry_path_fnamencmp(
        x: *const u8,
        y: *const u8,
        len: usize,
    ) -> i32 {
        // SAFETY: Caller passes valid path strings and byte limit.
        unsafe { compare::reovim_path_fnamencmp(x, y, len, PLATFORM) }
    }
}

/// Returns `true` if `dir` is searchable (`+x` traversal permission on Unix), tested via
/// `stat("<dir>/.")`. Used by all `std::fs::read_dir` fast paths so readable-but-unsearchable
/// (`0444`) directories never leak unreachable child entries via `d_type`.
#[inline]
pub fn is_dir_searchable(dir: &std::path::Path) -> bool {
    std::fs::metadata(dir.join(".")).is_ok()
}

/// Opens `dir` with `std::fs::read_dir` only if `dir` is also searchable (`is_dir_searchable`).
#[inline]
pub fn read_searchable_dir(dir: &std::path::Path) -> Option<std::fs::ReadDir> {
    let rd = std::fs::read_dir(dir).ok()?;
    if !is_dir_searchable(dir) {
        return None;
    }
    Some(rd)
}
