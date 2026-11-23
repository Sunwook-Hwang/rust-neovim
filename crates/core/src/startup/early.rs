//! Process, option and argument-list initialization.
use crate::{
    allocation::xfree,
    completion::boundary::cmdline_init,
    environment::{
        access::{os_getenv, os_unsetenv},
        home::init_homedir,
        locale::{init_locale, set_lang_var},
    },
    filesystem::operations::os_exepath,
    garray::GArray,
    highlight::core::abi::direct::highlight_init,
    options::lifecycle::set_init_tablocal,
    os_time::os_realtime,
    paths::path_tail,
    runtime::{cache::runtime_init, estack_init},
    text::xstrlcpy,
    value::{
        expression::evaluator::{
            direct::{set_vim_var_list, set_vim_var_string},
            vars::set_vim_var_nr,
        },
        tv_list_alloc, tv_list_append_string,
        window::frame::direct::win_alloc_first,
    },
};
use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn os_hint_priority();
    fn eval_init();
    fn init_normal_cmds();
    fn alist_init(list: *mut c_void);
    fn set_init_1(clean: bool);
    fn log_init();
    fn qf_init_stack();
    fn path_guess_exepath(name: *const c_char, dest: *mut c_char, size: usize);
    fn alist_name(entry: *mut u8) -> *mut c_char;
    fn vim_FullName(name: *const c_char, dest: *mut c_char, size: usize, force: bool) -> c_int;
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
            xstrlcpy(path.cast(), launcher, capacity);
            os_unsetenv(key.as_ptr().cast());
        } else if os_exepath(path.cast(), &mut len) != 0 {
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
        lock(list.cast(), 2);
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
