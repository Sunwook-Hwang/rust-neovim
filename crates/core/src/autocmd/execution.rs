//! Active iterator and callback payloads preserve vector reallocation and oneshot ordering.
use super::{
    field,
    registration::{ActiveCommand, RegistrationHost},
    registry, snprintf,
};
use crate::{
    api::autocmd::Command,
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    garray::string_len,
    value::{Callback, Payload, Value, expression::evaluator::parser::ScriptContext},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct ExecutionHost {
    pub registration: *const RegistrationHost,
    pub interrupted: *const bool,
    pub nested: *mut bool,
    pub script: *mut ScriptContext,
    pub stack_name: usize,
    pub stack_info: usize,
    pub matched: *const *mut u8,
    pub number: *const i32,
    pub response_changed: *mut bool,
    pub response_event: i32,
}
unsafe fn registry(h: &ExecutionHost) -> &registry::RegistryHost {
    unsafe { &*(*(*h.registration).groups).registry }
}
unsafe fn borrowed(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() { 0 } else { string_len(text) },
        }
    }
}
unsafe fn event_string(h: &ExecutionHost, event: i32) -> ApiString {
    unsafe {
        let metadata = &*(*(*h.registration).groups).metadata;
        if event >= 0 && event < metadata.count {
            let entry = &*metadata.names.add(event as usize);
            ApiString {
                data: entry.name.cast_mut(),
                size: entry.length,
            }
        } else {
            ApiString {
                data: c"Unknown".as_ptr().cast_mut().cast(),
                size: 7,
            }
        }
    }
}
struct CallbackSnapshot {
    pattern: *mut crate::api::autocmd::Pattern,
    id: i64,
    callback: Callback,
}
unsafe fn callback_snapshot(ac: *const Command) -> CallbackSnapshot {
    unsafe {
        CallbackSnapshot {
            pattern: (*ac).pattern,
            id: (*ac).id,
            callback: (*ac).callback,
        }
    }
}
fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: value },
    }
}
unsafe fn string(text: *const u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: borrowed(text),
            },
        }
    }
}
pub(super) unsafe fn duplicate(h: &ExecutionHost, text: *const u8) -> *mut u8 {
    unsafe { duplicate_with_size(h, text).0 }
}
pub(super) unsafe fn duplicate_with_size(h: &ExecutionHost, text: *const u8) -> (*mut u8, usize) {
    unsafe {
        if text.is_null() {
            return (ptr::null_mut(), 0);
        }
        let size = string_len(text) + 1;
        let p = ((*registry(h).arrays).alloc)(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, size);
        (p, size)
    }
}
pub(super) unsafe fn stack_entry(h: &ExecutionHost) -> *mut u8 {
    unsafe {
        let r = &*h.registration;
        let stack = &*r.stack;
        debug_assert!(stack.len > 0);
        stack.data.add((stack.len as usize - 1) * r.stack_item)
    }
}
pub(super) unsafe fn next(h: &ExecutionHost, apc: *mut ActiveCommand) {
    unsafe {
        let entry = stack_entry(h);
        let commands = registry(h).commands.add((*apc).event as usize);
        debug_assert!((*apc).size <= (*commands).size);
        let mut i = (*apc).index;
        while i < (*apc).size && !*h.interrupted {
            let ac = (*commands).items.add(i);
            let pat = (*ac).pattern;
            if pat.is_null() {
                i += 1;
                continue;
            }
            if pat != (*apc).last_pattern {
                if (*apc).group != -3 && (*apc).group != (*pat).group {
                    i += 1;
                    continue;
                }
                let matches = if (*pat).buffer == 0 {
                    super::retired::match_file_pat(
                        ptr::null_mut(),
                        ptr::addr_of_mut!((*pat).regex),
                        (*apc).filename,
                        (*apc).shortname,
                        (*apc).tail,
                        (*pat).allow_dirs as i32,
                    )
                } else {
                    (*pat).buffer == (*apc).buffer
                };
                if !matches {
                    i += 1;
                    continue;
                }
                let name = event_string(h, (*apc).event);
                let format = super::retired::reovim_autocmd_translate(
                    c"%s Autocommands for \"%s\"".as_ptr().cast(),
                );
                let size = string_len(format) + name.size + (*pat).len as usize + 1;
                let text = ((*registry(h).arrays).alloc)(size).cast::<u8>();
                snprintf(text, size, format, name.data, (*pat).pattern);
                if *(*h.registration).verbose >= 8 {
                    super::retired::reovim_autocmd_execution_verbose(0, ptr::null());
                    super::retired::reovim_autocmd_execution_verbose(1, text);
                    super::retired::reovim_autocmd_execution_verbose(2, ptr::null());
                }
                let old = field::<*mut u8>(entry.cast(), h.stack_name);
                ((*registry(h).arrays).free)((*old).cast());
                *old = text;
                *field::<*mut ActiveCommand>(entry.cast(), h.stack_info) = apc;
            }
            (*apc).last_pattern = pat;
            (*apc).index = i;
            super::retired::line_breakcheck();
            return;
        }
        let name = field::<*mut u8>(entry.cast(), h.stack_name);
        ((*registry(h).arrays).free)((*name).cast());
        *name = ptr::null_mut();
        *field::<*mut ActiveCommand>(entry.cast(), h.stack_info) = ptr::null_mut();
        (*apc).last_pattern = ptr::null_mut();
        (*apc).index = usize::MAX;
    }
}
unsafe fn callback(h: &ExecutionHost, ac: &CallbackSnapshot, apc: *const ActiveCommand) -> bool {
    unsafe {
        let mut cb = ac.callback;
        if cb.kind == 3 {
            let mut pairs = [MaybeUninit::<ApiPair>::uninit(); 7];
            let mut size = 0;
            let mut put = |key: &'static core::ffi::CStr, value: ApiObject| {
                pairs[size].write(ApiPair {
                    key: ApiString {
                        data: key.as_ptr().cast_mut().cast(),
                        size: key.to_bytes().len(),
                    },
                    value,
                });
                size += 1;
            };
            put(c"id", integer(ac.id));
            put(
                c"event",
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: event_string(h, (*apc).event),
                    },
                },
            );
            put(c"file", string((*apc).original_file));
            put(c"match", string(*h.matched));
            put(c"buf", integer(*h.number as i64));
            if !(*apc).data.is_null() {
                put(c"data", *(*apc).data);
            }
            let group = (*ac.pattern).group;
            match group {
                -2 => std::process::abort(),
                -1 | -3 | -4 => {}
                _ => put(c"group", integer(group as i64)),
            }
            let mut arg = ApiObject {
                kind: 6,
                data: ApiData {
                    dict: ApiDict {
                        size,
                        capacity: 7,
                        items: pairs.as_mut_ptr().cast(),
                    },
                },
            };
            let result = super::retired::nlua_call_ref(
                cb.data.lua_ref,
                ptr::null(),
                ApiArray {
                    size: 1,
                    capacity: 1,
                    items: &mut arg,
                },
                1,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            result.kind == 1 && result.data.boolean
        } else {
            let mut args = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            let mut ret = args;
            crate::value::expression::evaluator::retired::hosts::expression_callback_call(
                &mut cb, 0, &mut args, &mut ret,
            );
            false
        }
    }
}
unsafe fn getnext(h: &ExecutionHost, apc: *mut ActiveCommand) -> *mut u8 {
    unsafe {
        let commands = registry(h).commands.add((*apc).event as usize);
        next(h, apc);
        if (*apc).last_pattern.is_null() {
            return ptr::null_mut();
        }
        debug_assert!((*apc).index < (*commands).size);
        let ac = (*commands).items.add((*apc).index);
        debug_assert!(!(*ac).pattern.is_null());
        let mut oneshot = (*ac).once;
        if *(*h.registration).verbose >= 9 {
            super::retired::reovim_autocmd_execution_verbose(3, ptr::null());
            let text = registry::reovim_autocmd_handler_string(ac, registry(h));
            super::retired::reovim_autocmd_execution_verbose(4, text);
            ((*registry(h).arrays).free)(text.cast());
            super::retired::reovim_autocmd_execution_verbose(5, ptr::null());
        }
        *h.nested = (*ac).nested;
        *h.script = (*ac).script;
        (*apc).script = *h.script;
        let result = if !(*ac).command.is_null() {
            duplicate(h, (*ac).command)
        } else {
            // Callback may grow the vector. Copy its live owner and reacquire the slot afterwards.
            let copy = callback_snapshot(ac);
            if oneshot {
                (*ac).pattern = ptr::null_mut();
            }
            let remove = callback(h, &copy, apc);
            if oneshot {
                (*(*commands).items.add((*apc).index)).pattern = copy.pattern;
            }
            oneshot |= remove;
            let empty = ((*registry(h).arrays).alloc)(1).cast::<u8>();
            *empty = 0;
            empty
        };
        if oneshot {
            registry::release(registry(h), (*commands).items.add((*apc).index));
        }
        if (*apc).index < (*apc).size {
            (*apc).index += 1;
        } else {
            (*apc).index = usize::MAX;
        }
        result
    }
}
unsafe fn has(h: &ExecutionHost, event: i32, short: *mut u8, buf: *mut c_void) -> bool {
    unsafe {
        let tail = super::retired::path_tail(short);
        let fname = super::retired::FullName_save(short, false);
        if fname.is_null() {
            return false;
        }
        // BACKSLASH_IN_FILENAME: forward_slash() on a copy of the short name and on fname.
        #[cfg(windows)]
        let short = {
            let short = duplicate(h, short);
            super::retired::forward_slash(short);
            super::retired::forward_slash(fname);
            short
        };
        let commands = registry(h).commands.add(event as usize);
        let mut i = 0;
        let mut result = false;
        while i < (*commands).size {
            let pat = (*(*commands).items.add(i)).pattern;
            if !pat.is_null()
                && (if (*pat).buffer == 0 {
                    super::retired::match_file_pat(
                        ptr::null_mut(),
                        ptr::addr_of_mut!((*pat).regex),
                        fname,
                        short,
                        tail,
                        (*pat).allow_dirs as i32,
                    )
                } else {
                    !buf.is_null()
                        && (*pat).buffer
                            == *field::<i32>(
                                buf,
                                (*(*(*h.registration).groups).metadata).buffer_number,
                            )
                })
            {
                result = true;
                break;
            }
            i += 1;
        }
        ((*registry(h).arrays).free)(fname.cast());
        #[cfg(windows)]
        ((*registry(h).arrays).free)(short.cast());
        result
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host/editor states and input pointers follow Native active autocommand lifetime rules.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const ExecutionHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
export!(reovim_autocmd_next,(apc:*mut ActiveCommand)->(),h,{next(h,apc)});
export!(reovim_autocmd_callback,(ac:*const Command,apc:*const ActiveCommand)->bool,h,{callback(h,&callback_snapshot(ac),apc)});
export!(reovim_autocmd_getnext,(_c:i32,cookie:*mut c_void,_indent:i32,_concat:bool)->*mut u8,h,{getnext(h,cookie.cast())});
export!(reovim_autocmd_has_match,(event:i32,short:*mut u8,buf:*mut c_void)->bool,h,{has(h,event,short,buf)});
export!(reovim_autocmd_termresponse,(sequence:ApiString)->(),h,{
 let mut pair=ApiPair{key:ApiString{data:c"sequence".as_ptr().cast_mut().cast(),size:8},value:ApiObject{kind:4,data:ApiData{string:sequence}}};
 let mut data=ApiObject{kind:6,data:ApiData{dict:ApiDict{size:1,capacity:1,items:&mut pair}}};
 super::retired::apply_autocmds_group(h.response_event,ptr::null_mut(),ptr::null_mut(),true,-3,ptr::null_mut(),ptr::null_mut(),&mut data);*h.response_changed=true;
});
crate::foundations::layout!(
    reovim_autocmd_execution_layout,
    ExecutionHost {
        registration,
        interrupted,
        nested,
        script,
        stack_name,
        stack_info,
        matched,
        number,
        response_changed,
        response_event
    }
);
