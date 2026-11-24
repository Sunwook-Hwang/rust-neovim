//! Evaluator builtin bodies use typed Native editor services.
use super::*;
#[repr(C)]
pub struct BuiltinHost {
    values: *const ValueHost,
    control: *const control::ControlHost,
    invalid_argument: *const u8,
    server_error: unsafe extern "C" fn(i32),
    typebuf_length: *const i32,
    using_script: unsafe extern "C" fn() -> i32,
    autocmd_busy: *const bool,
    completion_active: unsafe extern "C" fn() -> bool,
    safe_state: unsafe extern "C" fn() -> bool,
    message_scrolled: *const i32,
    last_search: unsafe extern "C" fn() -> *const u8,
    last_forward: unsafe extern "C" fn() -> i32,
    last_until: unsafe extern "C" fn() -> i32,
    find_decl: unsafe extern "C" fn(*mut u8, usize, bool, bool, i32) -> bool,
    search_keep: i32,
    get_tags: unsafe extern "C" fn(*mut List, *mut u8, *mut u8) -> i32,
    get_mode: unsafe extern "C" fn(*mut u8),
    windows: bool,
    interrupt_process: unsafe extern "C" fn(i32) -> i32,
    open_process: Option<unsafe extern "C" fn(i32) -> *mut c_void>,
    break_process: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    close_process: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    random: unsafe extern "C" fn(*mut u8, usize) -> i32,
    current_buffer: *mut *mut c_void,
    buffer_number: usize,
    buffer_sequence: usize,
    buffer_filetype: usize,
    getchar_busy: *const i32,
    wild_menu: *const i32,
    state: *const i32,
    command_mode: i32,
    pum_visible: unsafe extern "C" fn() -> bool,
    wordcount: unsafe extern "C" fn(*mut Dict),
    pum_info: unsafe extern "C" fn(*mut Dict),
    swap_names: unsafe extern "C" fn(*mut List),
    swap_info: unsafe extern "C" fn(*const u8, *mut Dict),
    current_window: *mut *mut c_void,
    find_buffer: unsafe extern "C" fn(*mut Value, bool) -> *mut c_void,
    buffer_offsets: [usize; 6],
    window_offsets: [usize; 5],
    wininfo_offsets: [usize; 2],
    mark_offsets: [usize; 4],
    mark_sizes: [usize; 2],
    emsg_off: *mut i32,
    ignored: *mut i32,
    block_offsets: [usize; 4],
}
crate::foundations::layout!(
    reovim_builtin_layout,
    BuiltinHost {
        values,
        control,
        invalid_argument,
        server_error,
        typebuf_length,
        using_script,
        autocmd_busy,
        completion_active,
        safe_state,
        message_scrolled,
        last_search,
        last_forward,
        last_until,
        find_decl,
        search_keep,
        get_tags,
        get_mode,
        windows,
        interrupt_process,
        open_process,
        break_process,
        close_process,
        random,
        current_buffer,
        buffer_number,
        buffer_sequence,
        buffer_filetype,
        getchar_busy,
        wild_menu,
        state,
        command_mode,
        pum_visible,
        wordcount,
        pum_info,
        swap_names,
        swap_info,
        current_window,
        find_buffer,
        buffer_offsets,
        window_offsets,
        wininfo_offsets,
        mark_offsets,
        mark_sizes,
        emsg_off,
        ignored,
        block_offsets
    }
);
unsafe fn duplicate(v: &ValueHost, text: *const u8) -> *mut u8 {
    unsafe {
        let length = garray::string_len(text);
        let out = (v.malloc)(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, out, length + 1);
        out
    }
}
unsafe fn string(h: &BuiltinHost, value: *const Value) -> *const u8 {
    unsafe { control::reovim_value_get_string(h.control, value) }
}
macro_rules! builtin {
    ($name:ident,($h:ident,$args:ident,$ret:ident),$body:block) => {
        /// # Safety
        /// Native argument slots and result remain valid throughout the builtin call.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            host: *const BuiltinHost,
            $args: *mut Value,
            $ret: *mut Value,
        ) {
            unsafe {
                let $h = &*host;
                $body
            }
        }
    };
}
builtin!(reovim_builtin_serverstart, (h, args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    (*ret).kind = STRING;
    (*ret).data.string = ptr::null_mut();
    if crate::command::write_commands::reovim_write_secure(lifecycle::write_host()) {
        return;
    }
    let v = &*h.values;
    let sh = lifecycle::server_host();
    let address = if (*args).kind != UNKNOWN {
        if (*args).kind != STRING {
            (v.message)(h.invalid_argument);
            return;
        }
        duplicate(v, string(h, args))
    } else {
        crate::event::server::reovim_server_address_new(ptr::null(), sh)
    };
    let result = crate::event::server::reovim_server_start(address, sh);
    (v.free)(address.cast());
    if result != 0 {
        (h.server_error)(result);
        return;
    }
    let mut count = 0;
    let addresses = crate::event::server::reovim_server_address_list(&mut count, sh);
    (*ret).data.string = *addresses.add(count - 1);
    for index in 0..count - 1 {
        (v.free)((*addresses.add(index)).cast());
    }
    (v.free)(addresses.cast());
});
builtin!(reovim_builtin_serverstop, (h, args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    if crate::command::write_commands::reovim_write_secure(lifecycle::write_host()) {
        return;
    }
    let v = &*h.values;
    if (*args).kind != STRING {
        (v.message)(h.invalid_argument);
        return;
    }
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    let address = (*args).data.string;
    if !address.is_null() {
        (*ret).data.number = i64::from(crate::event::server::reovim_server_stop(
            address,
            false,
            lifecycle::server_host(),
        ));
    }
});
unsafe fn state_char(h: &BuiltinHost, array: *mut GArray, include: *const u8, character: u8) {
    unsafe {
        if include.is_null()
            || !crate::text_unicode::reovim_text_strchr(include, i32::from(character)).is_null()
        {
            garray::reovim_ga_append((*h.values).array, array, character);
        }
    }
}
/// # Safety
/// Native growarray and optional NUL terminated inclusion string are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_state_char(
    host: *const BuiltinHost,
    array: *mut GArray,
    include: *const u8,
    character: u8,
) {
    unsafe { state_char(&*host, array, include, character) }
}
builtin!(reovim_builtin_state, (h, args, ret), {
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    garray::reovim_ga_init((*h.values).array, array.as_mut_ptr(), 1, 20);
    let array = array.as_mut_ptr();
    let include = if (*args).kind != UNKNOWN {
        string(h, args)
    } else {
        ptr::null()
    };
    use crate::value::expression::evaluator::lifecycle;
    if !(crate::input::buffer::reovim_stuff_empty(lifecycle::input_buffer_host())
        && *h.typebuf_length == 0
        && (h.using_script)() == 0)
    {
        state_char(h, array, include, b'm');
    }
    if crate::value::normal_mode::reovim_op_pending(lifecycle::normal_mode_host()) {
        state_char(h, array, include, b'o');
    }
    if *h.autocmd_busy {
        state_char(h, array, include, b'x');
    }
    if (h.completion_active)() {
        state_char(h, array, include, b'a');
    }
    if !(h.safe_state)() {
        state_char(h, array, include, b'S');
    }
    let mut index = 0;
    let depth = *(*lifecycle::evaluator_host()).callback_depth;
    while index < depth && index < 3 {
        state_char(h, array, include, b'c');
        index += 1;
    }
    if *h.message_scrolled > 0 {
        state_char(h, array, include, b's');
    }
    (*ret).kind = STRING;
    (*ret).data.string = (*array).data.cast();
});
builtin!(reovim_builtin_getcharsearch, (h, _args, ret), {
    reovim_tv_dict_alloc_ret(h.values, ret);
    let dict = (*ret).data.dict;
    reovim_tv_dict_add_str_len(
        h.values,
        dict,
        c"char".as_ptr().cast(),
        4,
        (h.last_search)(),
        -1,
    );
    reovim_tv_dict_add_nr(
        h.values,
        dict,
        c"forward".as_ptr().cast(),
        7,
        i64::from((h.last_forward)()),
    );
    reovim_tv_dict_add_nr(
        h.values,
        dict,
        c"until".as_ptr().cast(),
        5,
        i64::from((h.last_until)()),
    );
});
builtin!(reovim_builtin_searchdecl, (h, args, ret), {
    let mut local = 1;
    let mut block = 0;
    let mut error = false;
    (*ret).data.number = 1;
    let name = control::reovim_value_string_checked(h.control, args);
    if (*args.add(1)).kind != UNKNOWN {
        local = i32::from(reovim_tv_get_number_chk(h.values, args.add(1), &mut error) == 0);
        if !error && (*args.add(2)).kind != UNKNOWN {
            block = i32::from(reovim_tv_get_number_chk(h.values, args.add(2), &mut error) != 0);
        }
    }
    if !error && !name.is_null() {
        (*ret).data.number = i64::from(!(h.find_decl)(
            name.cast_mut(),
            garray::string_len(name),
            local != 0,
            block != 0,
            h.search_keep,
        ));
    }
});
builtin!(reovim_builtin_taglist, (h, args, ret), {
    let pattern = string(h, args);
    (*ret).data.number = 0;
    if *pattern == 0 {
        return;
    }
    let filename = if (*args.add(1)).kind != UNKNOWN {
        string(h, args.add(1))
    } else {
        ptr::null()
    };
    let list = reovim_tv_list_alloc_ret(h.values, ret, -1);
    (h.get_tags)(list, pattern.cast_mut(), filename.cast_mut());
});
builtin!(reovim_builtin_mode, (h, args, ret), {
    let mut buffer = [0u8; 4];
    (h.get_mode)(buffer.as_mut_ptr());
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
    (*ret).data.string = duplicate(&*h.values, buffer.as_ptr());
    (*ret).kind = STRING;
});
builtin!(reovim_builtin_debugbreak, (h, args, ret), {
    (*ret).data.number = 0;
    let pid = reovim_tv_get_number_chk(h.values, args, ptr::null_mut()) as i32;
    if pid == 0 {
        ((*h.values).message)(h.invalid_argument);
        return;
    }
    if h.windows {
        // The Native MSWIN initializer supplies all three process services.
        let process = h.open_process.unwrap_unchecked()(pid);
        if process.is_null() {
            return;
        }
        h.break_process.unwrap_unchecked()(process);
        h.close_process.unwrap_unchecked()(process);
        (*ret).data.number = 1;
    } else {
        (h.interrupt_process)(pid);
    }
});
/// # Safety
/// Output points to one writable Native seed word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_init_srand(host: *const BuiltinHost, output: *mut u32) {
    unsafe {
        let h = &*host;
        let mut bytes = core::mem::MaybeUninit::<u32>::uninit();
        if (h.random)(bytes.as_mut_ptr().cast(), size_of::<u32>()) == 0 {
            *output = bytes.assume_init();
        } else {
            *output = crate::os_time::reovim_os_hrtime() as u32
                ^ crate::environment::reovim_os_get_pid() as u32;
        }
    }
}
builtin!(reovim_builtin_changenr, (h, _args, ret), {
    (*ret).data.number = *(*h.current_buffer)
        .byte_add(h.buffer_sequence)
        .cast::<i32>() as i64;
});
builtin!(reovim_builtin_did_filetype, (h, _args, ret), {
    (*ret).data.number = i64::from(
        *(*h.current_buffer)
            .byte_add(h.buffer_filetype)
            .cast::<bool>(),
    );
});
builtin!(reovim_builtin_eventhandler, (h, _args, ret), {
    (*ret).data.number = *h.getchar_busy as i64;
});
builtin!(reovim_builtin_foreground, (_h, _args, _ret), {});
builtin!(reovim_builtin_getfontname, (_h, _args, ret), {
    (*ret).kind = STRING;
    (*ret).data.string = ptr::null_mut();
});
builtin!(reovim_builtin_pumvisible, (h, _args, ret), {
    if (h.pum_visible)() {
        (*ret).data.number = 1;
    }
});
builtin!(reovim_builtin_wildmenumode, (h, _args, ret), {
    if *h.wild_menu != 0
        || (*h.state & h.command_mode != 0
            && crate::completion::reovim_cmdline_pum_active(
                crate::value::expression::evaluator::lifecycle::option_host(),
            ))
    {
        (*ret).data.number = 1;
    }
});
builtin!(reovim_builtin_wordcount, (h, _args, ret), {
    reovim_tv_dict_alloc_ret(h.values, ret);
    (h.wordcount)((*ret).data.dict);
});
builtin!(reovim_builtin_pum_getpos, (h, _args, ret), {
    reovim_tv_dict_alloc_ret(h.values, ret);
    (h.pum_info)((*ret).data.dict);
});
builtin!(reovim_builtin_swapfilelist, (h, _args, ret), {
    let list = reovim_tv_list_alloc_ret(h.values, ret, -1);
    (h.swap_names)(list);
});
builtin!(reovim_builtin_swapinfo, (h, args, ret), {
    reovim_tv_dict_alloc_ret(h.values, ret);
    (h.swap_info)(string(h, args), (*ret).data.dict);
});

unsafe fn int_at(object: *const c_void, offset: usize) -> i32 {
    unsafe { *object.byte_add(offset).cast::<i32>() }
}
unsafe fn pointer_at(object: *const c_void, offset: usize) -> *mut c_void {
    unsafe { *object.byte_add(offset).cast::<*mut c_void>() }
}
#[repr(C)]
struct WindowInfoArray {
    size: usize,
    capacity: usize,
    items: *mut *mut c_void,
}
unsafe fn mark_dictionary(h: &BuiltinHost, list: *mut List, mark: *const c_void, jump: bool) {
    unsafe {
        let dict = reovim_tv_dict_alloc(h.values);
        reovim_tv_list_append_dict(h.values, list, dict);
        let position = *mark.cast::<mbyte::Position>();
        for (key, number) in [
            (c"lnum", position.line),
            (c"col", position.col),
            (c"coladd", position.extra),
        ] {
            reovim_tv_dict_add_nr(
                h.values,
                dict,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                number as i64,
            );
        }
        if jump {
            reovim_tv_dict_add_nr(
                h.values,
                dict,
                c"bufnr".as_ptr().cast(),
                5,
                int_at(mark, h.mark_offsets[1]) as i64,
            );
            let filename = pointer_at(mark, h.mark_offsets[2]).cast::<u8>();
            if !filename.is_null() {
                reovim_tv_dict_add_str_len(
                    h.values,
                    dict,
                    c"filename".as_ptr().cast(),
                    8,
                    filename,
                    -1,
                );
            }
        }
    }
}
builtin!(reovim_builtin_getmarklist, (h, args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    let list = reovim_tv_list_alloc_ret(h.values, ret, -3);
    if (*args).kind == UNKNOWN {
        crate::value::marks::reovim_get_global_marks(list, lifecycle::mark_host());
        return;
    }
    let buffer = (h.find_buffer)(args, false);
    if buffer.is_null() {
        return;
    }
    crate::value::marks::reovim_get_buf_local_marks(buffer, list, lifecycle::mark_host());
});
builtin!(reovim_builtin_getjumplist, (h, args, ret), {
    use crate::value::expression::evaluator::lifecycle;
    reovim_tv_list_alloc_ret(h.values, ret, -3);
    let window =
        crate::value::window::reovim_find_tabwin(args, args.add(1), lifecycle::window_host());
    if window.is_null() {
        return;
    }
    crate::value::marks::reovim_cleanup_jumplist(window, true, lifecycle::mark_host());
    let list = reovim_tv_list_alloc(h.values, int_at(window, h.window_offsets[1]) as isize);
    reovim_tv_list_append_list(h.values, (*ret).data.list, list);
    reovim_tv_list_append_number(
        h.values,
        (*ret).data.list,
        int_at(window, h.window_offsets[2]) as i64,
    );
    let mut index = 0;
    while index < int_at(window, h.window_offsets[1]) {
        let mark = window.byte_add(h.window_offsets[0] + index as usize * h.mark_sizes[1]);
        if int_at(mark, 0) != 0 {
            mark_dictionary(h, list, mark, true);
        }
        index += 1;
    }
});
builtin!(reovim_builtin_getchangelist, (h, args, ret), {
    reovim_tv_list_alloc_ret(h.values, ret, 2);
    let buffer = if (*args).kind == UNKNOWN {
        *h.current_buffer
    } else {
        *h.ignored = reovim_tv_get_number_chk(h.values, args, ptr::null_mut()) as i32;
        *h.emsg_off += 1;
        let buffer = (h.find_buffer)(args, false);
        *h.emsg_off -= 1;
        buffer
    };
    if buffer.is_null() {
        return;
    }
    let list = reovim_tv_list_alloc(h.values, int_at(buffer, h.buffer_offsets[1]) as isize);
    reovim_tv_list_append_list(h.values, (*ret).data.list, list);
    let window = *h.current_window;
    let mut change_index;
    if buffer == pointer_at(window, h.window_offsets[3]) {
        change_index = int_at(window, h.window_offsets[4]);
    } else {
        change_index = int_at(buffer, h.buffer_offsets[1]);
        let mut index = 0;
        while index
            < (*buffer
                .byte_add(h.buffer_offsets[2])
                .cast::<WindowInfoArray>())
            .size
        {
            let info = *(*buffer
                .byte_add(h.buffer_offsets[2])
                .cast::<WindowInfoArray>())
            .items
            .add(index);
            if pointer_at(info, h.wininfo_offsets[0]) == *h.current_window {
                change_index = int_at(info, h.wininfo_offsets[1]);
                break;
            }
            index += 1;
        }
    }
    reovim_tv_list_append_number(h.values, (*ret).data.list, change_index as i64);
    let mut index = 0;
    while index < int_at(buffer, h.buffer_offsets[1]) {
        let mark = buffer.byte_add(h.buffer_offsets[0] + index as usize * h.mark_sizes[0]);
        if int_at(mark, 0) != 0 {
            mark_dictionary(h, list, mark, false);
        }
        index += 1;
    }
});
builtin!(reovim_builtin_swapname, (h, args, ret), {
    (*ret).kind = STRING;
    let buffer = (h.find_buffer)(args, false);
    let file = if buffer.is_null() {
        ptr::null_mut()
    } else {
        pointer_at(buffer, h.buffer_offsets[3])
    };
    let name = if file.is_null() {
        ptr::null_mut()
    } else {
        pointer_at(file, h.buffer_offsets[4]).cast::<u8>()
    };
    (*ret).data.string = if name.is_null() {
        ptr::null_mut()
    } else {
        duplicate(&*h.values, name)
    };
});
/// # Safety
/// Native block fields and its borrowed line text remain valid through the copy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_block_string(
    host: *const BuiltinHost,
    block: *const c_void,
) -> crate::decoration::ApiString {
    unsafe {
        let h = &*host;
        let start = int_at(block, h.block_offsets[0]) as usize;
        let end = int_at(block, h.block_offsets[1]) as usize;
        let length = int_at(block, h.block_offsets[2]) as usize;
        let text = pointer_at(block, h.block_offsets[3]).cast::<u8>();
        let size = start + end + length;
        let data = ((*h.values).malloc)(size + 1).cast::<u8>();
        ptr::write_bytes(data, b' ', start);
        ptr::copy(text, data.add(start), length);
        ptr::write_bytes(data.add(start + length), b' ', end);
        *data.add(size) = 0;
        crate::decoration::ApiString { data, size }
    }
}
/// # Safety
/// Result list and Native positions follow the original editor layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_region_range(
    host: *const BuiltinHost,
    result: *mut Value,
    first: mbyte::Position,
    last: mbyte::Position,
) {
    unsafe {
        let h = &*host;
        let list = reovim_tv_list_alloc(h.values, 2);
        reovim_tv_list_append_list(h.values, (*result).data.list, list);
        let left = reovim_tv_list_alloc(h.values, 4);
        reovim_tv_list_append_list(h.values, list, left);
        let right = reovim_tv_list_alloc(h.values, 4);
        reovim_tv_list_append_list(h.values, list, right);
        for (list, position) in [(left, first), (right, last)] {
            reovim_tv_list_append_number(
                h.values,
                list,
                int_at(*h.current_buffer, h.buffer_number) as i64,
            );
            for number in [position.line, position.col, position.extra] {
                reovim_tv_list_append_number(h.values, list, number as i64);
            }
        }
    }
}

#[path = "builtin_funcs_retired.rs"]
pub(crate) mod builtin_funcs_retired;
