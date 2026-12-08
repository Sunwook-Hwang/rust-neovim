//! User-function objects and closure frames share typed native storage.
//! Mutation remains on the main thread; no reference survives a host callback.
use super::*;
pub use crate::value::expr_types::SavedCall;
pub use crate::value::expr_types::{Call, FC_NATIVE_REF, FixedItem, Function};
use core::mem::{offset_of, size_of};
#[path = "userfunc_vm.rs"]
mod vm;

// The upstream flag layout ends at FC_LUAREF (0x800). Preserve Function's ABI
// by reusing its registry handle field and tagging the two other engines here.

unsafe fn argument_error(code: i32, arg: *const u8) {
    unsafe {
        match code {
            0 => (crate::value::typval_retired::reovim_value_string_error)(
                c"E125: Illegal argument: %s".as_ptr().cast(),
                arg,
            ),
            1 => (crate::value::typval_retired::reovim_value_string_error)(
                c"E853: Duplicate argument name: %s".as_ptr().cast(),
                arg,
            ),
            2 => (crate::value::typval_retired::reovim_value_message)(
                c"E989: Non-default argument follows default argument"
                    .as_ptr()
                    .cast(),
            ),
            3 => {
                crate::message::semsg_fmt(
                    crate::value::typval_retired::reovim_value_translate(
                        c"E1068: No white space allowed before '%s': %s"
                            .as_ptr()
                            .cast(),
                    ),
                    &[
                        crate::message::FormatArg::Str(c",".as_ptr().cast()),
                        crate::message::FormatArg::Str(arg),
                    ],
                );
            }
            4 => (crate::value::typval_retired::reovim_value_string_error)(
                super::eval_host::invarg(),
                arg,
            ),
            5 => (crate::value::typval_retired::reovim_value_string_error)(
                c"E193: %s not inside a function".as_ptr().cast(),
                c"defer".as_ptr().cast(),
            ),
            6 => (crate::value::typval_retired::reovim_value_message)(
                c"E129: Function name required".as_ptr().cast(),
            ),
            7 => (crate::value::typval_retired::reovim_value_message)(
                c"E718: Funcref required".as_ptr().cast(),
            ),
            8 => (crate::value::typval_retired::reovim_value_message)(
                c"E81: Using <SID> not in a script context".as_ptr().cast(),
            ),
            9 => (crate::value::typval_retired::reovim_value_string_error)(
                c"E128: Function name must start with a capital or \"s:\": %s"
                    .as_ptr()
                    .cast(),
                arg,
            ),
            10 => (crate::value::typval_retired::reovim_value_string_error)(
                c"E884: Function name cannot contain a colon: %s"
                    .as_ptr()
                    .cast(),
                arg,
            ),
            11 => (crate::value::typval_retired::reovim_value_string_error)(
                super::eval_host::invexpr(),
                arg,
            ),
            12 => (crate::value::typval_retired::reovim_value_message)(
                c"E1300: Cannot use a partial with dictionary for :defer"
                    .as_ptr()
                    .cast(),
            ),
            _ => {}
        }
    }
}
unsafe fn end_warning(arg: *const u8) {
    unsafe {
        let format = crate::value::typval_retired::reovim_value_translate(
            c"W22: Text found after :endfunction: %s".as_ptr().cast(),
        );
        let mut values = [
            Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: if arg.is_null() {
                        c"[NULL]".as_ptr().cast_mut().cast()
                    } else {
                        arg.cast_mut()
                    },
                },
            },
            Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            },
        ];
        crate::format::output::reovim_vsnprintf_typval(
            crate::message::host::io_buffer(),
            crate::message::host::io_capacity(),
            format,
            ptr::null_mut(),
            values.as_mut_ptr(),
        );
        crate::message::reovim_swmsg(true);
    }
}
#[path = "userfunc_retired.rs"]
pub mod retired;
pub(crate) use retired::def_host_fns as def_host;
pub(crate) use retired::user_host as fn_host;

macro_rules! function {
    ($name:ident, $symbol:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($($arg:$ty),*) -> $ret { $body }
        /// # Safety
        /// Native objects and host services obey the pinned user-function contract.
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller satisfies the user-function ABI contract.
            unsafe { $name($($arg),*) }
        }
    };
    ($name:ident, $symbol:ident, ($host:ident $($arg:ident:$ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($($arg:$ty),*) -> $ret { let $host: () = (); $body }
        /// # Safety
        /// Native objects and host services obey the pinned user-function contract.
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller satisfies the user-function ABI contract.
            unsafe { $name($($arg),*) }
        }
    };
}
#[inline]
unsafe fn find_item(key: *const u8) -> *mut HashItem {
    unsafe {
        crate::hashtab::reovim_hash_find(
            (*fn_host::table()).array,
            (*fn_host::table()).mask,
            key,
            crate::hashtab::removed(),
        )
    }
}
#[inline]
unsafe fn name(fp: *const Function) -> *mut u8 {
    unsafe { ptr::addr_of!((*fp).name).cast::<u8>().cast_mut() }
}
#[inline]
fn referenced(fc: &Call) -> bool {
    fc.varargs.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.locals.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.args.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.refs > 0
}
function!(func_init,reovim_user_func_init,()->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {crate::hashtab::reovim_hash_init(fn_host::table())}
});
function!(func_tbl_get,reovim_user_func_tbl_get,()->*mut HashTable,{fn_host::table()});
function!(find_func,reovim_user_find_func,(key:*const u8)->*mut Function,{
    unsafe {
        let item=find_item(key);
        if (*item).key.is_null() || (*item).key==crate::hashtab::removed() {ptr::null_mut()}
        else {(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast()}
    }
});
function!(func_is_global,reovim_user_func_is_global,(fp:*const Function)->bool,{
    unsafe {*name(fp)!=128}
});
/// Pure Safe Rust check for whether a function name is refcounted (anonymous digit or `<lambda>...`).
#[inline]
pub fn is_refcounted_func_name_bytes(key: &[u8]) -> bool {
    match key {
        [b, ..] if b.is_ascii_digit() => true,
        [b'<', b'l', ..] => true,
        _ => false,
    }
}

/// Pure Safe Rust arity check for user functions: returns `2` (too few), `1` (too many), or `0` (ok).
#[inline]
pub fn check_func_argcount(arg_len: i32, default_len: i32, has_varargs: bool, count: i32) -> i32 {
    if count < arg_len - default_len {
        2
    } else if !has_varargs && count > arg_len {
        1
    } else {
        0
    }
}

function!(func_name_refcount,reovim_user_func_name_refcount,(key:*const u8)->bool,{
    // SAFETY: `key` is a valid NUL-terminated function name string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() };
    is_refcounted_func_name_bytes(bytes)
});
function!(check_user_func_argcount,reovim_user_check_user_func_argcount,(fp:*mut Function,count:i32)->i32,{
    // SAFETY: `fp` is a valid `ufunc_T*` on the main thread.
    unsafe { check_func_argcount((*fp).args.len, (*fp).defaults.len, (*fp).varargs != 0, count) }
});
function!(func_remove,reovim_user_func_remove,(fp:*mut Function)->bool,{
    unsafe {
        let item=find_item(name(fp));
        if (*item).key.is_null() || (*item).key==crate::hashtab::removed() {return false;}
        crate::hashtab::reovim_hash_remove_full(fn_host::table(),item);true
    }
});
function!(func_clear_items,reovim_user_func_clear_items,(fp:*mut Function)->(),{
    unsafe {
        vm::invalidate(fp);
        for array in [ptr::addr_of_mut!((*fp).args),ptr::addr_of_mut!((*fp).defaults),ptr::addr_of_mut!((*fp).lines)] {
            garray::reovim_ga_clear_strings(array);
        }
        if (*fp).flags&0x800!=0 {retired::api_free_luaref((*fp).lua_ref);(*fp).lua_ref=crate::value::expression::evaluator::userfunc::retired::LUA_NOREF;}
        if let Some((engine, id)) = (*fp).script_ref() {
            crate::script::free_ref(engine, id);
            (*fp).flags &= !FC_NATIVE_REF;
        }
        crate::allocation::xfree((*fp).line_count.cast());(*fp).line_count=ptr::null_mut();
        crate::allocation::xfree((*fp).line_total.cast());(*fp).line_total=ptr::null_mut();
        crate::allocation::xfree((*fp).line_self.cast());(*fp).line_self=ptr::null_mut();
    }
});
function!(func_clear,reovim_user_func_clear,(fp:*mut Function,force:bool)->(),{
    unsafe {
        if (*fp).cleared {return;}
        (*fp).cleared=true;
        func_clear_items(fp);
        funccal_unref((*fp).scoped,fp,force);
    }
});
function!(func_free,reovim_user_func_free,(fp:*mut Function)->(),{
    unsafe {
        if (*fp).flags&0x30==0 {func_remove(fp);}
        crate::allocation::xfree((*fp).expanded_name.cast());(*fp).expanded_name=ptr::null_mut();
        crate::allocation::xfree(fp.cast());
    }
});
function!(func_clear_free,reovim_user_func_clear_free,(fp:*mut Function,force:bool)->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {func_clear(fp,force);func_free(fp);}
});
function!(func_ptr_unref,reovim_user_func_ptr_unref,(fp:*mut Function)->(),{
    unsafe {
        if !fp.is_null() {(*fp).refs-=1;if (*fp).refs<=0 && (*fp).calls==0 {func_clear_free(fp,false);}}
    }
});
function!(func_ptr_ref,reovim_user_func_ptr_ref,(fp:*mut Function)->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if !fp.is_null() {(*fp).refs+=1;}}
});
function!(func_ref,reovim_user_func_ref,(key:*mut u8)->(),{
    unsafe {
        if key.is_null() || !func_name_refcount(key) {return;}
        let fp=find_func(key);
        if !fp.is_null() {(*fp).refs+=1;}
        else if (*key).is_ascii_digit() {crate::message::reovim_internal_error(c"func_ref()".as_ptr().cast());}
    }
});
function!(func_unref,reovim_user_func_unref,(key:*mut u8)->(),{
    unsafe {
        if key.is_null() || !func_name_refcount(key) {return;}
        let fp=find_func(key);
        if fp.is_null() && (*key).is_ascii_digit() {retired::reovim_userfunc_fatal_unref();}
        func_ptr_unref(fp);
    }
});
function!(free_funccal,reovim_user_free_funccal,(fc:*mut Call)->(),{
    unsafe {
        let array=ptr::addr_of_mut!((*fc).functions);
        for i in 0..(*array).len {
            let fp=*(*array).data.cast::<*mut Function>().add(i as usize);
            if !fp.is_null() && (*fp).scoped==fc {(*fp).scoped=ptr::null_mut();}
        }
        garray::reovim_ga_clear(array);
        func_ptr_unref((*fc).function);
        crate::allocation::xfree(fc.cast());
    }
});
function!(free_funccal_contents,reovim_user_free_funccal_contents,(fc:*mut Call)->(),{
    unsafe {
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table));
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).args.table));
        let mut item=(*fc).varargs.first;
        while !item.is_null() {crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));item=(*item).next;}
        free_funccal(fc);
    }
});
function!(cleanup_function_call,reovim_user_cleanup_function_call,(fc:*mut Call)->(),{
    unsafe {
        let may_free=(*fc).refs<=0;
        let mut free=true;
        *fn_host::current()=(*fc).caller;
        if may_free && (*fc).locals.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table));}
        else {free=false;}
        if may_free && (*fc).args.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {reovim_vars_clear_ext(ptr::addr_of_mut!((*fc).args.table), false);}
        else {
            free=false;let mut remaining=(*fc).args.table.used;let mut item=(*fc).args.table.array;
            while remaining>0 {
                if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {
                    let value=(*item).key.byte_sub(offset_of!(DictItem,key)).cast_mut().cast::<Value>();
                    crate::value::reovim_tv_copy(value,value);remaining-=1;
                }
                item=item.add(1);
            }
        }
        if may_free && (*fc).varargs.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {(*fc).varargs.first=ptr::null_mut();}
        else {
            free=false;let mut item=(*fc).varargs.first;
            while !item.is_null() {let value=ptr::addr_of_mut!((*item).value);crate::value::reovim_tv_copy(value,value);item=(*item).next;}
        }
        if free {free_funccal(fc);}
        else {
            (*fc).caller= *fn_host::previous();*fn_host::previous()=fc;
            if reovim_base::editor_globals::want_garbage_collect() {*fn_host::made_copy()=0;}
            else {*fn_host::made_copy()+=1;if *fn_host::made_copy() >= (4096*1024/size_of::<Call>()) as i32 {*fn_host::made_copy()=0;reovim_base::editor_globals::set_want_garbage_collect(true);}}
        }
    }
});
function!(funccal_unref,reovim_user_funccal_unref,(fc:*mut Call,fp:*mut Function,force:bool)->(),{
    unsafe {
        if fc.is_null() {return;}
        (*fc).refs-=1;
        if if force {(*fc).refs<=0} else {!referenced(&*fc)} {
            let mut link=fn_host::previous();
            while !(*link).is_null() {
                if *link==fc {*link=(*fc).caller;free_funccal_contents(fc);return;}
                link=ptr::addr_of_mut!((**link).caller);
            }
        }
        for i in 0..(*fc).functions.len {
            let slot=(*fc).functions.data.cast::<*mut Function>().add(i as usize);
            if *slot==fp {*slot=ptr::null_mut();}
        }
    }
});
function!(create_funccal,reovim_user_create_funccal,(fp:*mut Function,result:*mut Value)->*mut Call,{
    unsafe {
        let fc=crate::allocation::xcalloc(1,size_of::<Call>()).cast::<Call>();
        (*fc).caller= *fn_host::current();*fn_host::current()=fc;(*fc).function=fp;
        func_ptr_ref(fp);(*fc).result=result;fc
    }
});
function!(remove_funccal,reovim_user_remove_funccal,()->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let fc=*fn_host::current();*fn_host::current()=(*fc).caller;free_funccal(fc);}
});
function!(register_closure,reovim_user_register_closure,(fp:*mut Function)->(),{
    unsafe {
        if (*fp).scoped==*fn_host::current() {return;}
        funccal_unref((*fp).scoped,fp,false);
        let fc=*fn_host::current();(*fp).scoped=fc;(*fc).refs+=1;
        let array=ptr::addr_of_mut!((*fc).functions);garray::reovim_ga_grow(array,1);
        *(*array).data.cast::<*mut Function>().add((*array).len as usize)=fp;(*array).len+=1;
    }
});
function!(save_funccal,reovim_user_save_funccal,(entry:*mut SavedCall)->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {(*entry).top= *fn_host::current();(*entry).next= *fn_host::stack();*fn_host::stack()=entry;*fn_host::current()=ptr::null_mut();}
});
function!(restore_funccal,reovim_user_restore_funccal,()->(),{
    unsafe {
        if (*fn_host::stack()).is_null() {crate::message::reovim_iemsg(c"INTERNAL: restore_funccal()".as_ptr().cast());}
        else {*fn_host::current()=(**fn_host::stack()).top;*fn_host::stack()=(**fn_host::stack()).next;}
    }
});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
function!(get_current_funccal,reovim_user_get_current_funccal,()->*mut Call,{unsafe {*fn_host::current()}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
function!(set_current_funccal,reovim_user_set_current_funccal,(fc:*mut Call)->(),{unsafe {*fn_host::current()=fc;}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
function!(fc_referenced,reovim_user_fc_referenced,(fc:*const Call)->bool,{
    // SAFETY: `fc` is a valid non-null `Call` pointer per the FFI contract.
    unsafe { referenced(&*fc) }
});
function!(can_free_funccal,reovim_user_can_free_funccal,(fc:*mut Call,id:i32)->bool,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {(*fc).varargs.copy_id!=id && (*fc).locals.copy_id!=id && (*fc).args.copy_id!=id && (*fc).copy_id!=id}
});
function!(free_unref_funccal,reovim_user_free_unref_funccal,(id:i32,testing:i32)->bool,{
    unsafe {
        let mut freed=false;let mut link=fn_host::previous();
        while !(*link).is_null() {
            let fc=*link;
            if can_free_funccal(fc,id) {*link=(*fc).caller;free_funccal_contents(fc);freed=true;}
            else {link=ptr::addr_of_mut!((*fc).caller);}
        }
        if freed {gc::reovim_gc_collect(fn_host::gc(), testing != 0);}freed
    }
});
function!(get_funccal,reovim_user_get_funccal,()->*mut Call,{
    unsafe {
        let mut fc=*fn_host::current();
        if reovim_base::editor_globals::debug_backtrace_level()>0 {
            let mut i=0;
            while i<reovim_base::editor_globals::debug_backtrace_level() {
                let next=(*fc).caller;
                if !next.is_null() {fc=next;}else {reovim_base::editor_globals::set_debug_backtrace_level(i);}i+=1;
            }
        }
        fc
    }
});
function!(func_has_ended,reovim_user_func_has_ended,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let fc=cookie.cast::<Call>();i32::from(((*(*fc).function).flags&1!=0 && *fn_host::did_emsg()!=0 && !retired::aborted_in_try()) || (*fc).returned!=0)}
});
function!(func_has_abort,reovim_user_func_has_abort,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {(*(*cookie.cast::<Call>()).function).flags&1}
});
function!(func_name,reovim_user_func_name,(cookie:*mut core::ffi::c_void)->*mut u8,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {name((*cookie.cast::<Call>()).function)}
});
function!(func_breakpoint,reovim_user_func_breakpoint,(cookie:*mut core::ffi::c_void)->*mut i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {ptr::addr_of_mut!((*cookie.cast::<Call>()).breakpoint)}
});
function!(func_dbg_tick,reovim_user_func_dbg_tick,(cookie:*mut core::ffi::c_void)->*mut i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {ptr::addr_of_mut!((*cookie.cast::<Call>()).debug_tick)}
});
function!(func_level,reovim_user_func_level,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {(*cookie.cast::<Call>()).level}
});
function!(current_func_returned,reovim_user_current_func_returned,()->i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {(**fn_host::current()).returned}
});

use crate::allocation::reovim_xstrnsave as duplicate;

/// Pure Safe Rust formatter for `cat_func_name` (expands leading `K_SPECIAL`/`<SNR>` byte into `"<SNR>"`).
/// Returns the written length (`(capacity - 1)` when truncated, or `total`).
pub(crate) fn format_func_name_into(raw_name: &[u8], out: &mut [u8]) -> i32 {
    let script = raw_name.first() == Some(&128) && raw_name.len() > 3;
    let source = if script { &raw_name[3..] } else { raw_name };
    let prefix = if script {
        b"<SNR>".as_slice()
    } else {
        b"".as_slice()
    };
    let total = source.len() + prefix.len();
    if let Some(cap) = out.len().checked_sub(1) {
        let used = prefix.len().min(cap);
        out[..used].copy_from_slice(&prefix[..used]);
        let copied = source.len().min(cap - used);
        out[used..used + copied].copy_from_slice(&source[..copied]);
        out[used + copied] = 0;
    }
    if total as i32 >= out.len() as i32 {
        (out.len() as i32).wrapping_sub(1)
    } else {
        total as i32
    }
}

function!(cat_func_name,reovim_user_cat_func_name,(buffer:*mut u8,capacity:usize,fp:*const Function)->i32,{
    // SAFETY: `fp` has a NUL-terminated `name`, and `buffer` has `capacity` writable bytes.
    unsafe {
        let raw = core::ffi::CStr::from_ptr(name(fp).cast()).to_bytes();
        let out = if capacity == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(buffer, capacity)
        };
        format_func_name_into(raw, out)
    }
});
function!(alloc_ufunc,reovim_user_alloc_ufunc,(key:*const u8,length:usize)->*mut Function,{
    unsafe {
        let fp=crate::allocation::xcalloc(1,offset_of!(Function,name)+length+1).cast::<Function>();
        ptr::copy_nonoverlapping(key,name(fp),length);*name(fp).add(length)=0;(*fp).name_len=length;
        if *key==128 {
            let capacity=length+3;(*fp).expanded_name=crate::allocation::xmalloc(capacity).cast();
            let output=(*fp).expanded_name;
            ptr::copy_nonoverlapping(b"<SNR>".as_ptr(),output,5);
            let suffix=name(fp).add(3);
            let suffix_len=garray::string_len(suffix).min(capacity-6);
            ptr::copy_nonoverlapping(suffix,output.add(5),suffix_len);*output.add(5+suffix_len)=0;
        }
        fp
    }
});
function!(one_function_arg,reovim_user_one_function_arg,(arg:*mut u8,newargs:*mut GArray,skip:bool)->*mut u8,{
    unsafe {
        let mut p=arg;
        while (*p).is_ascii_alphanumeric() || *p==b'_' {p=p.add(1);}
        let length=p.offset_from(arg) as usize;
        if arg==p || (*arg).is_ascii_digit()
            || (length==9 && core::slice::from_raw_parts(arg,length)==b"firstline")
            || (length==8 && core::slice::from_raw_parts(arg,length)==b"lastline") {
            if !skip {argument_error(0,arg);}return arg;
        }
        if !newargs.is_null() {
            garray::reovim_ga_grow(newargs,1);
            let saved=*p;*p=0;let owned=duplicate(arg,length);
            for i in 0..(*newargs).len {
                let old=*(*newargs).data.cast::<*mut u8>().add(i as usize);
                if core::ffi::CStr::from_ptr(old.cast())==core::ffi::CStr::from_ptr(owned.cast()) {
                    argument_error(1,owned);crate::allocation::xfree(owned.cast());return arg;
                }
            }
            *(*newargs).data.cast::<*mut u8>().add((*newargs).len as usize)=owned;
            (*newargs).len+=1;*p=saved;
        }
        p
    }
});
function!(get_function_args,reovim_user_get_function_args,(argp:*mut *mut u8,end:u8,newargs:*mut GArray,varargs:*mut i32,defaults:*mut GArray,skip:bool)->i32,{
    unsafe {
        for target in [newargs,defaults] {if !target.is_null() {garray::reovim_ga_init(target,size_of::<*mut u8>() as i32,3);}}
        if !varargs.is_null() {*varargs=0;}
        let mut must_end=false;let mut any_default=false;let mut p=*argp;
        let parse=||->bool {
            while *p!=end {
                if *p==b'.' && *p.add(1)==b'.' && *p.add(2)==b'.' {
                    if !varargs.is_null() {*varargs=1;}p=p.add(3);must_end=true;
                }else {
                    let arg=p;p=one_function_arg(p,newargs,skip);if p==arg {break;}
                    let white=crate::text::reovim_text_skipwhite(p);
                    if *white==b'=' && !defaults.is_null() {
                        any_default=true;p=crate::text::reovim_text_skipwhite(white.add(1));let expression=p;
                        let mut value=core::mem::MaybeUninit::<Value>::uninit();
                        if reovim_eval1(&mut p,value.as_mut_ptr(),ptr::null_mut())!=0 {
                            garray::reovim_ga_grow(defaults,1);
                            while p>expression && matches!(*p.sub(1),b' '|b'\t') {p=p.sub(1);}
                            let saved=*p;*p=0;let owned=duplicate(expression,p.offset_from(expression) as usize);
                            *(*defaults).data.cast::<*mut u8>().add((*defaults).len as usize)=owned;
                            (*defaults).len+=1;*p=saved;
                        }else {must_end=true;}
                    }else if any_default {argument_error(2,ptr::null());must_end=true;}
                    if matches!(*p,b' '|b'\t') && *crate::text::reovim_text_skipwhite(p)==b',' {
                        if !skip {argument_error(3,p);return false;}p=crate::text::reovim_text_skipwhite(p);
                    }
                    if *p==b',' {p=p.add(1);}else{must_end=true;}
                }
                p=crate::text::reovim_text_skipwhite(p);
                if must_end && *p!=end {if !skip {argument_error(4,*argp);}break;}
            }
            *p==end
        };
        let mut parse=parse;
        if !parse() {for target in [newargs,defaults] {if !target.is_null(){garray::reovim_ga_clear_strings(target);}}return 0;}
        *argp=p.add(1);1
    }
});
function!(get_funccal_local_dict,reovim_user_get_funccal_local_dict,()->*mut Dict,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if (*fn_host::current()).is_null() || (**fn_host::current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal()).locals)}}
});
function!(get_funccal_args_dict,reovim_user_get_funccal_args_dict,()->*mut Dict,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if (*fn_host::current()).is_null() || (**fn_host::current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal()).args)}}
});
function!(get_funccal_local_ht,reovim_user_get_funccal_local_ht,()->*mut HashTable,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let dict=get_funccal_local_dict();if dict.is_null(){ptr::null_mut()}else{ptr::addr_of_mut!((*dict).table)}}
});
function!(get_funccal_args_ht,reovim_user_get_funccal_args_ht,()->*mut HashTable,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let dict=get_funccal_args_dict();if dict.is_null(){ptr::null_mut()}else{ptr::addr_of_mut!((*dict).table)}}
});
function!(get_funccal_local_var,reovim_user_get_funccal_local_var,()->*mut DictItem,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if (*fn_host::current()).is_null() || (**fn_host::current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal()).local_scope).cast()}}
});
function!(get_funccal_args_var,reovim_user_get_funccal_args_var,()->*mut DictItem,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if (*fn_host::current()).is_null() || (**fn_host::current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal()).arg_scope).cast()}}
});
function!(get_current_funccal_dict,reovim_user_get_current_funccal_dict,(table:*mut HashTable)->*mut Dict,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let fc=*fn_host::current();if !fc.is_null() && table==ptr::addr_of_mut!((*fc).locals.table) {ptr::addr_of_mut!((*fc).locals)}else{ptr::null_mut()}}
});

function!(make_partial,reovim_user_make_partial,(selfdict:*mut Dict,result:*mut Value)->(),{
    unsafe {
        let mut fp=ptr::null_mut();
        if (*result).kind==PARTIAL && !(*result).data.pointer.is_null()
            && !(*(*result).data.pointer.cast::<Partial>()).func.is_null() {
            fp=(*(*result).data.pointer.cast::<Partial>()).func.cast::<Function>();
        }else {
            let key=if matches!((*result).kind,FUNC|STRING) {(*result).data.string}
                else if (*result).data.pointer.is_null(){ptr::null_mut()}
                else{(*(*result).data.pointer.cast::<Partial>()).name};
            if key.is_null(){(*result).kind=FUNC;(*result).data.string=ptr::null_mut();}
            else {
                let mut buffer=[0u8;41];let mut owned=ptr::null_mut();let mut error=0;
                let key=parser::reovim_fname_trans_sid(key,buffer.as_mut_ptr(),&mut owned,&mut error);
                fp=find_func(key);crate::allocation::xfree(owned.cast());
            }
        }
        if !fp.is_null() && (*fp).flags&4!=0 {
            let partial=crate::allocation::xcalloc(1,size_of::<Partial>()).cast::<Partial>();
            (*partial).refs=1;(*partial).dict=selfdict;(*selfdict).refs+=1;(*partial).auto=true;
            if matches!((*result).kind,FUNC|STRING) {(*partial).name=(*result).data.string;}
            else {
                let previous=(*result).data.pointer.cast::<Partial>();
                if !(*previous).name.is_null() {
                    (*partial).name=duplicate((*previous).name,garray::string_len((*previous).name));
                    func_ref((*partial).name);
                }else {(*partial).func=(*previous).func;func_ptr_ref((*partial).func.cast());}
                if (*previous).argc>0 {
                    (*partial).argv=crate::allocation::xmalloc(size_of::<Value>()*(*previous).argc as usize).cast();
                    (*partial).argc=(*previous).argc;
                    for i in 0..(*partial).argc {
                        crate::value::reovim_tv_copy((*previous).argv.add(i as usize),(*partial).argv.add(i as usize));
                    }
                }
                (crate::value::typval_retired::reovim_value_partial_unref)(previous.cast());
            }
            (*result).kind=PARTIAL;(*result).data.pointer=partial.cast();
        }
    }
});

function!(find_hi_in_scoped_ht,reovim_user_find_hi_in_scoped_ht,(key:*const u8,out:*mut *mut HashTable)->*mut HashItem,{
    unsafe {
        let saved=*fn_host::current();
        if saved.is_null() || (*(*saved).function).scoped.is_null(){return ptr::null_mut();}
        let length=garray::string_len(key);let mut item=ptr::null_mut();
        *fn_host::current()=(*(*saved).function).scoped;
        while !(*fn_host::current()).is_null() {
            let mut suffix=ptr::null();let mut dict=ptr::null_mut();
            let table=reovim_find_var_ht_dict(key,length,&mut suffix,&mut dict);
            if !table.is_null() && *suffix!=0 {
                let count=length-suffix.offset_from(key) as usize;
                let hash=crate::reovim_hash_hash_len(suffix,count);
                item=crate::hashtab::reovim_hash_lookup_host((*table).array,(*table).mask,suffix,count,hash);
                if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {*out=table;break;}
            }
            let parent=(*(**fn_host::current()).function).scoped;
            if *fn_host::current()==parent {break;}*fn_host::current()=parent;
        }
        *fn_host::current()=saved;item
    }
});
function!(find_var_in_scoped_ht,reovim_user_find_var_in_scoped_ht,(key:*const u8,length:usize,no_autoload:i32)->*mut DictItem,{
    unsafe {
        let saved=*fn_host::current();
        if saved.is_null() || (*(*saved).function).scoped.is_null(){return ptr::null_mut();}
        let mut item=ptr::null_mut();*fn_host::current()=(*(*saved).function).scoped;
        while !(*fn_host::current()).is_null() {
            let mut suffix=ptr::null();let mut dict=ptr::null_mut();
            let table=reovim_find_var_ht_dict(key,length,&mut suffix,&mut dict);
            if !table.is_null() && *suffix!=0 {
                item=reovim_find_var_in_ht(table,i32::from(*key),suffix,length-suffix.offset_from(key) as usize,no_autoload);
                if !item.is_null(){break;}
            }
            let parent=(*(**fn_host::current()).function).scoped;
            if *fn_host::current()==parent{break;}*fn_host::current()=parent;
        }
        *fn_host::current()=saved;item
    }
});
function!(set_ref_in_previous_funccal,reovim_user_set_ref_in_previous_funccal,(id:i32)->bool,{
    unsafe {
        let mark=id+1;let mut fc=*fn_host::previous();
        while !fc.is_null() {
            (*fc).copy_id=mark;
            if gc::reovim_gc_hash(fn_host::gc(),ptr::addr_of_mut!((*fc).locals.table),mark,ptr::null_mut())
                || gc::reovim_gc_hash(fn_host::gc(),ptr::addr_of_mut!((*fc).args.table),mark,ptr::null_mut())
                || gc::reovim_gc_list(fn_host::gc(),ptr::addr_of_mut!((*fc).varargs),mark,ptr::null_mut()){return true;}
            fc=(*fc).caller;
        }
        false
    }
});
function!(set_ref_in_funccal,reovim_user_set_ref_in_funccal,(fc:*mut Call,id:i32)->bool,{
    unsafe {
        if (*fc).copy_id!=id {
            (*fc).copy_id=id;
            if gc::reovim_gc_hash(fn_host::gc(),ptr::addr_of_mut!((*fc).locals.table),id,ptr::null_mut())
                || gc::reovim_gc_hash(fn_host::gc(),ptr::addr_of_mut!((*fc).args.table),id,ptr::null_mut())
                || gc::reovim_gc_list(fn_host::gc(),ptr::addr_of_mut!((*fc).varargs),id,ptr::null_mut())
                || vm::set_ref_in_slots(fc,id)
                || set_ref_in_func(ptr::null_mut(),(*fc).function,id){return true;}
        }
        false
    }
});
function!(set_ref_in_call_stack,reovim_user_set_ref_in_call_stack,(id:i32)->bool,{
    unsafe {
        let mut fc=*fn_host::current();
        while !fc.is_null(){if set_ref_in_funccal(fc,id){return true;}fc=(*fc).caller;}
        let mut entry=*fn_host::stack();
        while !entry.is_null(){
            let mut fc=(*entry).top;
            while !fc.is_null(){if set_ref_in_funccal(fc,id){return true;}fc=(*fc).caller;}
            entry=(*entry).next;
        }
        false
    }
});
function!(set_ref_in_functions,reovim_user_set_ref_in_functions,(id:i32)->bool,{
    unsafe {
        let mut remaining=(*fn_host::table()).used as i32;let mut item=(*fn_host::table()).array;
        while remaining>0 && !*crate::value::host::got_int() {
            if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {
                remaining-=1;
                let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                if !func_name_refcount(name(fp)) && set_ref_in_func(ptr::null_mut(),fp,id){return true;}
            }
            item=item.add(1);
        }
        false
    }
});
function!(set_ref_in_func_args,reovim_user_set_ref_in_func_args,(id:i32)->bool,{
    unsafe {
        let mut i=0;
        while i<(*fn_host::funcargs()).len {
            let value=*(*fn_host::funcargs()).data.cast::<*mut Value>().add(i as usize);
            if gc::reovim_gc_item(fn_host::gc(),value,id,ptr::null_mut(),ptr::null_mut()){return true;}i+=1;
        }
        false
    }
});
function!(set_ref_in_func,reovim_user_set_ref_in_func,(key:*mut u8,fp:*mut Function,id:i32)->bool,{
    unsafe {
        if key.is_null() && fp.is_null(){return false;}
        let mut fp=fp;let mut owned=ptr::null_mut();let mut buffer=[0u8;41];let mut error=5;
        if fp.is_null(){
            let key=parser::reovim_fname_trans_sid(key,buffer.as_mut_ptr(),&mut owned,&mut error);
            fp=find_func(key);
        }
        let mut abort=false;
        if !fp.is_null(){
            let mut fc=(*fp).scoped;
            while !fc.is_null(){abort=abort || set_ref_in_funccal(fc,id);fc=(*(*fc).function).scoped;}
        }
        crate::allocation::xfree(owned.cast());abort
    }
});

#[repr(C)]
pub struct Deferred {
    name: *mut u8,
    args: [Value; 21],
    count: i32,
}
#[repr(C)]
pub struct ExceptionState {
    exception: *mut core::ffi::c_void,
    thrown: bool,
    rethrow: bool,
    try_level: i32,
    did_emsg: i32,
}
function!(can_add_defer,reovim_user_can_add_defer,()->bool,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if (*fn_host::current()).is_null(){argument_error(5,ptr::null());false}else{true}}
});
function!(add_defer,reovim_user_add_defer,(key:*mut u8,count:i32,args:*mut Value)->(),{
    unsafe {
        let saved=duplicate(key,garray::string_len(key));
        let array=ptr::addr_of_mut!((**fn_host::current()).defer);
        if (*array).itemsize==0 {garray::reovim_ga_init(array,size_of::<Deferred>() as i32,10);}
        garray::reovim_ga_grow(array,1);
        let item=(*array).data.cast::<Deferred>().add((*array).len as usize);(*array).len+=1;
        (*item).name=saved;(*item).count=count;
        for i in (0..count).rev(){ptr::copy_nonoverlapping(args.add(i as usize),ptr::addr_of_mut!((*item).args).cast::<Value>().add(i as usize),1);}
    }
});
function!(handle_defer_one,reovim_user_handle_defer_one,(fc:*mut Call)->(),{
    unsafe {
        let mut index=(*fc).defer.len-1;
        while index>=0 {
            let item=(*fc).defer.data.cast::<Deferred>().add(index as usize);
            if !(*item).name.is_null(){
                let mut execution=FuncExec::evaluated();
                let mut result=core::mem::MaybeUninit::<Value>::uninit();
                ptr::write(ptr::addr_of_mut!((*result.as_mut_ptr()).kind),UNKNOWN);
                let key=(*item).name;(*item).name=ptr::null_mut();
                let mut state=core::mem::MaybeUninit::<ExceptionState>::uninit();
                retired::exception_state_save(state.as_mut_ptr().cast());retired::exception_state_clear();
                call_func(key,-1,result.as_mut_ptr(),(*item).count,ptr::addr_of_mut!((*item).args).cast::<Value>(),&mut execution);
                retired::exception_state_restore(state.as_mut_ptr().cast());
                crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());crate::allocation::xfree(key.cast());
                for i in (0..(*item).count).rev(){crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).args).cast::<Value>().add(i as usize));}
            }
            index-=1;
        }
        garray::reovim_ga_clear(ptr::addr_of_mut!((*fc).defer));
    }
});
function!(invoke_all_defer,reovim_user_invoke_all_defer,()->(),{
    unsafe {
        let mut fc=*fn_host::current();
        while !fc.is_null(){handle_defer_one(fc);fc=(*fc).caller;}
        let mut entry=*fn_host::stack();
        while !entry.is_null(){
            let mut fc=(*entry).top;
            while !fc.is_null(){handle_defer_one(fc);fc=(*fc).caller;}
            entry=(*entry).next;
        }
    }
});

pub use reovim_user_invoke_all_defer as invoke_all_defer_native;
function!(call_user_func_check,reovim_user_call_user_func_check,(fp:*mut Function,count:i32,args:*mut Value,result:*mut Value,execution:*mut FuncExec,selfdict:*mut Dict)->i32,{
    unsafe {
        if (*fp).flags&0x800!=0 {return retired::typval_exec_lua_callable((*fp).lua_ref,count,args,result);}
        if let Some((engine, id)) = (*fp).script_ref() {
            crate::upcalls_l6_api::reovim_upcall_l6a_call_script_ref(engine, id, count, args, result);
            return 5;
        }
        if (*fp).flags&2!=0 && !(*execution).doesrange.is_null(){*(*execution).doesrange=true;}
        let error=check_user_func_argcount(fp,count);if error!=0{return error;}
        if (*fp).flags&4!=0 && selfdict.is_null(){4}
        else {
            call_user_func(fp,count,args,result,(*execution).firstline,(*execution).lastline,if (*fp).flags&4!=0{selfdict}else{ptr::null_mut()});5
        }
    }
});

function!(argv_add_base,reovim_user_argv_add_base,(base:*mut Value,args:*mut *mut Value,count:*mut i32,storage:*mut Value,base_count:*mut i32)->(),{
    unsafe {
        if !base.is_null(){
            ptr::copy(*args,storage.add(1),*count as usize);
            ptr::copy(base,storage,1);
            *count+=1;*args=storage;*base_count=1;
        }
    }
});
function!(call_func,reovim_user_call_func,(key:*const u8,length:i32,result:*mut Value,input_count:i32,input:*mut Value,execution:*mut FuncExec)->i32,{
    unsafe {
                (*result).kind=UNKNOWN;
        let length=if length<=0{garray::string_len(key)}else{length as usize};
        let partial=(*execution).partial;
        let mut fp=if partial.is_null(){ptr::null_mut()}else{(*partial).func.cast::<Function>()};
        let mut owned=ptr::null_mut();let mut translated=ptr::null_mut();let mut buffer=[0u8;41];
        let mut error=5;let mut fname=ptr::null_mut();let mut diagnostic=key;
        if fp.is_null() {
            let key_slice = core::slice::from_raw_parts(key, length);
            let plain_ascii = length > 0
                && length < buffer.len()
                && key_slice
                    .iter()
                    .all(|&b| b.is_ascii_alphanumeric() || b == b'_');
            if plain_ascii {
                ptr::copy_nonoverlapping(key, buffer.as_mut_ptr(), length);
                buffer[length] = 0;
                fname = buffer.as_mut_ptr();
            } else {
                owned = duplicate(key, length);
                fname = parser::reovim_fname_trans_sid(
                    owned,
                    buffer.as_mut_ptr(),
                    &mut translated,
                    &mut error);
            }
        }
        if !(*execution).doesrange.is_null(){*(*execution).doesrange=false;}
        let mut count=input_count;let mut args=input;let mut selfdict=(*execution).selfdict;
        let mut storage=core::mem::MaybeUninit::<[Value;21]>::uninit();let argv=storage.as_mut_ptr().cast::<Value>();
        let mut copied=0;let mut base_count=0;let mut ret=0;
        'dispatch: {
            if !partial.is_null(){
                if !(*partial).dict.is_null() && (selfdict.is_null() || !(*partial).auto){selfdict=(*partial).dict;}
                if error==5 && (*partial).argc>0 {
                    while copied<(*partial).argc {
                        if copied+input_count>=20{error=1;break 'dispatch;}
                        crate::value::reovim_tv_copy((*partial).argv.add(copied as usize),argv.add(copied as usize));copied+=1;
                    }
                    ptr::copy_nonoverlapping(input,argv.add(copied as usize),input_count as usize);
                    args=argv;count=(*partial).argc+input_count;
                }
            }
            if error==5 && (*execution).evaluate {
                let global=fp.is_null() && *fname==b'g' && *fname.add(1)==b':';
                let resolved=if global{fname.add(2)}else{fname};
                (*result).kind=NUMBER;(*result).data.number=0;error=0;
                if partial == super::vars::reovim_vars_get_partial(101_i32){
                    if length>0 {
                        error=5;argv_add_base((*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                        retired::nlua_typval_call(key,length,args,count,result);
                    }else{crate::allocation::xfree(owned.cast());owned=ptr::null_mut();diagnostic=c"v:lua".as_ptr().cast();}
                }else if !fp.is_null() || !parser::reovim_builtin_function(resolved,-1) {
                    if fp.is_null(){fp=find_func(resolved);}
                    if fp.is_null() && retired::reovim_userfunc_undefined(resolved) && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){fp=find_func(resolved);}
                    if fp.is_null() && crate::runtime::retired::c_script_autoload(resolved,garray::string_len(resolved),true) && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){fp=find_func(resolved);}
                    if !fp.is_null() {
                        if (*fp).flags&0x10!=0{error=7;}else{
                            if let Some(fill)=(*execution).argv_func{count=fill(count,args,copied,fp.cast());}
                            argv_add_base((*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                            error=call_user_func_check(fp,count,args,result,execution,selfdict);
                        }
                    }
                }else if !(*execution).basetv.is_null(){error=reovim_call_internal_method(fname,count,args,result,(*execution).basetv);}
                else{error=reovim_call_internal_func(fname,count,args,result);}
                retired::update_force_abort();
            }
            if error==5{ret=1;}
        }
        if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){user_func_error(error,if owned.is_null(){diagnostic}else{owned},(*execution).found_var);}
        while copied>0{copied-=1;crate::value::typval_retired::entry_tv_clear(argv.add((copied+base_count) as usize));}
        crate::allocation::xfree(translated.cast());crate::allocation::xfree(owned.cast());ret
    }
});

function!(call_simple_luafunc,reovim_user_call_simple_luafunc,(key:*const u8,length:usize,result:*mut Value)->i32,{
    unsafe {
        (*result).kind=NUMBER;(*result).data.number=0;
        let mut arg=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*arg.as_mut_ptr()).kind),UNKNOWN);
        retired::nlua_typval_call(key,length,arg.as_mut_ptr(),0,result);
        1
    }
});
function!(call_simple_func,reovim_user_call_simple_func,(key:*const u8,length:usize,result:*mut Value)->i32,{
    unsafe {
        (*result).kind=NUMBER;(*result).data.number=0;
        let raw = core::slice::from_raw_parts(key, length);
        let n = raw.iter().position(|&b| b == 0).unwrap_or(length);
        let mut owned = Vec::with_capacity(n + 1);
        owned.extend_from_slice(&raw[..n]);
        owned.push(0);
        let mut error=5;let mut translated=ptr::null_mut();let mut buffer=[0u8;41];
        let fname=parser::reovim_fname_trans_sid(owned.as_ptr(),buffer.as_mut_ptr(),&mut translated,&mut error);
        let resolved=if *fname==b'g' && *fname.add(1)==b':'{fname.add(2)}else{fname};
        let fp=find_func(resolved);let mut ret=0;
        if fp.is_null(){ret=2;}else if (*fp).flags&0x10!=0{error=7;}else{
            let mut arg=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*arg.as_mut_ptr()).kind),UNKNOWN);
            let mut execution=FuncExec::evaluated();error=call_user_func_check(fp,0,arg.as_mut_ptr(),result,&mut execution,ptr::null_mut());
            if error==5{ret=1;}
        }
        user_func_error(error,owned.as_ptr(),false);crate::allocation::xfree(translated.cast());ret
    }
});
function!(printable_func_name,reovim_user_printable_func_name,(fp:*mut Function)->*mut u8,{
    unsafe {if (*fp).expanded_name.is_null(){name(fp)}else{(*fp).expanded_name}}
});
function!(translated_function_exists,reovim_user_translated_function_exists,(key:*const u8)->bool,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if parser::reovim_builtin_function(key,-1){!crate::value::expression::evaluator::vars::retired::builtin_lookup(key).is_null()}else{!find_func(key).is_null()}}
});

function!(function_exists,reovim_user_function_exists,(key:*const u8,no_deref:bool)->bool,{
    unsafe {
        let mut cursor=key.cast_mut();
        let owned=trans_function_name(&mut cursor,false,7|if no_deref{8}else{0},ptr::null_mut(),ptr::null_mut());
        cursor=crate::text::reovim_text_skipwhite(cursor);
        let exists=!owned.is_null() && matches!(*cursor,0|b'(') && translated_function_exists(owned);
        crate::allocation::xfree(owned.cast());exists
    }
});
function!(get_lambda_name,reovim_user_get_lambda_name,()->NativeString,{
    unsafe {
        *fn_host::lambda_counter()=(*fn_host::lambda_counter()).wrapping_add(1);
        let value=i64::from(*fn_host::lambda_counter());let mut magnitude=value.unsigned_abs();let mut digits=[0u8;10];let mut n=0;
        loop{digits[n]=b'0'+(magnitude%10) as u8;n+=1;magnitude/=10;if magnitude==0{break;}}
        ptr::copy_nonoverlapping(b"<lambda>".as_ptr(),fn_host::lambda_buffer(),8);let mut length=8;
        if value<0{*fn_host::lambda_buffer().add(length)=b'-';length+=1;}
        while n>0{n-=1;*fn_host::lambda_buffer().add(length)=digits[n];length+=1;}
        *fn_host::lambda_buffer().add(length)=0;NativeString{data:fn_host::lambda_buffer(),len:length}
    }
});
function!(register_luafunc,reovim_user_register_luafunc,(lua:i32)->*mut u8,{
    // SAFETY: the live host owns the function table and the Lua ref is transferred.
    unsafe { register_script_ref(crate::script::ScriptEngine::Lua, lua) }
});

/// # Safety
/// The user-function host is initialized and this function takes ownership of `id`.
pub unsafe fn register_script_ref(engine: crate::script::ScriptEngine, id: i32) -> *mut u8 {
    // SAFETY: allocation and insertion use the editor thread's live function table.
    unsafe {
        let key = get_lambda_name();
        let fp = alloc_ufunc(key.data, key.len);
        (*fp).refs = 1;
        (*fp).varargs = 1;
        (*fp).flags = match engine {
            crate::script::ScriptEngine::Native => FC_NATIVE_REF,
            crate::script::ScriptEngine::Lua => 0x800,
        };
        (*fp).calls = 0;
        ptr::copy_nonoverlapping(
            fn_host::script_context(),
            ptr::addr_of_mut!((*fp).script),
            1,
        );
        (*fp).lua_ref = id;
        crate::hashtab::reovim_hash_add(fn_host::table(), name(fp));
        name(fp)
    }
}

function!(function_list_modified,reovim_user_function_list_modified,(previous:i32)->i32,{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if previous!=(*fn_host::table()).changed{(crate::value::typval_retired::reovim_value_message)(fn_host::modified_error());1}else{0}}
});

static FUNC_LINE_COPIES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes `{"line_copies":N,"slot_calls":S,"dict_calls":D}` to `RVI_USERFUNC_STATS_PATH`:
/// body lines copied for `do_cmdline`, and compiled calls with slot or `l:` dict locals.
pub fn dump_userfunc_stats() {
    if let Ok(path) = std::env::var("RVI_USERFUNC_STATS_PATH")
        && !path.is_empty()
    {
        let n = FUNC_LINE_COPIES.load(core::sync::atomic::Ordering::Relaxed);
        let (slots, dicts) = vm::call_stats();
        let json =
            format!("{{\"line_copies\":{n},\"slot_calls\":{slots},\"dict_calls\":{dicts}}}\n");
        let _ = std::fs::write(path, json);
    }
}

function!(get_func_line,reovim_user_get_func_line,(c:i32,cookie:*mut core::ffi::c_void,indent:i32,do_concat:bool)->*mut u8,{
    unsafe {
        let _=(c,indent,do_concat);let fc=cookie.cast::<Call>();let fp=(*fc).function;
        if (*fc).debug_tick!=reovim_base::editor_globals::debug_tick() {
            (*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),*retired::reovim_userfunc_source_line());(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        }
        if reovim_base::editor_globals::do_profiling()==1{crate::profile::reovim_profile_function_line_end(cookie);}
        let mut line=ptr::null_mut();
        if !((*fp).flags&1!=0 && *fn_host::did_emsg()!=0 && !retired::aborted_in_try()) && (*fc).returned==0 {
            while (*fc).line<(*fp).lines.len && (*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize)).is_null(){(*fc).line+=1;}
            if (*fc).line<(*fp).lines.len {
                let source=*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize);
                line=duplicate(source,garray::string_len(source));FUNC_LINE_COPIES.fetch_add(1,core::sync::atomic::Ordering::Relaxed);(*fc).line+=1;*retired::reovim_userfunc_source_line()=(*fc).line;
                if reovim_base::editor_globals::do_profiling()==1{crate::profile::reovim_profile_function_line_start(cookie);}
            }
        }
        if (*fc).breakpoint!=0 && (*fc).breakpoint<=*retired::reovim_userfunc_source_line() {
            retired::reovim_userfunc_breakpoint(name(fp),*retired::reovim_userfunc_source_line());
            (*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),*retired::reovim_userfunc_source_line());(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        }
        line
    }
});

#[repr(C)]
pub struct FunctionDict {
    dict: *mut Dict,
    new_key: *mut u8,
    item: *mut DictItem,
}
#[inline]
fn is_script_sid_bytes(key: &[u8]) -> bool {
    key.first() == Some(&b's') || key.get(2).is_some_and(|b| b.eq_ignore_ascii_case(&b'I'))
}
function!(trans_function_name,reovim_user_trans_function_name,(cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict,partial:*mut *mut Partial)->*mut u8,{
    unsafe {
                if !dict.is_null(){ptr::write_bytes(dict,0,1);}
        let mut start=*cursor;
        if *start==128 && *start.add(1)==253 && *start.add(2)==82 {
            *cursor=(*cursor).add(3);let n=crate::value::expression::reovim_get_id_len(cursor.cast());return duplicate(start,(n+3) as usize);
        }
        let mut lead=parser::reovim_eval_fname_script(start);
        if lead>2{start=start.add(lead as usize);}
        let mut lv=core::mem::MaybeUninit::<LValue>::uninit();
        let end=lvalue::reovim_lvalue_get(fn_host::lvalue(),start,ptr::null_mut(),lv.as_mut_ptr(),false,skip,flags|16,if lead>2{0}else{2});
        let lp=lv.as_mut_ptr();let mut output=ptr::null_mut();
        'translate: {
            if end==start{if !skip{argument_error(6,start);}break 'translate;}
            if end.is_null() || (!(*lp).tv.is_null() && (lead>2 || (*lp).range)) {
                if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){if !end.is_null(){argument_error(4,start);}}
                else{*cursor=reovim_find_name_end(start,ptr::null_mut(),ptr::null_mut(),1).cast_mut();}
                break 'translate;
            }
            if !(*lp).tv.is_null() {
                if !dict.is_null(){(*dict).dict=(*lp).dict;(*dict).new_key=(*lp).key;(*lp).key=ptr::null_mut();(*dict).item=(*lp).dict_item;}
                let tv=(*lp).tv;
                if (*tv).kind==FUNC && !(*tv).data.string.is_null(){let key=(*tv).data.string;output=duplicate(key,garray::string_len(key));*cursor=end;}
                else if (*tv).kind==PARTIAL && !(*tv).data.pointer.is_null(){
                    let bound=(*tv).data.pointer.cast::<Partial>();
                    if bound == super::vars::reovim_vars_get_partial(101_i32) && *end==b'.' {
                        let len=super::eval_host::lua_name_check(end.add(1),true);
                        if len==0 {
                            argument_error(11,c"v:lua".as_ptr().cast());break 'translate;
                        }
                        output=duplicate(end.add(1),len as usize);*cursor=end.add(1+len as usize);
                    }else{let key=reovim_partial_name(bound);output=duplicate(key,garray::string_len(key));*cursor=end;}
                    if !partial.is_null(){*partial=bound;}
                }else{
                    if !skip && flags&2==0 && (dict.is_null() || (*lp).dict.is_null() || (*dict).new_key.is_null()){argument_error(7,start);}
                    else{*cursor=end;}
                }
                break 'translate;
            }
            if (*lp).name.is_null(){*cursor=end;break 'translate;}
            let mut length;
            let mut resolved=ptr::null_mut();
            if !(*lp).expanded.is_null(){
                length=garray::string_len((*lp).expanded) as i32;
                resolved=parser::reovim_deref_func_name((*lp).expanded,&mut length,partial,flags&4!=0,ptr::null_mut());
                if resolved==(*lp).expanded{resolved=ptr::null_mut();}
            }else if flags&8==0{
                length=end.offset_from(*cursor) as i32;
                resolved=parser::reovim_deref_func_name(*cursor,&mut length,partial,flags&4!=0,ptr::null_mut());
                if resolved==*cursor{resolved=ptr::null_mut();}
            }
            if !resolved.is_null(){
                output=duplicate(resolved,garray::string_len(resolved));*cursor=end;
                if core::slice::from_raw_parts(output,garray::string_len(output)).starts_with(b"<SNR>"){
                    *output=128;*output.add(1)=253;*output.add(2)=82;ptr::copy(output.add(5),output.add(3),garray::string_len(output.add(5))+1);
                }
                break 'translate;
            }
            if !(*lp).expanded.is_null(){
                length=garray::string_len((*lp).expanded) as i32;
                if lead<=2 && (*lp).name==(*lp).expanded && (*lp).len>=2 && *(*lp).name==b's' && *(*lp).name.add(1)==b':'{
                    (*lp).name=(*lp).name.add(2);(*lp).len-=2;length-=2;lead=2;
                }
            }else{
                if lead == 2 || (*(*lp).name == b'g' && *(*lp).name.add(1) == b':') {
                    (*lp).name = (*lp).name.add(2);
                    // Skipped names have an end pointer but get_lval leaves their length at zero.
                    if !skip {
                        (*lp).len -= 2;
                    }
                }
                length=end.offset_from((*lp).name) as i32;
            }
            let mut sid=[0u8;20];let mut sid_len=0;
            if skip{lead=0;}else if lead>0{
                lead=3;
                if (!(*lp).expanded.is_null()
                    && is_script_sid_bytes(core::ffi::CStr::from_ptr((*lp).expanded.cast()).to_bytes()))
                    || is_script_sid_bytes(core::ffi::CStr::from_ptr((*cursor).cast()).to_bytes())
                {
                    if *fn_host::script_id()<=0{argument_error(8,start);break 'translate;}
                    let mut number=*fn_host::script_id() as u32;let mut digits=[0u8;10];let mut n=0;
                    loop{digits[n]=b'0'+(number%10) as u8;n+=1;number/=10;if number==0{break;}}
                    while n>0{n-=1;sid[sid_len]=digits[n];sid_len+=1;}sid[sid_len]=b'_';sid_len+=1;lead+=sid_len as i32;
                }
            }else if flags&1==0 && parser::reovim_builtin_function((*lp).name,(*lp).len as i32){argument_error(9,start);break 'translate;}
            if !skip && flags&2==0 && flags&8==0 {
                let mut colon=ptr::null();for i in (0..(*lp).len).rev(){let key=(*lp).name.add(i);if *key==b':'{colon=key;break;}}
                if !colon.is_null() && colon<end{argument_error(10,start);break 'translate;}
            }
            output=crate::allocation::xmalloc((length+lead+1) as usize).cast::<u8>();
            if !skip && lead>0{*output=128;*output.add(1)=253;*output.add(2)=82;if sid_len>0{ptr::copy_nonoverlapping(sid.as_ptr(),output.add(3),sid_len);}}
            ptr::copy((*lp).name,output.add(lead as usize),length as usize);*output.add((lead+length) as usize)=0;*cursor=end;
        }
        lvalue::reovim_lvalue_clear(fn_host::lvalue(),lp);output
    }
});

#[repr(C)]
pub struct ConditionalStack {
    flags: [i32; 50],
    pending: [u8; 50],
    values: [*mut core::ffi::c_void; 50],
    for_info: [*mut core::ffi::c_void; 50],
    line: [i32; 50],
    index: i32,
    loop_level: i32,
    try_level: i32,
    silent_list: *mut core::ffi::c_void,
    loop_flags: i32,
}
impl ConditionalStack {
    #[inline]
    pub(crate) const fn empty(try_level: i32) -> Self {
        Self {
            flags: [0; 50],
            pending: [0; 50],
            values: [ptr::null_mut(); 50],
            for_info: [ptr::null_mut(); 50],
            line: [0; 50],
            index: -1,
            loop_level: 0,
            try_level,
            silent_list: ptr::null_mut(),
            loop_flags: 0,
        }
    }
}
function!(do_return,reovim_user_do_return,(command:*mut core::ffi::c_void,reanimate:bool,is_cmd:bool,value:*mut core::ffi::c_void)->bool,{
    // SAFETY: `command` is a valid `ExCommand`; `stack` may be NULL for synthetic commands.
    unsafe {
        let stack=(*command.cast::<ExCommand>()).stack.cast::<ConditionalStack>();let mut value=value.cast::<Value>();
        if reanimate{(**fn_host::current()).returned=0;}
        let index=if stack.is_null(){-1}else{crate::upcalls_features::reovim_upcall_feat_ex_cleanup_conditionals(stack.cast(), 0, 1)};
        if index>=0{
            let i=index as usize;(*stack).pending[i]=24;
            if !is_cmd && !reanimate{(*stack).values[i]=value.cast();}
            else{
                if reanimate{value=(**fn_host::current()).result;}
                if !value.is_null(){
                    let saved=crate::allocation::xcalloc(1,size_of::<Value>()).cast::<Value>();
                    ptr::copy_nonoverlapping(value,saved,1);(*stack).values[i]=saved.cast();
                }else{(*stack).values[i]=ptr::null_mut();}
                if reanimate{let result=(**fn_host::current()).result;(*result).kind=NUMBER;(*result).data.number=0;}
            }
            retired::report_make_pending(24,value.cast());
        }else{
            (**fn_host::current()).returned=1;
            if !reanimate && !value.is_null(){
                let result=(**fn_host::current()).result;crate::value::typval_retired::entry_tv_clear(result);ptr::copy(value,result,1);
                if !is_cmd{crate::allocation::xfree(value.cast());}
            }
        }
        index<0
    }
});
function!(get_return_cmd,reovim_user_get_return_cmd,(value:*mut core::ffi::c_void)->*mut u8,{
    unsafe {
        let encoded=if value.is_null(){ptr::null_mut()}else{parser::reovim_encode_tv2echo(value.cast(),ptr::null_mut())};
        let length=if encoded.is_null(){0}else{garray::string_len(encoded)};
        ptr::copy_nonoverlapping(b":return ".as_ptr(),fn_host::io_buffer(),8);
        let copied=length.min(crate::value::expression::evaluator::userfunc::retired::IOSIZE-9);
        if copied>0{ptr::copy_nonoverlapping(encoded,fn_host::io_buffer().add(8),copied);}
        *fn_host::io_buffer().add(8+copied)=0;
        let total=8+length;
        let saved_len=if total>=crate::value::expression::evaluator::userfunc::retired::IOSIZE {
            ptr::copy_nonoverlapping(c"...".as_ptr().cast::<u8>(),fn_host::io_buffer().add(crate::value::expression::evaluator::userfunc::retired::IOSIZE-4),4);crate::value::expression::evaluator::userfunc::retired::IOSIZE-1
        }else{total};
        crate::allocation::xfree(encoded.cast());duplicate(fn_host::io_buffer(),saved_len)
    }
});
function!(callback_call_retnr,reovim_user_callback_call_retnr,(callback:*mut Callback,count:i32,args:*mut Value)->i64,{
    unsafe {
        let mut result=core::mem::MaybeUninit::<Value>::uninit();
        if !reovim_callback_call(callback,count,args,result.as_mut_ptr()){return -2;}
        let number=crate::value::reovim_tv_get_number_chk(result.as_mut_ptr(),ptr::null_mut());
        crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());number
    }
});

function!(ex_defer_inner,reovim_user_ex_defer_inner,(key:*mut u8,cursor:*mut *mut u8,partial:*const Partial,context:*mut EvalArg)->i32,{
    unsafe {
        if !can_add_defer(){return 0;}
        let mut storage=core::mem::MaybeUninit::<[Value;21]>::uninit();let args=storage.as_mut_ptr().cast::<Value>();
        let mut bound=0;
        if !partial.is_null(){
            if !(*partial).dict.is_null(){argument_error(12,key);return 0;}
            if (*partial).argc>0 {
                bound=(*partial).argc;
                for i in 0..bound{crate::value::reovim_tv_copy((*partial).argv.add(i as usize),args.add(i as usize));}
            }
        }
        let mut count=0;let mut success=parser::reovim_get_func_arguments(cursor,context,0,args.add(bound as usize),&mut count);count+=bound;
        if success==1 {
            if parser::reovim_builtin_function(key,-1){
                let function=crate::value::expression::evaluator::vars::retired::builtin_lookup(key);
                if function.is_null(){user_func_error(0,key,false);success=0;}
                else if reovim_check_internal_func(function,count)==-1{success=0;}
            }else{
                let fp=find_func(key);
                if !fp.is_null(){let error=check_user_func_argcount(fp,count);if error!=0{user_func_error(error,key,false);success=0;}}
            }
        }
        if success==0{while count>0{count-=1;crate::value::typval_retired::entry_tv_clear(args.add(count as usize));}return 0;}
        add_defer(key,count,args);1
    }
});

function!(free_all_functions,reovim_user_free_all_functions,()->(),{
    unsafe {
        while !(*fn_host::current()).is_null(){
            crate::value::typval_retired::entry_tv_clear((**fn_host::current()).result);cleanup_function_call(*fn_host::current());
            if (*fn_host::current()).is_null() && !(*fn_host::stack()).is_null(){restore_funccal();}
        }
        let mut remaining=1;
        while remaining>0{
            remaining=(*fn_host::table()).used;let mut item=(*fn_host::table()).array;
            while remaining>0{
                if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {
                    let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if !func_name_refcount(name(fp)){
                        let changed=(*fn_host::table()).changed;func_clear(fp,true);
                        if changed!=(*fn_host::table()).changed{break;}
                    }
                    remaining-=1;
                }
                item=item.add(1);
            }
        }
        let mut skipped=0;
        while (*fn_host::table()).used>skipped{
            let mut remaining=(*fn_host::table()).used;let mut item=(*fn_host::table()).array;
            while remaining>0{
                if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {
                    remaining-=1;let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if func_name_refcount(name(fp)){skipped+=1;}
                    else{func_free(fp);skipped=0;break;}
                }
                item=item.add(1);
            }
        }
        if skipped==0{crate::hashtab::reovim_hash_clear(fn_host::table());}
    }
});

function!(emsg_funcname,reovim_user_emsg_funcname,(message:*const u8,key:*const u8)->(),{
    unsafe {
        let mut owned: Vec<u8> = Vec::new();
        let display = if *key==128 && *key.add(1)!=0 && *key.add(2)!=0 {
            let suffix = core::ffi::CStr::from_ptr(key.add(3).cast()).to_bytes();
            owned.reserve(5 + suffix.len() + 1);
            owned.extend_from_slice(b"<SNR>");
            owned.extend_from_slice(suffix);
            owned.push(0);
            owned.as_ptr()
        } else {
            key
        };
        (crate::value::typval_retired::reovim_value_string_error)(message,display);
    }
});
function!(user_func_error,reovim_user_user_func_error,(error:i32,key:*const u8,found_var:bool)->(),{
    unsafe {
        if error==0 && found_var{(crate::value::typval_retired::reovim_value_string_error)(c"E1085: Not a callable type: %s".as_ptr().cast(),key);return;}
        let message=match error{
            0=>super::eval_host::unknown_func(),
            1=>crate::value::typval_retired::reovim_value_translate(super::eval_host::too_many_args()),
            2=>crate::value::typval_retired::reovim_value_translate(super::eval_host::too_few_args()),
            3=>c"E120: Using <SID> not in a script context: %s".as_ptr().cast(),
            4=>c"E725: Calling dict function without Dictionary: %s".as_ptr().cast(),
            7=>c"E933: Function was deleted: %s".as_ptr().cast(),
            8=>c"E276: Cannot use function as a method: %s".as_ptr().cast(),
            _=>return,
        };
        emsg_funcname(message,key);
    }
});

pub use crate::value::abi_types::ExCommand;
function!(ex_return,reovim_user_ex_return,(command:*mut ExCommand)->(),{
    unsafe {
        let arg=(*command).arg;let mut returning=false;
        if (*fn_host::current()).is_null(){(crate::value::typval_retired::reovim_value_message)(c"E133: :return not inside a function".as_ptr().cast());return;}
        let mut context=EvalArg::parsing();context.flags=if (*command).skip!=0{0}else{1};
        if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(1);}
        (*command).next=ptr::null_mut();let mut result=core::mem::MaybeUninit::<Value>::uninit();
        if !matches!(*arg,0|b'|'|b'\n') && reovim_eval0(arg,result.as_mut_ptr(),command.cast(),&mut context)!=0{
            if (*command).skip==0{returning=do_return(command.cast(),false,true,result.as_mut_ptr().cast());}
            else{crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());}
        }else if (*command).skip==0{
            retired::update_force_abort();if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){returning=do_return(command.cast(),false,true,ptr::null_mut());}
        }
        if returning{(*command).next=ptr::null_mut();}else if (*command).next.is_null(){(*command).next=super::eval_host::next_command(arg);}
        if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(-1);}
        reovim_clear_evalarg(&mut context,command.cast());
    }
});
function!(ex_delfunction,reovim_user_ex_delfunction,(command:*mut ExCommand)->(),{
    unsafe {
        let mut cursor=(*command).arg;
        let mut dict=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dict.as_mut_ptr();
        let owned=trans_function_name(&mut cursor,(*command).skip!=0,0,dp,ptr::null_mut());crate::allocation::xfree((*dp).new_key.cast());
        if owned.is_null(){if !(*dp).dict.is_null() && (*command).skip==0{argument_error(7,(*command).arg);}return;}
        if !super::eval_host::ends_command(i32::from(*crate::text::reovim_text_skipwhite(cursor))){crate::allocation::xfree(owned.cast());(crate::value::typval_retired::reovim_value_string_error)(super::eval_host::trailing_arg(),cursor);return;}
        (*command).next=super::eval_host::next_command(cursor);if !(*command).next.is_null(){*cursor=0;}
        if (*owned).is_ascii_digit() && (*dp).dict.is_null(){if (*command).skip==0{argument_error(4,(*command).arg);}crate::allocation::xfree(owned.cast());return;}
        let fp=if (*command).skip==0{find_func(owned)}else{ptr::null_mut()};crate::allocation::xfree(owned.cast());
        if (*command).skip!=0{return;}
        if fp.is_null(){if (*command).force==0{(crate::value::typval_retired::reovim_value_string_error)(c"E130: Unknown function: %s".as_ptr().cast(),(*command).arg);}return;}
        if (*fp).calls>0{(crate::value::typval_retired::reovim_value_string_error)(c"E131: Cannot delete function %s: It is in use".as_ptr().cast(),(*command).arg);return;}
        if (*fp).refs>2{(crate::value::typval_retired::reovim_value_string_error)(c"Cannot delete function %s: It is being used internally".as_ptr().cast(),(*command).arg);return;}
        if !(*dp).dict.is_null(){crate::value::reovim_tv_dict_item_remove((*dp).dict,(*dp).item);}
        else if (*fp).refs>if func_name_refcount(name(fp)){0}else{1}{if func_remove(fp){(*fp).refs-=1;}(*fp).flags|=0x10;}
        else{func_clear_free(fp,false);}
    }
});

function!(ex_call_inner,reovim_user_ex_call_inner,(command:*mut ExCommand,key:*mut u8,cursor:*mut *mut u8,start:*mut u8,initial:*const FuncExec,context:*mut EvalArg)->i32,{
    unsafe {
        let mut line=(*command).firstline;let mut failed=0;
        while line<=(*command).lastline {
            if (*command).address_count>0{
                if line>*(*super::eval_host::current_buffer()).byte_add(crate::value::window::BUF_LINES).cast::<i32>(){(crate::value::typval_retired::reovim_value_message)(c"E16: Invalid range".as_ptr().cast());break;}
                *(*super::eval_host::current_window()).byte_add(crate::value::window::host::win_cursor()).cast::<crate::value::mbyte::Position>() = crate::value::mbyte::Position { line, col: 0, extra: 0 };
            }
            *cursor=start;let mut range=false;let mut execution=ptr::read(initial);execution.doesrange=&mut range;
            let mut result=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*result.as_mut_ptr()).kind),UNKNOWN);
            if parser::reovim_get_func_tv(key,-1,result.as_mut_ptr(),cursor,context,&mut execution)==0{failed=1;break;}
            let mut evaluate=EvalArg::parsing();evaluate.flags=1;
            if parser::reovim_handle_subscript(cursor.cast(),result.as_mut_ptr(),&mut evaluate,true)==0{failed=1;break;}
            crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());if range || crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){break;}line+=1;
        }
        failed
    }
});
function!(ex_call,reovim_user_ex_call,(command:*mut ExCommand)->(),{
    unsafe {
        let mut cursor=(*command).arg;
        let mut context=EvalArg::parsing();reovim_fill_evalarg_from_eap(&mut context,command.cast(),(*command).skip!=0);
        if (*command).skip!=0{
            let mut result=core::mem::MaybeUninit::<Value>::uninit();reovim_base::editor_globals::add_emsg_skip(1);
            if reovim_eval0((*command).arg,result.as_mut_ptr(),command.cast(),&mut context)!=0{crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());}
            reovim_base::editor_globals::add_emsg_skip(-1);reovim_clear_evalarg(&mut context,command.cast());return;
        }
        let mut dict=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dict.as_mut_ptr();let mut partial=ptr::null_mut();
        let owned=trans_function_name(&mut cursor,false,1,dp,&mut partial);
        if !(*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),(*dp).new_key);crate::allocation::xfree((*dp).new_key.cast());}
        if owned.is_null(){return;}
        if !(*dp).dict.is_null(){(*(*dp).dict).refs+=1;}
        let mut len=garray::string_len(owned) as i32;let mut found=false;
        let key=parser::reovim_deref_func_name(owned,&mut len,if partial.is_null(){&mut partial}else{ptr::null_mut()},false,&mut found);
        let start=crate::text::reovim_text_skipwhite(cursor);
        'execute: {
            if *start!=b'('{(crate::value::typval_retired::reovim_value_string_error)(c"E107: Missing parentheses: %s".as_ptr().cast(),(*command).arg);break 'execute;}

            let failed = if (*command).index==crate::value::expression::evaluator::userfunc::retired::CMD_DEFER{cursor=start;ex_defer_inner(key,&mut cursor,partial,&mut context)==0}
            else{
                let mut execution=FuncExec::evaluated();execution.partial=partial;execution.selfdict=(*dp).dict;
                execution.firstline=(*command).firstline;execution.lastline=(*command).lastline;execution.found_var=found;
                ex_call_inner(command,key,&mut cursor,start,&execution,&mut context)!=0
            };
            let in_try = !(*command).stack.is_null()
                && (*(*command).stack.cast::<ConditionalStack>()).try_level > 0;
            if (!crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() || *fn_host::thrown()) && (!failed || in_try){
                if !super::eval_host::ends_command(i32::from(*cursor)){
                    if !failed && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){reovim_base::editor_globals::set_emsg_severe(1);(crate::value::typval_retired::reovim_value_string_error)(super::eval_host::trailing_arg(),cursor);}
                }else{(*command).next=super::eval_host::next_command(cursor);}
            }
            reovim_clear_evalarg(&mut context,command.cast());
        }
        crate::value::reovim_tv_dict_unref((*dp).dict);crate::allocation::xfree(owned.cast());
    }
});

use crate::text::reovim_text_skipwhite as body_white;
#[inline]
unsafe fn body_command(p: *mut *mut u8, key: &core::ffi::CStr, min: i32) -> bool {
    // SAFETY: `p` points to a live command cursor and `key` is a NUL-terminated static literal.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_checkforcmd(p, key.as_ptr().cast(), min)
    }
}

/// Safe Rust heredoc language command matcher (`py`/`py3`/`pyx`, `pe`, `tc`, `lua`, `rub`, `mz`).
#[inline]
fn heredoc_language_bytes(line: &[u8]) -> bool {
    let b2 = line.get(2).copied().unwrap_or(0);
    let b3 = line.get(3).copied().unwrap_or(0);
    (line.starts_with(b"py")
        && (!b2.is_ascii_alphanumeric()
            || b2 == b't'
            || (matches!(b2, b'3' | b'x') && !b3.is_ascii_alphabetic())))
        || (line.starts_with(b"pe") && (!b2.is_ascii_alphabetic() || b2 == b'r'))
        || (line.starts_with(b"tc") && (!b2.is_ascii_alphabetic() || b2 == b'l'))
        || (line.starts_with(b"lua") && !b3.is_ascii_alphabetic())
        || (line.starts_with(b"rub") && (!b3.is_ascii_alphabetic() || b3 == b'y'))
        || (line.starts_with(b"mz") && (!b2.is_ascii_alphabetic() || b2 == b's'))
}

#[inline]
fn starts_with_keyword_delim(slice: &[u8], word: &[u8]) -> bool {
    slice.starts_with(word)
        && matches!(
            slice.get(word.len()).copied().unwrap_or(0),
            0 | b' ' | b'\t'
        )
}

function!(get_function_body,reovim_user_get_function_body,(command:*mut ExCommand,lines:*mut GArray,input:*mut u8,to_free:*mut *mut u8,show:bool)->i32,{
    unsafe {
        let mut wait=*fn_host::wait_return();let mut input=input;let mut indent=2;let mut nesting=0;
        let mut marker: Option<Vec<u8>> = None;
        let mut trimmed: Option<Vec<u8>> = None;
        let mut heredoc=false;let mut concatenate=true;let mut result=0;
        'body: loop {
            if *fn_host::key_typed(){reovim_base::editor_globals::set_msg_scroll(1);wait=false;}*fn_host::wait_return()=false;
            let line;
            if !input.is_null(){
                line=input;let mut end=input;while !matches!(*end,0|b'\n'){end=end.add(1);}
                if *end==0{input=end;}else{*end=0;input=end.add(1);}
            }else{
                crate::allocation::xfree((*to_free).cast());
                line=if let Some(get)=(*command).getline{get(i32::from(b':'),(*command).cookie,indent,concatenate)}else{retired::getcmdline(i32::from(b':'),0,indent,concatenate)};
                *to_free=line;
            }
            if *fn_host::key_typed(){reovim_base::editor_globals::set_lines_left(*fn_host::rows()-1);}
            if line.is_null(){
                if let Some(ref m) = marker {
                    let mut cstr = Vec::with_capacity(m.len() + 1);
                    cstr.extend_from_slice(m);
                    cstr.push(0);
                    (crate::value::typval_retired::reovim_value_string_error)(c"E1145: Missing heredoc end marker: %s".as_ptr().cast(), cstr.as_ptr());
                } else {
                    (crate::value::typval_retired::reovim_value_message)(c"E126: Missing :endfunction".as_ptr().cast());
                }
                break 'body;
            }
            if show{retired::ui_ext_cmdline_block_append(indent as usize,line);}
            let sourced=retired::get_sourced_lnum((*command).getline,(*command).cookie);let current=*retired::reovim_userfunc_source_line();let offset=if current<sourced{sourced-current}else{0};
            let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
            if let Some(ref m) = marker {
                let candidate = match trimmed.as_deref() {
                    None => Some(line_bytes),
                    Some(_) if heredoc && body_white(line) == line => Some(line_bytes),
                    Some(prefix_bytes) => line_bytes.strip_prefix(prefix_bytes),
                };
                if candidate == Some(m.as_slice()) {
                    marker = None;
                    trimmed = None;
                    concatenate = true;
                    heredoc = false;
                }
            }else{
                let mut p=line;while matches!(*p,b' '|b'\t'|b':'){p=p.add(1);}
                if body_command(&mut p,c"endfunction",4){
                    let outer=nesting==0;nesting-=1;
                    if outer{
                        if *p==b'!'{p=p.add(1);}
                        let next=if *p==b'|'{p.add(1)}else if !input.is_null() && *body_white(input)!=0{input}else{ptr::null_mut()};
                        if next.is_null() && !matches!(*p,0|b'"') && *fn_host::verbose()>0{end_warning(p);}
                        if !next.is_null(){(*command).next=next;if !(*to_free).is_null(){crate::allocation::xfree((*(*command).command_line).cast());*(*command).command_line= *to_free;*to_free=ptr::null_mut();}}
                        if *fn_host::did_emsg()==0{result=1;}break 'body;
                    }
                }
                let p_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                if indent>2 && p_bytes.starts_with(b"end"){indent-=2;}
                else if p_bytes.starts_with(b"if") || p_bytes.starts_with(b"wh") || p_bytes.starts_with(b"for") || p_bytes.starts_with(b"try"){indent+=2;}
                if body_command(&mut p,c"function",2){
                    if *p==b'!'{p=body_white(p.add(1));}
                    p=p.add(parser::reovim_eval_fname_script(p) as usize);
                    let key=trans_function_name(&mut p,true,0,ptr::null_mut(),ptr::null_mut());crate::allocation::xfree(key.cast());
                    if *body_white(p)==b'('{
                        if nesting==49{(crate::value::typval_retired::reovim_value_message)(c"E1058: Function nesting too deep".as_ptr().cast());}
                        else{nesting+=1;indent+=2;}
                    }
                }
                p=crate::upcalls_l4_eval::reovim_upcall_l4e_ex_range(p, ptr::null_mut(), 0);let saved=p;
                if (body_command(&mut p,c"append",1) || body_command(&mut p,c"change",1) || body_command(&mut p,c"insert",1)) && matches!(*p,0|b' '|b'\t'|b'\n'|b'!'|b'|'){
                    marker = Some(b".".to_vec());
                }else{p=saved;}
                let mut arg=body_white(crate::text::reovim_text_skiptowhite(p));
                let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
                let p_cmd_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                if arg_bytes.starts_with(b"<<") && heredoc_language_bytes(p_cmd_bytes){
                    p=body_white(arg.add(2));
                    let p_slice = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                    if starts_with_keyword_delim(p_slice, b"trim"){
                        p=body_white(p.add(4));
                        let trim_len = body_white(line).offset_from(line) as usize;
                        trimmed = Some(line_bytes[..trim_len].to_vec());
                    }
                    marker = if *p == 0 {
                        Some(b".".to_vec())
                    } else {
                        let mlen = crate::text::reovim_text_skiptowhite(p).offset_from(p) as usize;
                        Some(core::slice::from_raw_parts(p, mlen).to_vec())
                    };
                    concatenate=false;heredoc=true;
                }
                if !heredoc{
                    arg=p;
                    if body_command(&mut arg,c"let",2) || body_command(&mut p,c"const",5){
                        let mut count=0;let mut semicolon=0;
                        arg=reovim_skip_var_list(arg,&mut count,&mut semicolon,true).cast_mut();
                        if !arg.is_null(){arg=body_white(arg);}
                        if !arg.is_null() && core::ffi::CStr::from_ptr(arg.cast()).to_bytes().starts_with(b"=<<"){
                            p=body_white(arg.add(3));let mut has_trim=false;
                            loop{
                                let p_slice = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                                if starts_with_keyword_delim(p_slice, b"trim"){p=body_white(p.add(4));has_trim=true;continue;}
                                if starts_with_keyword_delim(p_slice, b"eval"){p=body_white(p.add(4));continue;}
                                break;
                            }
                            if has_trim{
                                let trim_len = body_white(line).offset_from(line) as usize;
                                trimmed = Some(line_bytes[..trim_len].to_vec());
                            }
                            let mlen = crate::text::reovim_text_skiptowhite(p).offset_from(p) as usize;
                            marker = Some(core::slice::from_raw_parts(p, mlen).to_vec());
                            concatenate=false;heredoc=true;
                        }
                    }
                }
            }
            garray::reovim_ga_grow(lines,1+offset);
            let copy=duplicate(line,line_bytes.len());let data=(*lines).data.cast::<*mut u8>();*data.add((*lines).len as usize)=copy;(*lines).len+=1;
            for _ in 0..offset{*data.add((*lines).len as usize)=ptr::null_mut();(*lines).len+=1;}
            if !input.is_null() && *input==0{input=ptr::null_mut();}
        }
        *fn_host::wait_return()|=wait;result
    }
});

function!(list_func_head,reovim_user_list_func_head,(fp:*mut Function,indent:bool,force:bool)->i32,{
    unsafe {
        let changed=(*fn_host::table()).changed;crate::message::reovim_msg_start();if function_list_modified(changed)!=0{return 0;}
        if indent{crate::message::reovim_msg_puts(c"   ".as_ptr().cast());}
        crate::message::reovim_msg_puts(if force{c"function! ".as_ptr().cast()}else{c"function ".as_ptr().cast()});
        crate::message::reovim_msg_puts(printable_func_name(fp));crate::message::reovim_msg_putchar(i32::from(b'('));let mut index=0;
        while index<(*fp).args.len {
            if index!=0{crate::message::reovim_msg_puts(c", ".as_ptr().cast());}
            crate::message::reovim_msg_puts(*(*fp).args.data.cast::<*mut u8>().add(index as usize));
            if index>=(*fp).args.len-(*fp).defaults.len {
                crate::message::reovim_msg_puts(c" = ".as_ptr().cast());crate::message::reovim_msg_puts(*(*fp).defaults.data.cast::<*mut u8>().add((index-(*fp).args.len+(*fp).defaults.len) as usize));
            }
            index+=1;
        }
        if (*fp).varargs!=0{if index!=0{crate::message::reovim_msg_puts(c", ".as_ptr().cast());}crate::message::reovim_msg_puts(c"...".as_ptr().cast());}
        crate::message::reovim_msg_putchar(i32::from(b')'));
        for (flag,word) in [(1,c" abort"),(2,c" range"),(4,c" dict"),(8,c" closure")]{if (*fp).flags&flag!=0{crate::message::reovim_msg_puts(word.as_ptr().cast());}}
        crate::message::reovim_msg_clr_eos();if *fn_host::verbose()>0{retired::last_set_msg(ptr::read(ptr::addr_of!((*fp).script)));}1
    }
});
function!(list_functions,reovim_user_list_functions,(regexp:*mut RegMatch)->(),{
    unsafe {
        let changed=(*fn_host::table()).changed;let mut todo=(*fn_host::table()).used;let mut item=(*fn_host::table()).array;crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        while todo>0 && !*crate::value::host::got_int(){
            if !(*item).key.is_null() && (*item).key!=crate::hashtab::removed() {
                let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();todo-=1;
                let show=if regexp.is_null(){!crate::message::reovim_message_filtered(name(fp)) && !func_name_refcount(name(fp))}else{!(*name(fp)).is_ascii_digit() && crate::regex::boundaries::reovim_regex_exec(regexp.cast(), name(fp), 0)};
                if show && (list_func_head(fp,false,false)==0 || function_list_modified(changed)!=0){return;}
            }
            item=item.add(1);
        }
    }
});
function!(list_one_function,reovim_user_list_one_function,(command:*mut ExCommand,key:*mut u8,cursor:*mut u8)->*mut Function,{
    unsafe {
        if !super::eval_host::ends_command(i32::from(*body_white(cursor))){(crate::value::typval_retired::reovim_value_string_error)(super::eval_host::trailing_arg(),cursor);return ptr::null_mut();}
        (*command).next=super::eval_host::next_command(cursor);if !(*command).next.is_null(){*cursor=0;}
        if (*command).skip!=0 || *crate::value::host::got_int(){return ptr::null_mut();}
        let fp=find_func(key);if fp.is_null(){emsg_funcname(c"E123: Undefined function: %s".as_ptr().cast(),key);return ptr::null_mut();}
        let changed=(*fn_host::table()).changed;crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        if list_func_head(fp,(*command).force==0,(*command).force!=0)==0{return fp;}
        let mut index=0;
        while index<(*fp).lines.len && !*crate::value::host::got_int(){
            if !(*(*fp).lines.data.cast::<*mut u8>().add(index as usize)).is_null(){
                crate::message::reovim_msg_putchar(i32::from(b'\n'));
                if (*command).force==0 {
                    crate::message::reovim_msg_outnum(index+1);if index<9{crate::message::reovim_msg_putchar(i32::from(b' '));}
if index<99{crate::message::reovim_msg_putchar(i32::from(b' '));}
                    if function_list_modified(changed)!=0{break;}
                }
                crate::message::reovim_msg_prt_line(*(*fp).lines.data.cast::<*mut u8>().add(index as usize), false);crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            }
            index+=1;
        }
        if !*crate::value::host::got_int(){crate::message::reovim_msg_putchar(i32::from(b'\n'));if function_list_modified(changed)==0{crate::message::reovim_msg_puts(if (*command).force!=0{c"endfunction".as_ptr().cast()}else{c"   endfunction".as_ptr().cast()});}}
        fp
    }
});
/// Pure Safe Rust formatter turning `s:name` or `<SID>name` into `<SNR>{id}_name`.
fn format_scriptlocal_funcname_bytes(key: &[u8], script_id: u32) -> Option<Vec<u8>> {
    let suffix = key
        .strip_prefix(b"s:")
        .or_else(|| key.strip_prefix(b"<SID>"))?;
    let prefix = format!("<SNR>{script_id}_");
    let mut out = Vec::with_capacity(prefix.len() + suffix.len());
    out.extend_from_slice(prefix.as_bytes());
    out.extend_from_slice(suffix);
    Some(out)
}

function!(get_scriptlocal_funcname,reovim_user_get_scriptlocal_funcname,(key:*mut u8)->*mut u8,{
    // SAFETY: `key` is NULL or a valid NUL-terminated C string; returned buffer is `xmalloc`-allocated.
    unsafe {
        if key.is_null() {
            return ptr::null_mut();
        }
        let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
        if !key_bytes.starts_with(b"s:") && !key_bytes.starts_with(b"<SID>") {
            return ptr::null_mut();
        }
        let id = *fn_host::script_id();
        if id <= 0 || id > *fn_host::script_count() {
            argument_error(8, key);
            return ptr::null_mut();
        }
        let formatted = format_scriptlocal_funcname_bytes(key_bytes, id as u32).unwrap();
        let result = crate::allocation::xmalloc(formatted.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(formatted.as_ptr(), result, formatted.len());
        *result.add(formatted.len()) = 0;
        result
    }
});

function!(get_lambda_tv,reovim_user_get_lambda_tv,(cursor:*mut *mut u8,result:*mut Value,context:*mut EvalArg)->i32,{
    unsafe {
        let evaluate=!context.is_null() && (*context).flags&1!=0;let mut args:GArray=core::mem::zeroed();
        let previous=*fn_host::local_usage();let mut used=false;let mut retained=ptr::null_mut();
        let mut probe=body_white((*cursor).add(1));
        if get_function_args(&mut probe,b'-',ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),true)==0 || *probe!=b'>'{return 2;}
        *cursor=body_white((*cursor).add(1));let mut varargs=0;let mut success=0;
        'parse: {
            if get_function_args(cursor,b'-',if evaluate{&mut args}else{ptr::null_mut()},&mut varargs,ptr::null_mut(),false)==0 || **cursor!=b'>'{break 'parse;}
            if evaluate{*fn_host::local_usage()=&mut used;}
            *cursor=body_white((*cursor).add(1));let start=*cursor;
            if reovim_skip_expr(cursor,context)==0{break 'parse;}
            let end=*cursor;
            if !context.is_null(){retained=(*context).tofree;(*context).tofree=ptr::null_mut();}
            *cursor=body_white(*cursor);
            if **cursor!=b'}'{(crate::value::typval_retired::reovim_value_string_error)(c"E451: Expected }: %s".as_ptr().cast(),*cursor);break 'parse;}
            *cursor=(*cursor).add(1);
            if evaluate{
                let key=get_lambda_name();let fp=alloc_ufunc(key.data,key.len);
                let partial=crate::allocation::xcalloc(1,size_of::<Partial>()).cast::<Partial>();
                let mut lines:GArray=core::mem::zeroed();garray::reovim_ga_init(&mut lines,size_of::<*mut u8>() as i32,1);garray::reovim_ga_grow(&mut lines,1);
                let len=end.offset_from(start) as usize;let line=crate::allocation::xmalloc(len+8).cast::<u8>();
                *lines.data.cast::<*mut u8>()=line;lines.len+=1;ptr::copy_nonoverlapping(b"return ".as_ptr(),line,7);ptr::copy_nonoverlapping(start,line.add(7),len);*line.add(7+len)=0;
                let mut flags=if core::slice::from_raw_parts(line.add(7),garray::string_len(line.add(7))).windows(2).any(|v|v==b"a:"){0}else{0x200};
                (*fp).refs=1;crate::hashtab::reovim_hash_add(fn_host::table(),name(fp));ptr::copy_nonoverlapping(&args,ptr::addr_of_mut!((*fp).args),1);
                garray::reovim_ga_init(ptr::addr_of_mut!((*fp).defaults),size_of::<*mut u8>() as i32,1);ptr::copy_nonoverlapping(&lines,ptr::addr_of_mut!((*fp).lines),1);
                if !(*fn_host::current()).is_null() && used{flags|=8;register_closure(fp);}else{(*fp).scoped=ptr::null_mut();}
                if retired::prof_def_func(){crate::profile::reovim_profile_function_init(fp.cast());}
                if *super::eval_host::sandbox()!=0{flags|=0x40;}
                (*fp).varargs=1;(*fp).flags=flags;(*fp).calls=0;ptr::copy_nonoverlapping(fn_host::script_context(),ptr::addr_of_mut!((*fp).script),1);
                (*fp).script.line+=*retired::reovim_userfunc_source_line()-lines.len;
                (*partial).func=fp.cast();(*partial).refs=1;(*result).data.pointer=partial.cast();(*result).kind=PARTIAL;
            }
            success=1;
        }
        if success==0{garray::reovim_ga_clear_strings(&mut args);crate::allocation::xfree(ptr::null_mut());}
        if success!=0{*fn_host::local_usage()=previous;}
        if !context.is_null() && (*context).tofree.is_null(){(*context).tofree=retained;}else{crate::allocation::xfree(retained.cast());}
        if success==0{*fn_host::local_usage()=previous;}
        success
    }
});

function!(save_function_name,reovim_user_save_function_name,(cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict)->*mut u8,{
    unsafe{
        let mut p=*cursor;let saved;
        if core::ffi::CStr::from_ptr(p.cast()).to_bytes().starts_with(b"<lambda>"){
            p=p.add(8);crate::value::expression::text::reovim_getdigits(&mut p,false,0);
            saved=duplicate(*cursor,p.offset_from(*cursor) as usize);if !dict.is_null(){ptr::write_bytes(dict,0,1);}
        }else{saved=trans_function_name(&mut p,skip,flags,dict,ptr::null_mut());}
        *cursor=p;saved
    }
});
function!(list_functions_matching_pat,reovim_user_list_functions_matching_pat,(command:*mut ExCommand)->*mut u8,{
    unsafe {
        let mut cursor=crate::regex::boundaries::reovim_regex_skip((*command).arg.add(1), i32::from(b'/'), 1);
        if (*command).skip==0 {
            let saved=*cursor;*cursor=0;let program=crate::regex::reovim_vim_regcomp((*command).arg.add(1), 1).cast::<core::ffi::c_void>();*cursor=saved;
            if !program.is_null(){
                let mut regexp=core::mem::MaybeUninit::<RegMatch>::uninit();
                ptr::write(ptr::addr_of_mut!((*regexp.as_mut_ptr()).program),program);
                ptr::write(ptr::addr_of_mut!((*regexp.as_mut_ptr()).ignorecase),*super::eval_host::ignorecase()!=0);
                list_functions(regexp.as_mut_ptr());crate::regex::boundaries::reovim_regex_free_program(program.cast());
            }
        }
        if *cursor==b'/'{cursor=cursor.add(1);}cursor
    }
});
function!(add_nr_var,reovim_user_add_nr_var,(dict:*mut Dict,item:*mut DictItem,key:*mut u8,number:i64)->(),{
    unsafe {
        let target=ptr::addr_of_mut!((*item).key).cast::<u8>();ptr::copy(key,target,garray::string_len(key)+1);(*item).flags=5;
        crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*dict).table),target);
        (*item).value.kind=NUMBER;(*item).value.lock=2;(*item).value.data.number=number;
    }
});

#[repr(C)]
pub struct BufferBlock {
    next: *mut BufferBlock,
    length: usize,
    bytes: [u8; 1],
}
#[repr(C)]
pub struct BufferHeader {
    first: BufferBlock,
    current: *mut BufferBlock,
    index: usize,
    space: usize,
    new_block: bool,
}
#[repr(C)]
pub struct SavedRedo {
    current: BufferHeader,
    previous: BufferHeader,
}
#[repr(C)]
pub struct UserRuntime {
    depth: *mut i32,
    max_depth: *const i64,
    redraw_disabled: *mut i32,
    try_level: *const i32,
    no_wait: *mut i32,
}
unsafe fn verbose_value(value: *mut Value, returning: bool) {
    unsafe {
        reovim_base::editor_globals::add_emsg_off(1);
        let owned = parser::reovim_encode_tv2string(value, ptr::null_mut());
        reovim_base::editor_globals::add_emsg_off(-1);
        if !owned.is_null() {
            let mut buffer = [0u8; 480];
            let mut display = owned;
            if retired::vim_strsize(owned) > 80 {
                retired::trunc_string(owned, buffer.as_mut_ptr(), 80, buffer.len() as i32);
                display = buffer.as_mut_ptr();
            }
            if returning {
                retired::reovim_userfunc_print_message(3, display, 0);
            } else {
                crate::message::reovim_msg_puts(display);
            }
            crate::allocation::xfree(owned.cast());
        }
    }
}
unsafe fn argument_slot(
    fc: *mut Call,
    index: &mut usize,
    key: *const u8,
    len: usize,
) -> *mut DictItem {
    unsafe {
        if *index < 12 && len <= 20 {
            let item = ptr::addr_of_mut!((*fc).fixed)
                .cast::<FixedItem<21>>()
                .add(*index)
                .cast::<DictItem>();
            *index += 1;
            (*item).flags = 5;
            ptr::copy(key, ptr::addr_of_mut!((*item).key).cast::<u8>(), len + 1);
            item
        } else {
            let item = crate::value::reovim_tv_dict_item_alloc_len(key, len);
            (*item).flags |= 5;
            item
        }
    }
}
function!(call_user_func,reovim_user_call_user_func,(fp:*mut Function,count:i32,args:*mut Value,result:*mut Value,firstline:i32,lastline:i32,selfdict:*mut Dict)->(),{
    unsafe {
        let r=&*fn_host::runtime();        if i64::from(*r.depth)>=*r.max_depth{(crate::value::typval_retired::reovim_value_message)(c"E132: Function call depth is higher than 'maxfuncdepth'".as_ptr().cast());(*result).kind=NUMBER;(*result).data.number= -1;return;}
        *r.depth+=1;crate::search::patterns::retired::entry_save_search_patterns();let mut redo=core::mem::MaybeUninit::<SavedRedo>::uninit();let saved_redo=!retired::ins_compl_active();
        if saved_redo{retired::saveRedobuff(redo.as_mut_ptr().cast());}
        (*fp).calls+=1;crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();let fc=create_funccal(fp,result);
        (*fc).level= reovim_base::editor_globals::ex_nesting_level();(*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),0);(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        garray::reovim_ga_init(ptr::addr_of_mut!((*fc).functions),size_of::<*mut Function>() as i32,1);
        let lambda=core::ffi::CStr::from_ptr(name(fp).cast()).to_bytes().starts_with(b"<lambda>");let mut fixed=0;
        reovim_init_var_dict(ptr::addr_of_mut!((*fc).locals),ptr::addr_of_mut!((*fc).local_scope).cast(),2);
        if !selfdict.is_null(){
            let item=argument_slot(fc,&mut fixed,c"self".as_ptr().cast(),4);
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast());
            (*item).value.kind=DICT;(*item).value.lock=0;(*item).value.data.dict=selfdict;(*selfdict).refs+=1;
        }
        reovim_init_var_dict(ptr::addr_of_mut!((*fc).args),ptr::addr_of_mut!((*fc).arg_scope).cast(),1);
        if (*fp).flags&0x200==0{
            let item=ptr::addr_of_mut!((*fc).fixed).cast::<FixedItem<21>>().add(fixed).cast::<DictItem>();fixed+=1;
            add_nr_var(ptr::addr_of_mut!((*fc).args),item,c"0".as_ptr().cast_mut().cast(),i64::from((count-(*fp).args.len).max(0)));
        }
        (*fc).args.lock=2;
        if (*fp).flags&0x200==0{
            let item=argument_slot(fc,&mut fixed,c"000".as_ptr().cast(),3);
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast());
            (*item).value.kind=LIST;(*item).value.lock=2;(*item).value.data.list=ptr::addr_of_mut!((*fc).varargs);
        }
        crate::value::reovim_tv_list_init_static(ptr::addr_of_mut!((*fc).varargs));(*fc).varargs.lock=2;
        if (*fp).flags&0x200==0{
            for (key,value) in [(c"firstline",firstline),(c"lastline",lastline)]{
                let item=ptr::addr_of_mut!((*fc).fixed).cast::<FixedItem<21>>().add(fixed).cast::<DictItem>();fixed+=1;
                add_nr_var(ptr::addr_of_mut!((*fc).args),item,key.as_ptr().cast_mut().cast(),i64::from(value));
            }
        }
        let mut defaults=[ptr::null_mut::<Value>();20];let mut defaults_len=0;let mut failed_default=false;let mut index=0;
        while index<count || index<(*fp).args.len{
            let argument=index-(*fp).args.len;let mut default=core::mem::MaybeUninit::<Value>::uninit();let mut is_default=false;let local;
            let key;let len;let mut number=[0u8;65];
            if argument<0{
                key= *(*fp).args.data.cast::<*mut u8>().add(index as usize);local=lambda;
                is_default=argument+(*fp).defaults.len>=0 && index>=count;
                if is_default{
                    ptr::write(ptr::addr_of_mut!((*default.as_mut_ptr()).kind),NUMBER);ptr::write(ptr::addr_of_mut!((*default.as_mut_ptr()).data.number),-1);
                    let mut expression=*(*fp).defaults.data.cast::<*mut u8>().add((argument+(*fp).defaults.len) as usize);let mut context=EvalArg::parsing();context.flags=1;
                    if reovim_eval1(&mut expression,default.as_mut_ptr(),&mut context)==0{failed_default=true;break;}
                }
                len=garray::string_len(key);
            }else{
                if (*fp).flags&0x200!=0{break;}local=false;
                let mut n=(argument+1) as u32;let mut digits=[0u8;10];let mut length=0;
                loop{digits[length]=b'0'+(n%10) as u8;length+=1;n/=10;if n==0{break;}}
                len=length;for j in 0..length{number[j]=digits[length-1-j];}number[length]=0;key=number.as_mut_ptr();
            }
            let item=argument_slot(fc,&mut fixed,key,len);let tv=ptr::addr_of_mut!((*item).value);
            ptr::copy_nonoverlapping(if is_default{default.as_ptr()}else{args.add(index as usize)},tv,1);(*tv).lock=2;
            if is_default{defaults[defaults_len]=tv;defaults_len+=1;}
            if local{crate::value::reovim_tv_copy(tv,tv);crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast());}
            else{crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast());}
            if (0..20).contains(&argument){
                let item=ptr::addr_of_mut!((*fc).arg_items).cast::<ListItem>().add(argument as usize);
                ptr::copy_nonoverlapping(args.add(index as usize),ptr::addr_of_mut!((*item).value),1);(*item).value.lock=2;
                crate::value::reovim_tv_list_append(ptr::addr_of_mut!((*fc).varargs),item);
            }
            index+=1;
        }
        *r.redraw_disabled+=1;let sandbox=(*fp).flags&0x40!=0;if sandbox{*super::eval_host::sandbox().cast_mut()+=1;}
        retired::estack_push_ufunc(fp.cast(),1);let stack_length=retired::reovim_userfunc_stack_length();
        if *fn_host::verbose()>=12{
            *r.no_wait+=1;retired::verbose_enter_scroll();retired::reovim_userfunc_print_message(0,ptr::null(),0);
            if *fn_host::verbose()>=14{crate::message::reovim_msg_puts(c"(".as_ptr().cast());for i in 0..count{if i>0{crate::message::reovim_msg_puts(c", ".as_ptr().cast());}let value=args.add(i as usize);if (*value).kind==NUMBER{crate::message::reovim_msg_outnum((*value).data.number as i32);}else{verbose_value(value,false);}}crate::message::reovim_msg_puts(c")".as_ptr().cast());}
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();*r.no_wait-=1;
        }
        let profiling=reovim_base::editor_globals::do_profiling()==1;let start_profile=profiling && (*fp).profiling==0 && retired::reovim_userfunc_profile_match(name(fp));
        if start_profile{crate::profile::reovim_profile_function_init(fp.cast());}
        let profile_call=profiling && ((*fp).profiling!=0 || (!(*fc).caller.is_null() && (*(*(*fc).caller).function).profiling!=0));
        let mut call_start=0;if profile_call{(*fp).time_count+=1;call_start=retired::profile_start();(*fp).time_children=0;}
        let mut wait_start=core::mem::MaybeUninit::<u64>::uninit();if profiling{retired::script_prof_save(wait_start.as_mut_ptr());}
        let context=ptr::read(fn_host::script_context());ptr::copy_nonoverlapping(ptr::addr_of!((*fp).script),fn_host::script_context().cast_mut(),1);
        let saved_error=*fn_host::did_emsg();*fn_host::did_emsg().cast_mut()=0;
        if failed_default && ((*fp).flags&1!=0 || *r.try_level>0){*fn_host::did_emsg().cast_mut()=1;}
        else if lambda{let mut expression=(*(*fp).lines.data.cast::<*mut u8>()).add(7);reovim_base::editor_globals::add_ex_nesting_level(1);let mut eval=EvalArg::parsing();eval.flags=1;reovim_eval1(&mut expression,result,&mut eval);reovim_base::editor_globals::add_ex_nesting_level(-1);}
        else if !vm::try_run(fc,fp,args){retired::reovim_userfunc_run_lines(fc);}
        handle_defer_one(*fn_host::current());*r.redraw_disabled-=1;
        if (*fn_host::did_emsg()!=0 && (*fp).flags&1!=0) || (*result).kind==UNKNOWN{crate::value::typval_retired::entry_tv_clear(result);(*result).kind=NUMBER;(*result).data.number= -1;}
        if profile_call{
            let elapsed=retired::profile_sub_wait(wait_start.assume_init(),retired::profile_end(call_start));(*fp).time_total=(*fp).time_total.wrapping_add(elapsed);
            if elapsed>(*fp).time_children{(*fp).time_self=(*fp).time_self.wrapping_add(elapsed).wrapping_sub((*fp).time_children);}
            if !(*fc).caller.is_null(){let caller=(*(*fc).caller).function;if (*caller).profiling!=0{(*caller).time_children=(*caller).time_children.wrapping_add(elapsed);(*caller).line_children=(*caller).line_children.wrapping_add(elapsed);}}
            if start_profile{(*fp).profiling=0;}
        }
        if *fn_host::verbose()>=12{
            *r.no_wait+=1;retired::verbose_enter_scroll();
            if crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){retired::reovim_userfunc_print_message(1,ptr::null(),0);}else if (*(*fc).result).kind==NUMBER{retired::reovim_userfunc_print_message(2,ptr::null(),(*(*fc).result).data.number);}else{verbose_value((*fc).result,true);}
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();*r.no_wait-=1;
        }
        retired::reovim_userfunc_stack_check(stack_length);retired::estack_pop();ptr::write(fn_host::script_context().cast_mut(),context);
        if profiling{retired::script_prof_restore(wait_start.as_mut_ptr());}
if sandbox{*super::eval_host::sandbox().cast_mut()-=1;}
        if *fn_host::verbose()>=12 && !retired::reovim_userfunc_source_name().is_null(){*r.no_wait+=1;retired::verbose_enter_scroll();retired::reovim_userfunc_print_message(4,ptr::null(),0);crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();*r.no_wait-=1;}
        *fn_host::did_emsg().cast_mut()|=saved_error;*r.depth-=1;for value in &defaults[..defaults_len]{crate::value::typval_retired::entry_tv_clear(*value);}cleanup_function_call(fc);
        (*fp).calls-=1;if (*fp).calls<=0 && (*fp).refs<=0{func_clear_free(fp,false);}
        if saved_redo{retired::restoreRedobuff(redo.as_mut_ptr().cast());}crate::search::patterns::retired::entry_restore_search_patterns();
    }
});

#[inline]
fn find_byte_offset(bytes: &[u8], byte: u8) -> Option<usize> {
    bytes.iter().position(|&b| b == byte)
}

function!(ex_function,reovim_user_ex_function,(command:*mut ExCommand)->(),{
    unsafe {
                if super::eval_host::ends_command(i32::from(*(*command).arg)){if (*command).skip==0{list_functions(ptr::null_mut());}(*command).next=super::eval_host::next_command((*command).arg);return;}
        if *(*command).arg==b'/'{let cursor=list_functions_matching_pat(command);(*command).next=super::eval_host::next_command(cursor);return;}
        let mut cursor=(*command).arg;let mut dictionary=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dictionary.as_mut_ptr();
        let mut key=save_function_name(&mut cursor,(*command).skip!=0,4,dp);
        let paren = find_byte_offset(core::ffi::CStr::from_ptr(cursor.cast()).to_bytes(), b'(').is_some();
        if key.is_null() && ((*dp).dict.is_null() || !paren) && (*command).skip==0 {
            if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){if !(*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),(*dp).new_key);}crate::allocation::xfree((*dp).new_key.cast());return;}
            (*command).skip=1;
        }
        let saved_error=*fn_host::did_emsg();*fn_host::did_emsg().cast_mut()=0;
        let mut fp=ptr::null_mut();let mut free_fp=false;let mut overwrite=false;let mut show=false;let mut line_free=ptr::null_mut();
        let mut args:GArray=core::mem::zeroed();let mut defaults:GArray=core::mem::zeroed();let mut lines:GArray=core::mem::zeroed();
        let mut cleanup=0;
        'define: {
            if !paren{list_one_function(command,key,cursor);break 'define;}
            cursor=body_white(cursor);
            if *cursor!=b'('{
                if (*command).skip==0{(crate::value::typval_retired::reovim_value_string_error)(c"E124: Missing '(': %s".as_ptr().cast(),(*command).arg);break 'define;}
                if let Some(off) = find_byte_offset(core::ffi::CStr::from_ptr(cursor.cast()).to_bytes(), b'(') {
                    cursor = cursor.add(off);
                }
            }
            cursor=body_white(cursor.add(1));garray::reovim_ga_init(&mut args,size_of::<*mut u8>() as i32,3);garray::reovim_ga_init(&mut lines,size_of::<*mut u8>() as i32,3);
            if (*command).skip==0{
                let arg=if !key.is_null(){key}else{(*dp).new_key};
                if !arg.is_null() && ((*dp).item.is_null() || !matches!((*(*dp).item).value.kind,FUNC|PARTIAL))
                    && arg!=(*dp).new_key{
                        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
                        let base_off = if arg_bytes.first() == Some(&128) {
                            find_byte_offset(arg_bytes, b'_').map_or(3, |off| off + 1)
                        } else {
                            0
                        };
                        let base = arg.add(base_off);
                        let mut index=0;
                        while *base.add(index)!=0 && if index==0{crate::value::expression::reovim_eval_isnamec1(i32::from(*base.add(index) as i8))}else{crate::value::expression::reovim_eval_isnamec(i32::from(*base.add(index) as i8))}{index+=1;}
                        if *base.add(index)!=0{emsg_funcname(super::eval_host::invarg(),arg);break 'define;}
                    }
                if !(*dp).dict.is_null() && (*(*dp).dict).scope==2{(crate::value::typval_retired::reovim_value_message)(c"E862: Cannot use g: here".as_ptr().cast());break 'define;}
            }
            let mut varargs=0;
            if get_function_args(&mut cursor,b')',&mut args,&mut varargs,&mut defaults,(*command).skip!=0)==0{cleanup=2;break 'define;}
            if *fn_host::key_typed() && retired::reovim_userfunc_command_ui(){show=true;retired::ui_ext_cmdline_block_append(0,(*command).command);}
            let cursor_bytes = core::ffi::CStr::from_ptr(cursor.cast()).to_bytes();
            let (mut flags, consumed, closure_err) = parse_func_flags_bytes(
                cursor_bytes,
                !(*fn_host::current()).is_null(),
            );
            cursor = cursor.add(consumed);
            if closure_err {
                emsg_funcname(
                    c"E932: Closure function should not be at top level: %s"
                        .as_ptr()
                        .cast(),
                    if key.is_null() {
                        c"".as_ptr().cast()
                    } else {
                        key
                    },
                );
                cleanup = 1;
                break 'define;
            }
            let input=if *cursor==b'\n'{cursor.add(1)}else{ptr::null_mut()};
            if input.is_null() && !matches!(*cursor,0|b'"') && (*command).skip==0 && *fn_host::did_emsg()==0{(crate::value::typval_retired::reovim_value_string_error)(super::eval_host::trailing_arg(),cursor);}
            if *fn_host::key_typed(){
                if (*command).skip==0 && (*command).force==0{
                    if !(*dp).dict.is_null() && (*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_message)(c"E717: Dictionary entry already exists".as_ptr().cast());}
                    else if !key.is_null() && !find_func(key).is_null(){emsg_funcname(c"E122: Function %s already exists, add ! to replace it".as_ptr().cast(),key);}
                }
                if (*command).skip==0 && *fn_host::did_emsg()!=0{cleanup=1;break 'define;}
                if !retired::reovim_userfunc_command_ui(){crate::message::reovim_msg_putchar(i32::from(b'\n'));}*def_host::command_row()= *def_host::message_row();
            }
            let top=*retired::reovim_userfunc_source_line();
            if get_function_body(command,&mut lines,input,&mut line_free,show)==0 || (*command).skip!=0{cleanup=1;break 'define;}
            let mut name_len=0;
            if (*dp).dict.is_null(){
                let mut table=ptr::null_mut();let value=reovim_find_var(key,garray::string_len(key),&mut table,0);
                if !value.is_null() && (*value).value.kind==FUNC{emsg_funcname(c"E707: Function name conflicts with variable: %s".as_ptr().cast(),key);cleanup=1;break 'define;}
                fp=find_func(key);
                if !fp.is_null(){
                    if (*command).force==0 && ((*fp).script.id!=(*fn_host::script_context()).id || (*fp).script.sequence==(*fn_host::script_context()).sequence){emsg_funcname(c"E122: Function %s already exists, add ! to replace it".as_ptr().cast(),key);cleanup=3;break 'define;}
                    if (*fp).calls>0{emsg_funcname(c"E127: Cannot redefine function %s: It is in use".as_ptr().cast(),key);cleanup=3;break 'define;}
                    if (*fp).refs>1{(*fp).refs-=1;(*fp).flags|=0x20;fp=ptr::null_mut();overwrite=true;}
                    else{
                        let expanded=(*fp).expanded_name;crate::allocation::xfree(key.cast());key=ptr::null_mut();(*fp).expanded_name=ptr::null_mut();func_clear_items(fp);(*fp).expanded_name=expanded;(*fp).profiling=0;(*fp).profile_initialized=0;
                    }
                }
            }else{
                if (*dp).new_key.is_null() && (*command).force==0{(crate::value::typval_retired::reovim_value_message)(c"E717: Dictionary entry already exists".as_ptr().cast());cleanup=1;break 'define;}
                let lock=if (*dp).item.is_null(){(*(*dp).dict).lock}else{(*(*dp).item).value.lock};
                if (crate::value::typval_retired::reovim_value_lock)(lock,(*command).arg,crate::value::TV_CSTRING){cleanup=1;break 'define;}
                crate::allocation::xfree(key.cast());*def_host::number()=(*def_host::number()).wrapping_add(1);
                let value=i64::from(*def_host::number());let mut magnitude=value.unsigned_abs();let mut digits=[0u8;10];let mut n=0;
                loop{digits[n]=b'0'+(magnitude%10) as u8;n+=1;magnitude/=10;if magnitude==0{break;}}
                let mut buffer=[0u8;65];let mut index=0;if value<0{buffer[index]=b'-';index+=1;}
                while n>0{n-=1;buffer[index]=digits[n];index+=1;}name_len=index;key=duplicate(buffer.as_ptr(),name_len);
            }
            if fp.is_null(){
                if (*dp).dict.is_null() && find_byte_offset(core::ffi::CStr::from_ptr(key.cast()).to_bytes(), b'#').is_some(){
                    let source=retired::reovim_userfunc_source_name();let mut matches=false;
                    if !source.is_null(){
                        let script=crate::runtime::reovim_autoload_name(key,garray::string_len(key));
                        let script_bytes = core::ffi::CStr::from_ptr(script.cast()).to_bytes();
                        if let Some(off) = find_byte_offset(script_bytes, b'/') {
                            let suffix = script.add(off);
                            let suffix_len = script_bytes.len() - off;
                            let source_len = garray::string_len(source);
                            if source_len>suffix_len && crate::paths::retired::entry_path_fnamecmp(suffix,source.add(source_len-suffix_len))==0{matches=true;}
                        }
                        crate::allocation::xfree(script.cast());
                    }
                    if !matches{(crate::value::typval_retired::reovim_value_string_error)(c"E746: Function name does not match script file name: %s".as_ptr().cast(),key);cleanup=1;break 'define;}
                }
                if name_len==0{name_len=garray::string_len(key);}fp=alloc_ufunc(key,name_len);
                if !(*dp).dict.is_null(){
                    if (*dp).item.is_null(){
                        (*dp).item=crate::value::reovim_tv_dict_item_alloc_len((*dp).new_key,garray::string_len((*dp).new_key));
                        if crate::value::reovim_tv_dict_add((*dp).dict,(*dp).item)==0{crate::allocation::xfree((*dp).item.cast());crate::allocation::xfree(fp.cast());fp=ptr::null_mut();cleanup=1;break 'define;}
                    }else{crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*(*dp).item).value));}
                    (*(*dp).item).value.kind=FUNC;(*(*dp).item).value.data.string=duplicate(key,name_len);flags|=4;
                }
                if overwrite{let item=find_item(key);(*item).key=name(fp);}
                else if crate::hashtab::reovim_hash_add(fn_host::table(),name(fp))==0{free_fp=true;cleanup=1;break 'define;}
                (*fp).refs=1;
            }
            ptr::copy_nonoverlapping(&args,ptr::addr_of_mut!((*fp).args),1);ptr::copy_nonoverlapping(&defaults,ptr::addr_of_mut!((*fp).defaults),1);ptr::copy_nonoverlapping(&lines,ptr::addr_of_mut!((*fp).lines),1);
            if flags&8!=0{register_closure(fp);}else{(*fp).scoped=ptr::null_mut();}
            if retired::prof_def_func(){crate::profile::reovim_profile_function_init(fp.cast());}
            (*fp).varargs=varargs;if *super::eval_host::sandbox()!=0{flags|=0x40;}(*fp).flags=flags;(*fp).calls=0;
            ptr::copy_nonoverlapping(fn_host::script_context(),ptr::addr_of_mut!((*fp).script),1);(*fp).script.line+=top;retired::reovim_userfunc_lua_context(ptr::addr_of_mut!((*fp).script));
        }
        if cleanup!=0{
            if cleanup==1 && !fp.is_null(){garray::reovim_ga_init(ptr::addr_of_mut!((*fp).args),size_of::<*mut u8>() as i32,1);garray::reovim_ga_init(ptr::addr_of_mut!((*fp).defaults),size_of::<*mut u8>() as i32,1);}
            if cleanup<=2{if !fp.is_null(){crate::allocation::xfree((*fp).expanded_name.cast());(*fp).expanded_name=ptr::null_mut();}
if free_fp{crate::allocation::xfree(fp.cast());}}
            for array in [&mut args,&mut defaults,&mut lines]{garray::reovim_ga_clear_strings(array);}
        }
        crate::allocation::xfree(line_free.cast());crate::allocation::xfree((*dp).new_key.cast());crate::allocation::xfree(key.cast());*fn_host::did_emsg().cast_mut()|=saved_error;if show{crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_leave();}
    }
});

#[repr(C)]
pub struct CompletionCursor {
    done: usize,
    changed: i32,
    item: *mut HashItem,
}
function!(get_user_func_name,reovim_user_get_user_func_name,(context:*mut core::ffi::c_void,index:i32)->*mut u8,{
    unsafe {
        let cursor=fn_host::completion();
        if index==0{(*cursor).done=0;(*cursor).item=(*fn_host::table()).array;(*cursor).changed=(*fn_host::table()).changed;}
        if (*cursor).changed!=(*fn_host::table()).changed || (*cursor).done>=(*fn_host::table()).used{return ptr::null_mut();}
        if (*cursor).done>0{(*cursor).item=(*cursor).item.add(1);}(*cursor).done+=1;
        while (*(*cursor).item).key.is_null() || (*(*cursor).item).key==crate::hashtab::removed(){(*cursor).item=(*cursor).item.add(1);}
        let fp=(*(*cursor).item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
        if (*fp).flags&4!=0 || core::ffi::CStr::from_ptr(name(fp).cast()).to_bytes().starts_with(b"<lambda>"){return c"".as_ptr().cast_mut().cast();}
        if (*fp).name_len+4>=crate::value::expression::evaluator::userfunc::retired::IOSIZE{return name(fp);}
        let mut len=cat_func_name(fn_host::io_buffer(),crate::value::expression::evaluator::userfunc::retired::IOSIZE,fp) as usize;
        if retired::reovim_userfunc_completion_context(context)!=crate::value::expression::evaluator::userfunc::retired::EXPAND_USER_FUNC {
            *fn_host::io_buffer().add(len)=b'(';*fn_host::io_buffer().add(len+1)=0;
            if (*fp).varargs==0 && (*fp).args.len==0{len+=1;*fn_host::io_buffer().add(len)=b')';*fn_host::io_buffer().add(len+1)=0;}
        }
        fn_host::io_buffer()
    }
});
function!(list_func_vars,reovim_user_list_func_vars,(first:*mut i32)->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {if !(*fn_host::current()).is_null() && (**fn_host::current()).locals.refs>0{vars::reovim_vars_list_table(ptr::addr_of_mut!((**fn_host::current()).locals.table), c"l:".as_ptr().cast(), 0, first);}}
});
function!(eval_fname_sid,reovim_user_eval_fname_sid,(key:*const u8)->bool,{
    // SAFETY: `key` is a valid NUL-terminated C string.
    is_script_sid_bytes(unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() })
});

pub mod direct {
    pub(crate) use super::{
        reovim_user_func_tbl_get as func_tbl_get, reovim_user_restore_funccal as restore_funccal,
        reovim_user_save_funccal as save_funccal,
    };
}

/// Pure Safe Rust parser for `:function` trailing flags (`range`, `dict`, `abort`, `closure`).
/// Returns `(flags_bitmask, consumed_bytes, closure_at_toplevel_error)`.
fn parse_func_flags_bytes(input: &[u8], in_function: bool) -> (i32, usize, bool) {
    let mut pos = 0usize;
    let mut flags = 0i32;
    loop {
        while pos < input.len() && matches!(input[pos], b' ' | b'\t') {
            pos += 1;
        }
        let rest = &input[pos..];
        if rest.starts_with(b"range") {
            flags |= 2;
            pos += 5;
        } else if rest.starts_with(b"dict") {
            flags |= 4;
            pos += 4;
        } else if rest.starts_with(b"abort") {
            flags |= 1;
            pos += 5;
        } else if rest.starts_with(b"closure") {
            flags |= 8;
            pos += 7;
            if !in_function {
                return (flags, pos, true);
            }
        } else {
            break;
        }
    }
    (flags, pos, false)
}

#[cfg(test)]
mod heredoc_tests {
    use super::{heredoc_language_bytes, starts_with_keyword_delim};

    #[test]
    fn heredoc_language_bytes_matches_vim_languages_safely() {
        // Short inputs must never panic or read out of bounds.
        assert!(!heredoc_language_bytes(b""));
        assert!(!heredoc_language_bytes(b"p"));
        assert!(heredoc_language_bytes(b"py"));
        assert!(heredoc_language_bytes(b"py3 << EOF"));
        assert!(heredoc_language_bytes(b"python3 << EOF"));
        assert!(heredoc_language_bytes(b"pyx << EOF"));
        assert!(!heredoc_language_bytes(b"py3a << EOF"));
        assert!(heredoc_language_bytes(b"lua << EOF"));
        assert!(!heredoc_language_bytes(b"luajit << EOF"));
        assert!(heredoc_language_bytes(b"ruby << EOF"));
        assert!(heredoc_language_bytes(b"perl << EOF"));
        assert!(heredoc_language_bytes(b"tcl << EOF"));
        assert!(heredoc_language_bytes(b"mzscheme << EOF"));
    }

    #[test]
    fn keyword_delim_checks_word_boundary() {
        assert!(starts_with_keyword_delim(b"trim", b"trim"));
        assert!(starts_with_keyword_delim(b"trim EOF", b"trim"));
        assert!(starts_with_keyword_delim(b"trim\tEOF", b"trim"));
        assert!(!starts_with_keyword_delim(b"trimmed", b"trim"));
    }

    #[test]
    fn script_sid_and_find_byte_handle_short_inputs_safely() {
        assert!(!super::is_script_sid_bytes(b""));
        assert!(!super::is_script_sid_bytes(b"g"));
        assert!(super::is_script_sid_bytes(b"s:foo"));
        assert!(super::is_script_sid_bytes(b"<SID>foo"));
        assert!(super::is_script_sid_bytes(b"<sid>foo"));
        assert!(!super::is_script_sid_bytes(b"<SNR>1_foo"));
        assert_eq!(super::find_byte_offset(b"foo(a, b)", b'('), Some(3));
        assert_eq!(super::find_byte_offset(b"foo", b'('), None);
    }

    #[test]
    fn format_scriptlocal_funcname_and_parse_func_flags_work_safely() {
        assert_eq!(
            super::format_scriptlocal_funcname_bytes(b"s:MyFunc", 17),
            Some(b"<SNR>17_MyFunc".to_vec())
        );
        assert_eq!(
            super::format_scriptlocal_funcname_bytes(b"<SID>Foo", 3),
            Some(b"<SNR>3_Foo".to_vec())
        );
        assert_eq!(super::format_scriptlocal_funcname_bytes(b"g:Foo", 1), None);

        assert_eq!(
            super::parse_func_flags_bytes(b" range dict abort closure\nbody", true),
            (1 | 2 | 4 | 8, 25, false)
        );
        assert_eq!(
            super::parse_func_flags_bytes(b" abort closure", false),
            (1 | 8, 14, true)
        );
        assert_eq!(
            super::parse_func_flags_bytes(b"  \" comment", true),
            (0, 2, false)
        );
    }

    #[test]
    fn format_func_name_into_expands_snr_and_truncates() {
        let mut buf = [0xAAu8; 20];
        let len = super::format_func_name_into(b"MyFunc", &mut buf);
        assert_eq!(len, 6);
        assert_eq!(&buf[..7], b"MyFunc\0");

        let snr_raw = b"\x80\xfdR12_Helper";
        let len = super::format_func_name_into(snr_raw, &mut buf);
        assert_eq!(len, 14);
        assert_eq!(&buf[..15], b"<SNR>12_Helper\0");

        let mut tiny = [0xAAu8; 6];
        let trunc = super::format_func_name_into(snr_raw, &mut tiny);
        assert_eq!(trunc, 5);
        assert_eq!(&tiny, b"<SNR>\0");
    }
}
