//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
use crate::value::TypedPayload;
use crate::value::expression::evaluator::channel_builtins::reovim_f_jobstop;
use crate::value::expression::evaluator::job_start::reovim_job_start;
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
    let empty = List::default();
    let mut list = &empty;
    if (*args.add(1)).kind == LIST {
        if let Some(words) = (*args.add(1)).list_ptr().as_ref() {
            list = words;
        }
        if let Some(index) = list.iter().position(|word| word.kind != STRING) {
            let text = format!("E5010: List item {index} of the second argument is not a string");
            crate::message::semsg_bytes(text.as_bytes());
            return;
        }
    }
    let program = (*args).text_ptr();
    if program.is_null() || *program == 0 {
        (crate::value::typval_retired::reovim_value_message)(retired::spawn_failed());
        return;
    }
    let argv =
        crate::allocation::xmalloc((list.items.len() + 2) * size_of::<*mut u8>()).cast::<*mut u8>();
    *argv = crate::allocation::xstrdup(program);
    let mut index = 1;
    // Empty Native string values use the shared unchecked getter buffer.
    let mut buffer = [0u8; 65];
    for word in list {
        let text =
            crate::value::control::reovim_value_string_buffer_checked(word, buffer.as_mut_ptr());
        *argv.add(index) = crate::allocation::xstrdup(if text.is_null() {
            crate::value::host::empty()
        } else {
            text
        });
        index += 1;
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
        crate::value::DictHandle::new(ptr::null_mut()),
        &mut status,
    );
    (*ret).set_number(status);
    if !channel.is_null() {
        retired::channel_create_event(channel, ptr::null());
    }
});
builtin!(rpcstop, (args, ret, _data), {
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
        reovim_f_jobstop(core::slice::from_raw_parts_mut(args, 1), &mut *ret);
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
builtin!(termopen, (args, ret, _data), {
    if retired::check_secure() {
        return;
    }
    let own_options = ((*args.add(1)).kind == UNKNOWN).then(crate::value::owned::OwnedDict::new);
    if let Some(options) = &own_options {
        *args.add(1) = options.as_value();
    }
    if (*args.add(1)).kind != DICT {
        crate::message::semsg_fmt(
            reovim_base::errors::E_INVARG2,
            &[crate::message::FormatArg::Str(c"expected dictionary")],
        );
        return;
    }
    if let Some(options) = (*args.add(1)).as_dict_mut() {
        options.add_bool(b"term", true);
    }
    reovim_job_start(core::slice::from_raw_parts_mut(args, 2), &mut *ret);
});
builtin!(last_buffer_nr, (_args, ret, _data), {
    let mut number = 0;
    let mut buffer = reovim_base::live_state::first_buffer_ptr();
    while !buffer.is_null() {
        number = number.max(*buffer.byte_add(retired::B_FNUM).cast::<i32>());
        buffer = *buffer.byte_add(retired::B_NEXT).cast::<*mut c_void>();
    }
    (*ret).set_number(number as i64);
});
