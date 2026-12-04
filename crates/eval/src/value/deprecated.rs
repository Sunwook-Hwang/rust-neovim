//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
mod retired;
unsafe fn duplicate(_v: &ValueHost, text: *const u8) -> *mut u8 {
    unsafe {
        let len = garray::string_len(text);
        let out = crate::allocation::xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, out, len + 1);
        out
    }
}
macro_rules! builtin {
    ($name:ident,($args:ident,$ret:ident,$data:ident),$body:block) => {
        /// # Safety
        /// Native argument slots, result and function data remain valid throughout the call.
        pub(super) unsafe fn $name($args: *mut Value, $ret: *mut Value, $data: *mut c_void) {
            unsafe { $body }
        }
    };
}
builtin!(rpcstart, (args, ret, _data), {
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    if retired::check_secure() {
        return;
    }
    let values = retired::values();
    let v = &*values;
    if (*args).kind != STRING || !matches!((*args.add(1)).kind, LIST | UNKNOWN) {
        (crate::value::typval_retired::reovim_value_message)(retired::invalid_argument());
        return;
    }
    let mut list = ptr::null_mut();
    let mut count = 0;
    if (*args.add(1)).kind == LIST {
        list = (*args.add(1)).data.list;
        if !list.is_null() {
            count = (*list).len;
            let mut item = (*list).first;
            let mut index = 0;
            while !item.is_null() {
                if (*item).value.kind != STRING {
                    retired::native_item_error(index);
                    return;
                }
                index += 1;
                item = (*item).next;
            }
        }
    }
    let program = (*args).data.string;
    if program.is_null() || *program == 0 {
        (crate::value::typval_retired::reovim_value_message)(retired::spawn_failed());
        return;
    }
    let argv =
        crate::allocation::xmalloc((count as usize + 2) * size_of::<*mut u8>()).cast::<*mut u8>();
    *argv = duplicate(v, program);
    let mut index = 1;
    // Empty Native string values use the shared unchecked getter buffer.
    let mut buffer = [0u8; 65];
    if count > 0 {
        let mut item = (*list).first;
        while !item.is_null() {
            let text = reovim_tv_get_string_buf_chk(
                values,
                ptr::addr_of!((*item).value),
                buffer.as_mut_ptr(),
            );
            *argv.add(index) = duplicate(v, if text.is_null() { v.empty() } else { text });
            index += 1;
            item = (*item).next;
        }
    }
    *argv.add(index) = ptr::null_mut();
    let channel = retired::native_job_start(argv, ptr::addr_of_mut!((*ret).data.number));
    if !channel.is_null() {
        retired::native_create_event(channel, ptr::null());
    }
});
builtin!(rpcstop, (args, ret, data), {
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    if retired::check_secure() {
        return;
    }
    let _values = retired::values();
    if (*args).kind != NUMBER {
        (crate::value::typval_retired::reovim_value_message)(retired::invalid_argument());
        return;
    }
    let id = (*args).data.number as u64;
    if !retired::native_find_job(id, false).is_null() {
        retired::native_jobstop(args, ret, data);
    } else {
        let mut error = ptr::null();
        (*ret).data.number = i64::from(retired::native_close_rpc(id, &mut error));
        if (*ret).data.number == 0 {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
    }
});
builtin!(termopen, (args, ret, data), {
    if retired::check_secure() {
        return;
    }
    let values = retired::values();
    let must_free = (*args.add(1)).kind == UNKNOWN;
    if must_free {
        (*args.add(1)).kind = DICT;
        (*args.add(1)).data.dict = reovim_tv_dict_alloc(values);
    }
    if (*args.add(1)).kind != DICT {
        retired::native_expected_dict();
        return;
    }
    reovim_tv_dict_add_bool(
        values,
        (*args.add(1)).data.dict,
        c"term".as_ptr().cast(),
        4,
        1,
    );
    retired::native_jobstart(args, ret, data);
    if must_free {
        reovim_tv_dict_free(values, (*args.add(1)).data.dict);
    }
});
builtin!(last_buffer_nr, (_args, ret, _data), {
    let mut number = 0;
    let mut buffer = *retired::first_buffer();
    while !buffer.is_null() {
        number = number.max(*buffer.byte_add(retired::B_FNUM).cast::<i32>());
        buffer = *buffer.byte_add(retired::B_NEXT).cast::<*mut c_void>();
    }
    (*ret).data.number = number as i64;
});
