//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
use crate::value::TypedPayload;
mod retired;
macro_rules! builtin {
    ($name:ident,($args:ident,$ret:ident,$data:ident),$body:block) => {
        /// # Safety
        /// Native argument slots, result and function data remain valid throughout the call.
        pub(super) unsafe fn $name($args: *mut Value, $ret: *mut Value, $data: *mut c_void) {
            // SAFETY: Caller guarantees `args`, `ret`, and `data` uphold the EvalFunc ABI.
            unsafe { $body }
        }
    };
}
builtin!(rpcstart, (args, ret, _data), {
    (*ret).set_payload(TypedPayload::Number(0));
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
        list = (*args.add(1)).list_ptr();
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
    let program = (*args).text_ptr();
    if program.is_null() || *program == 0 {
        (crate::value::typval_retired::reovim_value_message)(retired::spawn_failed());
        return;
    }
    let argv =
        crate::allocation::xmalloc((count as usize + 2) * size_of::<*mut u8>()).cast::<*mut u8>();
    *argv = crate::allocation::xstrdup(program);
    let mut index = 1;
    // Empty Native string values use the shared unchecked getter buffer.
    let mut buffer = [0u8; 65];
    if count > 0 {
        let mut item = (*list).first;
        while !item.is_null() {
            let text =
                reovim_tv_get_string_buf_chk(ptr::addr_of!((*item).value), buffer.as_mut_ptr());
            *argv.add(index) = crate::allocation::xstrdup(if text.is_null() {
                crate::value::host::empty()
            } else {
                text
            });
            index += 1;
            item = (*item).next;
        }
    }
    *argv.add(index) = ptr::null_mut();
    let mut status = (*ret).as_number().unwrap_or(0);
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
        &mut status,
    );
    (*ret).set_number(status);
    if !channel.is_null() {
        retired::channel_create_event(channel, ptr::null());
    }
});
builtin!(rpcstop, (args, ret, data), {
    (*ret).set_payload(TypedPayload::Number(0));
    if retired::check_secure() {
        return;
    }
    if (*args).kind != NUMBER {
        (crate::value::typval_retired::reovim_value_message)(retired::invalid_argument());
        return;
    }
    let id = (*args).as_number().unwrap_or(0) as u64;
    if !retired::find_job(id, false).is_null() {
        retired::f_jobstop(
            args,
            ret,
            crate::value::expression::evaluator::funcs_retired::Data { null: data },
        );
    } else {
        let mut error = ptr::null();
        (*ret).set_number(i64::from(retired::channel_close(
            id,
            retired::CHANNEL_PART_RPC,
            &mut error,
        )));
        if (*ret).as_number() == Some(0) {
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
        (*args.add(1)).set_payload(TypedPayload::Dict(reovim_tv_dict_alloc()));
    }
    if (*args.add(1)).kind != DICT {
        crate::message::semsg_fmt(
            reovim_base::errors::E_INVARG2,
            &[crate::message::FormatArg::Str(c"expected dictionary")],
        );
        return;
    }
    reovim_tv_dict_add_bool((*args.add(1)).dict_ptr(), c"term".as_ptr().cast(), 4, 1);
    retired::f_jobstart(
        args,
        ret,
        crate::value::expression::evaluator::funcs_retired::Data { null: data },
    );
    if must_free {
        reovim_tv_dict_free((*args.add(1)).dict_ptr());
    }
});
builtin!(last_buffer_nr, (_args, ret, _data), {
    let mut number = 0;
    let mut buffer = *retired::first_buffer();
    while !buffer.is_null() {
        number = number.max(*buffer.byte_add(retired::B_FNUM).cast::<i32>());
        buffer = *buffer.byte_add(retired::B_NEXT).cast::<*mut c_void>();
    }
    (*ret).set_number(number as i64);
});
