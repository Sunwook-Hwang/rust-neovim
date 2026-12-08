//! Filesystem builtin control keeps OS operations as Native atomic services.
use super::*;
#[path = "fs_retired.rs"]
pub mod retired;
#[repr(C)]
pub struct FileData {
    mode: u64,
    size: u64,
    time: i64,
}
const MAX_PATH: usize = 4096;
const FILE_MODES: [u64; 8] = [
    0xf000, 0x8000, 0x4000, 0xa000, 0x6000, 0x2000, 0x1000, 0xc000,
];
const INVALID_ARGUMENT: *const u8 = c"E474: Invalid argument".as_ptr().cast();
const INVALID_EXPRESSION: *const u8 = c"E15: Invalid expression: \"%s\"".as_ptr().cast();
const BACKSLASH: bool = cfg!(windows);
const WRITE_ERROR: *const u8 = c"E80: Error while writing: %s".as_ptr().cast();
const MKDIR_FAILURE: *const u8 = c"E739: Cannot create directory %s: %s".as_ptr().cast();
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
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{let $h=Fs;let _=$h;$body}}
};}
unsafe fn duplicate(_h: Fs, text: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated string pointer.
    unsafe {
        let size = garray::string_len(text);
        let output = crate::allocation::xmalloc(size + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, output, size + 1);
        output
    }
}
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
    let cwd = crate::allocation::xmalloc(MAX_PATH).cast();
    if crate::filesystem::operations::reovim_os_dirname(cwd, MAX_PATH) != 0 {
        if BACKSLASH {
            crate::paths::native::adjust_slashes(cwd);
        }
        (*result).data.string = duplicate(h, cwd);
    }
    crate::allocation::xfree(cwd.cast());
    let mut scope = 2;
    if (*args.add(1)).kind != UNKNOWN {
        let name = control::reovim_value_get_string(args.add(1));
        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let Some(parsed) = parse_chdir_scope(bytes) else {
            retired::fs_scope_error(name);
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
    let mut data = core::mem::MaybeUninit::<FileData>::uninit();
    if retired::fs_lstat(from, data.as_mut_ptr())
        && (is_mode((*data.as_ptr()).mode, 1) || is_mode((*data.as_ptr()).mode, 3))
    {
        (*result).data.number =
            i64::from(retired::vim_copyfile(control::reovim_value_get_string(args), control::reovim_value_get_string(args.add(1))) == 1);
    }
});
filesystem!(reovim_fs_getfperm,(h,args:*mut Value,result:*mut Value)->(),{
    let permission = crate::filesystem::reovim_os_getperm(control::reovim_value_get_string(args));
    let mut text = ptr::null_mut();
    if permission >= 0 {
        let formatted = format_permissions(permission);
        text = duplicate(h, formatted.as_ptr());
    }
    (*result).kind = STRING;
    (*result).data.string = text;
});
filesystem!(reovim_fs_getfsize,(h,args:*mut Value,result:*mut Value)->(),{
    let name = control::reovim_value_get_string(args);
    (*result).kind = NUMBER;
    let mut data = core::mem::MaybeUninit::<FileData>::uninit();
    if h.stat(name, data.as_mut_ptr()) {
        let size = (*data.as_ptr()).size;
        (*result).data.number = file_size_result(crate::filesystem::reovim_os_isdir(name), size);
    } else {
        (*result).data.number = -1;
    }
});
filesystem!(reovim_fs_getftime,(h,args:*mut Value,result:*mut Value)->(),{
    let mut data = core::mem::MaybeUninit::<FileData>::uninit();
    (*result).data.number = if h.stat(control::reovim_value_get_string(args), data.as_mut_ptr()) {
        (*data.as_ptr()).time
    } else {
        -1
    };
});
filesystem!(reovim_fs_getftype,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    let mut text = ptr::null_mut();
    let mut data = core::mem::MaybeUninit::<FileData>::uninit();
    if retired::fs_lstat(control::reovim_value_get_string(args), data.as_mut_ptr()) {
        let name = file_type_name((*data.as_ptr()).mode);
        text = duplicate(h, name.as_ptr().cast());
    }
    (*result).data.string = text;
});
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
        let output = duplicate(h, text);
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
filesystem!(reovim_fs_filereadable,(h,args:*mut Value,result:*mut Value)->(),{
    let name = control::reovim_value_get_string(args);
    (*result).data.number = i64::from(*name != 0 && !crate::filesystem::reovim_os_isdir(name) && crate::filesystem::reovim_os_file_is_readable(name));
});
filesystem!(reovim_fs_filewritable,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = i64::from(crate::filesystem::reovim_os_file_is_writable(control::reovim_value_get_string(args)));
});
filesystem!(reovim_fs_isdirectory,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = i64::from(crate::filesystem::reovim_os_isdir(control::reovim_value_get_string(args)));
});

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

// Scope parsing retains Native argument narrowing, lookup order and diagnostics.
unsafe fn directory_scope(h: Fs, args: *mut Value) -> Option<(i32, *mut c_void, *mut c_void)> {
    // SAFETY: Caller passes valid `Value` args array on the editor main thread.
    unsafe {
        let mut parsed_args = [None; 2];
        for (i, slot) in parsed_args.iter_mut().enumerate() {
            let arg = args.add(i);
            if (*arg).kind == UNKNOWN {
                break;
            }
            if (*arg).kind != NUMBER {
                (crate::value::typval_retired::reovim_value_message)(INVALID_ARGUMENT);
                return None;
            }
            *slot = Some((*arg).data.number as i32);
        }
        let req = match parse_dir_scope_args(&parsed_args) {
            Ok(req) => req,
            Err(DirScopeError::InvalidArgument) => {
                (crate::value::typval_retired::reovim_value_message)(INVALID_ARGUMENT);
                return None;
            }
            Err(DirScopeError::HigherScopeInvalid) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E5001: Higher scope cannot be -1 if lower scope is >= 0."
                        .as_ptr()
                        .cast(),
                );
                return None;
            }
        };
        let mut tab = h.current_tab();
        let mut window = h.current_window();
        if req.tab_nr > 0 {
            tab = crate::value::window::reovim_find_tabpage(req.tab_nr);
            if tab.is_null() {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E5000: Cannot find tab number.".as_ptr().cast(),
                );
                return None;
            }
        }
        if req.win_nr > 0 {
            window = crate::value::window::reovim_find_win_by_nr(args, tab);
            if window.is_null() {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E5002: Cannot find window number.".as_ptr().cast(),
                );
                return None;
            }
        }
        Some((req.scope, tab, window))
    }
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

filesystem!(reovim_fs_getcwd,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    (*result).data.string = ptr::null_mut();
    let Some((scope, tab, window)) = directory_scope(h, args) else {
        return;
    };
    let mut from = ptr::null();
    if scope == 0 {
        from = h.window_local(window);
    }
    if from.is_null() && (scope == 0 || scope == 1) {
        from = h.tab_local(tab);
    }
    if from.is_null() && scope >= 0 {
        from = retired::fs_global_directory();
    }
    if !from.is_null() {
        (*result).data.string = duplicate(h, from);
    } else {
        let mut cwd = core::mem::MaybeUninit::<[u8; MAX_PATH]>::uninit();
        let ptr = cwd.as_mut_ptr().cast::<u8>();
        if crate::filesystem::operations::reovim_os_dirname(ptr, MAX_PATH) == 0 {
            (*result).data.string = duplicate(h, c"".as_ptr().cast());
        } else {
            (*result).data.string = duplicate(h, ptr);
        }
    }
    if BACKSLASH {
        crate::paths::native::adjust_slashes((*result).data.string);
    }
});
filesystem!(reovim_fs_haslocaldir,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = NUMBER;
    (*result).data.number = 0;
    let Some((scope, tab, window)) = directory_scope(h, args) else {
        return;
    };
    (*result).data.number = i64::from(select_haslocaldir_scope(
        scope,
        !h.window_local(window).is_null(),
        !h.tab_local(tab).is_null(),
    ));
});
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
struct FileStorage([core::mem::MaybeUninit<u8>; 256]);
unsafe fn write_error(_h: Fs, error: i32) {
    unsafe {
        retired::fs_io_error(WRITE_ERROR, error, ptr::null());
    }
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
        let len = garray::string_len(text);
        let slice = core::slice::from_raw_parts(text, len);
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
        let mut flags = control::reovim_value_string_checked(args.add(2));
        if flags.is_null() {
            return;
        }
        while *flags != 0 {
            match *flags {
                b'b' => binary = true,
                b'a' => append = true,
                b'D' => defer = true,
                b's' => sync = true,
                b'S' => sync = false,
                b'p' => mkdir = true,
                _ => {
                    (crate::value::typval_retired::reovim_value_string_error)(c"E5060: Unknown flag: %s".as_ptr().cast(), flags);
                    return;
                }
            }
            flags = flags.add(1);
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
    let mut storage = FileStorage([core::mem::MaybeUninit::uninit(); 256]);
    let file = ptr::addr_of_mut!(storage).cast::<c_void>();
    let error = crate::filesystem::buffered::entry_file_open(
        file.cast(),
        name,
        (if append { 64 } else { 32 }) | (if mkdir { 256 } else { 2 }) | 2,
        0o666,
    );
    if error != 0 {
        retired::fs_io_error(
            c"E482: Can't open file %s for writing: %s".as_ptr().cast(),
            error,
            name,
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
            c"E80: Error when closing file %s: %s".as_ptr().cast(),
            error,
            name,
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
                retired::fs_io_error(MKDIR_FAILURE, error, failed);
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
                    string: duplicate(
                        h,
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

filesystem!(reovim_fs_read_blob,(h,file:*mut c_void,result:*mut Value,offset:i64,size:i64)->i32,{
    let mut offset = offset;
    let mut size = size;
    let blob = (*result).data.pointer.cast::<Blob>();
    let mut info = core::mem::MaybeUninit::<FileData>::uninit();
    if !retired::fs_stream_info(file, info.as_mut_ptr()) {
        return 0;
    }
    let data = info.assume_init();
    let file_size = data.size as i64;
    let character = is_mode(data.mode, 5);

    let whence = if offset >= 0 {
        if size == -1 || (size > file_size.wrapping_sub(offset) && !character) {
            size = file_size.wrapping_sub(offset);
        }
        SEEK_SET
    } else {
        if offset.wrapping_neg() > file_size && !character {
            offset = file_size.wrapping_neg();
        }
        if size == -1 || size > offset.wrapping_neg() {
            size = offset.wrapping_neg();
        }
        SEEK_END
    };
    if size <= 0 {
        return 1;
    }
    if offset != 0 && retired::fs_stream_seek(file, offset, whence) != 0 {
        return 1;
    }
    garray::reovim_ga_grow(
        ptr::addr_of_mut!((*blob).array),
        size as i32,
    );
    (*blob).array.len = size as i32;
    if control::fread(
        (*blob).array.data.cast(),
        1,
        (*blob).array.len as usize,
        file,
    ) < (*blob).array.len as usize
    {
        blob_free(blob);
        (*result).data.pointer = ptr::null_mut();
        return 0;
    }
    1
});
filesystem!(reovim_fs_read_file_or_blob,(h,args:*mut Value,result:*mut Value,always_blob:bool)->(),{
    let mut binary = false;
    let mut blob = always_blob;
    let mut buffer = FS_READ_BUF.with(|cell| core::mem::take(&mut *cell.borrow_mut()));
    if buffer.len() < FS_IO_CHUNK_SIZE {
        buffer.resize(FS_IO_CHUNK_SIZE, 0);
    }
    let mut previous: *mut u8 = ptr::null_mut();
    let mut previous_len = 0isize;
    let mut previous_size = 0isize;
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
            if std::ffi::CStr::from_ptr(first.cast()).to_bytes() == b"b" {
                binary = true;
            } else if std::ffi::CStr::from_ptr(control::reovim_value_get_string(args.add(1)).cast()).to_bytes() == b"B" {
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
    if crate::filesystem::reovim_os_isdir(name) {
        (crate::value::typval_retired::reovim_value_string_error)(DIRECTORY_ERROR, name);
        FS_READ_BUF.with(|cell| {
            *cell.borrow_mut() = buffer;
        });
        return;
    }
    let file = if *name == 0 {
        ptr::null_mut()
    } else {
        crate::filesystem::reovim_os_fopen(name, c"rb".as_ptr().cast())
    };
    if file.is_null() {
        (crate::value::typval_retired::reovim_value_string_error)(
            OPEN_ERROR,
            if *name == 0 {
                crate::value::typval_retired::reovim_value_translate(c"<empty>".as_ptr().cast())
            } else {
                name
            },
        );
        FS_READ_BUF.with(|cell| {
            *cell.borrow_mut() = buffer;
        });
        return;
    }
    if blob {
        if reovim_fs_read_blob(file, result, offset, size) == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(READ_ERROR, name);
        }
        control::fclose(file);
        FS_READ_BUF.with(|cell| {
            *cell.borrow_mut() = buffer;
        });
        return;
    }
    let list = (*result).data.list;
    while maxline < 0 || i64::from((*list).len) < maxline {
        let mut readlen = control::fread(buffer.as_mut_ptr().cast(), 1, FS_IO_CHUNK_SIZE, file) as isize;
        let mut cursor = 0isize;
        let mut start = 0isize;
        while cursor < readlen || (readlen <= 0 && (previous_len > 0 || binary)) {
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
                let mut len = cursor - start;
                if readlen > 0 && !binary {
                    while len > 0 && buffer[(start + len - 1) as usize] == b'\r' {
                        len -= 1;
                    }
                    if len == 0 {
                        while previous_len > 0 && *previous.offset(previous_len - 1) == b'\r' {
                            previous_len -= 1;
                        }
                    }
                }
                let text;
                if previous_len == 0 {
                    text = crate::allocation::xmalloc(len as usize + 1).cast::<u8>();
                    ptr::copy_nonoverlapping(buffer.as_ptr().offset(start), text, len as usize);
                    *text.offset(len) = 0;
                } else {
                    text = reovim_base::array_host::realloc(previous.cast(), (previous_len + len + 1) as usize)
                        .cast::<u8>();
                    ptr::copy_nonoverlapping(
                        buffer.as_ptr().offset(start),
                        text.offset(previous_len),
                        len as usize,
                    );
                    *text.offset(previous_len + len) = 0;
                    previous = ptr::null_mut();
                    previous_len = 0;
                    previous_size = 0;
                }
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
                } else if previous_len >= 1 {
                    *previous.offset(previous_len - 1)
                } else {
                    0
                };
                let back2 = if cursor >= 2 {
                    buffer[(cursor - 2) as usize]
                } else if cursor == 1 && previous_len >= 1 {
                    *previous.offset(previous_len - 1)
                } else if previous_len >= 2 {
                    *previous.offset(previous_len - 2)
                } else {
                    0
                };
                if back2 == 0xef && back1 == 0xbb {
                    let mut dest = cursor - 2;
                    if start == dest {
                        start = cursor + 1;
                    } else {
                        let adjust = if dest < 0 { -dest } else { 0 };
                        dest = dest.max(0);
                        if readlen > cursor + 1 {
                            buffer.copy_within((cursor + 1) as usize..readlen as usize, dest as usize);
                        }
                        readlen -= 3 - adjust;
                        previous_len -= adjust;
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
            let fragment = cursor - start;
            if fragment + previous_len >= previous_size {
                previous_size = if previous_size == 0 {
                    fragment
                } else {
                    ((previous_size * 3) / 2).max(fragment * 2 + previous_len)
                };
                previous = reovim_base::array_host::realloc(previous.cast(), previous_size as usize).cast();
            }
            ptr::copy_nonoverlapping(
                buffer.as_ptr().offset(start),
                previous.offset(previous_len),
                fragment as usize,
            );
            previous_len += fragment;
        }
    }
    crate::allocation::xfree(previous.cast());
    control::fclose(file);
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
    let mut saved = core::mem::MaybeUninit::<Value>::uninit();
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_prepare_vimvar(VALUE_INDEX, saved.as_mut_ptr());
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
    let mut output = core::mem::MaybeUninit::<Value>::uninit();
    let mut number = 0;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr_tv(expr,
        false,
        args.as_mut_ptr(),
        1,
        output.as_mut_ptr(),
    ) != 0
    {
        let mut error = false;
        number = reovim_tv_get_number_chk(output.as_ptr(), &mut error);
        if error {
            number = -1;
        }
        crate::value::typval_retired::entry_tv_clear(output.as_mut_ptr());
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VALUE_INDEX, ptr::null(), 0);
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_restore_vimvar(VALUE_INDEX, saved.as_ptr());
    number
});
unsafe extern "C-unwind" fn directory_check(context: *mut c_void, name: *const u8) -> i32 {
    // SAFETY: `context` is the filter expression `Value` pointer and `name` is a NUL-terminated entry name.
    unsafe { reovim_fs_readdir_checkitem(context, name) as i32 }
}
filesystem!(reovim_fs_readdir,(h,args:*mut Value,result:*mut Value)->(),{
    list_alloc_ret(result, -1);
    let path = control::reovim_value_get_string(args);
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    let status = crate::fileio::retired::c_readdir_core(
        array.as_mut_ptr(),
        path,
        args.add(1).cast(),
        Some(directory_check),
    );
    let array = array.as_mut_ptr();
    if status == 1 && (*array).len > 0 {
        for index in 0..(*array).len as usize {
            list_append_string((*result).data.list,
                *(*array).data.cast::<*const u8>().add(index),
                -1,
            );
        }
    }
    garray::reovim_ga_clear_strings(array);
});
#[repr(C, align(16))]
struct ExpandStorage([core::mem::MaybeUninit<u8>; 1024]);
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
    let mut storage = ExpandStorage([core::mem::MaybeUninit::uninit(); 1024]);
    let expansion = ptr::addr_of_mut!(storage).cast();
    retired::fs_expand_init(expansion);
    if retired::fs_wild_ignorecase() {
        options += 0x100;
    }
    let pattern = control::reovim_value_get_string(args).cast_mut();
    if (*result).kind == STRING {
        (*result).data.string = crate::upcalls_features::reovim_upcall_feat_cmp_expand_one(expansion, pattern, ptr::null_mut(), options, 6);
    } else {
        crate::upcalls_features::reovim_upcall_feat_cmp_expand_one(expansion, pattern, ptr::null_mut(), options, 8);
        let count = retired::fs_expand_count(expansion);
        list_alloc_ret(result, count as isize);
        for index in 0..count as usize {
            list_append_string((*result).data.list,
                *retired::fs_expand_files(expansion).add(index),
                -1,
            );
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
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    garray::reovim_ga_init(
        array.as_mut_ptr(),
        core::mem::size_of::<*mut u8>() as i32,
        10,
    );
    let array = array.as_mut_ptr();
    crate::upcalls_l4_eval::reovim_upcall_l4e_globpath(
        control::reovim_value_get_string(args).cast_mut(),
        file.cast_mut(),
        array,
        flags,
        false,
    );
    if (*result).kind == STRING {
        (*result).data.string =
            garray::reovim_ga_concat_strings(array, c"\n".as_ptr().cast());
    } else {
        list_alloc_ret(result, (*array).len as isize);
        for index in 0..(*array).len as usize {
            list_append_string((*result).data.list,
                *(*array).data.cast::<*const u8>().add(index),
                -1,
            );
        }
    }
    garray::reovim_ga_clear_strings(array);
});
filesystem!(reovim_fs_glob2regpat,(h,args:*mut Value,result:*mut Value)->(),{
    let pattern = control::reovim_value_string_checked(args);
    (*result).kind = STRING;
    (*result).data.string = if pattern.is_null() {
        ptr::null_mut()
    } else {
        retired::file_pat_to_reg_pat(pattern, ptr::null(), ptr::null_mut(), 0)
    };
});

unsafe fn duplicate_length(_h: Fs, text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let copy = crate::allocation::xmalloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, length);
        *copy.add(length) = 0;
        copy
    }
}
unsafe fn previous_character(_h: Fs, base: *const u8, text: *mut u8) -> *mut u8 {
    unsafe { text.sub(crate::value::mbyte::reovim_utf_head_off(base, text.sub(1)) as usize + 1) }
}
filesystem!(reovim_fs_modify_fname,(h,source:*mut u8,tilde_file:bool,used:*mut usize,filename:*mut *mut u8,buffer:*mut *mut u8,length:*mut usize)->i32,{
    let mut valid = 0;
    let mut full = false;
    let mut home = false;
    let directory = crate::allocation::xmalloc(MAX_PATH).cast::<u8>();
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
                *filename = retired::expand_env_save(name);
                crate::allocation::xfree((*buffer).cast());
                *buffer = *filename;
                if (*filename).is_null() {
                    crate::allocation::xfree(directory.cast());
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
                    crate::allocation::xfree(directory.cast());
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
                    retired::expand_env_save(*filename)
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
                        let saved = duplicate(h, directory);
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
                        let saved = duplicate(h, directory);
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
            while tail > start && crate::paths::after_pathsep(start, tail) {
                tail = previous_character(h, *filename, tail);
            }
            *length = tail.offset_from(*filename) as usize;
            if *length == 0 {
                crate::allocation::xfree((*buffer).cast());
                let saved = duplicate(h, c".".as_ptr().cast());
                *buffer = saved;
                *filename = saved;
                tail = saved;
                *length = 1;
            } else {
                while tail > start && !crate::paths::after_pathsep(start, tail) {
                    tail = previous_character(h, *filename, tail);
                }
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
            let pattern = duplicate_length(h, sub.pattern.as_ptr(), sub.pattern.len());
            let replacement = duplicate_length(h, sub.replacement.as_ptr(), sub.replacement.len());
            let input = duplicate_length(h, *filename, *length);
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
        crate::allocation::xfree(directory.cast());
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
        duplicate_length(h, filename, length)
    };
    crate::allocation::xfree(allocation.cast());
});

unsafe fn concatenate(_h: Fs, first: *const u8, second: *const u8) -> *mut u8 {
    unsafe {
        let a = garray::string_len(first);
        let b = garray::string_len(second);
        let output = crate::allocation::xmalloc(a + b + 1).cast::<u8>();
        ptr::copy_nonoverlapping(first, output, a);
        ptr::copy_nonoverlapping(second, output.add(a), b + 1);
        output
    }
}
filesystem!(reovim_fs_resolve,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    let name = control::reovim_value_get_string(args);
    if RESOLVE_MODE == 0 {
        let mut resolved = retired::fs_shortcut(name);
        if resolved.is_null() && retired::fs_reparse(name) {
            resolved = crate::filesystem::operations::reovim_os_realpath(name, ptr::null_mut(), MAX_PATH + 1);
        }
        (*result).data.string = if resolved.is_null() {
            duplicate(h, name)
        } else {
            resolved
        };
    } else if RESOLVE_MODE == 2 {
        let resolved = crate::filesystem::operations::reovim_os_realpath(name, ptr::null_mut(), MAX_PATH + 1);
        (*result).data.string = if resolved.is_null() {
            duplicate(h, name)
        } else {
            resolved
        };
    } else {
        let mut path = duplicate(h, name);
        let path_bytes = core::ffi::CStr::from_ptr(path.cast()).to_bytes();
        let relative = has_relative_dot_prefix(path_bytes, |b| crate::paths::is_pathsep(i32::from(b)));
        let length = garray::string_len(path);
        let trailing = length > 1 && crate::paths::after_pathsep(path, path.add(length));
        if trailing {
            *path.add(length - 1) = 0;
        }
        let mut remaining: *mut u8 = ptr::null_mut();
        let mut component = crate::paths::native::next_component(path).cast_mut();
        if *component != 0 {
            remaining = duplicate(h, component.sub(1));
            *component.sub(1) = 0;
        }
        let buffer = crate::allocation::xmalloc(MAX_PATH + 1).cast::<u8>();
        *buffer.add(MAX_PATH) = 0;
        let mut limit = 100;
        loop {
            loop {
                let length = h.read_link(path, buffer, MAX_PATH);
                if length <= 0 {
                    break;
                }
                *buffer.offset(length) = 0;
                if limit == 0 {
                    crate::allocation::xfree(path.cast());
                    crate::allocation::xfree(remaining.cast());
                    (crate::value::typval_retired::reovim_value_message)(c"E655: Too many symbolic links (cycle?)".as_ptr().cast());
                    (*result).data.string = ptr::null_mut();
                    crate::allocation::xfree(buffer.cast());
                    return;
                }
                limit -= 1;
                if remaining.is_null() && trailing {
                    crate::paths::add_pathsep(buffer);
                }
                component = crate::paths::native::next_component(if crate::paths::is_pathsep(i32::from(*buffer)) {
                    buffer.add(1)
                } else {
                    buffer
                })
                .cast_mut();
                if *component != 0 {
                    let saved = remaining;
                    remaining = if remaining.is_null() {
                        duplicate(h, component.sub(1))
                    } else {
                        concatenate(h, component.sub(1), remaining)
                    };
                    crate::allocation::xfree(saved.cast());
                    *component.sub(1) = 0;
                }
                component = crate::paths::path_tail(path);
                if component > path && *component == 0 {
                    *component.sub(1) = 0;
                    component = crate::paths::path_tail(path);
                }
                if component > path && !crate::paths::native::is_absolute(buffer) {
                    let old_length = garray::string_len(path);
                    let buffer_length = garray::string_len(buffer);
                    path = reovim_base::array_host::realloc(path.cast(), old_length + buffer_length + 1).cast();
                    ptr::copy_nonoverlapping(buffer, crate::paths::path_tail(path), buffer_length + 1);
                } else {
                    crate::allocation::xfree(path.cast());
                    path = duplicate(h, buffer);
                }
            }
            if remaining.is_null() {
                break;
            }
            component = crate::paths::native::next_component(remaining.add(1)).cast_mut();
            let length = component.offset_from(remaining) - isize::from(*component != 0);
            let path_length = garray::string_len(path);
            let copy = crate::allocation::xmalloc(path_length + length as usize + 1).cast::<u8>();
            ptr::copy_nonoverlapping(path, copy, path_length + 1);
            ptr::copy_nonoverlapping(remaining, copy.add(path_length), length as usize);
            *copy.add(path_length + length as usize) = 0;
            crate::allocation::xfree(path.cast());
            path = copy;
            if *component != 0 {
                ptr::copy(
                    component.sub(1),
                    remaining,
                    garray::string_len(component.sub(1)) + 1,
                );
            } else {
                crate::allocation::xfree(remaining.cast());
                remaining = ptr::null_mut();
            }
        }
        if !crate::paths::is_pathsep(i32::from(*path)) {
            let final_bytes = core::ffi::CStr::from_ptr(path.cast()).to_bytes();
            if relative
                && needs_leading_dot_slash(final_bytes, |b| crate::paths::is_pathsep(i32::from(b)))
            {
                let copy = concatenate(h, c"./".as_ptr().cast(), path);
                crate::allocation::xfree(path.cast());
                path = copy;
            } else if !relative {
                component = path;
                while *component == b'.' && crate::paths::is_pathsep(i32::from(*component.add(1))) {
                    component = component.add(2);
                }
                if component > path {
                    ptr::copy(path.add(2), path, garray::string_len(path.add(2)) + 1);
                }
            }
        }
        if !trailing {
            component = path.add(garray::string_len(path));
            if crate::paths::after_pathsep(path, component) {
                *crate::paths::path_tail_with_sep(path) = 0;
            }
        }
        (*result).data.string = path;
        crate::allocation::xfree(buffer.cast());
    }
    retired::simplify_filename((*result).data.string);
});
filesystem!(reovim_fs_simplify,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.string = duplicate(h, control::reovim_value_get_string(args));
    retired::simplify_filename((*result).data.string);
    (*result).kind = STRING;
});
filesystem!(reovim_fs_tempname,(h,_args:*mut Value,result:*mut Value)->(),{
    (*result).kind = STRING;
    (*result).data.string = retired::vim_tempname();
});
filesystem!(reovim_fs_isabsolutepath,(h,args:*mut Value,result:*mut Value)->(),{
    (*result).data.number = i64::from(crate::paths::native::is_absolute(control::reovim_value_get_string(args)));
});
filesystem!(reovim_fs_browse,(_h,_args:*mut Value,result:*mut Value)->(),{
    (*result).data.string = ptr::null_mut();
    (*result).kind = STRING;
});
filesystem!(reovim_fs_browsedir,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_fs_browse(args, result);
});

impl Fs {
    #[inline]
    unsafe fn window_directory(&self) -> *const u8 {
        // SAFETY: `curwin` is a valid window pointer and `WIN_LOCALDIR` is the offset of `w_localdir`.
        unsafe {
            *(*crate::value::window::host::current_win())
                .cast::<u8>()
                .add(crate::value::window::WIN_LOCALDIR)
                .cast::<*const u8>()
        }
    }
    #[inline]
    unsafe fn tab_directory(&self) -> *const u8 {
        // SAFETY: `curtab` is a valid tabpage pointer and `TAB_LOCALDIR` is the offset of `tp_localdir`.
        unsafe {
            *(*crate::value::window::host::current_tab())
                .cast::<u8>()
                .add(crate::value::window::TAB_LOCALDIR)
                .cast::<*const u8>()
        }
    }
    #[inline]
    unsafe fn stat(&self, path: *const u8, out: *mut FileData) -> bool {
        // SAFETY: `path` is a NUL-terminated path and `out` is writable `FileData` storage.
        unsafe {
            let mut st = core::mem::MaybeUninit::<crate::filesystem::Stat>::uninit();
            if !crate::filesystem::reovim_os_fileinfo(path, st.as_mut_ptr()) {
                return false;
            }
            let st = st.assume_init();
            out.write(FileData {
                mode: st.mode,
                size: st.size,
                time: st.modified_time().0,
            });
            true
        }
    }
    #[inline]
    unsafe fn current_tab(&self) -> *mut c_void {
        // SAFETY: `curtab` global pointer is initialized while editor builtins run.
        unsafe { *crate::value::window::host::current_tab() }
    }
    #[inline]
    unsafe fn current_window(&self) -> *mut c_void {
        // SAFETY: `curwin` global pointer is initialized while editor builtins run.
        unsafe { *crate::value::window::host::current_win() }
    }
    #[inline]
    unsafe fn window_local(&self, window: *mut c_void) -> *const u8 {
        // SAFETY: `window` is a valid window pointer and `WIN_LOCALDIR` is the offset of `w_localdir`.
        unsafe {
            *window
                .cast::<u8>()
                .add(crate::value::window::WIN_LOCALDIR)
                .cast::<*const u8>()
        }
    }
    #[inline]
    unsafe fn tab_local(&self, tab: *mut c_void) -> *const u8 {
        // SAFETY: `tab` is a valid tabpage pointer and `TAB_LOCALDIR` is the offset of `tp_localdir`.
        unsafe {
            *tab.cast::<u8>()
                .add(crate::value::window::TAB_LOCALDIR)
                .cast::<*const u8>()
        }
    }
    #[inline]
    unsafe fn suffixes(&self) -> *const u8 {
        // SAFETY: `curbuf` is a valid buffer pointer and `CLEANUP_B_P_SUA` is the offset of `b_p_sua`.
        unsafe {
            *(*crate::value::window::host::current_buf())
                .cast::<u8>()
                .add(crate::value::window::CLEANUP_B_P_SUA)
                .cast::<*const u8>()
        }
    }
    #[inline]
    unsafe fn fsync_option(&self) -> bool {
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
    unsafe fn read_link(&self, path: *const u8, buf: *mut u8, cap: usize) -> isize {
        #[cfg(unix)]
        // SAFETY: `path` is a NUL-terminated path and `buf` is writable for `cap` bytes.
        unsafe {
            control::readlink(path, buf, cap)
        }
        #[cfg(not(unix))]
        {
            let _ = (path, buf, cap);
            -1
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
}
