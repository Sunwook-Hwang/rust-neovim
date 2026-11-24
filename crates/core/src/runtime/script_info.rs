//! Vimscript script listings and script-local variable/function inspection.
use super::{reovim_value_host, script_items, scripts};
use crate::{
    allocation::xfree,
    command::{
        editing::{EditingHost, reovim_do_exedit},
        ranges::Exarg,
    },
    input::os::line_breakcheck,
    message::{self, Host as MessageHost},
    options::{field, load},
    regex::{
        Match, RegexHost,
        boundaries::{BoundaryHost, reovim_regex_exec, reovim_regex_free_program},
        reovim_vim_regcomp,
    },
    value::{
        self, Dict, List, Value,
        control::{ControlHost, reovim_value_check_optional_dict},
        expression::evaluator::{
            EvaluatorHost, parser::ScriptContext, reovim_get_copyID, userfunc::direct::func_tbl_get,
        },
    },
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub(super) struct Info {
    pub(super) variables: usize,
    pub(super) dict: usize,
    pub(super) file: *mut u8,
    pub(super) file_size: usize,
    pub(super) io: *mut u8,
    pub(super) io_size: usize,
    pub(super) expand: unsafe extern "C" fn(*const u8),
    pub(super) error: unsafe extern "C-unwind" fn(*const u8),
}
unsafe extern "C" {
    static reovim_value_control_host: ControlHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_editing_host: EditingHost;
    static reovim_message_core_host: MessageHost;
    static reovim_regex_host: RegexHost;
    static reovim_regex_boundary_host: BoundaryHost;
    static hash_removed: u8;
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_scriptnames(e: *mut Exarg) {
    unsafe {
        let h = super::retired::script_info_host();
        if (*e).addr_count > 0 || *(*e).arg != 0 {
            if (*e).addr_count > 0 {
                let id = (*e).line2;
                if !(1..=script_items.len).contains(&id) {
                    (h.error)(ptr::null());
                    return;
                }
                (*e).arg = scripts::name(id);
            } else {
                (h.expand)((*e).arg);
                (*e).arg = h.file;
            }
            reovim_do_exedit(e, ptr::null_mut(), &raw const reovim_editing_host);
            return;
        }
        let messages = &raw const reovim_message_core_host;
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), messages);
        let mut id = 1;
        while id <= script_items.len
            && !*(&raw mut crate::startup::globals_retired::got_int).cast::<bool>()
        {
            let filename = scripts::name(id);
            if !filename.is_null() {
                crate::environment::reovim_home_replace(false, filename, h.file, h.file_size, true);
                message::format_to_buf(
                    h.io,
                    h.io_size,
                    c"%3d: %s".as_ptr().cast(),
                    &[
                        message::FormatArg::Signed(id as i64),
                        message::FormatArg::Str(h.file),
                    ],
                );
                if !message::reovim_message_filtered(h.io, messages) {
                    if *(&raw mut crate::startup::globals_retired::msg_col).cast::<i32>() > 0 {
                        message::reovim_msg_putchar(10, messages);
                    }
                    message::reovim_msg_outtrans(h.io, 0, false, messages);
                    line_breakcheck();
                }
            }
            id += 1;
        }
    }
}

unsafe extern "C" fn reovim_get_script_local_funcs(id: i32) -> *mut List {
    unsafe {
        let table = func_tbl_get();
        let v = &raw const reovim_value_host;
        let mut left = (*table).used;
        let mut item = (*table).array;
        let list = value::reovim_tv_list_alloc(v, left as isize);
        while left > 0 {
            let key = (*item).key;
            if !key.is_null() && !ptr::eq(key, &raw const hash_removed) {
                left -= 1;
                let layout = super::retired::stack_fields();
                let f = key.sub(layout.name).cast_mut().cast::<c_void>();
                if load::<ScriptContext>(f, layout.function_context).id == id {
                    let expanded = load::<*const u8>(f, layout.expanded);
                    value::reovim_tv_list_append_string(
                        v,
                        list,
                        if expanded.is_null() { key } else { expanded },
                        -1,
                    );
                }
            }
            item = item.add(1);
        }
        list
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_f_getscriptinfo(args: *const Value, ret: *mut Value) {
    unsafe {
        let v = &raw const reovim_value_host;
        let h = super::retired::script_info_host();
        let list = value::reovim_tv_list_alloc_ret(v, ret, script_items.len as isize);
        if reovim_value_check_optional_dict(&raw const reovim_value_control_host, args, 0) == 0 {
            return;
        }
        let mut id = -1i64;
        let mut pat = ptr::null_mut();
        let mut matches: Match = core::mem::zeroed();
        matches.ic = *(&raw mut crate::startup::globals_retired::p_ic).cast::<i32>() != 0;
        if (*args).kind == 5 {
            let dict = (*args).data.dict;
            let sid = value::reovim_tv_dict_find(v, dict, c"sid".as_ptr().cast(), 3);
            let mut buffer = [0u8; 65];
            if sid.is_null() {
                pat = value::reovim_tv_dict_get_string(
                    v,
                    dict,
                    c"name".as_ptr().cast(),
                    true,
                    buffer.as_mut_ptr(),
                );
                if !pat.is_null() {
                    matches.prog = reovim_vim_regcomp(pat, 3, &raw const reovim_regex_host);
                }
            } else {
                let mut error = false;
                let val = &raw const (*sid).value;
                id = value::reovim_tv_get_number_chk(v, val, &mut error);
                if error {
                    return;
                }
                if id <= 0 {
                    (h.error)(value::reovim_tv_get_string_buf_chk(
                        v,
                        val,
                        buffer.as_mut_ptr(),
                    ));
                    return;
                }
            }
        }
        let filter = !matches.prog.is_null();
        let mut i = id.max(1);
        while i <= i64::from(script_items.len) && (id <= 0 || i == id) {
            let n = i as i32;
            i += 1;
            let path = scripts::name(n);
            if path.is_null()
                || (filter
                    && !reovim_regex_exec(
                        &mut matches,
                        path,
                        0,
                        &raw const reovim_regex_boundary_host,
                    ))
            {
                continue;
            }
            let d = value::reovim_tv_dict_alloc(v);
            value::reovim_tv_list_append_dict(v, list, d);
            value::reovim_tv_dict_add_str_len(v, d, c"name".as_ptr().cast(), 4, path, -1);
            value::reovim_tv_dict_add_nr(v, d, c"sid".as_ptr().cast(), 3, n.into());
            value::reovim_tv_dict_add_nr(v, d, c"version".as_ptr().cast(), 7, 1);
            value::reovim_tv_dict_add_bool(v, d, c"autoload".as_ptr().cast(), 8, 0);
            if id > 0 {
                let vars = load::<*mut c_void>(scripts::script(n), h.variables);
                let copied = value::reovim_tv_dict_copy(
                    v,
                    ptr::null(),
                    field::<Dict>(vars, h.dict),
                    true,
                    reovim_get_copyID(&raw const reovim_evaluator_host),
                );
                value::reovim_tv_dict_add_dict(v, d, c"variables".as_ptr().cast(), 9, copied);
                value::reovim_tv_dict_add_list(
                    v,
                    d,
                    c"functions".as_ptr().cast(),
                    9,
                    reovim_get_script_local_funcs(n),
                );
            }
        }
        reovim_regex_free_program(matches.prog, &raw const reovim_regex_boundary_host);
        xfree(pat.cast());
    }
}
