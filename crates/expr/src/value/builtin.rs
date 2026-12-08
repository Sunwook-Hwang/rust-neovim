//! Evaluator builtin bodies use typed Native editor services.
use super::*;
use crate::allocation::reovim_xstrdup as duplicate;
use builtin_funcs_retired as bfr;
use control::reovim_value_get_string as string;
pub(crate) fn reovim_builtin_serverstart(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        use crate::value::expression::evaluator::lifecycle;
        ret.kind = STRING;
        ret.data.string = ptr::null_mut();
        if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
            return;
        }
        let address = if let Some(arg0) = args.first_mut() {
            if arg0.kind != STRING {
                (crate::value::typval_retired::reovim_value_message)(bfr::invalid_argument());
                return;
            }
            duplicate(string(arg0))
        } else {
            crate::event::server::reovim_server_address_new(ptr::null())
        };
        let result = crate::event::server::reovim_server_start(address);
        crate::allocation::xfree(address.cast());
        if result != 0 {
            bfr::builtin_server_error(result);
            return;
        }
        let mut count = 0;
        let addresses = crate::event::server::reovim_server_address_list(&mut count);
        ret.data.string = *addresses.add(count - 1);
        for index in 0..count - 1 {
            crate::allocation::xfree((*addresses.add(index)).cast());
        }
        crate::allocation::xfree(addresses.cast());
    }
}

pub(crate) fn reovim_builtin_serverstop(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        use crate::value::expression::evaluator::lifecycle;
        if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
            return;
        }
        if args[0].kind != STRING {
            (crate::value::typval_retired::reovim_value_message)(bfr::invalid_argument());
            return;
        }
        ret.kind = NUMBER;
        ret.data.number = 0;
        let address = args[0].data.string;
        if !address.is_null() {
            ret.data.number = i64::from(crate::event::server::reovim_server_stop(address, false));
        }
    }
}

pub(crate) fn state_char(array: &mut GArray, include: Option<&[u8]>, character: u8) {
    if include.is_none_or(|s| s.contains(&character)) {
        // SAFETY: `array` is a live `garray_T` on the editor main thread.
        unsafe {
            garray::reovim_ga_append(array, character);
        }
    }
}

pub(crate) fn reovim_builtin_state(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut array = crate::value::expression::empty_byte_garray(20);
        let include = if let Some(arg0) = args.first_mut() {
            let s = string(arg0);
            (!s.is_null()).then(|| core::ffi::CStr::from_ptr(s.cast()).to_bytes())
        } else {
            None
        };
        use crate::value::expression::evaluator::lifecycle;
        if !(crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty()
            && *bfr::typebuf_length() == 0
            && crate::value::expression::evaluator::funcs_retired::native::using_script() == 0)
        {
            state_char(&mut array, include, b'm');
        }
        if crate::upcalls_l5_input::reovim_upcall_l5i_nm_op_pending() {
            state_char(&mut array, include, b'o');
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 {
            state_char(&mut array, include, b'x');
        }
        if crate::value::expression::evaluator::funcs_retired::native::ins_compl_active() {
            state_char(&mut array, include, b'a');
        }
        if !crate::value::expression::evaluator::funcs_retired::native::get_was_safe_state() {
            state_char(&mut array, include, b'S');
        }
        let mut index = 0;
        let depth = *crate::value::expression::evaluator::eval_host::callback_depth();
        while index < depth && index < 3 {
            state_char(&mut array, include, b'c');
            index += 1;
        }
        if *bfr::message_scrolled() > 0 {
            state_char(&mut array, include, b's');
        }
        ret.kind = STRING;
        ret.data.string = array.data.cast();
    }
}

pub(crate) fn reovim_builtin_getcharsearch(ret: &mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
    unsafe {
        reovim_tv_dict_alloc_ret(ret);
        let dict = ret.data.dict;
        reovim_tv_dict_add_str_len(
            dict,
            c"char".as_ptr().cast(),
            4,
            crate::value::expression::evaluator::funcs_retired::native::last_csearch(),
            -1,
        );
        reovim_tv_dict_add_nr(
            dict,
            c"forward".as_ptr().cast(),
            7,
            i64::from(
                crate::value::expression::evaluator::funcs_retired::native::last_csearch_forward(),
            ),
        );
        reovim_tv_dict_add_nr(
            dict,
            c"until".as_ptr().cast(),
            5,
            i64::from(
                crate::value::expression::evaluator::funcs_retired::native::last_csearch_until(),
            ),
        );
    }
}

pub(crate) fn reovim_builtin_searchdecl(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut local = 1;
        let mut block = 0;
        let mut error = false;
        ret.data.number = 1;
        let name = control::reovim_value_string_checked(&args[0]);
        if let Some(arg1) = args.get(1) {
            local = i32::from(reovim_tv_get_number_chk(arg1, &mut error) == 0);
            if !error && let Some(arg2) = args.get(2) {
                block = i32::from(reovim_tv_get_number_chk(arg2, &mut error) != 0);
            }
        }
        if !error && !name.is_null() {
            ret.data.number = i64::from(
                !crate::value::expression::evaluator::funcs_retired::native::find_decl(
                    name.cast_mut().cast(),
                    garray::string_len(name),
                    local != 0,
                    block != 0,
                    bfr::search_keep(),
                ),
            );
        }
    }
}

pub(crate) fn reovim_builtin_taglist(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let pattern = string(&args[0]);
        ret.data.number = 0;
        if *pattern == 0 {
            return;
        }
        let filename = if let Some(arg1) = args.get(1) {
            string(arg1)
        } else {
            ptr::null()
        };
        let list = reovim_tv_list_alloc_ret(ret, -1);
        crate::value::expression::evaluator::funcs_retired::native::get_tags(
            list,
            pattern.cast_mut(),
            filename.cast_mut(),
        );
    }
}

pub(crate) fn reovim_builtin_mode(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut buffer = [0u8; 4];
        crate::value::expression::evaluator::funcs_retired::native::get_mode(buffer.as_mut_ptr());
        let nonzero = match args.first() {
            Some(arg0) if arg0.kind == NUMBER => arg0.data.number != 0,
            Some(arg0) if arg0.kind == STRING => {
                let s = arg0.data.string;
                !s.is_null() && *s != 0
            }
            _ => false,
        };
        if !nonzero {
            buffer[1] = 0;
        }
        ret.data.string = duplicate(buffer.as_ptr());
        ret.kind = STRING;
    }
}

pub(crate) fn reovim_builtin_debugbreak(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        ret.data.number = 0;
        let pid = reovim_tv_get_number_chk(&args[0], ptr::null_mut()) as i32;
        if pid == 0 {
            (crate::value::typval_retired::reovim_value_message)(bfr::invalid_argument());
            return;
        }
        if bfr::windows() {
            #[cfg(windows)]
            {
                let process = bfr::reovim_builtin_open_process(pid);
                if process.is_null() {
                    return;
                }
                bfr::reovim_builtin_break_process(process);
                bfr::reovim_builtin_close_process(process);
                ret.data.number = 1;
            }
        } else {
            bfr::builtin_interrupt_process(pid);
        }
    }
}

pub(crate) fn reovim_builtin_init_srand(output: &mut u32) {
    let mut bytes = [0u8; 4];
    if bfr::builtin_random(&mut bytes) == 0 {
        *output = u32::from_ne_bytes(bytes);
    } else {
        // SAFETY: `os_hrtime` and `os_get_pid` are thread-safe OS queries.
        *output = unsafe {
            crate::os_time::reovim_os_hrtime() as u32
                ^ crate::environment::reovim_os_get_pid() as u32
        };
    }
}

pub(crate) fn reovim_builtin_changenr(ret: &mut Value) {
    // SAFETY: `curbuf` is live on the editor main thread.
    unsafe {
        ret.data.number = *(*bfr::current_buffer())
            .byte_add(bfr::buffer_sequence())
            .cast::<i32>() as i64;
    }
}

pub(crate) fn reovim_builtin_did_filetype(ret: &mut Value) {
    // SAFETY: `curbuf` is live on the editor main thread.
    unsafe {
        ret.data.number = i64::from(
            *(*bfr::current_buffer())
                .byte_add(bfr::buffer_filetype())
                .cast::<bool>(),
        );
    }
}

pub(crate) fn reovim_builtin_eventhandler(ret: &mut Value) {
    ret.data.number = reovim_base::editor_globals::vgetc_busy() as i64;
}

pub(crate) fn reovim_builtin_foreground(_args: *mut Value, _ret: *mut Value) {}

pub(crate) fn reovim_builtin_getfontname(ret: &mut Value) {
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
}

pub(crate) fn reovim_builtin_pumvisible(ret: &mut Value) {
    // SAFETY: `pum_visible` queries main-thread popup-menu state.
    if unsafe { crate::value::expression::evaluator::funcs_retired::native::pum_visible() } {
        ret.data.number = 1;
    }
}

pub(crate) fn reovim_builtin_wildmenumode(ret: &mut Value) {
    // SAFETY: `wild_menu` and `state` are main-thread editor globals.
    unsafe {
        if *bfr::wild_menu() != 0
            || (*bfr::state() & bfr::command_mode() != 0
                && crate::completion::reovim_cmdline_pum_active())
        {
            ret.data.number = 1;
        }
    }
}

pub(crate) fn reovim_builtin_wordcount(ret: &mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
    unsafe {
        reovim_tv_dict_alloc_ret(ret);
        crate::value::expression::evaluator::funcs_retired::native::cursor_pos_info(
            ret.data.dict.cast(),
        );
    }
}

pub(crate) fn reovim_builtin_pum_getpos(ret: &mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
    unsafe {
        reovim_tv_dict_alloc_ret(ret);
        crate::value::expression::evaluator::funcs_retired::native::pum_set_event_info(
            ret.data.dict,
        );
    }
}

pub(crate) fn reovim_builtin_swapfilelist(ret: &mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
    unsafe {
        let list = reovim_tv_list_alloc_ret(ret, -1);
        bfr::reovim_builtin_swap_names(&mut *list);
    }
}

pub(crate) fn reovim_builtin_swapinfo(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args[0]` and `ret` are valid references on the editor main thread.
    unsafe {
        reovim_tv_dict_alloc_ret(ret);
        crate::value::expression::evaluator::funcs_retired::native::swapfile_dict(
            string(&args[0]),
            ret.data.dict,
        );
    }
}

unsafe fn int_at(object: *const c_void, offset: usize) -> i32 {
    // SAFETY: Caller guarantees `object` has an `i32` field at `offset`.
    unsafe { *object.byte_add(offset).cast::<i32>() }
}
unsafe fn pointer_at(object: *const c_void, offset: usize) -> *mut c_void {
    // SAFETY: Caller guarantees `object` has a pointer field at `offset`.
    unsafe { *object.byte_add(offset).cast::<*mut c_void>() }
}
#[repr(C)]
struct WindowInfoArray {
    size: usize,
    capacity: usize,
    items: *mut *mut c_void,
}
unsafe fn mark_dictionary(list: *mut List, mark: *const c_void, jump: bool) {
    // SAFETY: `list` is a live `list_T*` and `mark` points to a valid mark/xfmark struct.
    unsafe {
        let dict = reovim_tv_dict_alloc();
        reovim_tv_list_append_dict(list, dict);
        let position = *mark.cast::<mbyte::Position>();
        for (key, number) in [
            (c"lnum", position.line),
            (c"col", position.col),
            (c"coladd", position.extra),
        ] {
            reovim_tv_dict_add_nr(
                dict,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                number as i64,
            );
        }
        if jump {
            reovim_tv_dict_add_nr(
                dict,
                c"bufnr".as_ptr().cast(),
                5,
                int_at(mark, bfr::mark_offsets()[1]) as i64,
            );
            let filename = pointer_at(mark, bfr::mark_offsets()[2]).cast::<u8>();
            if !filename.is_null() {
                reovim_tv_dict_add_str_len(dict, c"filename".as_ptr().cast(), 8, filename, -1);
            }
        }
    }
}
pub(crate) fn reovim_builtin_getmarklist(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let list = reovim_tv_list_alloc_ret(ret, -3);
        let Some(arg0) = args.first_mut() else {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_global_marks(list.cast());
            return;
        };
        let buffer = bfr::reovim_builtin_find_buffer(arg0, false);
        if buffer.is_null() {
            return;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_buf_local_marks(buffer, list.cast());
    }
}

pub(crate) fn reovim_builtin_getjumplist(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        use crate::value::expression::evaluator::lifecycle;
        reovim_tv_list_alloc_ret(ret, -3);
        let mut unknown0 = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        let mut unknown1 = unknown0;
        let (arg0, arg1) = match args {
            [] => (&mut unknown0, &mut unknown1),
            [a0] => (a0, &mut unknown1),
            [a0, a1, ..] => (a0, a1),
        };
        let window = crate::value::window::reovim_find_tabwin(arg0, arg1);
        if window.is_null() {
            return;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_cleanup_jumplist(window, true);
        let list = reovim_tv_list_alloc(int_at(window, bfr::window_offsets()[1]) as isize);
        reovim_tv_list_append_list(ret.data.list, list);
        reovim_tv_list_append_number(
            ret.data.list,
            int_at(window, bfr::window_offsets()[2]) as i64,
        );
        let mut index = 0;
        while index < int_at(window, bfr::window_offsets()[1]) {
            let mark =
                window.byte_add(bfr::window_offsets()[0] + index as usize * bfr::mark_sizes()[1]);
            if int_at(mark, 0) != 0 {
                mark_dictionary(list, mark, true);
            }
            index += 1;
        }
    }
}

pub(crate) fn reovim_builtin_getchangelist(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        reovim_tv_list_alloc_ret(ret, 2);
        let buffer = if let Some(arg0) = args.first_mut() {
            let _ = reovim_tv_get_number_chk(arg0, ptr::null_mut());
            reovim_base::editor_globals::add_emsg_off(1);
            let buffer = bfr::reovim_builtin_find_buffer(arg0, false);
            reovim_base::editor_globals::add_emsg_off(-1);
            buffer
        } else {
            *bfr::current_buffer()
        };
        if buffer.is_null() {
            return;
        }
        let list = reovim_tv_list_alloc(int_at(buffer, bfr::buffer_offsets()[1]) as isize);
        reovim_tv_list_append_list(ret.data.list, list);
        let window = *bfr::current_window();
        let mut change_index;
        if buffer == pointer_at(window, bfr::window_offsets()[3]) {
            change_index = int_at(window, bfr::window_offsets()[4]);
        } else {
            change_index = int_at(buffer, bfr::buffer_offsets()[1]);
            let mut index = 0;
            while index
                < (*buffer
                    .byte_add(bfr::buffer_offsets()[2])
                    .cast::<WindowInfoArray>())
                .size
            {
                let info = *(*buffer
                    .byte_add(bfr::buffer_offsets()[2])
                    .cast::<WindowInfoArray>())
                .items
                .add(index);
                if pointer_at(info, bfr::wininfo_offsets()[0]) == *bfr::current_window() {
                    change_index = int_at(info, bfr::wininfo_offsets()[1]);
                    break;
                }
                index += 1;
            }
        }
        reovim_tv_list_append_number(ret.data.list, change_index as i64);
        let mut index = 0;
        while index < int_at(buffer, bfr::buffer_offsets()[1]) {
            let mark =
                buffer.byte_add(bfr::buffer_offsets()[0] + index as usize * bfr::mark_sizes()[0]);
            if int_at(mark, 0) != 0 {
                mark_dictionary(list, mark, false);
            }
            index += 1;
        }
    }
}

pub(crate) fn reovim_builtin_swapname(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args[0]` and `ret` are valid references on the editor main thread.
    unsafe {
        ret.kind = STRING;
        let buffer = bfr::reovim_builtin_find_buffer(&mut args[0], false);
        let file = if buffer.is_null() {
            ptr::null_mut()
        } else {
            pointer_at(buffer, bfr::buffer_offsets()[3])
        };
        let name = if file.is_null() {
            ptr::null_mut()
        } else {
            pointer_at(file, bfr::buffer_offsets()[4]).cast::<u8>()
        };
        ret.data.string = if name.is_null() {
            ptr::null_mut()
        } else {
            duplicate(name)
        };
    }
}
pub(crate) unsafe fn reovim_builtin_block_string(
    block: *const c_void,
) -> crate::decoration::ApiString {
    // SAFETY: Caller guarantees `block` is a live `block_def*`.
    unsafe {
        let start = int_at(block, bfr::block_offsets()[0]) as usize;
        let end = int_at(block, bfr::block_offsets()[1]) as usize;
        let length = int_at(block, bfr::block_offsets()[2]) as usize;
        let text = pointer_at(block, bfr::block_offsets()[3]).cast::<u8>();
        let size = start + end + length;
        let data = crate::allocation::xmalloc(size + 1).cast::<u8>();
        ptr::write_bytes(data, b' ', start);
        ptr::copy(text, data.add(start), length);
        ptr::write_bytes(data.add(start + length), b' ', end);
        *data.add(size) = 0;
        crate::decoration::ApiString { data, size }
    }
}
pub(crate) fn reovim_builtin_region_range(
    result: &mut Value,
    first: mbyte::Position,
    last: mbyte::Position,
) {
    // SAFETY: `result` holds an initialized `LIST` Value on the editor main thread.
    unsafe {
        let list = reovim_tv_list_alloc(2);
        reovim_tv_list_append_list(result.data.list, list);
        let left = reovim_tv_list_alloc(4);
        reovim_tv_list_append_list(list, left);
        let right = reovim_tv_list_alloc(4);
        reovim_tv_list_append_list(list, right);
        for (list, position) in [(left, first), (right, last)] {
            reovim_tv_list_append_number(
                list,
                int_at(*bfr::current_buffer(), bfr::buffer_number()) as i64,
            );
            for number in [position.line, position.col, position.extra] {
                reovim_tv_list_append_number(list, number as i64);
            }
        }
    }
}

#[path = "builtin_funcs_retired.rs"]
pub(crate) mod builtin_funcs_retired;
