//! Feature query dispatch owns lookup and provider state preservation in Rust.
#[allow(unused_imports)]
use self::features_funcs_retired::*;
use super::*;
const PROVIDER: *const provider::ProviderHost = &raw const reovim_provider_host;
const NAMES: *const *const u8 = (&raw const reovim_feature_names).cast();
const COUNT: usize = FEATURE_COUNT;
const UNIX: bool = cfg!(unix);
const STARTING: *const i32 = (&raw const starting).cast();
const STDIN_TTY: *const bool = (&raw const stdin_isatty).cast();
const STDOUT_TTY: *const bool = (&raw const stdout_isatty).cast();
const WINDOW: *const *mut c_void = (&raw const curwin).cast();
const SHELL_ERROR: i32 = 6;
const WSL_CACHE: *mut i32 = &raw mut reovim_feature_wsl_cache;
unsafe fn equal(p: *const u8, name: &core::ffi::CStr) -> bool {
    unsafe { features_funcs_retired::reovim_feature_compare(p, name.as_ptr().cast()) == 0 }
}
/// # Safety
/// The cache and Lua service are live native main-thread state.
pub unsafe extern "C" fn reovim_has_wsl() -> bool {
    unsafe {
        if *WSL_CACHE == -1 {
            *WSL_CACHE = i32::from(features_funcs_retired::reovim_feature_wsl_probe());
        }
        *WSL_CACHE == 1
    }
}
/// # Safety
/// Native feature data, values and provider services follow the has() builtin contract.
pub unsafe extern "C" fn reovim_f_has(args: *mut Value, ret: *mut Value) {
    unsafe {
        let _e = &*vars::retired::reovim_evaluator_host.expression();
        let v = &crate::value::typval_retired::reovim_value_host;
        let mut buf = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(v, args, buf.as_mut_ptr());
        let name = if p.is_null() { v.empty() } else { p };
        let mut known = true;
        let mut found = false;
        if features_funcs_retired::reovim_feature_prefix(name, c"patch".as_ptr().cast(), 5) == 0 {
            if *name.add(5) == b'-'
                && garray::string_len(name) >= 11
                && (b'1'..=b'9').contains(&*name.add(6))
            {
                let mut end = ptr::null_mut();
                let major =
                    features_funcs_retired::reovim_feature_unsigned(name.add(6), &mut end) as i32;
                if *end == b'.'
                    && (*end.add(1)).is_ascii_digit()
                    && *end.add(2) == b'.'
                    && (*end.add(3)).is_ascii_digit()
                {
                    let minor = funcs_retired::native::atoi(end.add(1));
                    found = funcs_retired::native::has_vim_patch(
                        funcs_retired::native::atoi(end.add(3)),
                        major.wrapping_mul(100).wrapping_add(minor),
                    );
                }
            } else if (*name.add(5)).is_ascii_digit() {
                found = funcs_retired::native::has_vim_patch(
                    funcs_retired::native::atoi(name.add(5)),
                    0,
                );
            }
        } else if features_funcs_retired::reovim_feature_prefix(name, c"nvim-".as_ptr().cast(), 5)
            == 0
        {
            found = funcs_retired::native::has_nvim_version(name.add(5));
        } else if equal(name, c"vim_starting") {
            found = *STARTING != 0;
        } else if equal(name, c"ttyin") {
            found = *STDIN_TTY;
        } else if equal(name, c"ttyout") {
            found = *STDOUT_TTY;
        } else if equal(name, c"multi_byte_encoding") {
            found = true;
        } else if equal(name, c"gui_running") {
            found = funcs_retired::native::ui_gui_attached();
        } else if equal(name, c"syntax_items") {
            found = funcs_retired::native::syntax_present(*WINDOW);
        } else if equal(name, c"wsl") {
            found = reovim_has_wsl();
        } else {
            known = false;
        }
        if !known {
            for i in 0..COUNT {
                if features_funcs_retired::reovim_feature_compare(name, *NAMES.add(i)) == 0 {
                    known = true;
                    found = true;
                    break;
                }
            }
        }
        if !known {
            let shell = ptr::addr_of_mut!(
                (*vars::retired::reovim_evaluator_host.variable_slot(SHELL_ERROR)).value
            );
            // Native get_vim_var_nr reads the union during Lua bootstrap, before
            // all builtin variable type tags have been initialized.
            let saved = (*shell).data.number as i32;
            let feature =
                if equal(name, c"clipboard_working") || (UNIX && equal(name, c"unnamedplus")) {
                    c"clipboard".as_ptr().cast()
                } else if equal(name, c"pythonx") {
                    c"python3".as_ptr().cast()
                } else {
                    name
                };
            found = provider::reovim_provider_has(PROVIDER, feature, true);
            (*shell).data.number = i64::from(saved);
        }
        (*ret).data.number = i64::from(found);
    }
}

#[path = "features_funcs_retired.rs"]
pub(crate) mod features_funcs_retired;
