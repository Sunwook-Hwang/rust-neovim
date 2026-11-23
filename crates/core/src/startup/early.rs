//! Process, option and argument-list initialization.
use crate::garray::GArray;
use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn os_hint_priority();
    fn estack_init();
    fn cmdline_init();
    fn eval_init();
    fn os_realtime() -> i64;
    fn set_vim_var_nr(index: c_int, value: i64);
    fn init_normal_cmds();
    fn runtime_init();
    fn highlight_init();
    fn init_locale();
    fn set_init_tablocal();
    fn win_alloc_first();
    fn alist_init(list: *mut c_void);
    fn init_homedir();
    fn set_init_1(clean: bool);
    fn log_init();
    fn set_lang_var();
    fn qf_init_stack();
    fn os_getenv(key: *const u8) -> *mut u8;
    fn xfree(address: *mut c_void);
    fn xstrlcpy(dest: *mut c_char, src: *const c_char, size: usize) -> usize;
    fn os_unsetenv(key: *const u8) -> i32;
    fn os_exepath(dest: *mut c_char, size: *mut usize) -> c_int;
    fn path_guess_exepath(name: *const c_char, dest: *mut c_char, size: usize);
    fn set_vim_var_string(index: c_int, value: *const u8, len: isize);
    fn path_tail(path: *const u8) -> *mut u8;
    fn alist_name(entry: *mut u8) -> *mut c_char;
    fn tv_list_alloc(count: isize) -> *mut c_void;
    fn vim_FullName(name: *const c_char, dest: *mut c_char, size: usize, force: bool) -> c_int;
    fn tv_list_append_string(list: *mut c_void, text: *const u8, length: isize);
    fn set_vim_var_list(index: c_int, list: *mut c_void);
}

#[repr(C)]
struct Early {
    starttime: c_int,
    args: *mut c_void,
    args_id: *mut c_int,
    path: extern "C" fn(*const c_char),
    windows_version: Option<extern "C" fn()>,
    timing: extern "C" fn(*const c_char),
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_early_init(clean: bool, argv0: *const c_char, host: *const Early) {
    unsafe {
        let h = &*host;
        os_hint_priority();
        estack_init();
        cmdline_init();
        eval_init();
        set_vim_var_nr(h.starttime, os_realtime());
        (h.path)(if argv0.is_null() {
            c"nvim".as_ptr()
        } else {
            argv0
        });
        init_normal_cmds();
        runtime_init();
        highlight_init();
        if let Some(version) = h.windows_version {
            version();
        }
        (h.timing)(c"early init".as_ptr());
        init_locale();
        set_init_tablocal();
        win_alloc_first();
        (h.timing)(c"init first window".as_ptr());
        alist_init(h.args);
        *h.args_id = 0;
        init_homedir();
        set_init_1(clean);
        log_init();
        (h.timing)(c"inits 1".as_ptr());
        set_lang_var();
        qf_init_stack();
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_path(
    exename: *const c_char,
    path: *mut c_char,
    capacity: usize,
    progpath: c_int,
    progname: c_int,
    append: Option<unsafe extern "C" fn(*const c_char) -> bool>,
) {
    unsafe {
        let key = c"REOVIM_PORTABLE_LAUNCHER";
        let launcher = os_getenv(key.as_ptr().cast());
        let mut len = capacity;
        if !launcher.is_null() && *launcher != 0 {
            xstrlcpy(path, launcher.cast(), capacity);
            os_unsetenv(key.as_ptr().cast());
        } else if os_exepath(path, &mut len) != 0 {
            path_guess_exepath(exename, path, capacity);
        }
        xfree(launcher.cast());
        set_vim_var_string(progpath, path.cast(), -1);
        set_vim_var_string(progname, path_tail(exename.cast()), -1);
        if let Some(append) = append {
            append(path);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_fname(args: *const GArray) -> *mut c_char {
    unsafe { alist_name((*args).data) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_set_argf_var(
    args: *const GArray,
    stride: usize,
    namebuf: *mut c_char,
    size: usize,
    index: c_int,
    lock: unsafe extern "C" fn(*mut c_void, c_int),
) {
    unsafe {
        let list = tv_list_alloc(-3);
        let mut i = 0;
        while i < (*args).len {
            let name = alist_name((*args).data.add(i as usize * stride));
            if !name.is_null() {
                vim_FullName(name, namebuf, size, false);
                tv_list_append_string(list, namebuf.cast(), -1);
            }
            i += 1;
        }
        lock(list, 2);
        set_vim_var_list(index, list);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_params(
    params: *mut super::params::StartupParams,
    argc: c_int,
    argv: *mut *mut c_char,
) {
    unsafe {
        params.write_bytes(0, 1);
        (*params).argc = argc;
        (*params).argv = argv;
        (*params).use_debug_break_level = -1;
        (*params).window_count = -1;
        (*params).lua_arg0 = -1;
    }
}
