//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
mod retired;
unsafe fn duplicate(text: *const u8) -> *mut u8 {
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
                    let text =
                        format!("E5010: List item {index} of the second argument is not a string");
                    crate::message::semsg_bytes(text.as_bytes());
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
    *argv = duplicate(program);
    let mut index = 1;
    // Empty Native string values use the shared unchecked getter buffer.
    let mut buffer = [0u8; 65];
    if count > 0 {
        let mut item = (*list).first;
        while !item.is_null() {
            let text =
                reovim_tv_get_string_buf_chk(ptr::addr_of!((*item).value), buffer.as_mut_ptr());
            *argv.add(index) = duplicate(if text.is_null() {
                crate::value::host::empty()
            } else {
                text
            });
            index += 1;
            item = (*item).next;
        }
    }
    *argv.add(index) = ptr::null_mut();
    let channel = retired::channel_job_start(
        argv,
        ptr::null(),
        retired::callback_reader_init(),
        retired::callback_reader_init(),
        retired::callback_none(),
        false,
        true,
        false,
        false,
        retired::CHANNEL_STDIN_PIPE,
        ptr::null(),
        0,
        0,
        ptr::null_mut(),
        ptr::addr_of_mut!((*ret).data.number),
    );
    if !channel.is_null() {
        retired::channel_create_event(channel, ptr::null());
    }
});
builtin!(rpcstop, (args, ret, data), {
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    if retired::check_secure() {
        return;
    }
    if (*args).kind != NUMBER {
        (crate::value::typval_retired::reovim_value_message)(retired::invalid_argument());
        return;
    }
    let id = (*args).data.number as u64;
    if !retired::find_job(id, false).is_null() {
        retired::f_jobstop(
            args,
            ret,
            crate::value::expression::evaluator::funcs_retired::Data { null: data },
        );
    } else {
        let mut error = ptr::null();
        (*ret).data.number = i64::from(retired::channel_close(
            id,
            retired::CHANNEL_PART_RPC,
            &mut error,
        ));
        if (*ret).data.number == 0 {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
    }
});
builtin!(termopen, (args, ret, data), {
    if retired::check_secure() {
        return;
    }
    let must_free = (*args.add(1)).kind == UNKNOWN;
    if must_free {
        (*args.add(1)).kind = DICT;
        (*args.add(1)).data.dict = reovim_tv_dict_alloc();
    }
    if (*args.add(1)).kind != DICT {
        crate::message::semsg_fmt(
            retired::invalid_argument2(),
            &[crate::message::FormatArg::Str(
                c"expected dictionary".as_ptr().cast(),
            )],
        );
        return;
    }
    reovim_tv_dict_add_bool((*args.add(1)).data.dict, c"term".as_ptr().cast(), 4, 1);
    retired::f_jobstart(
        args,
        ret,
        crate::value::expression::evaluator::funcs_retired::Data { null: data },
    );
    if must_free {
        reovim_tv_dict_free((*args.add(1)).data.dict);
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
