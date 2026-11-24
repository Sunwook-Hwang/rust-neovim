//! Feature query dispatch owns lookup and provider state preservation in Rust.
use super::*;
#[repr(C)]
pub struct FeatureHost {
    evaluator: *const EvaluatorHost,
    provider: *const provider::ProviderHost,
    names: *const *const u8,
    count: usize,
    unix: bool,
    starting: *const i32,
    stdin_tty: *const bool,
    stdout_tty: *const bool,
    window: *const *mut c_void,
    shell_error: i32,
    compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    compare_prefix: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    unsigned: unsafe extern "C" fn(*const u8, *mut *mut u8) -> u64,
    integer: unsafe extern "C" fn(*const u8) -> i32,
    patch: unsafe extern "C" fn(i32, i32) -> bool,
    version: unsafe extern "C" fn(*const u8) -> bool,
    gui: unsafe extern "C" fn() -> bool,
    syntax: unsafe extern "C" fn(*mut c_void) -> bool,
    wsl_cache: *mut i32,
    wsl_probe: unsafe extern "C" fn() -> bool,
}
unsafe fn equal(h: &FeatureHost, p: *const u8, name: &core::ffi::CStr) -> bool {
    unsafe { (h.compare)(p, name.as_ptr().cast()) == 0 }
}
/// # Safety
/// The cache and Lua service are live native main-thread state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_has_wsl(host: *const FeatureHost) -> bool {
    unsafe {
        let h = &*host;
        if *h.wsl_cache == -1 {
            *h.wsl_cache = i32::from((h.wsl_probe)());
        }
        *h.wsl_cache == 1
    }
}
/// # Safety
/// Native feature data, values and provider services follow the has() builtin contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_f_has(host: *const FeatureHost, args: *mut Value, ret: *mut Value) {
    unsafe {
        let h = &*host;
        let e = &*(*h.evaluator).expression;
        let v = &*e.value;
        let mut buf = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(v, args, buf.as_mut_ptr());
        let name = if p.is_null() { v.empty } else { p };
        let mut known = true;
        let mut found = false;
        if (h.compare_prefix)(name, c"patch".as_ptr().cast(), 5) == 0 {
            if *name.add(5) == b'-'
                && garray::string_len(name) >= 11
                && (b'1'..=b'9').contains(&*name.add(6))
            {
                let mut end = ptr::null_mut();
                let major = (h.unsigned)(name.add(6), &mut end) as i32;
                if *end == b'.'
                    && (*end.add(1)).is_ascii_digit()
                    && *end.add(2) == b'.'
                    && (*end.add(3)).is_ascii_digit()
                {
                    let minor = (h.integer)(end.add(1));
                    found = (h.patch)(
                        (h.integer)(end.add(3)),
                        major.wrapping_mul(100).wrapping_add(minor),
                    );
                }
            } else if (*name.add(5)).is_ascii_digit() {
                found = (h.patch)((h.integer)(name.add(5)), 0);
            }
        } else if (h.compare_prefix)(name, c"nvim-".as_ptr().cast(), 5) == 0 {
            found = (h.version)(name.add(5));
        } else if equal(h, name, c"vim_starting") {
            found = *h.starting != 0;
        } else if equal(h, name, c"ttyin") {
            found = *h.stdin_tty;
        } else if equal(h, name, c"ttyout") {
            found = *h.stdout_tty;
        } else if equal(h, name, c"multi_byte_encoding") {
            found = true;
        } else if equal(h, name, c"gui_running") {
            found = (h.gui)();
        } else if equal(h, name, c"syntax_items") {
            found = (h.syntax)(*h.window);
        } else if equal(h, name, c"wsl") {
            found = reovim_has_wsl(host);
        } else {
            known = false;
        }
        if !known {
            for i in 0..h.count {
                if (h.compare)(name, *h.names.add(i)) == 0 {
                    known = true;
                    found = true;
                    break;
                }
            }
        }
        if !known {
            let shell = ptr::addr_of_mut!((*(*h.evaluator).variable_slot(h.shell_error)).value);
            // Native get_vim_var_nr reads the union during Lua bootstrap, before
            // all builtin variable type tags have been initialized.
            let saved = (*shell).data.number as i32;
            let feature = if equal(h, name, c"clipboard_working")
                || (h.unix && equal(h, name, c"unnamedplus"))
            {
                c"clipboard".as_ptr().cast()
            } else if equal(h, name, c"pythonx") {
                c"python3".as_ptr().cast()
            } else {
                name
            };
            found = provider::reovim_provider_has(h.provider, feature, true);
            (*shell).data.number = i64::from(saved);
        }
        (*ret).data.number = i64::from(found);
    }
}
crate::foundations::layout!(
    reovim_feature_layout,
    FeatureHost {
        evaluator,
        provider,
        names,
        count,
        unix,
        starting,
        stdin_tty,
        stdout_tty,
        window,
        shell_error,
        compare,
        compare_prefix,
        unsigned,
        integer,
        patch,
        version,
        gui,
        syntax,
        wsl_cache,
        wsl_probe
    }
);

#[path = "features_funcs_retired.rs"]
pub(crate) mod features_funcs_retired;
