//! Link-time upcall targets exported for L2 `reovim-storage` (`R1b`).

use core::ffi::{CStr, c_void};
use reovim_storage::paths::identity::FileId;

/// Forwards `os_fsync` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_fsync")]
pub extern "C-unwind" fn reovim_upcall_l2_mf_os_fsync(fd: i32) -> i32 {
    crate::filesystem::operations::os_fsync(fd)
}

/// The block size of the file system the open descriptor `fd` is on.
#[unsafe(export_name = "reovim_upcall_l2_mf_block_size")]
pub fn reovim_upcall_l2_mf_block_size(fd: i32) -> u64 {
    crate::filesystem::block_size(fd)
}

/// # Safety
/// Forwards `FullName_save` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_full_name_save")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_full_name_save(
    fname: *const u8,
    force: bool,
) -> *mut u8 {
    // SAFETY: caller guarantees NUL-terminated `fname`.
    unsafe { crate::paths::retired::entry_full_name_save(fname, force) }
}

/// # Safety
/// All output pointers must be non-null writable.
#[unsafe(export_name = "reovim_upcall_l2_fileio_iconv_step")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_iconv_step(
    fd: *mut c_void,
    input: *mut *const u8,
    left: *mut usize,
    output: *mut *mut u8,
    room: *mut usize,
    incomplete: *mut bool,
) -> usize {
    // SAFETY: forwards to `mbyte.iconv` and reads the iconv errno slot.
    unsafe {
        let result = crate::value::mbyte::retired::mbyte_hf::iconv(fd, input, left, output, room);
        *incomplete = result == usize::MAX
            && crate::value::mbyte::retired::mbyte_hf::get_errno()
                == *crate::value::mbyte::retired::mbyte_hf::errnos().add(1);
        result
    }
}

/// # Safety
/// `line_count`/`is_binary` must be non-null writable.
#[unsafe(export_name = "reovim_upcall_l2_fileio_decode_context")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_decode_context(
    line_count: *mut i32,
    is_binary: *mut bool,
) {
    // SAFETY: reads `buf::LINES` and `buf::BINARY` from the active buffer.
    unsafe {
        if let Some(live_b) = reovim_base::typed_refs::LiveBuffer::from_raw(
            reovim_base::live_state::current_buffer_ptr(),
        ) {
            *line_count = live_b.read(reovim_base::typed_refs::buf::LINES);
            *is_binary = live_b.read(reovim_base::typed_refs::buf::BINARY) != 0;
        }
    }
}

/// Forwards `filesystem::operations::os_file_mkdir` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_file_mkdir")]
pub fn reovim_upcall_l2_fs_os_file_mkdir(path: &core::ffi::CStr, mode: i32) -> i32 {
    crate::filesystem::operations::os_file_mkdir(path, mode)
}

/// # Safety
/// Forwards `uv::fs::open` for `reovim-storage::filesystem_descriptors`.
#[unsafe(export_name = "reovim_upcall_l2_fs_uv_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_uv_open(
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    // SAFETY: caller guarantees non-null NUL-terminated `path`.
    unsafe {
        crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::open(
            core::ffi::CStr::from_ptr(path.cast()),
            flags,
            mode,
        ))
    }
}

#[unsafe(export_name = "reovim_upcall_l2_fs_uv_close")]
pub extern "C-unwind" fn reovim_upcall_l2_fs_uv_close(fd: i32) -> i32 {
    crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::close(fd))
}

#[unsafe(export_name = "reovim_upcall_l2_fs_uv_from_sys_error")]
pub extern "C-unwind" fn reovim_upcall_l2_fs_uv_from_sys_error(error: i32) -> i32 {
    crate::runtime_rs::uv::error::UvError::from_sys_error(error).0
}

/// # Safety
/// Logs a `os_set_cloexec` failure for `reovim-storage::filesystem_descriptors`.
#[cfg(unix)]
#[unsafe(export_name = "reovim_upcall_l2_fs_log_cloexec_err")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_log_cloexec_err(
    level: i32,
    prefix: *const u8,
    prefix_len: usize,
    fd: i32,
    saved_errno: i32,
    line: u32,
) {
    // SAFETY: caller passes a valid UTF-8 slice `(prefix, prefix_len)` and valid errno.
    unsafe {
        let prefix_str =
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(prefix, prefix_len));
        crate::logging::log_line(
            level,
            c"os_set_cloexec",
            line,
            true,
            format_args!(
                "{prefix_str} {fd}: {}",
                crate::logging::cstr_lossy(crate::ffi::libc_ext::strerror(saved_errno)),
            ),
        );
    }
}

/// Forwards `os_win_console::reovim_os_replace_stdin_to_conin` on Windows.
#[cfg(windows)]
#[unsafe(export_name = "reovim_upcall_l2_fs_replace_stdin_to_conin")]
pub extern "C-unwind" fn reovim_upcall_l2_fs_replace_stdin_to_conin() {
    crate::os_win_console::reovim_os_replace_stdin_to_conin()
}

/// Reports a memline internal error for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_error(kind: i32, b: *mut c_void, arg: i64) {
    // SAFETY: Caller passes valid buffer pointer and error kind/arg.
    unsafe { crate::storage::memline::native::ml_error(kind, b, arg) }
}

/// Opens a memline buffer on demand for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_open_buffer")]
pub extern "C-unwind" fn reovim_upcall_l2_ml_open_buffer() -> i32 {
    crate::storage::memline::native::ml_open_buffer()
}

/// Returns canonical encoding properties for `reovim-storage::fileio_encoding`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_enc_canon_props")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_enc_canon_props(name: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated encoding name.
    let name = unsafe { core::ffi::CStr::from_ptr(name.cast()) };
    reovim_base::encoding::props(name.to_bytes())
}

/// Opens an iconv descriptor for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_my_iconv_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_my_iconv_open(
    to: *const u8,
    from: *const u8,
) -> *mut c_void {
    // SAFETY: Caller passes valid NUL-terminated encoding names.
    unsafe { crate::value::mbyte::reovim_my_iconv_open(to.cast_mut(), from.cast_mut()) }
}

/// Closes an iconv descriptor for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_iconv_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_iconv_close(cd: *mut c_void) {
    // SAFETY: Caller passes a valid iconv descriptor.
    unsafe {
        crate::value::mbyte::retired::mbyte_hf::iconv_close(cd);
    }
}

/// Runs `'charconvert'` conversion for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_convert")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_convert(
    name: *mut u8,
    enc: *mut u8,
    fd: *mut i32,
) -> *mut u8 {
    // SAFETY: Caller passes valid file name, encoding name, and fd pointer.
    unsafe { crate::fileio::read_support::convert(name, enc, fd) }
}

/// Whether the program `name` can be run, for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_can_exe")]
pub fn reovim_upcall_l2_path_os_can_exe(name: &CStr, use_path: bool) -> bool {
    crate::filesystem::os_can_exe(name, use_path)
}

/// The current directory, written to `buf`, or why there is none, for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_dirname")]
pub fn reovim_upcall_l2_path_os_dirname(buf: &mut [u8]) -> Result<&CStr, &'static CStr> {
    crate::runtime_rs::uv::os::current_dir(buf).map_err(|error| error.text())
}

/// Writes `path` with every link resolved to `buf`, as much as fits, for `reovim-storage::paths`; false
/// when `path` names nothing.
#[unsafe(export_name = "reovim_upcall_l2_path_os_realpath")]
pub fn reovim_upcall_l2_path_os_realpath(path: &CStr, buf: &mut [u8]) -> bool {
    crate::runtime_rs::uv::fs::realpath(path, |resolved| {
        reovim_base::text::strlcpy_bytes(buf, resolved.to_bytes());
    })
    .is_ok()
}

/// Checks if file is readable for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_file_is_readable")]
pub fn reovim_upcall_l2_path_os_file_is_readable(name: &CStr) -> bool {
    crate::filesystem::file_is_readable(name)
}

/// Which file `path` is, links followed, for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_fileid")]
pub fn reovim_upcall_l2_path_os_fileid(path: &CStr) -> Option<FileId> {
    crate::filesystem::fileinfo(path).map(|stat| stat.id())
}

/// Hands each name in the directory `path` to `each` until that answers false, for
/// `reovim-storage::paths`; false when `path` cannot be read.
#[unsafe(export_name = "reovim_upcall_l2_path_os_scandir")]
pub fn reovim_upcall_l2_path_os_scandir(
    path: &CStr,
    each: reovim_storage::upcalls::EachName<'_>,
) -> bool {
    crate::runtime_rs::uv::fs::each_entry(path, each).is_ok()
}

/// Checks if symlink/file exists without following links for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_link_exists")]
pub fn reovim_upcall_l2_path_link_exists(name: &CStr) -> bool {
    crate::filesystem::fileinfo_link(name).is_some()
}

/// Which file `name` is without following links for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_link_id")]
pub fn reovim_upcall_l2_path_link_id(name: &CStr) -> Option<FileId> {
    crate::filesystem::fileinfo_link(name).map(|stat| stat.id())
}

/// Expands environment variables allocating a copy for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_expand_env_save_opt")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_expand_env_save_opt(
    source: *mut u8,
    one: bool,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated source string.
    unsafe { crate::environment::expand::expand_env_save_opt_c(source.cast_const().cast(), one) }
}

/// Checks multibyte `mb_isalpha` for `reovim-storage::paths::tree`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_isalpha")]
pub extern "C-unwind" fn reovim_upcall_l2_path_mb_isalpha(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static immutable host descriptor.
    crate::value::mbyte::reovim_mb_isalpha(c)
}

/// Case-insensitive string compare for `reovim-storage::paths::compare`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_strcmp_ic")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_mb_strcmp_ic(
    ic: bool,
    a: *const u8,
    b: *const u8,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated strings.
    let (a, b) = unsafe {
        (
            core::ffi::CStr::from_ptr(a.cast()),
            core::ffi::CStr::from_ptr(b.cast()),
        )
    };
    reovim_base::mbyte::compare(ic, a.to_bytes(), b.to_bytes()) as i32
}

struct CompiledPath {
    compiled: crate::regex::Program,
    matched: crate::regex::Match,
}

impl reovim_storage::upcalls::PathPattern for CompiledPath {
    fn matches(&mut self, text: &core::ffi::CStr, ignore_case: bool) -> bool {
        self.matched.ic = ignore_case;
        self.matched.is_match(text)
    }

    fn replaced(&self) -> bool {
        self.matched
            .prog
            .as_ref()
            .is_none_or(|prog| !prog.is(&self.compiled))
    }

    fn is_lost(&self) -> bool {
        self.matched.prog.is_none()
    }
}

/// Compiles a pattern for `reovim-storage`; `None` after its error message.
#[unsafe(export_name = "reovim_upcall_l2_path_pattern")]
pub fn reovim_upcall_l2_path_pattern(
    pattern: &core::ffi::CStr,
    flags: i32,
) -> Option<Box<dyn reovim_storage::upcalls::PathPattern>> {
    let compiled = crate::regex::Program::compile(pattern, flags)?;
    let matched = crate::regex::Match::new(Some(compiled.clone()), false);
    Some(Box::new(CompiledPath { compiled, matched }))
}

/// Returns pointer to `STATE_HOST` for `reovim-storage::paths::file_search`.
#[unsafe(export_name = "reovim_upcall_l2_fs_state_host_ptr")]
pub extern "C-unwind" fn reovim_upcall_l2_fs_state_host_ptr() -> *const c_void {
    crate::paths::file_search::state_host_ptr()
}
