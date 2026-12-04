//! Active iterator and callback payloads preserve vector reallocation and oneshot ordering.
use super::{field, registration::ActiveCommand, registry, snprintf};
use crate::{
    garray::string_len,
    script::api_object::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    value::abi_types::{Command, Pattern},
    value::{Callback, Payload, Value, abi_types::ScriptContext},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
unsafe fn borrowed(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() { 0 } else { string_len(text) },
        }
    }
}
unsafe fn event_string(event: i32) -> ApiString {
    unsafe {
        if (0..super::COUNT).contains(&event) {
            let entry = &*super::NAMES.add(event as usize);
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
    pattern: *mut crate::value::abi_types::Pattern,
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
pub(super) unsafe fn duplicate(text: *const u8) -> *mut u8 {
    unsafe { duplicate_with_size(text).0 }
}
pub(super) unsafe fn duplicate_with_size(text: *const u8) -> (*mut u8, usize) {
    unsafe {
        if text.is_null() {
            return (ptr::null_mut(), 0);
        }
        let size = string_len(text) + 1;
        let p = (*crate::autocmd::registry::ARRAYS).alloc(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, size);
        (p, size)
    }
}
pub(super) unsafe fn stack_entry() -> *mut u8 {
    unsafe {
        let stack = &*crate::autocmd::registration::STACK;
        debug_assert!(stack.len > 0);
        stack
            .data
            .add((stack.len as usize - 1) * crate::autocmd::registration::STACK_ITEM)
    }
}
#[inline]
unsafe fn match_pattern(pat: *mut Pattern, fname: *mut u8, short: *mut u8, tail: *mut u8) -> bool {
    unsafe {
        let kind = (*pat).allow_dirs;
        if kind < 0 {
            if tail.is_null() {
                return false;
            }
            let tail_bytes = core::slice::from_raw_parts(tail, string_len(tail));
            // Fast path is only provably equivalent to the regex path when both pattern
            // (already plain ASCII) and target are pure ASCII without embedded newlines
            // (avoiding Unicode case-fold mismatches like U+212A/U+017F and combining marks).
            if tail_bytes.is_ascii() && !tail_bytes.contains(&b'\n') {
                if kind == super::registration::FAST_PAT_ANY {
                    return true;
                }
                let pat_bytes = core::slice::from_raw_parts((*pat).pattern, (*pat).len as usize);
                let ic = *(&raw const crate::startup::globals_retired::p_fic).cast::<i32>() != 0;
                return match kind {
                    super::registration::FAST_PAT_LITERAL => {
                        if ic {
                            tail_bytes.eq_ignore_ascii_case(pat_bytes)
                        } else {
                            tail_bytes == pat_bytes
                        }
                    }
                    super::registration::FAST_PAT_SUFFIX => {
                        let s = &pat_bytes[1..];
                        tail_bytes.len() >= s.len()
                            && if ic {
                                tail_bytes[tail_bytes.len() - s.len()..].eq_ignore_ascii_case(s)
                            } else {
                                &tail_bytes[tail_bytes.len() - s.len()..] == s
                            }
                    }
                    super::registration::FAST_PAT_PREFIX => {
                        let p = &pat_bytes[..pat_bytes.len() - 1];
                        tail_bytes.len() >= p.len()
                            && if ic {
                                tail_bytes[..p.len()].eq_ignore_ascii_case(p)
                            } else {
                                &tail_bytes[..p.len()] == p
                            }
                    }
                    _ => false,
                };
            }
            if (*pat).regex.is_null() {
                let Some((prog, _)) = super::registration::intern_or_compile_regex(
                    (*pat).pattern,
                    (*pat).len as usize,
                ) else {
                    return false;
                };
                (*pat).regex = prog;
            }
            super::registration::REGEX_EXECS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            return super::retired::match_file_pat(
                ptr::null_mut(),
                ptr::addr_of_mut!((*pat).regex),
                fname,
                short,
                tail,
                0,
            );
        }
        super::registration::REGEX_EXECS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        super::retired::match_file_pat(
            ptr::null_mut(),
            ptr::addr_of_mut!((*pat).regex),
            fname,
            short,
            tail,
            kind as i32,
        )
    }
}

/// Copies the non-null NUL-terminated `names` into one allocation. Returns
/// the allocation (free it once) and each copy, null where the input was null.
pub(super) unsafe fn pack_names<const N: usize>(names: [*mut u8; N]) -> (*mut u8, [*mut u8; N]) {
    unsafe {
        let lens = names.map(|n| if n.is_null() { 0 } else { string_len(n) + 1 });
        let base = (*crate::autocmd::registry::ARRAYS)
            .alloc(lens.iter().sum::<usize>().max(1))
            .cast::<u8>();
        let mut out = [ptr::null_mut(); N];
        let mut at = base;
        for i in 0..N {
            if !names[i].is_null() {
                ptr::copy_nonoverlapping(names[i], at, lens[i]);
                out[i] = at;
                at = at.add(lens[i]);
            }
        }
        (base, out)
    }
}

/// Clears the current entry's borrowed name and drops the reference it held
/// on `(*apc).last_pattern`.
pub(super) unsafe fn release_stack_name(apc: *const ActiveCommand) {
    unsafe {
        let name = field::<*mut u8>(stack_entry().cast(), STACK_NAME);
        if !(*name).is_null() {
            *name = ptr::null_mut();
            crate::autocmd::registry::unref_pattern((*apc).last_pattern);
        }
    }
}

/// Estack names formatted for matched patterns (RS-127 test hook).
pub(crate) static NAME_BUILDS: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

pub(super) unsafe fn next(apc: *mut ActiveCommand) {
    unsafe {
        let entry = stack_entry();
        let commands = crate::autocmd::registry::COMMANDS.add((*apc).event as usize);
        debug_assert!((*apc).size <= (*commands).size);
        let mut i = (*apc).index;
        while i < (*apc).size && !*INTERRUPTED {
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
                    match_pattern(pat, (*apc).filename, (*apc).shortname, (*apc).tail)
                } else {
                    (*pat).buffer == (*apc).buffer
                };
                if !matches {
                    i += 1;
                    continue;
                }
                if (*pat).name.is_null() {
                    let name = event_string((*apc).event);
                    let format = super::retired::reovim_autocmd_translate(
                        c"%s Autocommands for \"%s\"".as_ptr().cast(),
                    );
                    let size = string_len(format) + name.size + (*pat).len as usize + 1;
                    let text = (*crate::autocmd::registry::ARRAYS).alloc(size).cast::<u8>();
                    snprintf(text, size, format, name.data, (*pat).pattern);
                    NAME_BUILDS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    (*pat).name = text;
                }
                let text = (*pat).name;
                if *crate::autocmd::registration::VERBOSE >= 8 {
                    super::retired::reovim_autocmd_execution_verbose(0, ptr::null());
                    super::retired::reovim_autocmd_execution_verbose(1, text);
                    super::retired::reovim_autocmd_execution_verbose(2, ptr::null());
                }
                // The entry borrows the pattern's name and holds a reference
                // on it, so deleting the autocmd mid-fire cannot free it.
                let old = field::<*mut u8>(entry.cast(), STACK_NAME);
                (*pat).refs += 1;
                if !(*old).is_null() {
                    crate::autocmd::registry::unref_pattern((*apc).last_pattern);
                }
                *old = text;
                *field::<*mut ActiveCommand>(entry.cast(), STACK_INFO) = apc;
            }
            (*apc).last_pattern = pat;
            (*apc).index = i;
            super::retired::line_breakcheck();
            return;
        }
        release_stack_name(apc);
        *field::<*mut ActiveCommand>(entry.cast(), STACK_INFO) = ptr::null_mut();
        (*apc).last_pattern = ptr::null_mut();
        (*apc).index = usize::MAX;
    }
}
unsafe fn callback(ac: &CallbackSnapshot, apc: *const ActiveCommand) -> bool {
    unsafe {
        let mut cb = ac.callback;
        if (3..=5).contains(&cb.kind) {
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
                        string: event_string((*apc).event),
                    },
                },
            );
            put(c"file", string((*apc).original_file));
            put(c"match", string(*MATCHED));
            put(c"buf", integer(*NUMBER as i64));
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
            if cb.kind != 3 {
                return script_callback(cb, &arg);
            }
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
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(&mut cb, 0, &mut args, &mut ret);
            false
        }
    }
}
/// Native (kind 5) autocmd callbacks receive the same table as Lua callbacks.
/// Native callbacks can request detachment, and a native panic also detaches.
unsafe fn script_callback(cb: crate::value::Callback, arg: &ApiObject) -> bool {
    use crate::script::{AutocmdEvent, NativeEvent, NativeRef, Object, native};
    // SAFETY: kind 5 stores its ref in `lua_ref`.
    let id = unsafe { cb.data.lua_ref };
    // SAFETY: `arg` is the live dict built by `callback`.
    let table = unsafe { crate::script::api_object::from_api(arg) };
    let Object::Dict(fields) = table else {
        unreachable!("autocmd argument is a dict")
    };
    let mut event = AutocmdEvent {
        id: -1,
        event: String::new(),
        group: None,
        file: String::new(),
        r#match: String::new(),
        buf: 0,
        data: Object::Nil,
    };
    for (key, value) in fields {
        match (key.as_str(), value) {
            ("id", Object::Int(i)) => event.id = i,
            ("event", Object::Str(s)) => event.event = s,
            ("group", Object::Int(i)) => event.group = Some(i),
            ("file", Object::Str(s)) => event.file = s,
            ("match", Object::Str(s)) => event.r#match = s,
            ("buf", Object::Int(i)) => event.buf = i as i32,
            ("data", value) => event.data = value,
            _ => {}
        }
    }
    native::call(NativeRef(id), &NativeEvent::Autocmd(&event)).detaches()
}
unsafe fn getnext(apc: *mut ActiveCommand) -> *mut u8 {
    unsafe {
        let commands = crate::autocmd::registry::COMMANDS.add((*apc).event as usize);
        next(apc);
        if (*apc).last_pattern.is_null() {
            return ptr::null_mut();
        }
        debug_assert!((*apc).index < (*commands).size);
        let ac = (*commands).items.add((*apc).index);
        debug_assert!(!(*ac).pattern.is_null());
        let mut oneshot = (*ac).once;
        if *crate::autocmd::registration::VERBOSE >= 9 {
            super::retired::reovim_autocmd_execution_verbose(3, ptr::null());
            let text = registry::reovim_autocmd_handler_string(ac, ptr::null());
            super::retired::reovim_autocmd_execution_verbose(4, text);
            (*crate::autocmd::registry::ARRAYS).free(text.cast());
            super::retired::reovim_autocmd_execution_verbose(5, ptr::null());
        }
        *NESTED = (*ac).nested;
        *SCRIPT = (*ac).script;
        (*apc).script = *SCRIPT;
        let result = if !(*ac).command.is_null() {
            duplicate((*ac).command)
        } else {
            // Callback may grow the vector. Copy its live owner and reacquire the slot afterwards.
            let copy = callback_snapshot(ac);
            if oneshot {
                (*ac).pattern = ptr::null_mut();
            }
            let remove = callback(&copy, apc);
            if oneshot {
                (*(*commands).items.add((*apc).index)).pattern = copy.pattern;
            }
            oneshot |= remove;
            let empty = (*crate::autocmd::registry::ARRAYS).alloc(1).cast::<u8>();
            *empty = 0;
            empty
        };
        if oneshot {
            registry::release((*commands).items.add((*apc).index));
        }
        if (*apc).index < (*apc).size {
            (*apc).index += 1;
        } else {
            (*apc).index = usize::MAX;
        }
        result
    }
}
unsafe fn has(event: i32, short: *mut u8, buf: *mut c_void) -> bool {
    unsafe {
        let tail = super::retired::path_tail(short);
        let fname = super::retired::FullName_save(short, false);
        if fname.is_null() {
            return false;
        }
        // BACKSLASH_IN_FILENAME: forward_slash() on a copy of the short name and on fname.
        #[cfg(windows)]
        let short = {
            let short = duplicate(short);
            super::retired::forward_slash(short);
            super::retired::forward_slash(fname);
            short
        };
        let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
        let mut i = 0;
        let mut result = false;
        while i < (*commands).size {
            let pat = (*(*commands).items.add(i)).pattern;
            if !pat.is_null()
                && (if (*pat).buffer == 0 {
                    match_pattern(pat, fname, short, tail)
                } else {
                    !buf.is_null() && (*pat).buffer == *field::<i32>(buf, super::BUFFER_NUMBER)
                })
            {
                result = true;
                break;
            }
            i += 1;
        }
        (*crate::autocmd::registry::ARRAYS).free(fname.cast());
        #[cfg(windows)]
        ((*registry::ARRAYS).free)(short.cast());
        result
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Host/editor states and input pointers follow Native active autocommand lifetime rules.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*_h:*const c_void)->$ret{unsafe{$body}}
 };
}
export!(reovim_autocmd_next,(apc:*mut ActiveCommand)->(),{next(apc)});
export!(reovim_autocmd_callback,(ac:*const Command,apc:*const ActiveCommand)->bool,{callback(&callback_snapshot(ac),apc)});
export!(reovim_autocmd_getnext,(_c:i32,cookie:*mut c_void,_indent:i32,_concat:bool)->*mut u8,{getnext(cookie.cast())});
export!(reovim_autocmd_has_match,(event:i32,short:*mut u8,buf:*mut c_void)->bool,{has(event,short,buf)});
export!(reovim_autocmd_termresponse,(sequence:ApiString)->(),{
 let mut pair=ApiPair{key:ApiString{data:c"sequence".as_ptr().cast_mut().cast(),size:8},value:ApiObject{kind:4,data:ApiData{string:sequence}}};
 let mut data=ApiObject{kind:6,data:ApiData{dict:ApiDict{size:1,capacity:1,items:&mut pair}}};
 super::retired::apply_autocmds_group(RESPONSE_EVENT,ptr::null_mut(),ptr::null_mut(),true,-3,ptr::null_mut(),ptr::null_mut(),&mut data);*RESPONSE_CHANGED=true;
});

// Compile-time values that replaced `ExecutionHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&got_int`
pub(crate) const INTERRUPTED: *const bool =
    (&raw const crate::startup::globals_retired::got_int).cast();
/// `&autocmd_nested`
pub(crate) const NESTED: *mut bool = &raw mut crate::autocmd::retired::autocmd_nested;
/// `&current_sctx`
pub(crate) const SCRIPT: *mut ScriptContext =
    (&raw mut crate::startup::globals_retired::current_sctx).cast();
/// `offsetof(estack_T, es_name)`
pub(crate) const STACK_NAME: usize = 8;
/// `offsetof(estack_T, es_info)`
pub(crate) const STACK_INFO: usize = 24;
/// `&autocmd_match`
pub(crate) const MATCHED: *const *mut u8 =
    (&raw const crate::startup::globals_retired::autocmd_match).cast();
/// `&autocmd_bufnr`
pub(crate) const NUMBER: *const i32 =
    (&raw const crate::startup::globals_retired::autocmd_bufnr).cast();
/// `reovim_autocmd_dispatch_host.response_changed`
pub(crate) const RESPONSE_CHANGED: *mut bool =
    &raw mut crate::autocmd::retired::termresponse_changed;
/// `EVENT_TERMRESPONSE`
pub(crate) const RESPONSE_EVENT: i32 = 123;
