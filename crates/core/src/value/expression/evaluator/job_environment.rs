//! Child environment assembly shares Rust dictionary and process-environment logic.
use super::*;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    environment: *const environment::EnvironmentHost,
    ignored: *const *const u8,
    required: *const *const u8,
    truecolor: *const i32,
    microsoft: bool,
    server: unsafe extern "C" fn() -> *const u8,
    getenv: unsafe extern "C" fn(*const u8) -> *mut u8,
    uppercase: unsafe extern "C" fn(*const u8) -> *mut u8,
    string: unsafe extern "C" fn(*const Value) -> *const u8,
}
unsafe fn replace(
    v: *const ValueHost,
    dict: *mut Dict,
    key: *const u8,
    len: usize,
    text: *const u8,
) {
    unsafe {
        let item = crate::value::reovim_tv_dict_find(v, dict, key, len as isize);
        if !item.is_null() {
            crate::value::reovim_tv_dict_item_remove(v, dict, item);
        }
        crate::value::reovim_tv_dict_add_str_len(v, dict, key, len, text, -1);
    }
}
/// # Safety
/// Native environment strings and transferred OS allocations obey dictionary ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_environment(
    host: *const Host,
    custom: *const DictItem,
    clear: bool,
    pty: bool,
    address: bool,
    term: *const u8,
) -> *mut Dict {
    unsafe {
        let h = &*host;
        let v = (*(*h.evaluator).expression).value;
        let env = crate::value::reovim_tv_dict_alloc(v);
        if !clear {
            let mut temporary = Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            };
            environment::reovim_f_environ(h.environment, ptr::null_mut(), &mut temporary);
            crate::value::reovim_tv_dict_extend(
                v,
                env,
                temporary.data.dict,
                c"force".as_ptr().cast(),
            );
            crate::value::reovim_tv_dict_free(v, temporary.data.dict);
            if pty {
                let mut keys = h.ignored;
                while !(*keys).is_null() {
                    let item = crate::value::reovim_tv_dict_find(v, env, *keys, -1);
                    if !item.is_null() {
                        crate::value::reovim_tv_dict_item_remove(v, env, item);
                    }
                    keys = keys.add(1);
                }
                if *h.truecolor != 0 {
                    crate::value::reovim_tv_dict_add_str_len(
                        v,
                        env,
                        c"COLORTERM".as_ptr().cast(),
                        9,
                        c"truecolor".as_ptr().cast(),
                        -1,
                    );
                }
            }
        }
        if pty {
            replace(v, env, c"TERM".as_ptr().cast(), 4, term);
        }
        if address {
            let name = (h.server)();
            if *name != 0 {
                replace(v, env, c"NVIM".as_ptr().cast(), 4, name);
            }
        }
        if !custom.is_null() {
            if h.microsoft {
                crate::value::each_dict(&*v, (*custom).value.data.dict, |_, item| {
                    let key = (h.uppercase)(crate::value::dict_key(item));
                    let len = crate::garray::string_len(key);
                    let old = crate::value::reovim_tv_dict_find(v, env, key, len as isize);
                    if !old.is_null() {
                        crate::value::reovim_tv_dict_item_remove(v, env, old);
                    }
                    let text = (h.string)(ptr::addr_of!((*item).value));
                    crate::value::reovim_tv_dict_add_str_len(v, env, key, len, text, -1);
                    ((*v).free)(key.cast());
                    true
                });
            } else {
                crate::value::reovim_tv_dict_extend(
                    v,
                    env,
                    (*custom).value.data.dict,
                    c"force".as_ptr().cast(),
                );
            }
        }
        if pty {
            let mut keys = h.required;
            while !(*keys).is_null() {
                let key = *keys;
                let len = crate::garray::string_len(key);
                if crate::value::reovim_tv_dict_find(v, env, key, len as isize).is_null() {
                    let text = (h.getenv)(key);
                    if !text.is_null() {
                        crate::value::reovim_tv_dict_add_allocated_str(v, env, key, len, text);
                    }
                }
                keys = keys.add(1);
            }
        }
        env
    }
}

crate::foundations::layout!(
    reovim_final_layout_21,
    Host {
        evaluator,
        environment,
        ignored,
        required,
        truecolor,
        microsoft,
        server,
        getenv,
        uppercase,
        string
    }
);

#[path = "job_environment_funcs_retired.rs"]
pub(crate) mod job_environment_funcs_retired;
