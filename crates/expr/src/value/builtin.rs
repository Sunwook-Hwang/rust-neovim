//! Evaluator builtin bodies use typed Native editor services.
use super::*;
use builtin_funcs_retired as bfr;
unsafe fn duplicate(text: *const u8) -> *mut u8 {
    // SAFETY: `text` is a NUL-terminated C string.
    unsafe {
        let length = garray::string_len(text);
        let out = crate::allocation::xmalloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, out, length + 1);
        out
    }
}
unsafe fn string(value: *const Value) -> *const u8 {
    // SAFETY: `value` is a live `typval_T*`.
    unsafe { control::reovim_value_get_string(value) }
}
macro_rules! builtin {
    ($name:ident,($args:ident,$ret:ident),$body:block) => {
        /// # Safety
        /// Native argument slots and result remain valid throughout the builtin call.
        #[allow(unused_unsafe)]
        pub unsafe extern "C" fn $name($args: *mut Value, $ret: *mut Value) {
            unsafe { $body }
        }
    };
}
builtin!(reovim_builtin_serverstart, (args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    (*ret).kind = STRING;
    (*ret).data.string = ptr::null_mut();
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        return;
    }
    let address = if (*args).kind != UNKNOWN {
        if (*args).kind != STRING {
            (crate::value::typval_retired::reovim_value_message)(bfr::invalid_argument());
            return;
        }
        duplicate(string(args))
    } else {
        crate::event::server::reovim_server_address_new(ptr::null())
    };
    let result = crate::event::server::reovim_server_start(address);
    crate::allocation::xfree(address.cast());
    if result != 0 {
        bfr::reovim_builtin_server_error(result);
        return;
    }
    let mut count = 0;
    let addresses = crate::event::server::reovim_server_address_list(&mut count);
    (*ret).data.string = *addresses.add(count - 1);
    for index in 0..count - 1 {
        crate::allocation::xfree((*addresses.add(index)).cast());
    }
    crate::allocation::xfree(addresses.cast());
});
builtin!(reovim_builtin_serverstop, (args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    if crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() {
        return;
    }
    if (*args).kind != STRING {
        (crate::value::typval_retired::reovim_value_message)(bfr::invalid_argument());
        return;
    }
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    let address = (*args).data.string;
    if !address.is_null() {
        (*ret).data.number = i64::from(crate::event::server::reovim_server_stop(address, false));
    }
});
unsafe fn state_char(array: *mut GArray, include: *const u8, character: u8) {
    // SAFETY: `array` is a live `garray_T*` and `include` is null or a NUL-terminated string.
    unsafe {
        if include.is_null()
            || !crate::text_unicode::reovim_text_strchr(include, i32::from(character)).is_null()
        {
            garray::reovim_ga_append(array, character);
        }
    }
}
/// # Safety
/// Native growarray and optional NUL terminated inclusion string are valid.
pub unsafe extern "C" fn reovim_builtin_state_char(
    array: *mut GArray,
    include: *const u8,
    character: u8,
) {
    // SAFETY: Caller guarantees `array` and `include` obey the contract.
    unsafe { state_char(array, include, character) }
}
builtin!(reovim_builtin_state, (args, ret), {
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    garray::reovim_ga_init(array.as_mut_ptr(), 1, 20);
    let array = array.as_mut_ptr();
    let include = if (*args).kind != UNKNOWN {
        string(args)
    } else {
        ptr::null()
    };
    use crate::value::expression::evaluator::lifecycle;
    if !(crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty()
        && *bfr::typebuf_length() == 0
        && crate::value::expression::evaluator::funcs_retired::native::using_script() == 0)
    {
        state_char(array, include, b'm');
    }
    if crate::upcalls_l5_input::reovim_upcall_l5i_nm_op_pending() {
        state_char(array, include, b'o');
    }
    if *bfr::autocmd_busy() {
        state_char(array, include, b'x');
    }
    if crate::value::expression::evaluator::funcs_retired::native::ins_compl_active() {
        state_char(array, include, b'a');
    }
    if !crate::value::expression::evaluator::funcs_retired::native::get_was_safe_state() {
        state_char(array, include, b'S');
    }
    let mut index = 0;
    let depth = *crate::value::expression::evaluator::eval_host::callback_depth();
    while index < depth && index < 3 {
        state_char(array, include, b'c');
        index += 1;
    }
    if *bfr::message_scrolled() > 0 {
        state_char(array, include, b's');
    }
    (*ret).kind = STRING;
    (*ret).data.string = (*array).data.cast();
});
builtin!(reovim_builtin_getcharsearch, (_args, ret), {
    reovim_tv_dict_alloc_ret(ret);
    let dict = (*ret).data.dict;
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
        i64::from(crate::value::expression::evaluator::funcs_retired::native::last_csearch_until()),
    );
});
builtin!(reovim_builtin_searchdecl, (args, ret), {
    let mut local = 1;
    let mut block = 0;
    let mut error = false;
    (*ret).data.number = 1;
    let name = control::reovim_value_string_checked(args);
    if (*args.add(1)).kind != UNKNOWN {
        local = i32::from(reovim_tv_get_number_chk(args.add(1), &mut error) == 0);
        if !error && (*args.add(2)).kind != UNKNOWN {
            block = i32::from(reovim_tv_get_number_chk(args.add(2), &mut error) != 0);
        }
    }
    if !error && !name.is_null() {
        (*ret).data.number = i64::from(
            !crate::value::expression::evaluator::funcs_retired::native::find_decl(
                name.cast_mut().cast(),
                garray::string_len(name),
                local != 0,
                block != 0,
                bfr::search_keep(),
            ),
        );
    }
});
builtin!(reovim_builtin_taglist, (args, ret), {
    let pattern = string(args);
    (*ret).data.number = 0;
    if *pattern == 0 {
        return;
    }
    let filename = if (*args.add(1)).kind != UNKNOWN {
        string(args.add(1))
    } else {
        ptr::null()
    };
    let list = reovim_tv_list_alloc_ret(ret, -1);
    crate::value::expression::evaluator::funcs_retired::native::get_tags(
        list,
        pattern.cast_mut(),
        filename.cast_mut(),
    );
});
builtin!(reovim_builtin_mode, (args, ret), {
    let mut buffer = [0u8; 4];
    crate::value::expression::evaluator::funcs_retired::native::get_mode(buffer.as_mut_ptr());
    let nonzero = match (*args).kind {
        NUMBER => (*args).data.number != 0,
        STRING => {
            let s = (*args).data.string;
            !s.is_null() && *s != 0
        }
        _ => false,
    };
    if !nonzero {
        buffer[1] = 0;
    }
    (*ret).data.string = duplicate(buffer.as_ptr());
    (*ret).kind = STRING;
});
builtin!(reovim_builtin_debugbreak, (args, ret), {
    (*ret).data.number = 0;
    let pid = reovim_tv_get_number_chk(args, ptr::null_mut()) as i32;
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
            (*ret).data.number = 1;
        }
    } else {
        bfr::reovim_builtin_interrupt_process(pid);
    }
});
/// # Safety
/// Output points to one writable Native seed word.
pub unsafe extern "C" fn reovim_builtin_init_srand(output: *mut u32) {
    // SAFETY: `output` points to writable `u32` storage.
    unsafe {
        let mut bytes = core::mem::MaybeUninit::<u32>::uninit();
        if bfr::reovim_builtin_random(bytes.as_mut_ptr().cast(), size_of::<u32>()) == 0 {
            *output = bytes.assume_init();
        } else {
            *output = crate::os_time::reovim_os_hrtime() as u32
                ^ crate::environment::reovim_os_get_pid() as u32;
        }
    }
}
builtin!(reovim_builtin_changenr, (_args, ret), {
    (*ret).data.number = *(*bfr::current_buffer())
        .byte_add(bfr::buffer_sequence())
        .cast::<i32>() as i64;
});
builtin!(reovim_builtin_did_filetype, (_args, ret), {
    (*ret).data.number = i64::from(
        *(*bfr::current_buffer())
            .byte_add(bfr::buffer_filetype())
            .cast::<bool>(),
    );
});
builtin!(reovim_builtin_eventhandler, (_args, ret), {
    (*ret).data.number = *bfr::getchar_busy() as i64;
});
builtin!(reovim_builtin_foreground, (_args, _ret), {});
builtin!(reovim_builtin_getfontname, (_args, ret), {
    (*ret).kind = STRING;
    (*ret).data.string = ptr::null_mut();
});
builtin!(reovim_builtin_pumvisible, (_args, ret), {
    if crate::value::expression::evaluator::funcs_retired::native::pum_visible() {
        (*ret).data.number = 1;
    }
});
builtin!(reovim_builtin_wildmenumode, (_args, ret), {
    if *bfr::wild_menu() != 0
        || (*bfr::state() & bfr::command_mode() != 0
            && crate::completion::reovim_cmdline_pum_active())
    {
        (*ret).data.number = 1;
    }
});
builtin!(reovim_builtin_wordcount, (_args, ret), {
    reovim_tv_dict_alloc_ret(ret);
    crate::value::expression::evaluator::funcs_retired::native::cursor_pos_info(
        (*ret).data.dict.cast(),
    );
});
builtin!(reovim_builtin_pum_getpos, (_args, ret), {
    reovim_tv_dict_alloc_ret(ret);
    crate::value::expression::evaluator::funcs_retired::native::pum_set_event_info(
        (*ret).data.dict,
    );
});
builtin!(reovim_builtin_swapfilelist, (_args, ret), {
    let list = reovim_tv_list_alloc_ret(ret, -1);
    bfr::reovim_builtin_swap_names(list);
});
builtin!(reovim_builtin_swapinfo, (args, ret), {
    reovim_tv_dict_alloc_ret(ret);
    crate::value::expression::evaluator::funcs_retired::native::swapfile_dict(
        string(args),
        (*ret).data.dict,
    );
});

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
builtin!(reovim_builtin_getmarklist, (args, ret), {
    let list = reovim_tv_list_alloc_ret(ret, -3);
    if (*args).kind == UNKNOWN {
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_global_marks(list.cast());
        return;
    }
    let buffer = bfr::reovim_builtin_find_buffer(args, false);
    if buffer.is_null() {
        return;
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_buf_local_marks(buffer, list.cast());
});
builtin!(reovim_builtin_getjumplist, (args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    reovim_tv_list_alloc_ret(ret, -3);
    let window = crate::value::window::reovim_find_tabwin(args, args.add(1));
    if window.is_null() {
        return;
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_m_cleanup_jumplist(window, true);
    let list = reovim_tv_list_alloc(int_at(window, bfr::window_offsets()[1]) as isize);
    reovim_tv_list_append_list((*ret).data.list, list);
    reovim_tv_list_append_number(
        (*ret).data.list,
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
});
builtin!(reovim_builtin_getchangelist, (args, ret), {
    reovim_tv_list_alloc_ret(ret, 2);
    let buffer = if (*args).kind == UNKNOWN {
        *bfr::current_buffer()
    } else {
        *bfr::ignored() = reovim_tv_get_number_chk(args, ptr::null_mut()) as i32;
        *bfr::emsg_off() += 1;
        let buffer = bfr::reovim_builtin_find_buffer(args, false);
        *bfr::emsg_off() -= 1;
        buffer
    };
    if buffer.is_null() {
        return;
    }
    let list = reovim_tv_list_alloc(int_at(buffer, bfr::buffer_offsets()[1]) as isize);
    reovim_tv_list_append_list((*ret).data.list, list);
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
    reovim_tv_list_append_number((*ret).data.list, change_index as i64);
    let mut index = 0;
    while index < int_at(buffer, bfr::buffer_offsets()[1]) {
        let mark =
            buffer.byte_add(bfr::buffer_offsets()[0] + index as usize * bfr::mark_sizes()[0]);
        if int_at(mark, 0) != 0 {
            mark_dictionary(list, mark, false);
        }
        index += 1;
    }
});
builtin!(reovim_builtin_swapname, (args, ret), {
    (*ret).kind = STRING;
    let buffer = bfr::reovim_builtin_find_buffer(args, false);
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
    (*ret).data.string = if name.is_null() {
        ptr::null_mut()
    } else {
        duplicate(name)
    };
});
/// # Safety
/// Native block fields and its borrowed line text remain valid through the copy.
pub unsafe extern "C" fn reovim_builtin_block_string(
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
/// # Safety
/// Result list and Native positions follow the original editor layout.
pub unsafe extern "C" fn reovim_builtin_region_range(
    result: *mut Value,
    first: mbyte::Position,
    last: mbyte::Position,
) {
    // SAFETY: Caller guarantees `result` is a live list `typval_T*`.
    unsafe {
        let list = reovim_tv_list_alloc(2);
        reovim_tv_list_append_list((*result).data.list, list);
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
