//! Vimscript script listings and script-local variable/function inspection.
use super::{NAMEBUFF, retired};
use crate::value::function as functions;
use crate::{
    message,
    regex::{Match, Program},
    upcalls_l4_eval::reovim_upcall_l4e_do_exedit as reovim_do_exedit,
    upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
    value::ex_command::ExCommand,
    value::{self, Dict, List, Value, arg_check::ArgType, script_table},
};
use core::{ffi::CStr, ptr};
use std::ffi::CString;

/// `:scriptnames`.
pub fn reovim_ex_scriptnames(e: &mut ExCommand<'_>) {
    if e.addr_count > 0 || !e.arg().is_empty() {
        let mut name = if e.addr_count > 0 {
            let Some(script) = script_table::find(e.line2) else {
                retired::script_id_error(None);
                return;
            };
            // A script that has no file has no name to edit.
            let name = script.name.as_deref().unwrap_or_default();
            name.to_bytes_with_nul().to_vec()
        } else {
            retired::expand_script_name(e.arg_cstr());
            // SAFETY: the expanded name in the name buffer ends in a NUL.
            unsafe { CStr::from_ptr(NAMEBUFF.cast()) }
                .to_bytes_with_nul()
                .to_vec()
        };
        e.with_arg(&mut name, |e| reovim_do_exedit(e, ptr::null_mut()));
        return;
    }
    message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    let mut id = 1;
    while id <= script_table::count() && !reovim_base::editor_globals::got_int() {
        if let Some(name) = script_table::name(id) {
            let mut text = format!("{id:3}: ").into_bytes();
            let mut shown = script_table::name_from_home(&name);
            shown.truncate(retired::NAMEBUFF_SIZE - 1);
            text.extend_from_slice(&shown);
            text.truncate(retired::IOBUFF_SIZE - 1);
            let text = CString::new(text).expect("a name has no NUL");
            if !message::filtered_cstr(&text) {
                if reovim_base::editor_globals::msg_col() > 0 {
                    message::reovim_msg_putchar(10);
                }
                message::msg_outtrans_bytes(text.to_bytes(), 0, false);
                line_breakcheck();
            }
        }
        id += 1;
    }
}

fn reovim_get_script_local_funcs(id: i32) -> &'static mut List {
    let list = List::alloc_new(functions::count() as isize);
    for function in functions::all().filter(|function| function.script.id == id) {
        list.append_text(Some(function.display_name()));
    }
    list
}

pub(super) fn reovim_f_getscriptinfo(args: &Value, ret: &mut Value) {
    let Some(mut list) = ret.alloc_list(script_table::count() as isize) else {
        return;
    };
    if !ArgType::Dict.check_optional(args, 0) {
        return;
    }
    let mut id = -1i64;
    let mut filter = false;
    let mut matches = Match::new(None, retired::ignore_case_pattern());
    if let Some(dict) = args.as_dict() {
        let mut buffer = [0u8; 65];
        if let Some(val) = dict.find_value(b"sid") {
            let mut error = false;
            id = val.get_number(Some(&mut error));
            if error {
                return;
            }
            if id <= 0 {
                let s = val.text(&mut buffer);
                retired::script_id_error(s);
                return;
            }
        } else if let Some(name) = dict.find_value(b"name") {
            let pattern = name.text(&mut buffer).unwrap_or_default().to_owned();
            matches.prog = Program::compile(&pattern, 3);
            filter = matches.prog.is_some();
        }
    }
    let mut i = id.max(1);
    while i <= i64::from(script_table::count()) && (id <= 0 || i == id) {
        let n = i as i32;
        i += 1;
        let Some(script) = script_table::find(n) else {
            continue;
        };
        let Some(path) = &script.name else {
            continue;
        };
        if filter && !matches.is_match(path) {
            continue;
        }
        let d = Dict::alloc_new(0);
        d.add_text(b"name", Some(path));
        d.add_number(b"sid", n.into());
        d.add_number(b"version", 1);
        d.add_bool(b"autoload", false);
        if id > 0 {
            let id = crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_copy_id();
            if let Some(copied) = value::copy::Copying::new(None, true, id).dict(&script.variables)
            {
                d.insert(b"variables", copied.into());
            }
            d.add_list(b"functions", reovim_get_script_local_funcs(n));
        }
        list.append_dict(d.into());
    }
}
