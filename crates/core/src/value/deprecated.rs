//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
mod retired;
#[repr(C)]
pub struct DeprecatedHost {
    values: *const ValueHost,
    secure: unsafe extern "C" fn() -> bool,
    invalid_argument: *const u8,
    spawn_failed: *const u8,
    item_error: unsafe extern "C" fn(i32),
    expected_dict: unsafe extern "C" fn(),
    job_start: unsafe extern "C" fn(*mut *mut u8, *mut i64) -> *mut c_void,
    create_event: unsafe extern "C" fn(*mut c_void, *const u8),
    find_job: unsafe extern "C" fn(u64, bool) -> *mut c_void,
    close_rpc: unsafe extern "C" fn(u64, *mut *const u8) -> bool,
    jobstop: unsafe extern "C" fn(*mut Value, *mut Value, *mut c_void),
    jobstart: unsafe extern "C" fn(*mut Value, *mut Value, *mut c_void),
    first_buffer: *mut *mut c_void,
    buffer_next: usize,
    buffer_number: usize,
}
crate::foundations::layout!(
    reovim_deprecated_layout,
    DeprecatedHost {
        values,
        secure,
        invalid_argument,
        spawn_failed,
        item_error,
        expected_dict,
        job_start,
        create_event,
        find_job,
        close_rpc,
        jobstop,
        jobstart,
        first_buffer,
        buffer_next,
        buffer_number
    }
);
unsafe fn duplicate(v: &ValueHost, text: *const u8) -> *mut u8 {
    unsafe {
        let len = garray::string_len(text);
        let out = (v.malloc)(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, out, len + 1);
        out
    }
}
macro_rules! builtin {
    ($name:ident,($h:ident,$args:ident,$ret:ident,$data:ident),$body:block) => {
        /// # Safety
        /// Native argument slots, result and function data remain valid throughout the call.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            host: *const DeprecatedHost,
            $args: *mut Value,
            $ret: *mut Value,
            $data: *mut c_void,
        ) {
            unsafe {
                let $h = &*host;
                $body
            }
        }
    };
}
builtin!(reovim_deprecated_rpcstart, (h, args, ret, _data), {
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    if (h.secure)() {
        return;
    }
    let v = &*h.values;
    if (*args).kind != STRING || !matches!((*args.add(1)).kind, LIST | UNKNOWN) {
        (v.message)(h.invalid_argument);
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
                    (h.item_error)(index);
                    return;
                }
                index += 1;
                item = (*item).next;
            }
        }
    }
    let program = (*args).data.string;
    if program.is_null() || *program == 0 {
        (v.message)(h.spawn_failed);
        return;
    }
    let argv = (v.malloc)((count as usize + 2) * size_of::<*mut u8>()).cast::<*mut u8>();
    *argv = duplicate(v, program);
    let mut index = 1;
    // Empty Native string values use the shared unchecked getter buffer.
    let mut buffer = [0u8; 65];
    if count > 0 {
        let mut item = (*list).first;
        while !item.is_null() {
            let text = reovim_tv_get_string_buf_chk(
                h.values,
                ptr::addr_of!((*item).value),
                buffer.as_mut_ptr(),
            );
            *argv.add(index) = duplicate(v, if text.is_null() { v.empty } else { text });
            index += 1;
            item = (*item).next;
        }
    }
    *argv.add(index) = ptr::null_mut();
    let channel = (h.job_start)(argv, ptr::addr_of_mut!((*ret).data.number));
    if !channel.is_null() {
        (h.create_event)(channel, ptr::null());
    }
});
builtin!(reovim_deprecated_rpcstop, (h, args, ret, data), {
    (*ret).kind = NUMBER;
    (*ret).data.number = 0;
    if (h.secure)() {
        return;
    }
    if (*args).kind != NUMBER {
        ((*h.values).message)(h.invalid_argument);
        return;
    }
    let id = (*args).data.number as u64;
    if !(h.find_job)(id, false).is_null() {
        (h.jobstop)(args, ret, data);
    } else {
        let mut error = ptr::null();
        (*ret).data.number = i64::from((h.close_rpc)(id, &mut error));
        if (*ret).data.number == 0 {
            ((*h.values).message)(error);
        }
    }
});
builtin!(reovim_deprecated_termopen, (h, args, ret, data), {
    if (h.secure)() {
        return;
    }
    let v = &*h.values;
    let must_free = (*args.add(1)).kind == UNKNOWN;
    if must_free {
        (*args.add(1)).kind = DICT;
        (*args.add(1)).data.dict = reovim_tv_dict_alloc(h.values);
    }
    if (*args.add(1)).kind != DICT {
        (h.expected_dict)();
        return;
    }
    reovim_tv_dict_add_bool(
        h.values,
        (*args.add(1)).data.dict,
        c"term".as_ptr().cast(),
        4,
        1,
    );
    (h.jobstart)(args, ret, data);
    if must_free {
        reovim_tv_dict_free(h.values, (*args.add(1)).data.dict);
    }
    let _ = v;
});
builtin!(reovim_deprecated_last_buffer_nr, (h, _args, ret, _data), {
    let mut number = 0;
    let mut buffer = *h.first_buffer;
    while !buffer.is_null() {
        number = number.max(*buffer.byte_add(h.buffer_number).cast::<i32>());
        buffer = *buffer.byte_add(h.buffer_next).cast::<*mut c_void>();
    }
    (*ret).data.number = number as i64;
});
