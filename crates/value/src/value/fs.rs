//! Filesystem builtin control keeps OS operations as Native atomic services.
use super::*;
#[path = "fs_retired.rs"]
pub mod retired;
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FileData {
    mode: u64,
    size: u64,
    time: i64,
}

impl FileData {
    #[inline]
    pub(super) fn from_stat(info: &crate::filesystem::Stat) -> Self {
        Self {
            mode: info.mode,
            size: info.size,
            time: info.modified_time().0,
        }
    }
}
const MAX_PATH: usize = 4096;
const FILE_MODES: [u64; 8] = [
    0xf000, 0x8000, 0x4000, 0xa000, 0x6000, 0x2000, 0x1000, 0xc000,
];
const INVALID_ARGUMENT: *const u8 = c"E474: Invalid argument".as_ptr().cast();
const INVALID_EXPRESSION: *const u8 = c"E15: Invalid expression: \"%s\"".as_ptr().cast();
const BACKSLASH: bool = cfg!(windows);
const WRITE_ERROR: &core::ffi::CStr = c"E80: Error while writing: %s";
const MKDIR_FAILURE: &core::ffi::CStr = c"E739: Cannot create directory %s: %s";
const DIRECTORY_ERROR: *const u8 = c"E17: \"%s\" is a directory".as_ptr().cast();
const OPEN_ERROR: *const u8 = c"E484: Can't open file %s".as_ptr().cast();
const READ_ERROR: *const u8 = c"E485: Can't read file %s".as_ptr().cast();
const SEEK_SET: i32 = 0;
const SEEK_END: i32 = 2;
const VALUE_INDEX: i32 = 35;
const UNIX_PATHS: bool = cfg!(unix);
const WINDOWS_PATHS: bool = cfg!(windows);
const RESOLVE_MODE: i32 = if cfg!(windows) { 0 } else { 1 };

#[derive(Copy, Clone)]
struct Fs;
macro_rules! filesystem{($symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native argument slots, result storage and filesystem services obey the pinned builtin contract.
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{
     // SAFETY: Caller satisfies the pinned builtin C ABI and main-thread invariants for `$symbol`.
     unsafe{let $h=Fs;let _=$h;$body}
 }
};}
fn is_mode(mode: u64, index: usize) -> bool {
    mode & FILE_MODES[0] == FILE_MODES[index]
}

fn parse_chdir_scope(bytes: &[u8]) -> Option<i32> {
    match bytes {
        b"global" => Some(2),
        b"tabpage" => Some(1),
        b"window" => Some(0),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeleteMode {
    File,
    Dir,
    Recursive,
}

fn parse_delete_mode(bytes: &[u8]) -> Option<DeleteMode> {
    match bytes {
        b"" => Some(DeleteMode::File),
        b"d" => Some(DeleteMode::Dir),
        b"rf" => Some(DeleteMode::Recursive),
        _ => None,
    }
}

fn format_permissions(permission: i32) -> [u8; 10] {
    let mut out = *b"---------\0";
    for (index, slot) in out[..9].iter_mut().enumerate() {
        if permission & (1 << (8 - index)) != 0 {
            *slot = b"rwx"[index % 3];
        }
    }
    out
}

fn file_size_result(is_dir: bool, size: u64) -> i64 {
    if is_dir {
        0
    } else {
        i64::try_from(size).unwrap_or(-2)
    }
}

fn file_type_name(mode: u64) -> &'static core::ffi::CStr {
    const NAMES: [&core::ffi::CStr; 7] = [
        c"file", c"dir", c"link", c"bdev", c"cdev", c"fifo", c"socket",
    ];
    for (index, candidate) in NAMES.into_iter().enumerate() {
        if is_mode(mode, index + 1) {
            return candidate;
        }
    }
    c"other"
}
filesystem!(reovim_fs_chdir,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    (*result).data.string = ptr::null_mut();
    if (*args).kind != STRING {
        return;
    }
    if let Ok(mut cwd) = crate::runtime_rs::uv::os::cwd() {
        if BACKSLASH {
            reovim_base::paths::forward_slash_bytes(&mut cwd);
        }
        (*result).data.string = duplicate_bytes(&cwd);
    }
    let mut scope = 2;
    if (*args.add(1)).kind != UNKNOWN {
        let name = control::reovim_value_get_string(args.add(1));
        let scope_cstr = std::ffi::CStr::from_ptr(name.cast());
        let Some(parsed) = parse_chdir_scope(scope_cstr.to_bytes()) else {
            retired::fs_scope_error(scope_cstr);
            return;
        };
        scope = parsed;
    } else if !h.window_directory().is_null() {
        scope = 0;
    } else if !h.tab_directory().is_null() {
        scope = 1;
    }
    if !retired::changedir_func((*args).data.string, scope) {
        crate::allocation::xfree((*result).data.string.cast());
        (*result).data.string = ptr::null_mut();
    }
});
filesystem!(reovim_fs_delete,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = -1;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        return;
    }
    let name = control::reovim_value_get_string(args);
    if *name == 0 {
        (crate::value::typval_retired::reovim_value_message)(INVALID_ARGUMENT);
        return;
    }
    let mut buffer = [0u8; 65];
    let flags = if (*args.add(1)).kind != UNKNOWN {
        control::reovim_value_string_buffer(args.add(1), buffer.as_mut_ptr())
    } else {
        c"".as_ptr().cast()
    };
    let bytes = std::ffi::CStr::from_ptr(flags.cast()).to_bytes();
    match parse_delete_mode(bytes) {
        Some(DeleteMode::File) => {
            (*result).data.number = if crate::filesystem::operations::reovim_os_remove(name) == 0 {
                0
            } else {
                -1
            };
        }
        Some(DeleteMode::Dir) => {
            (*result).data.number = if retired::os_rmdir(name) == 0 { 0 } else { -1 };
        }
        Some(DeleteMode::Recursive) => {
            (*result).data.number = i64::from(retired::delete_recursive(name));
        }
        None => (crate::value::typval_retired::reovim_value_string_error)(INVALID_EXPRESSION, flags),
    }
});
filesystem!(reovim_fs_executable,(h,args:*mut Value,result:*mut Value)->(),{
    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args, 0) == 0 {
        return;
    }
    (*result).data.number = i64::from(crate::filesystem::reovim_os_can_exe(control::reovim_value_get_string(args), ptr::null_mut(), true));
});
filesystem!(reovim_fs_exepath,(h,args:*mut Value,result:*mut Value)->(),{
    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonempty_str(args, 0) == 0 {
        return;
    }
    let mut path = ptr::null_mut();
    crate::filesystem::reovim_os_can_exe(control::reovim_value_get_string(args), &mut path, true);
    if BACKSLASH && !path.is_null() {
        crate::paths::native::adjust_slashes(path);
    }
    (*result).kind = STRING;
    (*result).data.string = path;
});
filesystem!(reovim_fs_filecopy,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = 0;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure()
        || crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args, 0) == 0
        || crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args, 1) == 0
    {
        return;
    }
    let from = control::reovim_value_get_string(args);
    if !from.is_null()
        && let Some(data) = retired::fs_lstat(core::ffi::CStr::from_ptr(from.cast()))
        && (is_mode(data.mode, 1) || is_mode(data.mode, 3))
    {
        (*result).data.number =
            i64::from(retired::vim_copyfile(control::reovim_value_get_string(args), control::reovim_value_get_string(args.add(1))) == 1);
    }
});
fn arg_path_cstr(args: EvalArgs<'_>) -> Option<std::ffi::CString> {
    let mut nbuf = [0u8; 65];
    args.get(0)
        .and_then(|arg| arg.str_bytes(&mut nbuf))
        .and_then(|bytes| std::ffi::CString::new(bytes).ok())
}

pub(super) fn f_getfperm(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
    if let Some(cstr) = arg_path_cstr(args)
        && let Some(data) = Fs.stat(&cstr)
    {
        let formatted = format_permissions(data.mode as i32);
        ret.set_bytes(&formatted[..9]);
    }
}
pub(super) fn f_getfsize(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let size = arg_path_cstr(args)
        .and_then(|cstr| Fs.stat(&cstr))
        .map_or(-1, |data| {
            file_size_result(is_mode(data.mode, 2), data.size)
        });
    ret.set_number(size);
}
pub(super) fn f_getftime(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let time = arg_path_cstr(args)
        .and_then(|cstr| Fs.stat(&cstr))
        .map_or(-1, |data| data.time);
    ret.set_number(time);
}
pub(super) fn f_getftype(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
    if let Some(cstr) = arg_path_cstr(args)
        && let Some(data) = retired::fs_lstat(&cstr)
    {
        ret.set_bytes(file_type_name(data.mode).to_bytes());
    }
}
filesystem!(reovim_fs_pathshorten,(h,args:*mut Value,result:*mut Value)->(),{
    let trim = if (*args.add(1)).kind == UNKNOWN {
        1
    } else {
        (control::reovim_value_number(args.add(1)) as i32).max(1)
    };
    (*result).kind = STRING;
    let text = control::reovim_value_string_checked(args);
    if text.is_null() {
        (*result).data.string = ptr::null_mut();
    } else {
        let output = crate::allocation::reovim_xstrdup(text);
        (*result).data.string = output;
        crate::paths::native::shorten_dir(output, trim);
    }
});
filesystem!(reovim_fs_rename,(h,args:*mut Value,result:*mut Value)->(),{
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        (*result).data.number = -1;
    } else {
        let mut buffer = [0u8; 65];
        let first = control::reovim_value_get_string(args);
        let second =
            control::reovim_value_string_buffer(args.add(1), buffer.as_mut_ptr());
        (*result).data.number = i64::from(retired::vim_rename(first, second));
    }
});
pub(super) fn f_filereadable(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let readable = arg_path_cstr(args)
        .filter(|cstr| !cstr.as_bytes().is_empty())
        .is_some_and(|cstr| {
            !Fs.stat(&cstr).is_some_and(|data| is_mode(data.mode, 2))
                && crate::runtime_rs::uv::fs::access(&cstr, 4).is_ok()
        });
    ret.set_number(i64::from(readable));
}
pub(super) fn f_filewritable(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let writable = arg_path_cstr(args).map_or(0, |cstr| {
        if crate::runtime_rs::uv::fs::access(&cstr, 2).is_err() {
            0
        } else if Fs.stat(&cstr).is_some_and(|data| is_mode(data.mode, 2)) {
            2
        } else {
            1
        }
    });
    ret.set_number(writable);
}
pub(super) fn f_isdirectory(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let is_dir = arg_path_cstr(args)
        .is_some_and(|cstr| Fs.stat(&cstr).is_some_and(|data| is_mode(data.mode, 2)));
    ret.set_number(i64::from(is_dir));
}

/// Parsed scope arguments for `getcwd([winnr [, tabnr]])` and `haslocaldir([winnr [, tabnr]])`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DirScopeRequest {
    scope: i32,
    win_nr: i32,
    tab_nr: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirScopeError {
    InvalidArgument,
    HigherScopeInvalid,
}

/// Pure Safe Rust parser for up to two optional numeric scope arguments (`[winnr, tabnr]`).
fn parse_dir_scope_args(args: &[Option<i32>; 2]) -> Result<DirScopeRequest, DirScopeError> {
    let mut scope = -1;
    let mut numbers = [0i32; 2];
    for (i, slot) in numbers.iter_mut().enumerate() {
        let Some(number) = args[i] else {
            break;
        };
        if number < -1 {
            return Err(DirScopeError::InvalidArgument);
        }
        *slot = number;
        if number >= 0 && scope == -1 {
            scope = i as i32;
        } else if number < 0 {
            scope = i as i32 + 1;
        }
    }
    if numbers[0] >= 0 && numbers[1] < 0 {
        return Err(DirScopeError::HigherScopeInvalid);
    }
    Ok(DirScopeRequest {
        scope,
        win_nr: numbers[0],
        tab_nr: numbers[1],
    })
}

/// Pure Safe Rust scope-to-local-dir predicate for `haslocaldir()`.
#[inline]
fn select_haslocaldir_scope(scope: i32, has_win_dir: bool, has_tab_dir: bool) -> bool {
    match scope {
        -1 | 0 => has_win_dir,
        1 => has_tab_dir,
        2 => false,
        _ => std::process::abort(),
    }
}

/// Pure Safe Rust lookup of a 1-based tabpage (0 returns current tabpage).
fn find_tabpage_safe<'a>(tab_nr: i32) -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
    if tab_nr == 0 {
        crate::value::window::host::curtab_live()
    } else if tab_nr > 0 {
        crate::value::window::host::tabpages_live_iter().nth((tab_nr - 1) as usize)
    } else {
        None
    }
}

/// Pure Safe Rust lookup of a window by 1-based number or window handle (`>= 1000`) within `tab`.
fn find_window_safe<'a>(
    win_nr: i32,
    tab: Option<reovim_base::typed_refs::LiveTabpage<'a>>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    if win_nr == 0 {
        return crate::value::window::host::curwin_live();
    }
    let search_tab = tab.or_else(crate::value::window::host::curtab_live)?;
    let mut wins = core::iter::successors(search_tab.first_win(), |w| w.next());
    if win_nr >= 1000 {
        wins.find(|w| w.handle() == win_nr)
    } else if win_nr > 0 {
        wins.nth((win_nr - 1) as usize)
    } else {
        None
    }
}

// Scope parsing retains Native argument narrowing, lookup order and diagnostics.
fn directory_scope(
    h: Fs,
    args: EvalArgs<'_>,
) -> Option<(
    i32,
    Option<reovim_base::typed_refs::LiveTabpage<'static>>,
    Option<reovim_base::typed_refs::LiveWindow<'static>>,
)> {
    let mut parsed_args = [None; 2];
    let mut bad_type = false;
    for (i, slot) in parsed_args.iter_mut().enumerate() {
        let Some(arg) = args.get(i) else {
            break;
        };
        if let Some(crate::value::ScalarSnapshot::Number(n)) = arg.scalar_snapshot() {
            *slot = Some(n as i32);
        } else {
            bad_type = true;
            break;
        }
    }
    let req_res = if bad_type {
        Err(DirScopeError::InvalidArgument)
    } else {
        parse_dir_scope_args(&parsed_args)
    };
    let req = match req_res {
        Ok(req) => req,
        Err(DirScopeError::InvalidArgument) => {
            crate::message::emsg_cstr(c"E474: Invalid argument");
            return None;
        }
        Err(DirScopeError::HigherScopeInvalid) => {
            crate::message::emsg_cstr(c"E5001: Higher scope cannot be -1 if lower scope is >= 0.");
            return None;
        }
    };
    let mut tab = h.current_tab();
    let mut window = h.current_window();
    if req.tab_nr > 0 {
        tab = find_tabpage_safe(req.tab_nr);
        if tab.is_none() {
            crate::message::emsg_cstr(c"E5000: Cannot find tab number.");
            return None;
        }
    }
    if req.win_nr > 0 {
        window = find_window_safe(req.win_nr, tab);
        if window.is_none() {
            crate::message::emsg_cstr(c"E5002: Cannot find window number.");
            return None;
        }
    }
    Some((req.scope, tab, window))
}
/// # Safety
/// Resolves the process working directory (matching 0-arg `getcwd()`, `scope == -1`)
/// into caller-supplied `buf[..cap]`, returning `(ptr, len)` without heap allocation.
pub unsafe fn getcwd_current(buf: *mut u8, cap: usize) -> (*const u8, usize) {
    // SAFETY: Filesystem services are initialized on the main thread and `buf[..cap]` is valid.
    unsafe {
        if crate::filesystem::operations::reovim_os_dirname(buf, cap) == 0 {
            return (c"".as_ptr().cast(), 0);
        }
        if BACKSLASH {
            crate::paths::native::adjust_slashes(buf);
        }
        (buf.cast_const(), garray::string_len(buf))
    }
}

pub(super) fn f_getcwd(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let h = Fs;
    ret.set_empty_string();
    let Some((scope, tab, window)) = directory_scope(h, args) else {
        return;
    };
    let mut from = None;
    if scope == 0 {
        from = h.window_local(window).map(<[u8]>::to_vec);
    }
    if from.is_none() && (scope == 0 || scope == 1) {
        from = h.tab_local(tab).map(<[u8]>::to_vec);
    }
    if from.is_none() && scope >= 0 {
        from = reovim_base::editor_globals::GLOBALDIR
            .get()
            .map(std::ffi::CString::into_bytes);
    }
    let mut bytes = match from {
        Some(dir) => dir,
        None => crate::runtime_rs::uv::os::cwd().unwrap_or_default(),
    };
    if BACKSLASH {
        reovim_base::paths::forward_slash_bytes(&mut bytes);
    }
    ret.set_bytes(&bytes);
}
pub(super) fn f_haslocaldir(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let h = Fs;
    ret.set_number(0);
    let Some((scope, tab, window)) = directory_scope(h, args) else {
        return;
    };
    ret.set_number(i64::from(select_haslocaldir_scope(
        scope,
        h.window_local(window).is_some(),
        h.tab_local(tab).is_some(),
    )));
}
filesystem!(reovim_fs_findfilendir,(h,args:*mut Value,result:*mut Value,find_what:i32)->(),{
    let mut found: *mut u8 = ptr::null_mut();
    let mut path = retired::fs_search_path();
    let mut count = 1i32;
    let mut first = true;
    let mut error = false;
    (*result).kind = STRING;
    (*result).data.string = ptr::null_mut();
    let name = control::reovim_value_get_string(args);
    let mut buffer = [0u8; 65];
    if (*args.add(1)).kind != UNKNOWN {
        let option = reovim_tv_get_string_buf_chk(args.add(1), buffer.as_mut_ptr());
        if option.is_null() {
            error = true;
        } else {
            if *option != 0 {
                path = option;
            }
            if (*args.add(2)).kind != UNKNOWN {
                count = reovim_tv_get_number_chk(args.add(2), &mut error) as i32;
            }
        }
    }
    if count < 0 {
        list_alloc_ret(result, -1);
    }
    if *name != 0 && !error {
        let mut file = ptr::null_mut();
        let mut context = ptr::null_mut();
        loop {
            if (*result).kind == STRING || (*result).kind == LIST {
                crate::allocation::xfree(found.cast());
            }
            found = retired::find_file_in_path_option(
                if first {
                    name.cast_mut()
                } else {
                    ptr::null_mut()
                },
                if first { garray::string_len(name) } else { 0 },
                0,
                i32::from(first),
                path.cast_mut(),
                find_what,
                retired::fs_buffer_name().cast_mut(),
                if find_what == 1 {
                    c"".as_ptr().cast_mut().cast()
                } else {
                    h.suffixes().cast_mut()
                },
                &mut file,
                &mut context,
            );
            first = false;
            if !found.is_null() && (*result).kind == LIST {
                list_append_string((*result).data.list, found, -1);
            }
            let more = if (*result).kind == LIST {
                true
            } else {
                count = count.wrapping_sub(1);
                count > 0
            };
            if !more || found.is_null() {
                break;
            }
        }
        crate::allocation::xfree(file.cast());
        retired::vim_findfile_cleanup(context.cast());
    }
    if (*result).kind == STRING {
        (*result).data.string = found;
    }
});
filesystem!(reovim_fs_finddir,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_fs_findfilendir(args, result, 1);
});
filesystem!(reovim_fs_findfile,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_fs_findfilendir(args, result, 0);
});

#[repr(C, align(16))]
struct FileStorage([u8; 256]);
fn write_error(_h: Fs, error: i32) {
    retired::fs_io_error(WRITE_ERROR, error, None);
}
filesystem!(reovim_fs_write_data,(h,file:*mut c_void,data:*const u8,size:usize)->bool,{
    if size > 0 {
        let written = crate::filesystem::buffered::entry_file_write(file.cast(), data, size);
        if written < (size as isize) {
            write_error(h, written as i32);
            return false;
        }
    }
    let error = crate::filesystem::buffered::entry_file_flush(file.cast());
    if error != 0 {
        write_error(h, error);
        return false;
    }
    true
});
filesystem!(reovim_fs_write_blob,(h,file:*mut c_void,blob:*const Blob)->bool,{
    reovim_fs_write_data(file, (*blob).array.data, (*blob).array.len as usize)
});
filesystem!(reovim_fs_write_string,(h,file:*mut c_void,data:*const u8)->bool,{
    reovim_fs_write_data(file, data, garray::string_len(data))
});
const FS_IO_CHUNK_SIZE: usize = 64 * 1024;

std::thread_local! {
    static FS_WRITE_STAGE: core::cell::RefCell<Vec<u8>> =
        const { core::cell::RefCell::new(Vec::new()) };
    static FS_READ_BUF: core::cell::RefCell<Vec<u8>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

#[inline(always)]
fn has_zero_byte_u64(x: u64) -> bool {
    x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0
}

#[inline]
fn find_byte_swar(haystack: &[u8], needle: u8) -> Option<usize> {
    let splat = u64::from(needle) * 0x0101_0101_0101_0101;
    let (chunks, rem) = haystack.as_chunks::<8>();
    for (idx, chunk) in chunks.iter().enumerate() {
        let w = u64::from_ne_bytes(*chunk);
        if has_zero_byte_u64(w ^ splat) {
            return chunk
                .iter()
                .position(|&b| b == needle)
                .map(|off| idx * 8 + off);
        }
    }
    rem.iter()
        .position(|&b| b == needle)
        .map(|off| chunks.len() * 8 + off)
}

#[inline]
fn find_readfile_special(haystack: &[u8], binary: bool) -> Option<usize> {
    const NL: u64 = (b'\n' as u64) * 0x0101_0101_0101_0101;
    const BF: u64 = 0xbfu64 * 0x0101_0101_0101_0101;
    let (chunks, rem) = haystack.as_chunks::<8>();
    for (idx, chunk) in chunks.iter().enumerate() {
        let w = u64::from_ne_bytes(*chunk);
        if has_zero_byte_u64(w ^ NL)
            || has_zero_byte_u64(w)
            || (!binary && has_zero_byte_u64(w ^ BF))
        {
            return chunk
                .iter()
                .position(|&b| b == b'\n' || b == 0 || (!binary && b == 0xbf))
                .map(|off| idx * 8 + off);
        }
    }
    rem.iter()
        .position(|&b| b == b'\n' || b == 0 || (!binary && b == 0xbf))
        .map(|off| chunks.len() * 8 + off)
}

#[inline]
fn append_line_encoded(out: &mut Vec<u8>, line: &[u8]) {
    let mut pos = 0usize;
    while pos < line.len() {
        match find_byte_swar(&line[pos..], b'\n') {
            Some(off) => {
                out.extend_from_slice(&line[pos..pos + off]);
                out.push(0);
                pos += off + 1;
            }
            None => {
                out.extend_from_slice(&line[pos..]);
                break;
            }
        }
    }
}

filesystem!(reovim_fs_write_list,(h,file:*mut c_void,list:*const List,binary:bool)->bool,{
    let mut stage = FS_WRITE_STAGE.with(|cell| core::mem::take(&mut *cell.borrow_mut()));
    stage.clear();
    if stage.capacity() < FS_IO_CHUNK_SIZE {
        stage.reserve(FS_IO_CHUNK_SIZE - stage.capacity());
    }
    let mut ok = true;
    let mut item = if list.is_null() {
        ptr::null_mut()
    } else {
        (*list).first
    };
    while !item.is_null() {
        let text = control::reovim_value_string_checked(ptr::addr_of!((*item).value));
        if text.is_null() {
            ok = false;
            break;
        }
        let slice = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        append_line_encoded(&mut stage, slice);
        if !binary || !(*item).next.is_null() {
            stage.push(b'\n');
        }
        if stage.len() >= FS_IO_CHUNK_SIZE {
            let written = crate::filesystem::buffered::entry_file_write(file.cast(), stage.as_ptr(), stage.len());
            if written < 0 {
                write_error(h, written as i32);
                ok = false;
                break;
            }
            stage.clear();
        }
        item = (*item).next;
    }
    if ok && !stage.is_empty() {
        let written = crate::filesystem::buffered::entry_file_write(file.cast(), stage.as_ptr(), stage.len());
        if written < 0 {
            write_error(h, written as i32);
            ok = false;
        }
    }
    stage.clear();
    if stage.capacity() <= 256 * 1024 {
        FS_WRITE_STAGE.with(|cell| {
            *cell.borrow_mut() = stage;
        });
    }
    if !ok {
        return false;
    }
    let error = crate::filesystem::buffered::entry_file_flush(file.cast());
    if error != 0 {
        write_error(h, error);
        return false;
    }
    true
});
filesystem!(reovim_fs_writefile,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = -1;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        return;
    }
    let kind = (*args).kind;
    if kind == LIST {
        let list = (*args).data.list;
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            if !crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str_or_nr(ptr::addr_of!((*item).value)) {
                return;
            }
            item = (*item).next;
        }
    } else if kind != BLOB && !(kind == STRING && retired::fs_lua_script()) {
        (crate::value::typval_retired::reovim_value_string_error)(
            c"E475: Invalid argument: %s".as_ptr().cast(),
            c"writefile() first argument must be a List or a Blob"
                .as_ptr()
                .cast(),
        );
        return;
    }
    let (mut binary, mut append, mut defer, mut sync, mut mkdir) =
        (false, false, false, h.fsync_option(), false);
    if (*args.add(2)).kind != UNKNOWN {
        let flags = control::reovim_value_string_checked(args.add(2));
        if flags.is_null() {
            return;
        }
        let flag_bytes = core::ffi::CStr::from_ptr(flags.cast()).to_bytes();
        for (idx, &flag) in flag_bytes.iter().enumerate() {
            match flag {
                b'b' => binary = true,
                b'a' => append = true,
                b'D' => defer = true,
                b's' => sync = true,
                b'S' => sync = false,
                b'p' => mkdir = true,
                _ => {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E5060: Unknown flag: %s".as_ptr().cast(),
                        flags.add(idx),
                    );
                    return;
                }
            }
        }
    }
    let mut buffer = [0u8; 65];
    let name = reovim_tv_get_string_buf_chk(args.add(1), buffer.as_mut_ptr());
    if name.is_null() {
        return;
    }
    if defer && !crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_can_add_defer() {
        return;
    }
    if *name == 0 {
        (crate::value::typval_retired::reovim_value_message)(c"E482: Can't open file with an empty name".as_ptr().cast());
        return;
    }
    let mut storage = FileStorage([0u8; 256]);
    let file = ptr::addr_of_mut!(storage).cast::<c_void>();
    let error = crate::filesystem::buffered::entry_file_open(
        file.cast(),
        name,
        (if append { 64 } else { 32 }) | (if mkdir { 256 } else { 2 }) | 2,
        0o666,
    );
    if error != 0 {
        retired::fs_io_error(
            c"E482: Can't open file %s for writing: %s",
            error,
            (!name.is_null()).then(|| std::ffi::CStr::from_ptr(name.cast())),
        );
        return;
    }
    if defer {
        let mut value = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: crate::paths::full_name_save(name, false),
            },
        };
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_add_defer(c"delete".as_ptr().cast_mut().cast(),
            1,
            &mut value,
        );
    }
    let success = match kind {
        BLOB => {
            let blob = (*args).data.pointer.cast::<Blob>();
            blob.is_null() || reovim_fs_write_blob(file, blob)
        }
        STRING => reovim_fs_write_string(file, (*args).data.string),
        _ => reovim_fs_write_list(file, (*args).data.list, binary),
    };
    if success {
        (*result).data.number = 0;
    }
    let error = crate::filesystem::buffered::entry_file_close(file.cast(), sync);
    if error != 0 {
        retired::fs_io_error(
            c"E80: Error when closing file %s: %s",
            error,
            (!name.is_null()).then(|| std::ffi::CStr::from_ptr(name.cast())),
        );
    }
});
filesystem!(reovim_fs_mkdir,(h,args:*mut Value,result:*mut Value)->(),{
    let mut permissions = 0o755;
    (*result).data.number = 0;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        return;
    }
    let mut buffer = [0u8; 65];
    let directory = control::reovim_value_string_buffer(args, buffer.as_mut_ptr());
    if *directory == 0 {
        return;
    }
    if *crate::paths::path_tail(directory) == 0 {
        *crate::paths::path_tail_with_sep(directory.cast_mut()) = 0;
    }
    let (mut defer, mut recursive) = (false, false);
    let mut created: *mut u8 = ptr::null_mut();
    if (*args.add(1)).kind != UNKNOWN {
        if (*args.add(2)).kind != UNKNOWN {
            permissions = reovim_tv_get_number_chk(args.add(2), ptr::null_mut()) as i32;
            if permissions == -1 {
                return;
            }
        }
        let flags = control::reovim_value_get_string(args.add(1));
        let bytes = std::ffi::CStr::from_ptr(flags.cast()).to_bytes();
        defer = bytes.contains(&b'D');
        recursive = bytes.contains(&b'R');
        if (defer || recursive)
            && !crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_can_add_defer()
        {
            return;
        }
        if bytes.contains(&b'p') {
            let mut failed = ptr::null_mut();
            let error = retired::os_mkdir_recurse(
                directory,
                permissions,
                &mut failed,
                if defer || recursive {
                    &mut created
                } else {
                    ptr::null_mut()
                },
            );
            if error != 0 {
                retired::fs_io_error(
                    MKDIR_FAILURE,
                    error,
                    (!failed.is_null()).then(|| std::ffi::CStr::from_ptr(failed.cast())),
                );
                crate::allocation::xfree(failed.cast());
                return;
            }
            (*result).data.number = 1;
        }
    }
    if (*result).data.number == 0 {
        (*result).data.number = i64::from(retired::vim_mkdir_emsg(directory, permissions));
    }
    if (*result).data.number == 1 && created.is_null() && (defer || recursive) {
        created = crate::paths::full_name_save(directory, false);
    }
    if !created.is_null() {
        let mut values = [
            Value {
                kind: STRING,
                lock: 0,
                data: Payload { string: created },
            },
            Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: crate::allocation::reovim_xstrdup(
                        if recursive {
                            c"rf".as_ptr().cast()
                        } else {
                            c"d".as_ptr().cast()
                        },
                    ),
                },
            },
        ];
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_add_defer(c"delete".as_ptr().cast_mut().cast(),
            2,
            values.as_mut_ptr(),
        );
    }
});

/// Pure Safe Rust range/seek resolver for `readblob(file, offset, size)`.
/// Returns `Some((seek_offset, read_len, whence))` when bytes should be read, or `None` for empty read.
fn resolve_blob_read_range(
    mut offset: i64,
    mut size: i64,
    file_size: i64,
    is_char_device: bool,
) -> Option<(i64, usize, i32)> {
    let whence = if offset >= 0 {
        if size == -1 || (size > file_size.wrapping_sub(offset) && !is_char_device) {
            size = file_size.wrapping_sub(offset);
        }
        SEEK_SET
    } else {
        if offset.wrapping_neg() > file_size && !is_char_device {
            offset = file_size.wrapping_neg();
        }
        if size == -1 || size > offset.wrapping_neg() {
            size = offset.wrapping_neg();
        }
        SEEK_END
    };
    if size <= 0 {
        None
    } else {
        Some((offset, size as usize, whence))
    }
}

fn open_readable_file(path: &[u8]) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::fs::File::open(std::ffi::OsStr::from_bytes(path))
    }
    #[cfg(not(unix))]
    {
        let text = core::str::from_utf8(path)
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        std::fs::File::open(text)
    }
}

fn read_chunk_eintr(file: &mut std::fs::File, buf: &mut [u8]) -> usize {
    loop {
        match std::io::Read::read(file, buf) {
            Ok(n) => return n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return 0,
        }
    }
}

fn read_blob_vec(file: &mut std::fs::File, offset: i64, size: i64) -> Result<Option<Vec<u8>>, ()> {
    let Ok(meta) = file.metadata() else {
        return Err(());
    };
    #[cfg(unix)]
    let is_char_device = {
        use std::os::unix::fs::MetadataExt;
        is_mode(u64::from(meta.mode()), 5)
    };
    #[cfg(not(unix))]
    let is_char_device = false;
    let Some((seek_offset, read_len, whence)) =
        resolve_blob_read_range(offset, size, meta.len() as i64, is_char_device)
    else {
        return Ok(None);
    };
    if seek_offset != 0 {
        let pos = if whence == SEEK_SET {
            std::io::SeekFrom::Start(seek_offset as u64)
        } else {
            std::io::SeekFrom::End(seek_offset)
        };
        if std::io::Seek::seek(file, pos).is_err() {
            return Ok(None);
        }
    }
    let mut bytes = vec![0u8; read_len];
    if std::io::Read::read_exact(file, &mut bytes).is_err() {
        return Err(());
    }
    Ok(Some(bytes))
}

filesystem!(reovim_fs_read_file_or_blob,(h,args:*mut Value,result:*mut Value,always_blob:bool)->(),{
    let mut binary = false;
    let mut blob = always_blob;
    let mut buffer = FS_READ_BUF.with(|cell| core::mem::take(&mut *cell.borrow_mut()));
    if buffer.len() < FS_IO_CHUNK_SIZE {
        buffer.resize(FS_IO_CHUNK_SIZE, 0);
    }
    let mut previous: Vec<u8> = Vec::new();
    let mut maxline = 0x7fffffff_i64;
    let mut offset = 0;
    let mut size = -1;
    if (*args.add(1)).kind != UNKNOWN {
        if always_blob {
            offset = control::reovim_value_number(args.add(1));
            if (*args.add(2)).kind != UNKNOWN {
                size = control::reovim_value_number(args.add(2));
            }
        } else {
            let first = control::reovim_value_get_string(args.add(1));
            let mode_bytes = core::ffi::CStr::from_ptr(first.cast()).to_bytes();
            if mode_bytes == b"b" {
                binary = true;
            } else if mode_bytes == b"B" {
                blob = true;
            }
            if (*args.add(2)).kind != UNKNOWN {
                maxline = control::reovim_value_number(args.add(2));
            }
        }
    }
    if blob {
        blob_alloc_ret(result);
    } else {
        list_alloc_ret(result, -1);
    }
    let name = control::reovim_value_get_string(args);
    let name_cstr = core::ffi::CStr::from_ptr(name.cast());
    let name_bytes = name_cstr.to_bytes();
    if crate::runtime_rs::uv::fs::stat(name_cstr).is_ok_and(|st| is_mode(st.mode, 2)) {
        (crate::value::typval_retired::reovim_value_string_error)(DIRECTORY_ERROR, name);
    } else if name_bytes.is_empty() {
        (crate::value::typval_retired::reovim_value_string_error)(
            OPEN_ERROR,
            crate::value::typval_retired::reovim_value_translate(c"<empty>".as_ptr().cast()),
        );
    } else if let Ok(mut file) = open_readable_file(name_bytes) {
        if blob {
            match read_blob_vec(&mut file, offset, size) {
                Ok(None) => {}
                Ok(Some(bytes)) => {
                    let blob_ptr = (*result).data.pointer.cast::<Blob>();
                    let read_len = bytes.len();
                    garray::reovim_ga_grow(
                        ptr::addr_of_mut!((*blob_ptr).array),
                        read_len as i32,
                    );
                    (*blob_ptr).array.len = read_len as i32;
                    core::slice::from_raw_parts_mut((*blob_ptr).array.data, read_len)
                        .copy_from_slice(&bytes);
                }
                Err(()) => {
                    let blob_ptr = (*result).data.pointer.cast::<Blob>();
                    blob_free(blob_ptr);
                    (*result).data.pointer = ptr::null_mut();
                    (crate::value::typval_retired::reovim_value_string_error)(READ_ERROR, name);
                }
            }
        } else {
            let list = (*result).data.list;
            while maxline < 0 || i64::from((*list).len) < maxline {
                let mut readlen = read_chunk_eintr(&mut file, &mut buffer[..FS_IO_CHUNK_SIZE]) as isize;
                let mut cursor = 0isize;
                let mut start = 0isize;
                while cursor < readlen || (readlen <= 0 && (!previous.is_empty() || binary)) {
                    if readlen > 0 {
                        if let Some(off) =
                            find_readfile_special(&buffer[cursor as usize..readlen as usize], binary)
                        {
                            cursor += off as isize;
                        } else {
                            cursor = readlen;
                            break;
                        }
                    }
                    if readlen <= 0 || buffer[cursor as usize] == b'\n' {
                        let mut len = (cursor - start) as usize;
                        if readlen > 0 && !binary {
                            while len > 0 && buffer[start as usize + len - 1] == b'\r' {
                                len -= 1;
                            }
                            if len == 0 {
                                while previous.last() == Some(&b'\r') {
                                    previous.pop();
                                }
                            }
                        }
                        let text = if previous.is_empty() {
                            crate::allocation::xmemdupz(buffer.as_ptr().add(start as usize).cast(), len)
                                .cast::<u8>()
                        } else {
                            previous.extend_from_slice(&buffer[start as usize..start as usize + len]);
                            let out =
                                crate::allocation::xmemdupz(previous.as_ptr().cast(), previous.len())
                                    .cast::<u8>();
                            previous.clear();
                            out
                        };
                        list_append_owned(list,
                            Value {
                                kind: STRING,
                                lock: 0,
                                data: Payload { string: text },
                            },
                        );
                        start = cursor + 1;
                        if maxline < 0 {
                            if i64::from((*list).len) > maxline.wrapping_neg() {
                                list_item_remove(list, (*list).first);
                            }
                        } else if i64::from((*list).len) >= maxline {
                            break;
                        }
                        if readlen <= 0 {
                            break;
                        }
                    } else if buffer[cursor as usize] == 0 {
                        buffer[cursor as usize] = b'\n';
                    } else if buffer[cursor as usize] == 0xbf && !binary {
                        let back1 = if cursor >= 1 {
                            buffer[(cursor - 1) as usize]
                        } else {
                            previous.last().copied().unwrap_or(0)
                        };
                        let back2 = if cursor >= 2 {
                            buffer[(cursor - 2) as usize]
                        } else if cursor == 1 {
                            previous.last().copied().unwrap_or(0)
                        } else if previous.len() >= 2 {
                            previous[previous.len() - 2]
                        } else {
                            0
                        };
                        if back2 == 0xef && back1 == 0xbb {
                            let mut dest = cursor - 2;
                            if start == dest {
                                start = cursor + 1;
                            } else {
                                let adjust = if dest < 0 { (-dest) as usize } else { 0 };
                                dest = dest.max(0);
                                if readlen > cursor + 1 {
                                    buffer.copy_within((cursor + 1) as usize..readlen as usize, dest as usize);
                                }
                                readlen -= 3 - adjust as isize;
                                previous.truncate(previous.len().saturating_sub(adjust));
                                cursor = dest - 1;
                            }
                        }
                    }
                    cursor += 1;
                }
                if (maxline >= 0 && i64::from((*list).len) >= maxline) || readlen <= 0 {
                    break;
                }
                if start < cursor {
                    previous.extend_from_slice(&buffer[start as usize..cursor as usize]);
                }
            }
        }
    } else {
        (crate::value::typval_retired::reovim_value_string_error)(OPEN_ERROR, name);
    }
    FS_READ_BUF.with(|cell| {
        *cell.borrow_mut() = buffer;
    });
});
filesystem!(reovim_fs_readblob,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_fs_read_file_or_blob(args, result, true);
});
filesystem!(reovim_fs_readfile,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_fs_read_file_or_blob(args, result, false);
});

filesystem!(reovim_fs_readdir_checkitem,(h,context:*mut c_void,name:*const u8)->i64,{
    let expr = context.cast::<Value>();
    if (*expr).kind == UNKNOWN {
        return 1;
    }
    let mut saved = Value {
        kind: UNKNOWN,
        lock: 0,
        data: Payload { number: 0 },
    };
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_prepare_vimvar(VALUE_INDEX, &mut saved);
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VALUE_INDEX, name, -1);
    let mut args = [
        Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: name.cast_mut(),
            },
        },
        Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        },
    ];
    let mut output = Value {
        kind: UNKNOWN,
        lock: 0,
        data: Payload { number: 0 },
    };
    let mut number = 0;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr_tv(expr,
        false,
        args.as_mut_ptr(),
        1,
        &mut output,
    ) != 0
    {
        let mut error = false;
        number = reovim_tv_get_number_chk(&output, &mut error);
        if error {
            number = -1;
        }
        crate::value::typval_retired::entry_tv_clear(&mut output);
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VALUE_INDEX, ptr::null(), 0);
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_restore_vimvar(VALUE_INDEX, &saved);
    number
});
filesystem!(reovim_fs_readdir,(h,args:*mut Value,result:*mut Value)->(),{
    list_alloc_ret(result, -1);
    let path = control::reovim_value_get_string(args);
    let path_bytes = core::ffi::CStr::from_ptr(path.cast()).to_bytes();
    let filter_ctx = args.add(1).cast::<c_void>();
    match crate::fileio::retired::read_dir_entries_filtered(path_bytes, |nul_name| {
        reovim_fs_readdir_checkitem(filter_ctx, nul_name.as_ptr()) as i32
    }) {
        Ok(entries) => {
            for entry in &entries {
                list_append_string(
                    (*result).data.list,
                    entry.as_ptr(),
                    entry.len() as isize,
                );
            }
        }
        Err(_) => crate::fileio::retired::directory_error(path),
    }
});
#[repr(C, align(16))]
struct ExpandStorage {
    _head: [u8; 8],
    xp_context: i32,
    _mid1: [u8; 68],
    xp_numfiles: i32,
    _mid2: [u8; 20],
    xp_files: *const *const u8,
    _tail: [u8; 1024 - 104 - core::mem::size_of::<*const *const u8>()],
}

const _: () = {
    assert!(core::mem::size_of::<ExpandStorage>() == 1024);
    assert!(core::mem::offset_of!(ExpandStorage, xp_context) == 8);
    assert!(core::mem::offset_of!(ExpandStorage, xp_numfiles) == 80);
    assert!(core::mem::offset_of!(ExpandStorage, xp_files) == 104);
};

impl ExpandStorage {
    const EXPAND_FILES: i32 = 2;

    fn new_files() -> Self {
        Self {
            _head: [0u8; 8],
            xp_context: Self::EXPAND_FILES,
            _mid1: [0u8; 68],
            xp_numfiles: -1,
            _mid2: [0u8; 20],
            xp_files: ptr::null(),
            _tail: [0u8; 1024 - 104 - core::mem::size_of::<*const *const u8>()],
        }
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut c_void {
        ptr::addr_of_mut!(*self).cast()
    }

    fn files(&self) -> &[*const u8] {
        let count = self.xp_numfiles;
        if count <= 0 || self.xp_files.is_null() {
            return &[];
        }
        // SAFETY: `reovim_upcall_feat_cmp_expand_one` populated `count` valid `*const u8` entries at `xp_files`.
        unsafe { core::slice::from_raw_parts(self.xp_files, count as usize) }
    }
}
filesystem!(reovim_fs_glob,(h,args:*mut Value,result:*mut Value)->(),{
    let mut options = 0x40 | 0x04;
    let mut error = false;
    (*result).kind = STRING;
    if (*args.add(1)).kind != UNKNOWN {
        if reovim_tv_get_number_chk(args.add(1), &mut error) != 0 {
            options |= 0x20;
        }
        if (*args.add(2)).kind != UNKNOWN {
            if reovim_tv_get_number_chk(args.add(2), &mut error) != 0 {
                (*result).kind = LIST;
                (*result).data.list = ptr::null_mut();
            }
            if (*args.add(3)).kind != UNKNOWN
                && reovim_tv_get_number_chk(args.add(3), &mut error) != 0
            {
                options |= 0x200;
            }
        }
    }
    if error {
        (*result).data.string = ptr::null_mut();
        return;
    }
    let mut storage = ExpandStorage::new_files();
    let expansion = storage.as_mut_ptr();
    if retired::fs_wild_ignorecase() {
        options += 0x100;
    }
    let pattern = control::reovim_value_get_string(args).cast_mut();
    if (*result).kind == STRING {
        (*result).data.string = crate::upcalls_features::reovim_upcall_feat_cmp_expand_one(expansion, pattern, ptr::null_mut(), options, 6);
    } else {
        crate::upcalls_features::reovim_upcall_feat_cmp_expand_one(expansion, pattern, ptr::null_mut(), options, 8);
        let files = storage.files();
        list_alloc_ret(result, files.len() as isize);
        for &file in files {
            list_append_string((*result).data.list, file, -1);
        }
        crate::upcalls_features::reovim_upcall_feat_cmp_expand_cleanup(expansion);
    }
});
filesystem!(reovim_fs_globpath,(h,args:*mut Value,result:*mut Value)->(),{
    let mut flags = 0x400;
    let mut error = false;
    (*result).kind = STRING;
    if (*args.add(2)).kind != UNKNOWN {
        if reovim_tv_get_number_chk(args.add(2), &mut error) != 0 {
            flags |= 0x20;
        }
        if (*args.add(3)).kind != UNKNOWN {
            if reovim_tv_get_number_chk(args.add(3), &mut error) != 0 {
                (*result).kind = LIST;
                (*result).data.list = ptr::null_mut();
            }
            if (*args.add(4)).kind != UNKNOWN
                && reovim_tv_get_number_chk(args.add(4), &mut error) != 0
            {
                flags |= 0x200;
            }
        }
    }
    let mut buffer = [0u8; 65];
    let file = reovim_tv_get_string_buf_chk(args.add(1), buffer.as_mut_ptr());
    if file.is_null() || error {
        (*result).data.string = ptr::null_mut();
        return;
    }
    let mut array = OwnedGArrayStrings::new(10);
    crate::upcalls_l4_eval::reovim_upcall_l4e_globpath(
        control::reovim_value_get_string(args).cast_mut(),
        file.cast_mut(),
        array.as_mut_ptr(),
        flags,
        false,
    );
    if (*result).kind == STRING {
        (*result).data.string =
            garray::reovim_ga_concat_strings(array.as_mut_ptr(), c"\n".as_ptr().cast());
    } else {
        let slice = array.as_ptrs();
        list_alloc_ret(result, slice.len() as isize);
        for &item in slice {
            list_append_string((*result).data.list, item, -1);
        }
    }
});

/// RAII wrapper around a `GArray` of `xmalloc`-owned NUL-terminated C strings.
struct OwnedGArrayStrings(GArray);

impl OwnedGArrayStrings {
    fn new(growsize: i32) -> Self {
        Self(GArray {
            len: 0,
            maxlen: 0,
            itemsize: core::mem::size_of::<*mut u8>() as i32,
            growsize,
            data: ptr::null_mut(),
        })
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut GArray {
        &mut self.0
    }

    #[inline]
    fn as_ptrs(&self) -> &[*const u8] {
        if self.0.len <= 0 || self.0.data.is_null() {
            &[]
        } else {
            // SAFETY: `self.0` holds `self.0.len` initialized `*const u8` string pointers.
            unsafe { core::slice::from_raw_parts(self.0.data.cast(), self.0.len as usize) }
        }
    }
}

impl Drop for OwnedGArrayStrings {
    fn drop(&mut self) {
        // SAFETY: `self.0` owns its `GArray` buffer and string elements.
        unsafe {
            garray::reovim_ga_clear_strings(&mut self.0);
        }
    }
}
filesystem!(reovim_fs_glob2regpat,(h,args:*mut Value,result:*mut Value)->(),{
    let pattern = control::reovim_value_string_checked(args);
    (*result).kind = STRING;
    (*result).data.string = if pattern.is_null() {
        ptr::null_mut()
    } else {
        retired::file_pat_to_reg_pat(pattern, ptr::null(), ptr::null_mut(), 0)
    };
});

fn previous_char_offset(bytes: &[u8], pos: usize) -> usize {
    if pos == 0 {
        return 0;
    }
    pos - (crate::value::mbyte::utf_head_off_slice(bytes, pos - 1) + 1)
}
filesystem!(reovim_fs_modify_fname,(h,source:*mut u8,tilde_file:bool,used:*mut usize,filename:*mut *mut u8,buffer:*mut *mut u8,length:*mut usize)->i32,{
    let mut valid = 0;
    let mut full = false;
    let mut home = false;
    let mut directory_buf = vec![0u8; MAX_PATH];
    let directory = directory_buf.as_mut_ptr();
    loop {
        if *source.add(*used) == b':' && *source.add(*used + 1) == b'p' {
            full = true;
            valid |= 1;
            *used += 2;
            let name = *filename;
            if *name == b'~'
                && (UNIX_PATHS
                    || *name.add(1) == b'/'
                    || (BACKSLASH && *name.add(1) == b'\\')
                    || *name.add(1) == 0)
                && !(tilde_file && *name.add(1) == 0)
            {
                *filename = retired::expand_env_save(name.cast_const());
                crate::allocation::xfree((*buffer).cast());
                *buffer = *filename;
                if (*filename).is_null() {
                    return -1;
                }
            }
            let mut cursor = *filename;
            while *cursor != 0 {
                if crate::paths::is_pathsep(i32::from(*cursor))
                    && *cursor.add(1) == b'.'
                    && (*cursor.add(2) == 0
                        || crate::paths::is_pathsep(i32::from(*cursor.add(2)))
                        || (*cursor.add(2) == b'.'
                            && (*cursor.add(3) == 0 || crate::paths::is_pathsep(i32::from(*cursor.add(3))))))
                {
                    break;
                }
                cursor = cursor.add(crate::paths::native::character_len(cursor));
            }
            if *cursor != 0
                || !crate::paths::native::is_abs_name(*filename)
                || (WINDOWS_PATHS && (**filename == b'/' || **filename == b'\\'))
            {
                *filename = crate::paths::full_name_save(*filename, *cursor != 0);
                crate::allocation::xfree((*buffer).cast());
                *buffer = *filename;
                if (*filename).is_null() {
                    return -1;
                }
            }
            if crate::filesystem::reovim_os_isdir(*filename) {
                let count = garray::string_len(*filename);
                let expanded = crate::allocation::xmalloc(count + 3).cast::<u8>();
                ptr::copy_nonoverlapping(*filename, expanded, count + 1);
                ptr::write_bytes(expanded.add(count), 0, 3);
                *filename = expanded;
                crate::allocation::xfree((*buffer).cast());
                *buffer = *filename;
                crate::paths::add_pathsep(*filename);
            }
        }
        while *source.add(*used) == b':' && matches!(*source.add(*used + 1), b'.' | b'~' | b'8') {
            let modifier = *source.add(*used + 1);
            *used += 2;
            if modifier == b'8' {
                continue;
            }
            let mut temporary = ptr::null_mut();
            let mut path = if !full && !home {
                temporary = if **filename == b'~' {
                    retired::expand_env_save((*filename).cast_const())
                } else {
                    crate::paths::full_name_save(*filename, false)
                };
                temporary
            } else {
                *filename
            };
            full = false;
            if !path.is_null() {
                if modifier == b'.' {
                    crate::filesystem::operations::reovim_os_dirname(directory, MAX_PATH);
                    if home {
                        let saved = crate::allocation::reovim_xstrdup(directory);
                        crate::environment::home::home_replace_c(ptr::null(), saved, directory, MAX_PATH, true);
                        crate::allocation::xfree(saved.cast());
                    }
                    let count = garray::string_len(directory);
                    if crate::paths::native::fnamencmp(path, directory, count) == 0 {
                        path = path.add(count);
                        if crate::paths::is_pathsep(i32::from(*path)) {
                            while *path != 0 && crate::paths::is_pathsep(i32::from(*path)) {
                                path = path.add(1);
                            }
                            *filename = path;
                            if !temporary.is_null() {
                                crate::allocation::xfree((*buffer).cast());
                                *buffer = temporary;
                                temporary = ptr::null_mut();
                            }
                        }
                    }
                } else {
                    crate::environment::home::home_replace_c(ptr::null(), path, directory, MAX_PATH, true);
                    if *directory == b'~' {
                        let saved = crate::allocation::reovim_xstrdup(directory);
                        *filename = saved;
                        crate::allocation::xfree((*buffer).cast());
                        *buffer = saved;
                        home = true;
                    }
                }
                crate::allocation::xfree(temporary.cast());
            }
        }
        let mut tail = crate::paths::path_tail(*filename);
        *length = garray::string_len(*filename);
        while *source.add(*used) == b':' && *source.add(*used + 1) == b'h' {
            valid |= 2;
            *used += 2;
            let start = crate::paths::native::past_head(*filename);
            let start_off = start.offset_from(*filename) as usize;
            let mut tail_off = tail.offset_from(*filename) as usize;
            let fname_slice = core::slice::from_raw_parts(*filename, *length);
            while tail_off > start_off
                && crate::paths::after_pathsep(start, (*filename).add(tail_off))
            {
                tail_off = previous_char_offset(fname_slice, tail_off);
            }
            *length = tail_off;
            if *length == 0 {
                crate::allocation::xfree((*buffer).cast());
                let saved = crate::allocation::reovim_xstrdup(c".".as_ptr().cast());
                *buffer = saved;
                *filename = saved;
                tail = saved;
                *length = 1;
            } else {
                while tail_off > start_off
                    && !crate::paths::after_pathsep(start, (*filename).add(tail_off))
                {
                    tail_off = previous_char_offset(fname_slice, tail_off);
                }
                tail = (*filename).add(tail_off);
            }
        }
        if *source.add(*used) == b':' && *source.add(*used + 1) == b'8' {
            *used += 2;
        }
        if *source.add(*used) == b':' && *source.add(*used + 1) == b't' {
            *used += 2;
            *length -= tail.offset_from(*filename) as usize;
            *filename = tail;
        }
        while *source.add(*used) == b':' && matches!(*source.add(*used + 1), b'e' | b'r') {
            let extension = *source.add(*used + 1) == b'e';
            let second = *filename > tail;
            let mut cursor = if extension && second {
                (*filename).wrapping_sub(2)
            } else {
                (*filename).wrapping_add(*length).wrapping_sub(1)
            };
            while cursor > tail {
                if *cursor == b'.' {
                    break;
                }
                cursor = cursor.sub(1);
            }
            if extension {
                if cursor > tail {
                    let start = cursor.add(1);
                    *length = length
                        .read()
                        .wrapping_add((*filename).offset_from(start) as usize);
                    *filename = start;
                } else if *filename <= tail {
                    *length = 0;
                }
            } else if cursor > tail.max(*filename) {
                *length = cursor.offset_from(*filename) as usize;
            }
            *used += 2;
        }
        let mod_tail = core::ffi::CStr::from_ptr(source.add(*used).cast()).to_bytes();
        if let Some(sub) = parse_fnamemodify_sub(mod_tail) {
            let pattern = crate::allocation::xmemdupz(sub.pattern.as_ptr().cast(), sub.pattern.len())
                .cast::<u8>();
            let replacement =
                crate::allocation::xmemdupz(sub.replacement.as_ptr().cast(), sub.replacement.len())
                    .cast::<u8>();
            let input = crate::allocation::xmemdupz((*filename).cast(), *length).cast::<u8>();
            *used += sub.consumed;
            let mut output_length = 0;
            let output = crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_string_sub(
                input,
                *length,
                pattern,
                replacement,
                ptr::null_mut(),
                if sub.global {
                    c"g".as_ptr().cast()
                } else {
                    c"".as_ptr().cast()
                },
                &mut output_length,
            );
            *filename = output;
            *length = output_length;
            crate::allocation::xfree((*buffer).cast());
            *buffer = output;
            crate::allocation::xfree(replacement.cast());
            crate::allocation::xfree(input.cast());
            crate::allocation::xfree(pattern.cast());
            continue;
        }
        if *source.add(*used) == b':' && *source.add(*used + 1) == b'S' {
            let byte = *(*filename).add(*length);
            if byte != 0 {
                *(*filename).add(*length) = 0;
            }
            let escaped = crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape(*filename, false, false);
            if byte != 0 {
                *(*filename).add(*length) = byte;
            }
            crate::allocation::xfree((*buffer).cast());
            *buffer = escaped;
            *filename = escaped;
            *length = garray::string_len(escaped);
            *used += 2;
        }
        return valid;
    }
});
filesystem!(reovim_fs_fnamemodify,(h,args:*mut Value,result:*mut Value)->(),{
    let mut allocation = ptr::null_mut();
    let mut length = 0;
    let mut storage = [0u8; 65];
    let mut filename = control::reovim_value_string_checked(args).cast_mut();
    let modifiers = reovim_tv_get_string_buf_chk(args.add(1), storage.as_mut_ptr());
    if modifiers.is_null() || filename.is_null() {
        filename = ptr::null_mut();
    } else {
        length = garray::string_len(filename);
        if *modifiers != 0 {
            let mut used = 0;
            reovim_fs_modify_fname(
                modifiers.cast_mut(),
                false,
                &mut used,
                &mut filename,
                &mut allocation,
                &mut length,
            );
        }
    }
    (*result).kind = STRING;
    (*result).data.string = if filename.is_null() {
        ptr::null_mut()
    } else {
        crate::allocation::xmemdupz(filename.cast(), length).cast()
    };
    crate::allocation::xfree(allocation.cast());
});

fn next_posix_component_offset(bytes: &[u8]) -> usize {
    match bytes.iter().position(|&b| b == b'/') {
        Some(pos) => pos + 1,
        None => bytes.len(),
    }
}

/// Pure Safe Rust POSIX symlink resolver matching Neovim's `f_resolve()` loop.
/// Returns `Err(())` when more than 100 symlink indirections are encountered (cycle).
fn resolve_symlinks_posix(
    name: &[u8],
    mut read_link: impl FnMut(&[u8]) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, ()> {
    let mut path = name.to_vec();
    let relative = has_relative_dot_prefix(&path, |b| b == b'/');
    let trailing = path.len() > 1 && path.last() == Some(&b'/');
    if trailing {
        path.pop();
    }
    let mut remaining: Option<Vec<u8>> = None;
    let comp = next_posix_component_offset(&path);
    if comp < path.len() {
        remaining = Some(path[comp - 1..].to_vec());
        path.truncate(comp - 1);
    }
    let mut limit = 100usize;
    loop {
        while let Some(mut link) = read_link(&path) {
            if limit == 0 {
                return Err(());
            }
            limit -= 1;
            if remaining.is_none() && trailing && !link.is_empty() && !link.ends_with(b"/") {
                link.push(b'/');
            }
            let skip = usize::from(link.first() == Some(&b'/'));
            let comp = skip + next_posix_component_offset(&link[skip..]);
            if comp < link.len() {
                let mut next_rem = link[comp - 1..].to_vec();
                if let Some(old_rem) = remaining.take() {
                    next_rem.extend_from_slice(&old_rem);
                }
                remaining = Some(next_rem);
                link.truncate(comp - 1);
            }
            let mut tail_off = path.len() - crate::paths::native::path_tail_slice(&path).len();
            if tail_off > 0 && tail_off == path.len() {
                path.pop();
                tail_off = path.len() - crate::paths::native::path_tail_slice(&path).len();
            }
            if tail_off > 0 && link.first() != Some(&b'/') {
                path.truncate(tail_off);
                path.extend_from_slice(&link);
            } else {
                path = link;
            }
        }
        let Some(mut rem) = remaining.take() else {
            break;
        };
        let comp = 1 + next_posix_component_offset(&rem[1..]);
        let has_more = comp < rem.len();
        let chunk_len = comp - usize::from(has_more);
        path.extend_from_slice(&rem[..chunk_len]);
        if has_more {
            rem.drain(..comp - 1);
            remaining = Some(rem);
        }
    }
    if path.first() != Some(&b'/') {
        if relative && needs_leading_dot_slash(&path, |b| b == b'/') {
            let mut prefixed = Vec::with_capacity(2 + path.len());
            prefixed.extend_from_slice(b"./");
            prefixed.extend_from_slice(&path);
            path = prefixed;
        } else if !relative && path.starts_with(b"./") {
            path.drain(..2);
        }
    }
    if !trailing && path.len() > 1 && path.last() == Some(&b'/') {
        while path.len() > 1 && path.last() == Some(&b'/') {
            path.pop();
        }
    }
    Ok(path)
}

filesystem!(reovim_fs_resolve,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    let name = control::reovim_value_get_string(args);
    if RESOLVE_MODE == 0 {
        let name_cstr = std::ffi::CStr::from_ptr(name.cast());
        let mut resolved = retired::fs_shortcut(name_cstr);
        if resolved.is_null() && retired::fs_reparse(name_cstr) {
            resolved = crate::filesystem::operations::reovim_os_realpath(name, ptr::null_mut(), MAX_PATH + 1);
        }
        (*result).data.string = if resolved.is_null() {
            crate::allocation::reovim_xstrdup(name)
        } else {
            resolved
        };
    } else if RESOLVE_MODE == 2 {
        let resolved = crate::filesystem::operations::reovim_os_realpath(name, ptr::null_mut(), MAX_PATH + 1);
        (*result).data.string = if resolved.is_null() {
            crate::allocation::reovim_xstrdup(name)
        } else {
            resolved
        };
    } else {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        match resolve_symlinks_posix(name_bytes, |candidate| h.read_link_bytes(candidate)) {
            Ok(resolved) => {
                (*result).data.string =
                    crate::allocation::xmemdupz(resolved.as_ptr().cast(), resolved.len()).cast();
            }
            Err(()) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E655: Too many symbolic links (cycle?)".as_ptr().cast(),
                );
                (*result).data.string = ptr::null_mut();
                return;
            }
        }
    }
    retired::simplify_filename((*result).data.string);
});
filesystem!(reovim_fs_simplify,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.string = crate::allocation::reovim_xstrdup(control::reovim_value_get_string(args));
    retired::simplify_filename((*result).data.string);
    (*result).kind = STRING;
});
filesystem!(reovim_fs_tempname,(h,_args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    (*result).data.string = retired::vim_tempname();
});
pub(super) fn f_isabsolutepath(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let mut nbuf = [0u8; 65];
    let abs = args
        .get(0)
        .and_then(|arg| arg.str_bytes(&mut nbuf))
        .is_some_and(|bytes| {
            reovim_base::paths::is_absolute_bytes(bytes, reovim_base::paths::HOST_PATH_FLAGS)
        });
    ret.set_number(i64::from(abs));
}
pub(super) fn f_browse(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
}
pub(super) fn f_browsedir(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    f_browse(args, ret);
}

impl Fs {
    #[inline]
    fn window_directory(&self) -> *const u8 {
        crate::value::window::host::curwin_live().map_or(ptr::null(), |w| {
            w.read(reovim_base::typed_refs::win::LOCALDIR).cast_const()
        })
    }
    #[inline]
    fn tab_directory(&self) -> *const u8 {
        crate::value::window::host::curtab_live().map_or(ptr::null(), |t| {
            t.read(reovim_base::typed_refs::tab::LOCALDIR).cast_const()
        })
    }
    #[inline]
    fn stat(&self, path: &core::ffi::CStr) -> Option<FileData> {
        crate::runtime_rs::uv::fs::stat(path)
            .ok()
            .map(|st| FileData::from_stat(&st))
    }
    #[inline]
    fn current_tab(&self) -> Option<reovim_base::typed_refs::LiveTabpage<'static>> {
        crate::value::window::host::curtab_live()
    }
    #[inline]
    fn current_window(&self) -> Option<reovim_base::typed_refs::LiveWindow<'static>> {
        crate::value::window::host::curwin_live()
    }
    #[inline]
    fn window_local<'a>(
        &self,
        window: Option<reovim_base::typed_refs::LiveWindow<'a>>,
    ) -> Option<&'a [u8]> {
        window
            .filter(|w| !w.read(reovim_base::typed_refs::win::LOCALDIR).is_null())
            .map(|w| w.read_cstr_bytes(reovim_base::typed_refs::win::LOCALDIR))
    }
    #[inline]
    fn tab_local<'a>(
        &self,
        tab: Option<reovim_base::typed_refs::LiveTabpage<'a>>,
    ) -> Option<&'a [u8]> {
        tab.filter(|t| !t.read(reovim_base::typed_refs::tab::LOCALDIR).is_null())
            .map(|t| t.read_cstr_bytes(reovim_base::typed_refs::tab::LOCALDIR))
    }
    #[inline]
    fn suffixes(&self) -> *const u8 {
        crate::value::window::host::curbuf_live().map_or(ptr::null(), |b| {
            b.read(reovim_base::typed_refs::buf::SUFFIXESADD)
                .cast_const()
        })
    }
    #[inline]
    fn fsync_option(&self) -> bool {
        // SAFETY: `p_fs` is a static global integer option flag.
        unsafe {
            *crate::startup::globals_retired::p_fs
                .get()
                .cast_const()
                .cast::<i32>()
                != 0
        }
    }
    #[inline]
    fn read_link_bytes(&self, path: &[u8]) -> Option<Vec<u8>> {
        if path.contains(&0) {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::{OsStrExt, OsStringExt};
            std::fs::read_link(std::ffi::OsStr::from_bytes(path))
                .ok()
                .map(|target| target.into_os_string().into_vec())
                .filter(|bytes| !bytes.is_empty())
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            None
        }
    }
}

/// Parsed `:s<delim><pat><delim><rep><delim>` or `:gs...` modifier from `fnamemodify()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SubModifier<'a> {
    global: bool,
    pattern: &'a [u8],
    replacement: &'a [u8],
    consumed: usize,
}

/// Pure Safe Rust parser for `fnamemodify()` `:s` / `:gs` substitution modifiers.
fn parse_fnamemodify_sub(tail: &[u8]) -> Option<SubModifier<'_>> {
    let (global, prefix_len) = if tail.starts_with(b":gs") {
        (true, 3)
    } else if tail.starts_with(b":s") {
        (false, 2)
    } else {
        return None;
    };
    let &delim = tail.get(prefix_len)?;
    if delim == 0 {
        return None;
    }
    let after_delim = &tail[prefix_len + 1..];
    let pat_end = after_delim.iter().position(|&b| b == delim)?;
    let pattern = &after_delim[..pat_end];
    let after_pat = &after_delim[pat_end + 1..];
    let rep_end = after_pat.iter().position(|&b| b == delim)?;
    let replacement = &after_pat[..rep_end];
    let consumed = prefix_len + 1 + pat_end + 1 + rep_end + 1;
    Some(SubModifier {
        global,
        pattern,
        replacement,
        consumed,
    })
}

/// Pure Safe Rust check whether `path` begins with `./` or `../`.
fn has_relative_dot_prefix(path: &[u8], is_sep: impl Fn(u8) -> bool) -> bool {
    match path {
        [b'.', sep, ..] if is_sep(*sep) => true,
        [b'.', b'.', sep, ..] if is_sep(*sep) => true,
        _ => false,
    }
}

/// Pure Safe Rust check whether a resolved relative path should be re-prefixed with `./`.
fn needs_leading_dot_slash(path: &[u8], is_sep: impl Fn(u8) -> bool) -> bool {
    match path {
        [] | [b'.'] | [b'.', b'.'] => false,
        [b'.', sep, ..] if is_sep(*sep) => false,
        [b'.', b'.', sep, ..] if is_sep(*sep) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_permissions_formats_posix_mode_bits() {
        assert_eq!(&format_permissions(0o000), b"---------\0");
        assert_eq!(&format_permissions(0o755), b"rwxr-xr-x\0");
        assert_eq!(&format_permissions(0o644), b"rw-r--r--\0");
        assert_eq!(&format_permissions(0o777), b"rwxrwxrwx\0");
        assert_eq!(&format_permissions(0o100700), b"rwx------\0");
    }

    #[test]
    fn file_type_name_maps_all_posix_file_types_and_fallback() {
        assert_eq!(file_type_name(0o100644), c"file");
        assert_eq!(file_type_name(0o040755), c"dir");
        assert_eq!(file_type_name(0o120777), c"link");
        assert_eq!(file_type_name(0o060600), c"bdev");
        assert_eq!(file_type_name(0o020600), c"cdev");
        assert_eq!(file_type_name(0o010644), c"fifo");
        assert_eq!(file_type_name(0o140755), c"socket");
        assert_eq!(file_type_name(0o000000), c"other");
    }

    #[test]
    fn parse_chdir_scope_and_delete_mode_validate_inputs() {
        assert_eq!(parse_chdir_scope(b"global"), Some(2));
        assert_eq!(parse_chdir_scope(b"tabpage"), Some(1));
        assert_eq!(parse_chdir_scope(b"window"), Some(0));
        assert_eq!(parse_chdir_scope(b"local"), None);

        assert_eq!(parse_delete_mode(b""), Some(DeleteMode::File));
        assert_eq!(parse_delete_mode(b"d"), Some(DeleteMode::Dir));
        assert_eq!(parse_delete_mode(b"rf"), Some(DeleteMode::Recursive));
        assert_eq!(parse_delete_mode(b"r"), None);
    }

    #[test]
    fn file_size_result_handles_dirs_normal_sizes_and_overflow() {
        assert_eq!(file_size_result(true, 4096), 0);
        assert_eq!(file_size_result(false, 0), 0);
        assert_eq!(file_size_result(false, 1024), 1024);
        assert_eq!(file_size_result(false, i64::MAX as u64), i64::MAX);
        assert_eq!(file_size_result(false, (i64::MAX as u64) + 1), -2);
        assert_eq!(file_size_result(false, u64::MAX), -2);
    }

    #[test]
    fn find_byte_swar_and_readfile_special_handle_chunks_and_tails() {
        let data = b"0123456789abcdef\nghi";
        assert_eq!(find_byte_swar(data, b'\n'), Some(16));
        assert_eq!(find_byte_swar(data, b'z'), None);
        assert_eq!(find_byte_swar(b"", b'\n'), None);

        assert_eq!(find_readfile_special(b"abcdefgh\xbfxyz", false), Some(8));
        assert_eq!(find_readfile_special(b"abcdefgh\xbfxyz", true), None);
        assert_eq!(find_readfile_special(b"abcdefgh\0xyz", true), Some(8));
    }

    #[test]
    fn append_line_encoded_maps_newlines_to_nuls() {
        let mut out = Vec::new();
        append_line_encoded(&mut out, b"line1\nline2\n");
        assert_eq!(out, b"line1\0line2\0");

        out.clear();
        append_line_encoded(&mut out, b"no_newline_here");
        assert_eq!(out, b"no_newline_here");
    }

    #[test]
    fn dir_scope_args_and_haslocaldir_cover_all_combinations() {
        assert_eq!(
            parse_dir_scope_args(&[None, None]),
            Ok(DirScopeRequest {
                scope: -1,
                win_nr: 0,
                tab_nr: 0,
            })
        );
        assert_eq!(
            parse_dir_scope_args(&[Some(0), None]),
            Ok(DirScopeRequest {
                scope: 0,
                win_nr: 0,
                tab_nr: 0,
            })
        );
        assert_eq!(
            parse_dir_scope_args(&[Some(-1), Some(0)]),
            Ok(DirScopeRequest {
                scope: 1,
                win_nr: -1,
                tab_nr: 0,
            })
        );
        assert_eq!(
            parse_dir_scope_args(&[Some(-1), Some(-1)]),
            Ok(DirScopeRequest {
                scope: 2,
                win_nr: -1,
                tab_nr: -1,
            })
        );
        assert_eq!(
            parse_dir_scope_args(&[Some(1), Some(-1)]),
            Err(DirScopeError::HigherScopeInvalid)
        );
        assert_eq!(
            parse_dir_scope_args(&[Some(-2), None]),
            Err(DirScopeError::InvalidArgument)
        );

        assert!(select_haslocaldir_scope(-1, true, false));
        assert!(select_haslocaldir_scope(0, true, false));
        assert!(!select_haslocaldir_scope(0, false, true));
        assert!(select_haslocaldir_scope(1, false, true));
        assert!(!select_haslocaldir_scope(2, true, true));
    }

    #[test]
    fn fnamemodify_sub_and_resolve_relative_helpers_work() {
        assert_eq!(
            parse_fnamemodify_sub(b":s/foo/bar/:t"),
            Some(SubModifier {
                global: false,
                pattern: b"foo",
                replacement: b"bar",
                consumed: 11,
            })
        );
        assert_eq!(
            parse_fnamemodify_sub(b":gs|a|bb|"),
            Some(SubModifier {
                global: true,
                pattern: b"a",
                replacement: b"bb",
                consumed: 9,
            })
        );
        assert_eq!(parse_fnamemodify_sub(b":s/unterminated"), None);
        assert_eq!(parse_fnamemodify_sub(b":t"), None);

        let is_sep = |b: u8| b == b'/';
        assert!(has_relative_dot_prefix(b"./foo", is_sep));
        assert!(has_relative_dot_prefix(b"../foo", is_sep));
        assert!(!has_relative_dot_prefix(b".hidden", is_sep));
        assert!(!has_relative_dot_prefix(b"foo", is_sep));

        assert!(needs_leading_dot_slash(b"foo/bar", is_sep));
        assert!(needs_leading_dot_slash(b".hidden", is_sep));
        assert!(!needs_leading_dot_slash(b"", is_sep));
        assert!(!needs_leading_dot_slash(b".", is_sep));
        assert!(!needs_leading_dot_slash(b"..", is_sep));
        assert!(!needs_leading_dot_slash(b"./foo", is_sep));
        assert!(!needs_leading_dot_slash(b"../foo", is_sep));
    }

    #[test]
    fn resolve_symlinks_posix_handles_relative_absolute_chains_and_cycles() {
        let links = |p: &[u8]| -> Option<Vec<u8>> {
            match p {
                b"/a/link" => Some(b"sub/real".to_vec()),
                b"/a/abs" => Some(b"/opt/dir".to_vec()),
                b"/a/loop1" => Some(b"loop2".to_vec()),
                b"/a/loop2" => Some(b"loop1".to_vec()),
                b"./rel" => Some(b"target".to_vec()),
                _ => None,
            }
        };
        assert_eq!(
            resolve_symlinks_posix(b"/a/plain", links),
            Ok(b"/a/plain".to_vec())
        );
        assert_eq!(
            resolve_symlinks_posix(b"/a/link/file", links),
            Ok(b"/a/sub/real/file".to_vec())
        );
        assert_eq!(
            resolve_symlinks_posix(b"/a/abs/x", links),
            Ok(b"/opt/dir/x".to_vec())
        );
        assert_eq!(
            resolve_symlinks_posix(b"/a/abs/", links),
            Ok(b"/opt/dir/".to_vec())
        );
        assert_eq!(
            resolve_symlinks_posix(b"./rel", links),
            Ok(b"./target".to_vec())
        );
        assert_eq!(resolve_symlinks_posix(b"/a/loop1", links), Err(()));
    }

    #[test]
    fn file_data_from_stat_preserves_mode_size_and_mtime() {
        let st = crate::filesystem::Stat {
            mode: 0o100644,
            size: 12345,
            times: [[0; 2], [1_700_000_000, 0], [0; 2], [0; 2]],
            ..Default::default()
        };
        let data = FileData::from_stat(&st);
        assert_eq!(data.mode, 0o100644);
        assert_eq!(data.size, 12345);
        assert_eq!(data.time, 1_700_000_000);
    }

    #[test]
    fn resolve_blob_read_range_handles_positive_negative_and_char_device() {
        // Positive offset, unbounded size (-1) reads to EOF
        assert_eq!(
            resolve_blob_read_range(10, -1, 100, false),
            Some((10, 90, SEEK_SET))
        );
        // Positive offset clamped to remaining bytes on regular file
        assert_eq!(
            resolve_blob_read_range(80, 50, 100, false),
            Some((80, 20, SEEK_SET))
        );
        // Positive offset past EOF yields None
        assert_eq!(resolve_blob_read_range(100, 10, 100, false), None);
        // Character device ignores file_size clamping
        assert_eq!(
            resolve_blob_read_range(0, 64, 0, true),
            Some((0, 64, SEEK_SET))
        );
        // Negative offset clamps to file start and caps size to -offset
        assert_eq!(
            resolve_blob_read_range(-25, -1, 100, false),
            Some((-25, 25, SEEK_END))
        );
        assert_eq!(
            resolve_blob_read_range(-25, 10, 100, false),
            Some((-25, 10, SEEK_END))
        );
        assert_eq!(
            resolve_blob_read_range(-200, -1, 100, false),
            Some((-100, 100, SEEK_END))
        );
        // Zero size yields None
        assert_eq!(resolve_blob_read_range(0, 0, 100, false), None);
    }

    #[test]
    fn previous_char_offset_handles_ascii_and_multibyte_utf8() {
        let s = "/a/한글/b".as_bytes();
        let mut pos = s.len();
        pos = previous_char_offset(s, pos);
        assert_eq!(&s[pos..], "b".as_bytes());
        pos = previous_char_offset(s, pos);
        assert_eq!(&s[pos..], "/b".as_bytes());
        pos = previous_char_offset(s, pos);
        assert_eq!(&s[pos..], "글/b".as_bytes());
        pos = previous_char_offset(s, pos);
        assert_eq!(&s[pos..], "한글/b".as_bytes());
        assert_eq!(previous_char_offset(s, 0), 0);
    }
}
