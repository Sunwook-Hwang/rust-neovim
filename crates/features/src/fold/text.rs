//! Foldtext control keeps evaluator reentry, API values and Native allocator ownership.
use super::{retired, *};
use crate::{
    decoration::{ApiData, ApiError, ApiObject, NativeVec, VirtChunk},
    value::Value,
};
#[repr(C)]
pub struct TextState {
    pub error: bool,
    pub window: *mut c_void,
    pub line: i32,
    pub entered: bool,
}
use crate::ffi::libc_ext::snprintf;
unsafe fn white(p: *mut u8) -> *mut u8 {
    unsafe { crate::text::reovim_text_skipwhite(p) }
}
fn iswhite(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
unsafe fn window() -> *mut c_void {
    unsafe { *super::host::current() }
}
unsafe fn line(lnum: i32) -> *mut u8 {
    unsafe {
        retired::ml_get_buf(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
            lnum,
        )
    }
}
unsafe fn free(p: *mut u8) {
    unsafe {
        reovim_base::array_host::free(p.cast());
    }
}
unsafe fn cleanup(base: *mut u8) {
    unsafe {
        let w = window();
        let cms = white(
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::buf::COMMENTSTRING),
        );
        let mut start_len = garray::string_len(cms);
        while start_len > 0 && iswhite(*cms.add(start_len - 1)) {
            start_len -= 1;
        }
        let mut end = crate::ffi::libc_ext::strstr(cms, c"%s".as_ptr().cast());
        let mut end_len = 0;
        if !end.is_null() {
            end_len = start_len.wrapping_sub(end.offset_from(cms) as usize);
            start_len = end.offset_from(cms) as usize;
            while start_len > 0 && iswhite(*cms.add(start_len - 1)) {
                start_len -= 1;
            }
            let after = white(end.add(2));
            end_len = end_len.wrapping_sub(after.offset_from(end) as usize);
            end = after;
        }
        parse_markers(w);
        let (mut did_start, mut did_end) = (false, false);
        let mut s = base;
        while *s != 0 {
            let mut len = if (*retired::foldstartmarkerlen.get() == 0
                || *s
                    == **reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                        .field(reovim_state::typed_refs::win::FOLDMARKER))
                && crate::ffi::libc_ext::strncmp(
                    s.cast(),
                    (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                        .field(reovim_state::typed_refs::win::FOLDMARKER))
                    .cast(),
                    *retired::foldstartmarkerlen.get(),
                ) == 0
            {
                *retired::foldstartmarkerlen.get()
            } else if (*retired::foldendmarkerlen.get() == 0
                || *s == **retired::foldendmarker.get())
                && crate::ffi::libc_ext::strncmp(
                    s.cast(),
                    (*retired::foldendmarker.get()).cast(),
                    *retired::foldendmarkerlen.get(),
                ) == 0
            {
                *retired::foldendmarkerlen.get()
            } else {
                0
            };
            if len > 0 {
                if (*s.add(len)).is_ascii_digit() {
                    len += 1;
                }
                let mut p = s;
                while p > base && iswhite(*p.sub(1)) {
                    p = p.sub(1);
                }
                if p.offset_from(base) as usize >= start_len
                    && crate::ffi::libc_ext::strncmp(p.sub(start_len).cast(), cms.cast(), start_len)
                        == 0
                {
                    len += s.offset_from(p) as usize + start_len;
                    s = p.sub(start_len);
                }
            } else if !end.is_null() {
                if !did_start
                    && start_len > 0
                    && *s == *cms
                    && crate::ffi::libc_ext::strncmp(s.cast(), cms.cast(), start_len) == 0
                {
                    len = start_len;
                    did_start = true;
                } else if !did_end
                    && end_len > 0
                    && *s == *end
                    && crate::ffi::libc_ext::strncmp(s.cast(), end.cast(), end_len) == 0
                {
                    len = end_len;
                    did_end = true;
                }
            }
            if len != 0 {
                while iswhite(*s.add(len)) {
                    len += 1;
                }
                ptr::copy(s.add(len), s, garray::string_len(s.add(len)) + 1);
            } else {
                s = s.add(if *s < 0x80 && *s.add(1) < 0x80 {
                    1
                } else {
                    retired::utfc_ptr2len(s) as usize
                });
            }
        }
    }
}
pub(super) unsafe fn get_text(
    w: *mut c_void,
    first: i32,
    last: i32,
    info: FoldInfo,
    buf: *mut u8,
    vt: *mut NativeVec<VirtChunk>,
) -> *mut u8 {
    unsafe {
        let mut result = ptr::null_mut();
        let state = retired::reovim_fold_text_state.get();
        let saved_error = *crate::startup::globals_retired::did_emsg
            .get()
            .cast_const()
            .cast::<i32>();
        if (*state).window.is_null()
            || (*state).window != w
            || (*state).line > first
            || (*state).line == 0
        {
            (*state).error = false;
        }
        if !(*state).error {
            *crate::startup::globals_retired::did_emsg
                .get()
                .cast::<i32>() = 0;
        }
        if **reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FOLDTEXT)
            .cast::<*const u8>()
            != 0
        {
            let mut dashes = [b'-'; 22];
            let level = info.level.min(21);
            dashes[level as usize] = 0;
            retired::reovim_fold_native_set_number(retired::VV_FOLDSTART, first as i64);
            retired::reovim_fold_native_set_number(retired::VV_FOLDEND, last as i64);
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_FOLDDASHES,
                dashes.as_ptr(),
                level as isize,
            );
            retired::reovim_fold_native_set_number(retired::VV_FOLDLEVEL, level as i64);
            if !(*state).error {
                let current = super::host::current().cast_mut();
                let saved_window = *current;
                let saved_context = *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast_const()
                    .cast::<crate::value::abi_types::ScriptContext>();
                *current = w;
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>() =
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast();
                *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast::<crate::value::abi_types::ScriptContext>() =
                    *field(w, retired::W_P_SCRIPT_CTX_FOLDTEXT);
                *crate::startup::globals_retired::emsg_off
                    .get()
                    .cast::<i32>() += 1;
                let mut object = ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                };
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_foldtext(
                    w,
                    ptr::addr_of_mut!(object).cast(),
                );
                if object.kind == 5 {
                    let mut error = ApiError {
                        kind: -1,
                        message: ptr::null_mut(),
                    };
                    *vt = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_parse_virt_text(
                        object.data.array,
                        &mut error,
                        ptr::null_mut(),
                    );
                    if error.kind == -1 {
                        *buf = 0;
                        result = buf;
                    }
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(
                        &mut error,
                    );
                } else if object.kind == 4 {
                    result = object.data.string.data;
                    object = ApiObject {
                        kind: 0,
                        data: ApiData { integer: 0 },
                    };
                }
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_free_object_native(object);
                *crate::startup::globals_retired::emsg_off
                    .get()
                    .cast::<i32>() -= 1;
                if result.is_null()
                    || *crate::startup::globals_retired::did_emsg
                        .get()
                        .cast_const()
                        .cast::<i32>()
                        != 0
                {
                    (*state).error = true;
                }
                *current = saved_window;
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>() =
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast();
                *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast::<crate::value::abi_types::ScriptContext>() = saved_context;
            }
            (*state).line = first;
            (*state).window = w;
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_FOLDDASHES,
                ptr::null(),
                -1,
            );
            if *crate::startup::globals_retired::did_emsg
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
                && saved_error != 0
            {
                *crate::startup::globals_retired::did_emsg
                    .get()
                    .cast::<i32>() = saved_error;
            }
            if !result.is_null() {
                let mut p = result;
                while *p != 0 {
                    let len = if *p < 0x80 && *p.add(1) < 0x80 {
                        1
                    } else {
                        retired::utfc_ptr2len(p)
                    };
                    if len > 1 {
                        if !retired::vim_isprintc(crate::utf8::reovim_utf_ptr2char(p)) {
                            break;
                        }
                        p = p.add(len as usize);
                    } else if *p == b'\t' {
                        *p = b' ';
                        p = p.add(1);
                    } else if crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells(p) > 1 {
                        break;
                    } else {
                        p = p.add(1);
                    }
                }
                if *p != 0 {
                    let translated =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_transstr(result, true);
                    free(result);
                    result = translated;
                }
            }
        }
        if result.is_null() {
            let count = last - first + 1;
            snprintf(
                buf,
                51,
                retired::reovim_fold_native_text_plural(false, count),
                count,
            );
            result = buf;
        }
        result
    }
}
pub(super) unsafe fn builtin(result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let first = retired::reovim_fold_native_text_number(retired::VV_FOLDSTART) as i32;
        let last = retired::reovim_fold_native_text_number(retired::VV_FOLDEND) as i32;
        let dashes = retired::reovim_fold_native_text_string(retired::VV_FOLDDASHES);
        if first > 0
            && last
                <= *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::buf::LINES)
        {
            let mut n = first;
            while n < last {
                if *white(line(n)) != 0 {
                    break;
                }
                n += 1;
            }
            let mut s = white(line(n));
            if *s == b'/' && (*s.add(1) == b'*' || *s.add(1) == b'/') {
                s = white(s.add(2));
                if *white(s) == 0 && n + 1 < last {
                    s = white(line(n + 1));
                    if *s == b'*' {
                        s = white(s.add(1));
                    }
                }
            }
            let count = last - first + 1;
            let fmt = retired::reovim_fold_native_text_plural(true, count);
            let text_length = garray::string_len(s);
            let size = garray::string_len(fmt) + garray::string_len(dashes) + 20 + text_length;
            let r = reovim_base::array_host::alloc(size).cast::<u8>();
            snprintf(r, size, fmt, dashes, count);
            let prefix = garray::string_len(r);
            ptr::copy_nonoverlapping(s, r.add(prefix), text_length + 1);
            cleanup(r.add(prefix));
            (*result).data.string = r;
        }
    }
}
pub(super) unsafe fn builtin_result(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let state = retired::reovim_fold_text_state.get();
        if (*state).entered {
            return;
        }
        (*state).entered = true;
        let n = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args).max(0);
        let info = reovim_fold_info(window(), n);
        if info.lines > 0 {
            let mut buf = [0u8; 51];
            let mut vt = NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
            let mut text = get_text(
                window(),
                n,
                n + info.lines - 1,
                info,
                buf.as_mut_ptr(),
                &mut vt,
            );
            if text == buf.as_mut_ptr() {
                let size = garray::string_len(text) + 1;
                let allocated = reovim_base::array_host::alloc(size).cast::<u8>();
                ptr::copy_nonoverlapping(text, allocated, size);
                text = allocated;
            }
            if vt.size > 0 {
                debug_assert_eq!(*text, 0);
                let mut i = 0;
                while i < vt.size {
                    let mut attr = 0;
                    let chunk =
                        crate::upcalls_l4_display::reovim_upcall_l4d_decor_next_virt_text_chunk(
                            vt, &mut i, &mut attr,
                        );
                    if chunk.is_null() {
                        break;
                    }
                    let concatenated =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_concat_str(text, chunk);
                    free(text);
                    text = concatenated;
                }
            }
            crate::upcalls_l4_display::reovim_upcall_l4d_decor_clear_virttext(&mut vt);
            (*result).data.string = text;
        }
        (*state).entered = false;
    }
}
