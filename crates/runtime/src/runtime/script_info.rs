//! Vimscript script listings and script-local variable/function inspection.
use super::{script_items, scripts};
use crate::{
    allocation::xfree,
    message,
    options::{field, load},
    regex::{
        Match,
        boundaries::{reovim_regex_exec, reovim_regex_free_program},
        reovim_vim_regcomp,
    },
    upcalls_l4_eval::reovim_upcall_l4e_do_exedit as reovim_do_exedit,
    upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
    value::abi_types::Exarg,
    value::{
        self, Dict, List, Value, abi_types::ScriptContext,
        control::reovim_value_check_optional_dict,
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
    pub(super) expand: unsafe fn(*const u8),
    pub(super) error: unsafe fn(*const u8),
}
use crate::foundations::hashtab_retired::HASH_REMOVED as hash_removed;

pub(crate) unsafe fn reovim_ex_scriptnames(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        let h = super::retired::script_info_host();
        if (*e).addr_count > 0 || *(*e).arg != 0 {
            if (*e).addr_count > 0 {
                let id = (*e).line2;
                if !(1..=(*script_items.get()).len).contains(&id) {
                    (h.error)(ptr::null());
                    return;
                }
                (*e).arg = scripts::name(id);
            } else {
                (h.expand)((*e).arg);
                (*e).arg = h.file;
            }
            reovim_do_exedit(e, ptr::null_mut());
            return;
        }
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        let mut id = 1;
        while id <= (*script_items.get()).len
            && !*crate::startup::globals_retired::got_int
                .get()
                .cast::<bool>()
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
                if !message::reovim_message_filtered(h.io) {
                    if *crate::startup::globals_retired::msg_col.get().cast::<i32>() > 0 {
                        message::reovim_msg_putchar(10);
                    }
                    message::reovim_msg_outtrans(h.io, 0, false);
                    line_breakcheck();
                }
            }
            id += 1;
        }
    }
}

unsafe fn reovim_get_script_local_funcs(id: i32) -> *mut List {
    // SAFETY: Main-thread read of the global function hash table.
    unsafe {
        let table = crate::upcalls_l4_eval::reovim_upcall_l4e_x_func_tbl_get();
        let mut left = (*table).used;
        let mut item = (*table).array;
        let list = value::reovim_tv_list_alloc(left as isize);
        while left > 0 {
            let key = (*item).key;
            if !key.is_null() && !ptr::eq(key, &raw const hash_removed) {
                left -= 1;
                let layout = super::retired::stack_fields();
                let f = key.sub(layout.name).cast_mut().cast::<c_void>();
                if load::<ScriptContext>(f, layout.function_context).id == id {
                    let expanded = load::<*const u8>(f, layout.expanded);
                    value::reovim_tv_list_append_string(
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

pub(super) unsafe fn reovim_f_getscriptinfo(args: *const Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` are valid builtin function value pointers on the main thread.
    unsafe {
        let h = super::retired::script_info_host();
        let list = value::reovim_tv_list_alloc_ret(ret, (*script_items.get()).len as isize);
        if reovim_value_check_optional_dict(args, 0) == 0 {
            return;
        }
        let mut id = -1i64;
        let mut pat = ptr::null_mut();
        let mut matches: Match = core::mem::zeroed();
        matches.ic = *crate::startup::globals_retired::p_ic.get().cast::<i32>() != 0;
        if (*args).kind == 5 {
            let dict = (*args).data.dict;
            let sid = value::reovim_tv_dict_find(dict, c"sid".as_ptr().cast(), 3);
            let mut buffer = [0u8; 65];
            if sid.is_null() {
                pat = value::reovim_tv_dict_get_string(
                    dict,
                    c"name".as_ptr().cast(),
                    true,
                    buffer.as_mut_ptr(),
                );
                if !pat.is_null() {
                    matches.prog = reovim_vim_regcomp(pat, 3);
                }
            } else {
                let mut error = false;
                let val = &raw const (*sid).value;
                id = value::reovim_tv_get_number_chk(val, &mut error);
                if error {
                    return;
                }
                if id <= 0 {
                    (h.error)(value::reovim_tv_get_string_buf_chk(
                        val,
                        buffer.as_mut_ptr(),
                    ));
                    return;
                }
            }
        }
        let filter = !matches.prog.is_null();
        let mut i = id.max(1);
        while i <= i64::from((*script_items.get()).len) && (id <= 0 || i == id) {
            let n = i as i32;
            i += 1;
            let path = scripts::name(n);
            if path.is_null() || (filter && !reovim_regex_exec(&mut matches, path, 0)) {
                continue;
            }
            let d = value::reovim_tv_dict_alloc();
            value::reovim_tv_list_append_dict(list, d);
            value::reovim_tv_dict_add_str_len(d, c"name".as_ptr().cast(), 4, path, -1);
            value::reovim_tv_dict_add_nr(d, c"sid".as_ptr().cast(), 3, n.into());
            value::reovim_tv_dict_add_nr(d, c"version".as_ptr().cast(), 7, 1);
            value::reovim_tv_dict_add_bool(d, c"autoload".as_ptr().cast(), 8, 0);
            if id > 0 {
                let vars = load::<*mut c_void>(scripts::script(n), h.variables);
                let copied = value::reovim_tv_dict_copy(
                    ptr::null(),
                    field::<Dict>(vars, h.dict),
                    true,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_copy_id(),
                );
                value::reovim_tv_dict_add_dict(d, c"variables".as_ptr().cast(), 9, copied);
                value::reovim_tv_dict_add_list(
                    d,
                    c"functions".as_ptr().cast(),
                    9,
                    reovim_get_script_local_funcs(n),
                );
            }
        }
        reovim_regex_free_program(matches.prog);
        xfree(pat.cast());
    }
}
