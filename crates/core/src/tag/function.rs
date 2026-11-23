//! Tagfunc arguments and returned dictionaries share canonical Rust value owners.
use crate::{
    cursor::CursorHost,
    garray::GArray,
    value::{
        self, Callback, Value, ValueHost, expression::evaluator::EvaluatorHost, mbyte::Position,
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct FunctionHost {
    pub values: *const ValueHost,
    pub evaluator: *const EvaluatorHost,
    pub cursor: *const CursorHost,
    pub message: *const crate::message::Host,
    pub buffer: *const *mut c_void,
    pub window: *const *mut c_void,
    pub buffer_option: usize,
    pub buffer_callback: usize,
    pub window_stack: usize,
    pub stack_size: usize,
    pub stack_user: usize,
    pub window_length: usize,
    pub window_index: usize,
    pub window_cursor: usize,
    pub at_cursor: *const bool,
}
unsafe fn invalid(h: &FunctionHost) {
    unsafe {
        crate::message::reovim_emsg(
            ((*(*h.message).prompt_input).translate)(
                c"E987: Invalid return value from tagfunc".as_ptr().cast(),
            ),
            h.message,
        );
    }
}
#[inline]
unsafe fn key_type(key: *const u8) -> u8 {
    unsafe {
        match *key {
            b'n' if *key.add(1) == b'a'
                && *key.add(2) == b'm'
                && *key.add(3) == b'e'
                && *key.add(4) == 0 =>
            {
                1
            }
            b'f' if *key.add(1) == b'i'
                && *key.add(2) == b'l'
                && *key.add(3) == b'e'
                && *key.add(4) == b'n'
                && *key.add(5) == b'a'
                && *key.add(6) == b'm'
                && *key.add(7) == b'e'
                && *key.add(8) == 0 =>
            {
                2
            }
            b'c' if *key.add(1) == b'm' && *key.add(2) == b'd' && *key.add(3) == 0 => 3,
            b'k' if *key.add(1) == b'i'
                && *key.add(2) == b'n'
                && *key.add(3) == b'd'
                && *key.add(4) == 0 =>
            {
                4
            }
            _ => 0,
        }
    }
}
#[inline]
unsafe fn copy_string(out: *mut u8, source: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(source);
        ptr::copy_nonoverlapping(source, out, n + 1);
        out.add(n)
    }
}
unsafe fn run(
    h: &FunctionHost,
    pat: *mut u8,
    ga: *mut GArray,
    count: *mut i32,
    flags: i32,
    filename: *mut u8,
) -> i32 {
    unsafe {
        let v = &*h.values;
        let win = (*h.window).cast::<u8>();
        let len = *win.add(h.window_length).cast::<i32>();
        let mut tag = ptr::null_mut();
        if len > 0 {
            let index = *win.add(h.window_index).cast::<i32>();
            tag = win
                .add(h.window_stack)
                .add((if index == len { index - 1 } else { index }) as usize * h.stack_size);
        }
        let buffer = (*h.buffer).cast::<u8>();
        if **buffer.add(h.buffer_option).cast::<*mut u8>() == 0
            || (*buffer.add(h.buffer_callback).cast::<Callback>()).kind == 0
        {
            return 0;
        }
        let mut args = MaybeUninit::<[Value; 4]>::uninit();
        let argv = args.as_mut_ptr().cast::<Value>();
        let mut flags_string = [0u8; 4];
        (*argv).kind = 2;
        (*argv).data.string = pat;
        (*argv.add(1)).kind = 2;
        let dict = value::reovim_tv_dict_alloc_lock(h.values, 2);
        if flags & 64 == 0 && !tag.is_null() {
            let data = *tag.add(h.stack_user).cast::<*mut u8>();
            if !data.is_null() {
                value::reovim_tv_dict_add_str_len(
                    h.values,
                    dict,
                    c"user_data".as_ptr().cast(),
                    9,
                    data,
                    -1,
                );
            }
        }
        if !filename.is_null() {
            value::reovim_tv_dict_add_str_len(
                h.values,
                dict,
                c"buf_ffname".as_ptr().cast(),
                10,
                filename,
                -1,
            );
        }
        (*dict).refs += 1;
        (*argv.add(2)).kind = 5;
        (*argv.add(2)).data.dict = dict;
        (*argv.add(3)).kind = 0;
        let mut n = 0;
        if *h.at_cursor {
            flags_string[n] = b'c';
            n += 1;
        }
        if flags & 64 != 0 {
            flags_string[n] = b'i';
            n += 1;
        }
        if flags & 4 != 0 {
            flags_string[n] = b'r';
        }
        (*argv.add(1)).data.string = flags_string.as_mut_ptr();
        let saved = *(*h.window)
            .cast::<u8>()
            .add(h.window_cursor)
            .cast::<Position>();
        let mut returned = MaybeUninit::<Value>::uninit();
        let ret = returned.as_mut_ptr();
        let called = value::expression::evaluator::reovim_callback_call(
            h.evaluator,
            (*h.buffer).cast::<u8>().add(h.buffer_callback).cast(),
            3,
            argv,
            ret,
        );
        *(*h.window)
            .cast::<u8>()
            .add(h.window_cursor)
            .cast::<Position>() = saved;
        crate::cursor::reovim_check_cursor(*h.window, h.cursor);
        (*dict).refs -= 1;
        if !called {
            return 0;
        }
        if (*ret).kind == 8 && (*ret).data.small == 0 {
            value::clear_value(v, ret);
            return 2;
        }
        if (*ret).kind != 4 || (*ret).data.list.is_null() {
            value::clear_value(v, ret);
            invalid(h);
            return 0;
        }
        let names_only = flags & 2 != 0;
        let mut item = (*(*ret).data.list).first;
        let mut total = 0;
        let result = 1;
        while !item.is_null() {
            let tv = ptr::addr_of_mut!((*item).value);
            if (*tv).kind != 5 {
                invalid(h);
                break;
            }
            let d = (*tv).data.dict;
            let mut size = 2;
            let mut fields = [ptr::null_mut::<u8>(); 4];
            let mut extra = false;
            value::each_dict(v, d, |_, di| {
                let tv = ptr::addr_of_mut!((*di).value);
                if (*tv).kind != 2 || (*tv).data.string.is_null() {
                    return true;
                }
                let string = (*tv).data.string;
                let key = value::dict_key(di);
                if !names_only {
                    size += crate::text::length(string) + 1;
                }
                let kind = key_type(key);
                if kind != 0 {
                    fields[(kind - 1) as usize] = string;
                }
                if !names_only && (kind == 0 || kind == 4) {
                    extra = true;
                }
                if !names_only && kind == 0 {
                    size += crate::text::length(key) + 1;
                }
                true
            });
            if fields[..3].iter().any(|p| p.is_null()) {
                invalid(h);
                break;
            }
            if extra {
                size += 2;
            }
            let record;
            if names_only {
                let size = crate::text::length(fields[0]) + 1;
                record = (v.malloc)(size).cast::<u8>();
                ptr::copy_nonoverlapping(fields[0], record, size);
            } else {
                record = (v.malloc)(size + 2).cast::<u8>();
                *record = 3;
                *record.add(1) = 2;
                let mut out = copy_string(record.add(2), fields[0]);
                *out = b'\t';
                out = copy_string(out.add(1), fields[1]);
                *out = b'\t';
                out = copy_string(out.add(1), fields[2]);
                if extra {
                    *out = b';';
                    *out.add(1) = b'"';
                    *out.add(2) = 0;
                    out = out.add(2);
                    if !fields[3].is_null() {
                        *out = b'\t';
                        out = copy_string(out.add(1), fields[3]);
                    }
                    value::each_dict(v, d, |_, di| {
                        let tv = ptr::addr_of_mut!((*di).value);
                        if (*tv).kind != 2 || (*tv).data.string.is_null() {
                            return true;
                        }
                        let key = value::dict_key(di);
                        if key_type(key) != 0 {
                            return true;
                        }
                        *out = b'\t';
                        out = copy_string(out.add(1), key);
                        *out = b':';
                        out = copy_string(out.add(1), (*tv).data.string);
                        true
                    });
                }
            }
            crate::garray::reovim_ga_grow(v.array, ga, 1);
            *(*ga).data.cast::<*mut u8>().add((*ga).len as usize) = record;
            (*ga).len += 1;
            total += 1;
            item = (*item).next;
        }
        value::clear_value(v, ret);
        *count = total;
        result
    }
}
/// # Safety
/// Callback arguments/return values obey Native reference counts and owned-record lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tag_function(
    pat: *mut u8,
    ga: *mut GArray,
    count: *mut i32,
    flags: i32,
    filename: *mut u8,
    host: *const FunctionHost,
) -> i32 {
    unsafe { run(&*host, pat, ga, count, flags, filename) }
}
crate::foundations::layout!(
    reovim_tag_function_layout,
    FunctionHost {
        values,
        evaluator,
        cursor,
        message,
        buffer,
        window,
        buffer_option,
        buffer_callback,
        window_stack,
        stack_size,
        stack_user,
        window_length,
        window_index,
        window_cursor,
        at_cursor
    }
);
