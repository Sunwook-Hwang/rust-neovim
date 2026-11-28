//! User-function objects and closure frames share typed native storage.
//! Mutation remains on the main thread; no reference survives a host callback.
use super::*;
use core::mem::{offset_of, size_of};
#[path = "userfunc_vm.rs"]
mod vm;

#[repr(C)]
pub struct Function {
    pub(super) varargs: i32,
    pub(crate) flags: i32,
    calls: i32,
    cleared: bool,
    pub(super) args: GArray,
    pub(super) defaults: GArray,
    pub(crate) lines: GArray,
    pub(crate) profiling: i32,
    pub(crate) profile_initialized: i32,
    pub(crate) lua_ref: i32,
    pub(crate) time_count: i32,
    pub(crate) time_total: u64,
    pub(crate) time_self: u64,
    pub(crate) time_children: u64,
    pub(crate) line_count: *mut i32,
    pub(crate) line_total: *mut u64,
    pub(crate) line_self: *mut u64,
    pub(crate) line_start: u64,
    pub(crate) line_children: u64,
    pub(crate) line_wait: u64,
    pub(crate) line_index: i32,
    pub(crate) line_executed: i32,
    pub(crate) script: parser::ScriptContext,
    refs: i32,
    scoped: *mut Call,
    expanded_name: *mut u8,
    name_len: usize,
    pub(crate) name: [u8; 0],
}
#[repr(C)]
pub struct FixedItem<const N: usize> {
    value: Value,
    flags: u8,
    key: [u8; N],
}
#[repr(C)]
pub struct Call {
    pub(crate) function: *mut Function,
    line: i32,
    returned: i32,
    fixed: [FixedItem<21>; 12],
    locals: Dict,
    local_scope: FixedItem<1>,
    args: Dict,
    arg_scope: FixedItem<1>,
    varargs: List,
    arg_items: [ListItem; 20],
    result: *mut Value,
    breakpoint: i32,
    debug_tick: i32,
    level: i32,
    defer: GArray,
    pub(crate) profile_child: u64,
    caller: *mut Call,
    refs: i32,
    copy_id: i32,
    functions: GArray,
}
#[repr(C)]
pub struct SavedCall {
    top: *mut Call,
    next: *mut SavedCall,
}
pub struct UserFunctionHost(pub u8);

// The upstream flag layout ends at FC_LUAREF (0x800). Preserve Function's ABI
// by reusing its registry handle field and tagging the two other engines here.
const FC_STEEL_REF: i32 = 0x1000;
const FC_NATIVE_REF: i32 = 0x2000;

impl Function {
    pub(crate) fn script_ref(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        use crate::script::ScriptEngine;
        let engine = match self.flags & (FC_STEEL_REF | FC_NATIVE_REF) {
            FC_STEEL_REF => ScriptEngine::Steel,
            FC_NATIVE_REF => ScriptEngine::Native,
            _ => return None,
        };
        Some((engine, self.lua_ref))
    }
}
unsafe fn argument_error(h: &UserFunctionHost, code: i32, arg: *const u8) {
    unsafe {
        let _v = &*h.values();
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
                (*h.evaluator()).invarg(),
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
                (*h.evaluator()).invexpr(),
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
unsafe fn end_warning(_h: &UserFunctionHost, arg: *const u8) {
    unsafe {
        let mh = lifecycle::message_host();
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
            (*mh).io_buffer(),
            (*mh).io_capacity(),
            format,
            ptr::null_mut(),
            values.as_mut_ptr(),
        );
        crate::message::reovim_swmsg(true, mh);
    }
}
#[path = "userfunc_retired.rs"]
pub(crate) mod retired;

macro_rules! function {
    ($name:ident, $symbol:ident, ($host:ident $(,$arg:ident:$ty:ty)*) -> $ret:ty, $body:block) => {
        // Original native signatures are retained at this ABI boundary.
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($host: &UserFunctionHost, $($arg:$ty),*) -> $ret { let _ = $host; $body }
        /// # Safety
        /// Native objects and host services obey the pinned user-function contract.
        pub unsafe extern "C" fn $symbol(host:*const UserFunctionHost,$($arg:$ty),*) -> $ret {
            unsafe {$name(&*host,$($arg),*)}
        }
    };
}
#[inline]
unsafe fn find_item(h: &UserFunctionHost, key: *const u8) -> *mut HashItem {
    unsafe {
        crate::hashtab::reovim_hash_find(
            (*h.table()).array,
            (*h.table()).mask,
            key,
            (*h.hash()).removed(),
        )
    }
}
#[inline]
unsafe fn name(fp: *const Function) -> *mut u8 {
    unsafe { ptr::addr_of!((*fp).name).cast::<u8>().cast_mut() }
}
#[inline]
unsafe fn referenced(_h: &UserFunctionHost, fc: *const Call) -> bool {
    unsafe {
        (*fc).varargs.refs
            != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
            || (*fc).locals.refs
                != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
            || (*fc).args.refs
                != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
            || (*fc).refs > 0
    }
}
function!(func_init,reovim_user_func_init,(h)->(),{
    unsafe {crate::hashtab::reovim_hash_init(h.table())}
});
function!(func_tbl_get,reovim_user_func_tbl_get,(h)->*mut HashTable,{h.table()});
function!(find_func,reovim_user_find_func,(h, key:*const u8)->*mut Function,{
    unsafe {
        let item=find_item(h,key);
        if (*item).key.is_null() || (*item).key==(*h.hash()).removed() {ptr::null_mut()}
        else {(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast()}
    }
});
function!(func_is_global,reovim_user_func_is_global,(h, fp:*const Function)->bool,{
    unsafe {*name(fp)!=128}
});
function!(func_name_refcount,reovim_user_func_name_refcount,(h, key:*const u8)->bool,{
    unsafe {(*key).is_ascii_digit() || (*key==b'<' && *key.add(1)==b'l')}
});
function!(check_user_func_argcount,reovim_user_check_user_func_argcount,(h, fp:*mut Function,count:i32)->i32,{
    unsafe {
        if count<(*fp).args.len-(*fp).defaults.len {2}
        else if (*fp).varargs==0 && count>(*fp).args.len {1} else {0}
    }
});
function!(func_remove,reovim_user_func_remove,(h, fp:*mut Function)->bool,{
    unsafe {
        let item=find_item(h,name(fp));
        if (*item).key.is_null() || (*item).key==(*h.hash()).removed() {return false;}
        crate::hashtab::reovim_hash_remove_full(h.table(),item,h.hash());true
    }
});
function!(func_clear_items,reovim_user_func_clear_items,(h, fp:*mut Function)->(),{
    unsafe {
        vm::invalidate(fp);
        let values=&*h.values();
        for array in [ptr::addr_of_mut!((*fp).args),ptr::addr_of_mut!((*fp).defaults),ptr::addr_of_mut!((*fp).lines)] {
            garray::reovim_ga_clear_strings(values.array(),array);
        }
        if (*fp).flags&0x800!=0 {retired::api_free_luaref((*fp).lua_ref);(*fp).lua_ref=crate::value::expression::evaluator::userfunc::retired::LUA_NOREF;}
        if let Some((engine, id)) = (*fp).script_ref() {
            crate::script::free_ref(engine, id);
            (*fp).flags &= !(FC_STEEL_REF | FC_NATIVE_REF);
        }
        crate::allocation::xfree((*fp).line_count.cast());(*fp).line_count=ptr::null_mut();
        crate::allocation::xfree((*fp).line_total.cast());(*fp).line_total=ptr::null_mut();
        crate::allocation::xfree((*fp).line_self.cast());(*fp).line_self=ptr::null_mut();
    }
});
function!(func_clear,reovim_user_func_clear,(h, fp:*mut Function,force:bool)->(),{
    unsafe {
        if (*fp).cleared {return;}
        (*fp).cleared=true;
        func_clear_items(h,fp);
        funccal_unref(h,(*fp).scoped,fp,force);
    }
});
function!(func_free,reovim_user_func_free,(h, fp:*mut Function)->(),{
    unsafe {
        if (*fp).flags&0x30==0 {func_remove(h,fp);}
        crate::allocation::xfree((*fp).expanded_name.cast());(*fp).expanded_name=ptr::null_mut();
        crate::allocation::xfree(fp.cast());
    }
});
function!(func_clear_free,reovim_user_func_clear_free,(h, fp:*mut Function,force:bool)->(),{
    unsafe {func_clear(h,fp,force);func_free(h,fp);}
});
function!(func_ptr_unref,reovim_user_func_ptr_unref,(h, fp:*mut Function)->(),{
    unsafe {
        if !fp.is_null() {(*fp).refs-=1;if (*fp).refs<=0 && (*fp).calls==0 {func_clear_free(h,fp,false);}}
    }
});
function!(func_ptr_ref,reovim_user_func_ptr_ref,(h, fp:*mut Function)->(),{
    unsafe {let _=h;if !fp.is_null() {(*fp).refs+=1;}}
});
function!(func_ref,reovim_user_func_ref,(h, key:*mut u8)->(),{
    unsafe {
        if key.is_null() || !func_name_refcount(h,key) {return;}
        let fp=find_func(h,key);
        if !fp.is_null() {(*fp).refs+=1;}
        else if (*key).is_ascii_digit() {crate::message::reovim_internal_error(c"func_ref()".as_ptr().cast(), lifecycle::message_host());}
    }
});
function!(func_unref,reovim_user_func_unref,(h, key:*mut u8)->(),{
    unsafe {
        if key.is_null() || !func_name_refcount(h,key) {return;}
        let fp=find_func(h,key);
        if fp.is_null() && (*key).is_ascii_digit() {retired::reovim_userfunc_fatal_unref();}
        func_ptr_unref(h,fp);
    }
});
function!(free_funccal,reovim_user_free_funccal,(h, fc:*mut Call)->(),{
    unsafe {
        let array=ptr::addr_of_mut!((*fc).functions);
        for i in 0..(*array).len {
            let fp=*(*array).data.cast::<*mut Function>().add(i as usize);
            if !fp.is_null() && (*fp).scoped==fc {(*fp).scoped=ptr::null_mut();}
        }
        garray::reovim_ga_clear((*h.values()).array(),array);
        func_ptr_unref(h,(*fc).function);
        crate::allocation::xfree(fc.cast());
    }
});
function!(free_funccal_contents,reovim_user_free_funccal_contents,(h, fc:*mut Call)->(),{
    unsafe {
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table), lifecycle::var_runtime_host());
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).args.table), lifecycle::var_runtime_host());
        let mut item=(*fc).varargs.first;
        while !item.is_null() {crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));item=(*item).next;}
        free_funccal(h,fc);
    }
});
function!(cleanup_function_call,reovim_user_cleanup_function_call,(h, fc:*mut Call)->(),{
    unsafe {
        let may_free=(*fc).refs<=0;
        let mut free=true;
        *h.current()=(*fc).caller;
        if may_free && (*fc).locals.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table), lifecycle::var_runtime_host());}
        else {free=false;}
        if may_free && (*fc).args.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {reovim_vars_clear_ext(h.evaluator(), ptr::addr_of_mut!((*fc).args.table), false);}
        else {
            free=false;let mut remaining=(*fc).args.table.used;let mut item=(*fc).args.table.array;
            while remaining>0 {
                if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {
                    let value=(*item).key.byte_sub(offset_of!(DictItem,key)).cast_mut().cast::<Value>();
                    crate::value::reovim_tv_copy(h.values(),value,value);remaining-=1;
                }
                item=item.add(1);
            }
        }
        if may_free && (*fc).varargs.refs==crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT {(*fc).varargs.first=ptr::null_mut();}
        else {
            free=false;let mut item=(*fc).varargs.first;
            while !item.is_null() {let value=ptr::addr_of_mut!((*item).value);crate::value::reovim_tv_copy(h.values(),value,value);item=(*item).next;}
        }
        if free {free_funccal(h,fc);}
        else {
            (*fc).caller= *h.previous();*h.previous()=fc;
            if *h.want_gc() {*h.made_copy()=0;}
            else {*h.made_copy()+=1;if *h.made_copy() >= (4096*1024/size_of::<Call>()) as i32 {*h.made_copy()=0;*h.want_gc()=true;}}
        }
    }
});
function!(funccal_unref,reovim_user_funccal_unref,(h, fc:*mut Call,fp:*mut Function,force:bool)->(),{
    unsafe {
        if fc.is_null() {return;}
        (*fc).refs-=1;
        if if force {(*fc).refs<=0} else {!referenced(h,fc)} {
            let mut link=h.previous();
            while !(*link).is_null() {
                if *link==fc {*link=(*fc).caller;free_funccal_contents(h,fc);return;}
                link=ptr::addr_of_mut!((**link).caller);
            }
        }
        for i in 0..(*fc).functions.len {
            let slot=(*fc).functions.data.cast::<*mut Function>().add(i as usize);
            if *slot==fp {*slot=ptr::null_mut();}
        }
    }
});
function!(create_funccal,reovim_user_create_funccal,(h, fp:*mut Function,result:*mut Value)->*mut Call,{
    unsafe {
        let fc=crate::allocation::xcalloc(1,size_of::<Call>()).cast::<Call>();
        (*fc).caller= *h.current();*h.current()=fc;(*fc).function=fp;
        func_ptr_ref(h,fp);(*fc).result=result;fc
    }
});
function!(remove_funccal,reovim_user_remove_funccal,(h)->(),{
    unsafe {let fc=*h.current();*h.current()=(*fc).caller;free_funccal(h,fc);}
});
function!(register_closure,reovim_user_register_closure,(h, fp:*mut Function)->(),{
    unsafe {
        if (*fp).scoped==*h.current() {return;}
        funccal_unref(h,(*fp).scoped,fp,false);
        let fc=*h.current();(*fp).scoped=fc;(*fc).refs+=1;
        let array=ptr::addr_of_mut!((*fc).functions);garray::reovim_ga_grow((*h.values()).array(),array,1);
        *(*array).data.cast::<*mut Function>().add((*array).len as usize)=fp;(*array).len+=1;
    }
});
function!(save_funccal,reovim_user_save_funccal,(h, entry:*mut SavedCall)->(),{
    unsafe {(*entry).top= *h.current();(*entry).next= *h.stack();*h.stack()=entry;*h.current()=ptr::null_mut();}
});
function!(restore_funccal,reovim_user_restore_funccal,(h)->(),{
    unsafe {
        if (*h.stack()).is_null() {crate::message::reovim_iemsg(c"INTERNAL: restore_funccal()".as_ptr().cast(), lifecycle::message_host());}
        else {*h.current()=(**h.stack()).top;*h.stack()=(**h.stack()).next;}
    }
});
function!(get_current_funccal,reovim_user_get_current_funccal,(h)->*mut Call,{unsafe {*h.current()}});
function!(set_current_funccal,reovim_user_set_current_funccal,(h, fc:*mut Call)->(),{unsafe {*h.current()=fc;}});
function!(fc_referenced,reovim_user_fc_referenced,(h, fc:*const Call)->bool,{unsafe {referenced(h,fc)}});
function!(can_free_funccal,reovim_user_can_free_funccal,(h, fc:*mut Call,id:i32)->bool,{
    unsafe {let _=h;(*fc).varargs.copy_id!=id && (*fc).locals.copy_id!=id && (*fc).args.copy_id!=id && (*fc).copy_id!=id}
});
function!(free_unref_funccal,reovim_user_free_unref_funccal,(h, id:i32,testing:i32)->bool,{
    unsafe {
        let mut freed=false;let mut link=h.previous();
        while !(*link).is_null() {
            let fc=*link;
            if can_free_funccal(h,fc,id) {*link=(*fc).caller;free_funccal_contents(h,fc);freed=true;}
            else {link=ptr::addr_of_mut!((*fc).caller);}
        }
        if freed {gc::reovim_gc_collect(h.gc(), testing != 0);}freed
    }
});
function!(get_funccal,reovim_user_get_funccal,(h)->*mut Call,{
    unsafe {
        let mut fc=*h.current();
        if *h.backtrace()>0 {
            let mut i=0;
            while i<*h.backtrace() {
                let next=(*fc).caller;
                if !next.is_null() {fc=next;}else {*h.backtrace()=i;}i+=1;
            }
        }
        fc
    }
});
function!(func_has_ended,reovim_user_func_has_ended,(h, cookie:*mut core::ffi::c_void)->i32,{
    unsafe {let fc=cookie.cast::<Call>();i32::from(((*(*fc).function).flags&1!=0 && *h.did_emsg()!=0 && !retired::aborted_in_try()) || (*fc).returned!=0)}
});
function!(func_has_abort,reovim_user_func_has_abort,(h, cookie:*mut core::ffi::c_void)->i32,{
    unsafe {let _=h;(*(*cookie.cast::<Call>()).function).flags&1}
});
function!(func_name,reovim_user_func_name,(h, cookie:*mut core::ffi::c_void)->*mut u8,{
    unsafe {let _=h;name((*cookie.cast::<Call>()).function)}
});
function!(func_breakpoint,reovim_user_func_breakpoint,(h, cookie:*mut core::ffi::c_void)->*mut i32,{
    unsafe {let _=h;ptr::addr_of_mut!((*cookie.cast::<Call>()).breakpoint)}
});
function!(func_dbg_tick,reovim_user_func_dbg_tick,(h, cookie:*mut core::ffi::c_void)->*mut i32,{
    unsafe {let _=h;ptr::addr_of_mut!((*cookie.cast::<Call>()).debug_tick)}
});
function!(func_level,reovim_user_func_level,(h, cookie:*mut core::ffi::c_void)->i32,{
    unsafe {let _=h;(*cookie.cast::<Call>()).level}
});
function!(current_func_returned,reovim_user_current_func_returned,(h)->i32,{
    unsafe {(**h.current()).returned}
});

#[inline]
unsafe fn duplicate(_h: &UserFunctionHost, source: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let output = crate::allocation::xmalloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(source, output, length);
        *output.add(length) = 0;
        output
    }
}
function!(cat_func_name,reovim_user_cat_func_name,(h,buffer:*mut u8,capacity:usize,fp:*const Function)->i32,{
    unsafe {
        let script=!func_is_global(h,fp) && (*fp).name_len>3;
        let source=if script {name(fp).add(3)}else{name(fp)};
        let length=garray::string_len(source);
        let total=length+if script {5}else{0};
        if capacity>0 {
            let prefix=if script {b"<SNR>".as_slice()}else{b"".as_slice()};
            let used=prefix.len().min(capacity-1);
            ptr::copy_nonoverlapping(prefix.as_ptr(),buffer,used);
            let copied=length.min(capacity-1-used);
            ptr::copy_nonoverlapping(source,buffer.add(used),copied);*buffer.add(used+copied)=0;
        }
        if total as i32>=capacity as i32 {(capacity as i32).wrapping_sub(1)}else{total as i32}
    }
});
function!(alloc_ufunc,reovim_user_alloc_ufunc,(h,key:*const u8,length:usize)->*mut Function,{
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
function!(one_function_arg,reovim_user_one_function_arg,(h,arg:*mut u8,newargs:*mut GArray,skip:bool)->*mut u8,{
    unsafe {
        let mut p=arg;
        while (*p).is_ascii_alphanumeric() || *p==b'_' {p=p.add(1);}
        let length=p.offset_from(arg) as usize;
        if arg==p || (*arg).is_ascii_digit()
            || (length==9 && core::slice::from_raw_parts(arg,length)==b"firstline")
            || (length==8 && core::slice::from_raw_parts(arg,length)==b"lastline") {
            if !skip {argument_error(h, 0,arg);}return arg;
        }
        if !newargs.is_null() {
            garray::reovim_ga_grow((*h.values()).array(),newargs,1);
            let saved=*p;*p=0;let owned=duplicate(h,arg,length);
            for i in 0..(*newargs).len {
                let old=*(*newargs).data.cast::<*mut u8>().add(i as usize);
                if core::ffi::CStr::from_ptr(old.cast())==core::ffi::CStr::from_ptr(owned.cast()) {
                    argument_error(h, 1,owned);crate::allocation::xfree(owned.cast());return arg;
                }
            }
            *(*newargs).data.cast::<*mut u8>().add((*newargs).len as usize)=owned;
            (*newargs).len+=1;*p=saved;
        }
        p
    }
});
function!(get_function_args,reovim_user_get_function_args,(h,argp:*mut *mut u8,end:u8,newargs:*mut GArray,varargs:*mut i32,defaults:*mut GArray,skip:bool)->i32,{
    unsafe {
        let array=(*h.values()).array();
        for target in [newargs,defaults] {if !target.is_null() {garray::reovim_ga_init(array,target,size_of::<*mut u8>() as i32,3);}}
        if !varargs.is_null() {*varargs=0;}
        let mut must_end=false;let mut any_default=false;let mut p=*argp;
        let parse=||->bool {
            while *p!=end {
                if *p==b'.' && *p.add(1)==b'.' && *p.add(2)==b'.' {
                    if !varargs.is_null() {*varargs=1;}p=p.add(3);must_end=true;
                }else {
                    let arg=p;p=one_function_arg(h,p,newargs,skip);if p==arg {break;}
                    let white=crate::text::reovim_text_skipwhite(p);
                    if *white==b'=' && !defaults.is_null() {
                        any_default=true;p=crate::text::reovim_text_skipwhite(white.add(1));let expression=p;
                        let mut value=core::mem::MaybeUninit::<Value>::uninit();
                        if reovim_eval1(h.evaluator(),&mut p,value.as_mut_ptr(),ptr::null_mut())!=0 {
                            garray::reovim_ga_grow(array,defaults,1);
                            while p>expression && matches!(*p.sub(1),b' '|b'\t') {p=p.sub(1);}
                            let saved=*p;*p=0;let owned=duplicate(h,expression,p.offset_from(expression) as usize);
                            *(*defaults).data.cast::<*mut u8>().add((*defaults).len as usize)=owned;
                            (*defaults).len+=1;*p=saved;
                        }else {must_end=true;}
                    }else if any_default {argument_error(h, 2,ptr::null());must_end=true;}
                    if matches!(*p,b' '|b'\t') && *crate::text::reovim_text_skipwhite(p)==b',' {
                        if !skip {argument_error(h, 3,p);return false;}p=crate::text::reovim_text_skipwhite(p);
                    }
                    if *p==b',' {p=p.add(1);}else{must_end=true;}
                }
                p=crate::text::reovim_text_skipwhite(p);
                if must_end && *p!=end {if !skip {argument_error(h, 4,*argp);}break;}
            }
            *p==end
        };
        let mut parse=parse;
        if !parse() {for target in [newargs,defaults] {if !target.is_null(){garray::reovim_ga_clear_strings(array,target);}}return 0;}
        *argp=p.add(1);1
    }
});
function!(get_funccal_local_dict,reovim_user_get_funccal_local_dict,(h)->*mut Dict,{
    unsafe {if (*h.current()).is_null() || (**h.current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal(h)).locals)}}
});
function!(get_funccal_args_dict,reovim_user_get_funccal_args_dict,(h)->*mut Dict,{
    unsafe {if (*h.current()).is_null() || (**h.current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal(h)).args)}}
});
function!(get_funccal_local_ht,reovim_user_get_funccal_local_ht,(h)->*mut HashTable,{
    unsafe {let dict=get_funccal_local_dict(h);if dict.is_null(){ptr::null_mut()}else{ptr::addr_of_mut!((*dict).table)}}
});
function!(get_funccal_args_ht,reovim_user_get_funccal_args_ht,(h)->*mut HashTable,{
    unsafe {let dict=get_funccal_args_dict(h);if dict.is_null(){ptr::null_mut()}else{ptr::addr_of_mut!((*dict).table)}}
});
function!(get_funccal_local_var,reovim_user_get_funccal_local_var,(h)->*mut DictItem,{
    unsafe {if (*h.current()).is_null() || (**h.current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal(h)).local_scope).cast()}}
});
function!(get_funccal_args_var,reovim_user_get_funccal_args_var,(h)->*mut DictItem,{
    unsafe {if (*h.current()).is_null() || (**h.current()).locals.refs==0 {ptr::null_mut()}else{ptr::addr_of_mut!((*get_funccal(h)).arg_scope).cast()}}
});
function!(get_current_funccal_dict,reovim_user_get_current_funccal_dict,(h,table:*mut HashTable)->*mut Dict,{
    unsafe {let fc=*h.current();if !fc.is_null() && table==ptr::addr_of_mut!((*fc).locals.table) {ptr::addr_of_mut!((*fc).locals)}else{ptr::null_mut()}}
});

function!(make_partial,reovim_user_make_partial,(h,selfdict:*mut Dict,result:*mut Value)->(),{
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
                let key=parser::reovim_fname_trans_sid(h.evaluator(),key,buffer.as_mut_ptr(),&mut owned,&mut error);
                fp=find_func(h,key);crate::allocation::xfree(owned.cast());
            }
        }
        if !fp.is_null() && (*fp).flags&4!=0 {
            let partial=crate::allocation::xcalloc(1,size_of::<Partial>()).cast::<Partial>();
            (*partial).refs=1;(*partial).dict=selfdict;(*selfdict).refs+=1;(*partial).auto=true;
            if matches!((*result).kind,FUNC|STRING) {(*partial).name=(*result).data.string;}
            else {
                let previous=(*result).data.pointer.cast::<Partial>();
                if !(*previous).name.is_null() {
                    (*partial).name=duplicate(h,(*previous).name,garray::string_len((*previous).name));
                    func_ref(h,(*partial).name);
                }else {(*partial).func=(*previous).func;func_ptr_ref(h,(*partial).func.cast());}
                if (*previous).argc>0 {
                    (*partial).argv=crate::allocation::xmalloc(size_of::<Value>()*(*previous).argc as usize).cast();
                    (*partial).argc=(*previous).argc;
                    for i in 0..(*partial).argc {
                        crate::value::reovim_tv_copy(h.values(),(*previous).argv.add(i as usize),(*partial).argv.add(i as usize));
                    }
                }
                (crate::value::typval_retired::reovim_value_partial_unref)(previous.cast());
            }
            (*result).kind=PARTIAL;(*result).data.pointer=partial.cast();
        }
    }
});

function!(find_hi_in_scoped_ht,reovim_user_find_hi_in_scoped_ht,(h,key:*const u8,out:*mut *mut HashTable)->*mut HashItem,{
    unsafe {
        let saved=*h.current();
        if saved.is_null() || (*(*saved).function).scoped.is_null(){return ptr::null_mut();}
        let length=garray::string_len(key);let mut item=ptr::null_mut();
        *h.current()=(*(*saved).function).scoped;
        while !(*h.current()).is_null() {
            let mut suffix=ptr::null();let mut dict=ptr::null_mut();
            let table=reovim_find_var_ht_dict(h.evaluator(),key,length,&mut suffix,&mut dict);
            if !table.is_null() && *suffix!=0 {
                let count=length-suffix.offset_from(key) as usize;
                let hash=crate::reovim_hash_hash_len(suffix,count);
                item=crate::hashtab::reovim_hash_lookup_host((*table).array,(*table).mask,suffix,count,hash,h.hash());
                if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {*out=table;break;}
            }
            let parent=(*(**h.current()).function).scoped;
            if *h.current()==parent {break;}*h.current()=parent;
        }
        *h.current()=saved;item
    }
});
function!(find_var_in_scoped_ht,reovim_user_find_var_in_scoped_ht,(h,key:*const u8,length:usize,no_autoload:i32)->*mut DictItem,{
    unsafe {
        let saved=*h.current();
        if saved.is_null() || (*(*saved).function).scoped.is_null(){return ptr::null_mut();}
        let mut item=ptr::null_mut();*h.current()=(*(*saved).function).scoped;
        while !(*h.current()).is_null() {
            let mut suffix=ptr::null();let mut dict=ptr::null_mut();
            let table=reovim_find_var_ht_dict(h.evaluator(),key,length,&mut suffix,&mut dict);
            if !table.is_null() && *suffix!=0 {
                item=reovim_find_var_in_ht(h.evaluator(),table,i32::from(*key),suffix,length-suffix.offset_from(key) as usize,no_autoload);
                if !item.is_null(){break;}
            }
            let parent=(*(**h.current()).function).scoped;
            if *h.current()==parent{break;}*h.current()=parent;
        }
        *h.current()=saved;item
    }
});
function!(set_ref_in_previous_funccal,reovim_user_set_ref_in_previous_funccal,(h,id:i32)->bool,{
    unsafe {
        let mark=id+1;let mut fc=*h.previous();
        while !fc.is_null() {
            (*fc).copy_id=mark;
            if gc::reovim_gc_hash(h.gc(),ptr::addr_of_mut!((*fc).locals.table),mark,ptr::null_mut())
                || gc::reovim_gc_hash(h.gc(),ptr::addr_of_mut!((*fc).args.table),mark,ptr::null_mut())
                || gc::reovim_gc_list(h.gc(),ptr::addr_of_mut!((*fc).varargs),mark,ptr::null_mut()){return true;}
            fc=(*fc).caller;
        }
        false
    }
});
function!(set_ref_in_funccal,reovim_user_set_ref_in_funccal,(h,fc:*mut Call,id:i32)->bool,{
    unsafe {
        if (*fc).copy_id!=id {
            (*fc).copy_id=id;
            if gc::reovim_gc_hash(h.gc(),ptr::addr_of_mut!((*fc).locals.table),id,ptr::null_mut())
                || gc::reovim_gc_hash(h.gc(),ptr::addr_of_mut!((*fc).args.table),id,ptr::null_mut())
                || gc::reovim_gc_list(h.gc(),ptr::addr_of_mut!((*fc).varargs),id,ptr::null_mut())
                || vm::set_ref_in_slots(h,fc,id)
                || set_ref_in_func(h,ptr::null_mut(),(*fc).function,id){return true;}
        }
        false
    }
});
function!(set_ref_in_call_stack,reovim_user_set_ref_in_call_stack,(h,id:i32)->bool,{
    unsafe {
        let mut fc=*h.current();
        while !fc.is_null(){if set_ref_in_funccal(h,fc,id){return true;}fc=(*fc).caller;}
        let mut entry=*h.stack();
        while !entry.is_null(){
            let mut fc=(*entry).top;
            while !fc.is_null(){if set_ref_in_funccal(h,fc,id){return true;}fc=(*fc).caller;}
            entry=(*entry).next;
        }
        false
    }
});
function!(set_ref_in_functions,reovim_user_set_ref_in_functions,(h,id:i32)->bool,{
    unsafe {
        let mut remaining=(*h.table()).used as i32;let mut item=(*h.table()).array;
        while remaining>0 && !*(*h.values()).got_int() {
            if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {
                remaining-=1;
                let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                if !func_name_refcount(h,name(fp)) && set_ref_in_func(h,ptr::null_mut(),fp,id){return true;}
            }
            item=item.add(1);
        }
        false
    }
});
function!(set_ref_in_func_args,reovim_user_set_ref_in_func_args,(h,id:i32)->bool,{
    unsafe {
        let mut i=0;
        while i<(*h.funcargs()).len {
            let value=*(*h.funcargs()).data.cast::<*mut Value>().add(i as usize);
            if gc::reovim_gc_item(h.gc(),value,id,ptr::null_mut(),ptr::null_mut()){return true;}i+=1;
        }
        false
    }
});
function!(set_ref_in_func,reovim_user_set_ref_in_func,(h,key:*mut u8,fp:*mut Function,id:i32)->bool,{
    unsafe {
        if key.is_null() && fp.is_null(){return false;}
        let mut fp=fp;let mut owned=ptr::null_mut();let mut buffer=[0u8;41];let mut error=5;
        if fp.is_null(){
            let key=parser::reovim_fname_trans_sid(h.evaluator(),key,buffer.as_mut_ptr(),&mut owned,&mut error);
            fp=find_func(h,key);
        }
        let mut abort=false;
        if !fp.is_null(){
            let mut fc=(*fp).scoped;
            while !fc.is_null(){abort=abort || set_ref_in_funccal(h,fc,id);fc=(*(*fc).function).scoped;}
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
function!(can_add_defer,reovim_user_can_add_defer,(h)->bool,{
    unsafe {if (*h.current()).is_null(){argument_error(h, 5,ptr::null());false}else{true}}
});
function!(add_defer,reovim_user_add_defer,(h,key:*mut u8,count:i32,args:*mut Value)->(),{
    unsafe {
        let saved=duplicate(h,key,garray::string_len(key));
        let array=ptr::addr_of_mut!((**h.current()).defer);
        if (*array).itemsize==0 {garray::reovim_ga_init((*h.values()).array(),array,size_of::<Deferred>() as i32,10);}
        garray::reovim_ga_grow((*h.values()).array(),array,1);
        let item=(*array).data.cast::<Deferred>().add((*array).len as usize);(*array).len+=1;
        (*item).name=saved;(*item).count=count;
        for i in (0..count).rev(){ptr::copy_nonoverlapping(args.add(i as usize),ptr::addr_of_mut!((*item).args).cast::<Value>().add(i as usize),1);}
    }
});
function!(handle_defer_one,reovim_user_handle_defer_one,(h,fc:*mut Call)->(),{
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
                retired::exception_state_save(state.as_mut_ptr());retired::exception_state_clear();
                call_func(h,key,-1,result.as_mut_ptr(),(*item).count,ptr::addr_of_mut!((*item).args).cast::<Value>(),&mut execution);
                retired::exception_state_restore(state.as_mut_ptr());
                crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());crate::allocation::xfree(key.cast());
                for i in (0..(*item).count).rev(){crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).args).cast::<Value>().add(i as usize));}
            }
            index-=1;
        }
        garray::reovim_ga_clear((*h.values()).array(),ptr::addr_of_mut!((*fc).defer));
    }
});
function!(invoke_all_defer,reovim_user_invoke_all_defer,(h)->(),{
    unsafe {
        let mut fc=*h.current();
        while !fc.is_null(){handle_defer_one(h,fc);fc=(*fc).caller;}
        let mut entry=*h.stack();
        while !entry.is_null(){
            let mut fc=(*entry).top;
            while !fc.is_null(){handle_defer_one(h,fc);fc=(*fc).caller;}
            entry=(*entry).next;
        }
    }
});

pub(crate) unsafe fn invoke_all_defer_native() {
    unsafe { reovim_user_invoke_all_defer(crate::api::helpers::helpers_hf::user()) }
}
function!(call_user_func_check,reovim_user_call_user_func_check,(h,fp:*mut Function,count:i32,args:*mut Value,result:*mut Value,execution:*mut FuncExec,selfdict:*mut Dict)->i32,{
    unsafe {
        if (*fp).flags&0x800!=0 {return retired::typval_exec_lua_callable((*fp).lua_ref,count,args,result);}
        if let Some((engine, id)) = (*fp).script_ref() {
            crate::api::converter::call_script_ref(engine, id, count, args, result);
            return 5;
        }
        if (*fp).flags&2!=0 && !(*execution).doesrange.is_null(){*(*execution).doesrange=true;}
        let error=check_user_func_argcount(h,fp,count);if error!=0{return error;}
        if (*fp).flags&4!=0 && selfdict.is_null(){4}
        else {
            call_user_func(h,fp,count,args,result,(*execution).firstline,(*execution).lastline,if (*fp).flags&4!=0{selfdict}else{ptr::null_mut()});5
        }
    }
});

function!(argv_add_base,reovim_user_argv_add_base,(h,base:*mut Value,args:*mut *mut Value,count:*mut i32,storage:*mut Value,base_count:*mut i32)->(),{
    unsafe {
        if !base.is_null(){
            ptr::copy(*args,storage.add(1),*count as usize);
            ptr::copy(base,storage,1);
            *count+=1;*args=storage;*base_count=1;
        }
    }
});
function!(call_func,reovim_user_call_func,(h,key:*const u8,length:i32,result:*mut Value,input_count:i32,input:*mut Value,execution:*mut FuncExec)->i32,{
    unsafe {
        let e=&*h.evaluator();let _v=&*h.values();
        (*result).kind=UNKNOWN;
        let length=if length<=0{garray::string_len(key)}else{length as usize};
        let partial=(*execution).partial;
        let mut fp=if partial.is_null(){ptr::null_mut()}else{(*partial).func.cast::<Function>()};
        let mut owned=ptr::null_mut();let mut translated=ptr::null_mut();let mut buffer=[0u8;41];
        let mut error=5;let mut fname=ptr::null_mut();let mut diagnostic=key;
        if fp.is_null(){owned=duplicate(h,key,length);fname=parser::reovim_fname_trans_sid(h.evaluator(),owned,buffer.as_mut_ptr(),&mut translated,&mut error);}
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
                        crate::value::reovim_tv_copy(h.values(),(*partial).argv.add(copied as usize),argv.add(copied as usize));copied+=1;
                    }
                    ptr::copy_nonoverlapping(input,argv.add(copied as usize),input_count as usize);
                    args=argv;count=(*partial).argc+input_count;
                }
            }
            if error==5 && (*execution).evaluate {
                let global=fp.is_null() && *fname==b'g' && *fname.add(1)==b':';
                let resolved=if global{fname.add(2)}else{fname};
                (*result).kind=NUMBER;(*result).data.number=0;error=0;
                #[cfg(feature = "steel")]
                {
                    let key_bytes = core::slice::from_raw_parts(key, length);
                    if let Some(function) = e
                        .is_lua_partial(partial)
                        .then(|| crate::steel::commands::lua_override_for(key_bytes))
                        .flatten()
                    {
                        argv_add_base(h,(*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                        error = 5;
                        crate::steel::commands::call_function(function, args, count, result);
                        retired::update_force_abort();
                        ret = 1;
                        break 'dispatch;
                    }
                    let steel_name = if e.is_steel_partial(partial) {
                        Some(key_bytes)
                    } else {
                        key_bytes.strip_prefix(b"v:steel.")
                    };
                    if let Some(steel_name) = steel_name {
                        argv_add_base(h,(*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                        error = 5;
                        if let Some(stl_str) =
                            crate::steel::defaults::eval_native_statusline_fn(steel_name)
                        {
                            (*result).kind = STRING;
                            (*result).data.string = crate::allocation::reovim_xmemdupz(
                                stl_str.as_ptr().cast(),
                                stl_str.len(),
                                &raw const crate::foundations::memory_retired::reovim_allocation_host,
                            )
                            .cast();
                        } else if crate::runtime_rs::man::try_call_native_man_fn(
                            steel_name, args, count, result,
                        ) {
                            // Handled directly in Rust without locking the Steel VM.
                        } else {
                            crate::steel::commands::call_named(steel_name, args, count, result);
                        }
                        retired::update_force_abort();
                        ret = 1;
                        break 'dispatch;
                    }
                }
                if e.is_lua_partial(partial){
                    if length>0 {
                        error=5;argv_add_base(h,(*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                        if !try_call_steel_ts_lua_func(key, length, args, count, result) {
                            retired::nlua_typval_call(key,length,args,count,result);
                        }
                    }else{crate::allocation::xfree(owned.cast());owned=ptr::null_mut();diagnostic=c"v:lua".as_ptr().cast();}
                }else if !fp.is_null() || !parser::reovim_builtin_function(h.evaluator(),resolved,-1) {
                    if fp.is_null(){fp=find_func(h,resolved);}
                    if fp.is_null() && retired::reovim_userfunc_undefined(resolved) && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){fp=find_func(h,resolved);}
                    if fp.is_null() && crate::runtime::retired::c_script_autoload(resolved,garray::string_len(resolved),true) && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){fp=find_func(h,resolved);}
                    if !fp.is_null() {
                        if (*fp).flags&0x10!=0{error=7;}else{
                            if let Some(fill)=(*execution).argv_func{count=fill(count,args,copied,fp.cast());}
                            argv_add_base(h,(*execution).basetv,&mut args,&mut count,argv,&mut base_count);
                            error=call_user_func_check(h,fp,count,args,result,execution,selfdict);
                        }
                    }
                }else if !(*execution).basetv.is_null(){error=reovim_call_internal_method(h.evaluator(),fname,count,args,result,(*execution).basetv);}
                else{error=reovim_call_internal_func(h.evaluator(),fname,count,args,result);}
                retired::update_force_abort();
            }
            if error==5{ret=1;}
        }
        if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){user_func_error(h,error,if owned.is_null(){diagnostic}else{owned},(*execution).found_var);}
        while copied>0{copied-=1;crate::value::typval_retired::entry_tv_clear(argv.add((copied+base_count) as usize));}
        crate::allocation::xfree(translated.cast());crate::allocation::xfree(owned.cast());ret
    }
});
#[cfg(feature = "steel")]
/// # Safety
/// The caller supplies a writable result slot on the editor thread.
pub(super) unsafe fn call_simple_steel(name: &[u8], ret: *mut Value) {
    // SAFETY: no argument slots are read and the result is live through the call.
    unsafe {
        (*ret).kind = NUMBER;
        (*ret).data.number = 0;
        if let Some(stl_str) = crate::steel::defaults::eval_native_statusline_fn(name) {
            (*ret).kind = STRING;
            (*ret).data.string = crate::allocation::reovim_xmemdupz(
                stl_str.as_ptr().cast(),
                stl_str.len(),
                &raw const crate::foundations::memory_retired::reovim_allocation_host,
            )
            .cast();
        } else if crate::runtime_rs::man::try_call_native_man_fn(name, ptr::null_mut(), 0, ret) {
            // Handled directly in Rust without locking the Steel VM.
        } else {
            crate::steel::commands::call_named(name, ptr::null_mut(), 0, ret);
        }
        retired::update_force_abort();
    }
}

/// Intercepts `v:lua.vim.treesitter.get_captures_at_cursor([win])` in Steel startup mode
/// so upstream Vimscript (`plugin/matchparen.vim`, `matchit.vim`, `indent/*.vim`) queries
/// the native Rust Tree-sitter highlighter without booting Lua `vim.treesitter`.
unsafe fn try_call_steel_ts_lua_func(
    key: *const u8,
    length: usize,
    args: *mut Value,
    count: i32,
    result: *mut Value,
) -> bool {
    if !crate::runtime::steel_loader::is_steel_startup_mode() || key.is_null() || length == 0 {
        return false;
    }
    // SAFETY: Caller passes valid `key` bytes of `length` and writable `result` on the main thread.
    unsafe {
        let raw = core::slice::from_raw_parts(key, length);
        let name = raw.strip_prefix(b"v:lua.").unwrap_or(raw);
        if name != b"vim.treesitter.get_captures_at_cursor" {
            return false;
        }
        let win = if count >= 1 && !args.is_null() && (*args).kind == NUMBER {
            (*args).data.number as i32
        } else {
            0
        };
        let captures = crate::runtime_rs::treesitter::get_captures_at_cursor_in_editor(win);
        let list =
            crate::value::typval_retired::entry_tv_list_alloc_ret(result, captures.len() as isize);
        if !list.is_null() {
            for cap in &captures {
                crate::value::typval_retired::entry_tv_list_append_string(
                    list,
                    cap.as_ptr(),
                    cap.len() as isize,
                );
            }
        }
        true
    }
}

function!(call_simple_luafunc,reovim_user_call_simple_luafunc,(h,key:*const u8,length:usize,result:*mut Value)->i32,{
    unsafe {
        (*result).kind=NUMBER;(*result).data.number=0;
        let mut arg=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*arg.as_mut_ptr()).kind),UNKNOWN);
        if !try_call_steel_ts_lua_func(key, length, arg.as_mut_ptr(), 0, result) {
            retired::nlua_typval_call(key,length,arg.as_mut_ptr(),0,result);
        }
        1
    }
});
function!(call_simple_func,reovim_user_call_simple_func,(h,key:*const u8,length:usize,result:*mut Value)->i32,{
    unsafe {
        (*result).kind=NUMBER;(*result).data.number=0;
        let mut n=0;while n<length && *key.add(n)!=0{n+=1;}
        let owned=crate::allocation::xmalloc(length+1).cast::<u8>();ptr::copy_nonoverlapping(key,owned,n);ptr::write_bytes(owned.add(n),0,length+1-n);
        let mut error=5;let mut translated=ptr::null_mut();let mut buffer=[0u8;41];
        let fname=parser::reovim_fname_trans_sid(h.evaluator(),owned,buffer.as_mut_ptr(),&mut translated,&mut error);
        let resolved=if *fname==b'g' && *fname.add(1)==b':'{fname.add(2)}else{fname};
        let fp=find_func(h,resolved);let mut ret=0;
        if fp.is_null(){ret=2;}else if (*fp).flags&0x10!=0{error=7;}else{
            let mut arg=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*arg.as_mut_ptr()).kind),UNKNOWN);
            let mut execution=FuncExec::evaluated();error=call_user_func_check(h,fp,0,arg.as_mut_ptr(),result,&mut execution,ptr::null_mut());
            if error==5{ret=1;}
        }
        user_func_error(h,error,owned,false);crate::allocation::xfree(translated.cast());crate::allocation::xfree(owned.cast());ret
    }
});
function!(printable_func_name,reovim_user_printable_func_name,(h,fp:*mut Function)->*mut u8,{
    unsafe {if (*fp).expanded_name.is_null(){name(fp)}else{(*fp).expanded_name}}
});
function!(translated_function_exists,reovim_user_translated_function_exists,(h,key:*const u8)->bool,{
    unsafe {if parser::reovim_builtin_function(h.evaluator(),key,-1){!crate::value::expression::evaluator::vars::retired::builtin_lookup(key).is_null()}else{!find_func(h,key).is_null()}}
});

function!(function_exists,reovim_user_function_exists,(h,key:*const u8,no_deref:bool)->bool,{
    unsafe {
        let mut cursor=key.cast_mut();
        let owned=trans_function_name(h,&mut cursor,false,7|if no_deref{8}else{0},ptr::null_mut(),ptr::null_mut());
        cursor=crate::text::reovim_text_skipwhite(cursor);
        let exists=!owned.is_null() && matches!(*cursor,0|b'(') && translated_function_exists(h,owned);
        crate::allocation::xfree(owned.cast());exists
    }
});
function!(get_lambda_name,reovim_user_get_lambda_name,(h)->NativeString,{
    unsafe {
        *h.lambda_counter()=(*h.lambda_counter()).wrapping_add(1);
        let value=i64::from(*h.lambda_counter());let mut magnitude=value.unsigned_abs();let mut digits=[0u8;10];let mut n=0;
        loop{digits[n]=b'0'+(magnitude%10) as u8;n+=1;magnitude/=10;if magnitude==0{break;}}
        ptr::copy_nonoverlapping(b"<lambda>".as_ptr(),h.lambda_buffer(),8);let mut length=8;
        if value<0{*h.lambda_buffer().add(length)=b'-';length+=1;}
        while n>0{n-=1;*h.lambda_buffer().add(length)=digits[n];length+=1;}
        *h.lambda_buffer().add(length)=0;NativeString{data:h.lambda_buffer(),len:length}
    }
});
function!(register_luafunc,reovim_user_register_luafunc,(h,lua:i32)->*mut u8,{
    // SAFETY: the live host owns the function table and the Lua ref is transferred.
    unsafe { register_script_ref(h, crate::script::ScriptEngine::Lua, lua) }
});

/// # Safety
/// The user-function host is initialized and this function takes ownership of `id`.
pub(crate) unsafe fn register_script_ref(
    h: &UserFunctionHost,
    engine: crate::script::ScriptEngine,
    id: i32,
) -> *mut u8 {
    // SAFETY: allocation and insertion use the editor thread's live function table.
    unsafe {
        let key = get_lambda_name(h);
        let fp = alloc_ufunc(h, key.data, key.len);
        (*fp).refs = 1;
        (*fp).varargs = 1;
        (*fp).flags = match engine {
            crate::script::ScriptEngine::Steel => FC_STEEL_REF,
            crate::script::ScriptEngine::Native => FC_NATIVE_REF,
            crate::script::ScriptEngine::Lua => 0x800,
        };
        (*fp).calls = 0;
        ptr::copy_nonoverlapping(h.script_context(), ptr::addr_of_mut!((*fp).script), 1);
        (*fp).lua_ref = id;
        crate::hashtab::reovim_hash_add(h.table(), name(fp), h.hash());
        name(fp)
    }
}

function!(function_list_modified,reovim_user_function_list_modified,(h,previous:i32)->i32,{
    unsafe {if previous!=(*h.table()).changed{(crate::value::typval_retired::reovim_value_message)(h.modified_error());1}else{0}}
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

function!(get_func_line,reovim_user_get_func_line,(h,c:i32,cookie:*mut core::ffi::c_void,indent:i32,do_concat:bool)->*mut u8,{
    unsafe {
        let _=(c,indent,do_concat);let fc=cookie.cast::<Call>();let fp=(*fc).function;
        if (*fc).debug_tick!=*h.debug_tick() {
            (*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),*retired::reovim_userfunc_source_line());(*fc).debug_tick= *h.debug_tick();
        }
        if *h.profiling()==1{crate::profile::reovim_profile_function_line_end(cookie, lifecycle::profile_host());}
        let mut line=ptr::null_mut();
        if !((*fp).flags&1!=0 && *h.did_emsg()!=0 && !retired::aborted_in_try()) && (*fc).returned==0 {
            while (*fc).line<(*fp).lines.len && (*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize)).is_null(){(*fc).line+=1;}
            if (*fc).line<(*fp).lines.len {
                let source=*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize);
                line=duplicate(h,source,garray::string_len(source));FUNC_LINE_COPIES.fetch_add(1,core::sync::atomic::Ordering::Relaxed);(*fc).line+=1;*retired::reovim_userfunc_source_line()=(*fc).line;
                if *h.profiling()==1{crate::profile::reovim_profile_function_line_start(cookie, lifecycle::profile_host());}
            }
        }
        if (*fc).breakpoint!=0 && (*fc).breakpoint<=*retired::reovim_userfunc_source_line() {
            retired::reovim_userfunc_breakpoint(name(fp),*retired::reovim_userfunc_source_line());
            (*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),*retired::reovim_userfunc_source_line());(*fc).debug_tick= *h.debug_tick();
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
unsafe fn script_sid(key: *const u8) -> bool {
    unsafe { *key == b's' || (*key.add(2)).eq_ignore_ascii_case(&b'I') }
}
function!(trans_function_name,reovim_user_trans_function_name,(h,cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict,partial:*mut *mut Partial)->*mut u8,{
    unsafe {
        let e=&*h.evaluator();let _v=&*h.values();
        if !dict.is_null(){ptr::write_bytes(dict,0,1);}
        let mut start=*cursor;
        if *start==128 && *start.add(1)==253 && *start.add(2)==82 {
            *cursor=(*cursor).add(3);let n=crate::value::expression::reovim_get_id_len(e.expression(),cursor.cast());return duplicate(h,start,(n+3) as usize);
        }
        let mut lead=parser::reovim_eval_fname_script(h.evaluator(),start);
        if lead>2{start=start.add(lead as usize);}
        let mut lv=core::mem::MaybeUninit::<LValue>::uninit();
        let end=lvalue::reovim_lvalue_get(h.lvalue(),start,ptr::null_mut(),lv.as_mut_ptr(),false,skip,flags|16,if lead>2{0}else{2});
        let lp=lv.as_mut_ptr();let mut output=ptr::null_mut();
        'translate: {
            if end==start{if !skip{argument_error(h, 6,start);}break 'translate;}
            if end.is_null() || (!(*lp).tv.is_null() && (lead>2 || (*lp).range)) {
                if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){if !end.is_null(){argument_error(h, 4,start);}}
                else{*cursor=reovim_find_name_end(h.evaluator(),start,ptr::null_mut(),ptr::null_mut(),1).cast_mut();}
                break 'translate;
            }
            if !(*lp).tv.is_null() {
                if !dict.is_null(){(*dict).dict=(*lp).dict;(*dict).new_key=(*lp).key;(*lp).key=ptr::null_mut();(*dict).item=(*lp).dict_item;}
                let tv=(*lp).tv;
                if (*tv).kind==FUNC && !(*tv).data.string.is_null(){let key=(*tv).data.string;output=duplicate(h,key,garray::string_len(key));*cursor=end;}
                else if (*tv).kind==PARTIAL && !(*tv).data.pointer.is_null(){
                    let bound=(*tv).data.pointer.cast::<Partial>();
                    if e.is_script_namespace(bound) && *end==b'.' {
                        let len=e.lua_name_check(end.add(1),true);
                        if len==0 {
                            let namespace=if e.is_steel_partial(bound){c"v:steel"}else{c"v:lua"};
                            argument_error(h,11,namespace.as_ptr().cast());break 'translate;
                        }
                        output=duplicate(h,end.add(1),len as usize);*cursor=end.add(1+len as usize);
                    }else{let key=reovim_partial_name(h.evaluator(),bound);output=duplicate(h,key,garray::string_len(key));*cursor=end;}
                    if !partial.is_null(){*partial=bound;}
                }else{
                    if !skip && flags&2==0 && (dict.is_null() || (*lp).dict.is_null() || (*dict).new_key.is_null()){argument_error(h, 7,start);}
                    else{*cursor=end;}
                }
                break 'translate;
            }
            if (*lp).name.is_null(){*cursor=end;break 'translate;}
            let mut length;
            let mut resolved=ptr::null_mut();
            if !(*lp).expanded.is_null(){
                length=garray::string_len((*lp).expanded) as i32;
                resolved=parser::reovim_deref_func_name(h.evaluator(),(*lp).expanded,&mut length,partial,flags&4!=0,ptr::null_mut());
                if resolved==(*lp).expanded{resolved=ptr::null_mut();}
            }else if flags&8==0{
                length=end.offset_from(*cursor) as i32;
                resolved=parser::reovim_deref_func_name(h.evaluator(),*cursor,&mut length,partial,flags&4!=0,ptr::null_mut());
                if resolved==*cursor{resolved=ptr::null_mut();}
            }
            if !resolved.is_null(){
                output=duplicate(h,resolved,garray::string_len(resolved));*cursor=end;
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
                if (!(*lp).expanded.is_null() && script_sid((*lp).expanded)) || script_sid(*cursor){
                    if *h.script_id()<=0{argument_error(h, 8,start);break 'translate;}
                    let mut number=*h.script_id() as u32;let mut digits=[0u8;10];let mut n=0;
                    loop{digits[n]=b'0'+(number%10) as u8;n+=1;number/=10;if number==0{break;}}
                    while n>0{n-=1;sid[sid_len]=digits[n];sid_len+=1;}sid[sid_len]=b'_';sid_len+=1;lead+=sid_len as i32;
                }
            }else if flags&1==0 && parser::reovim_builtin_function(h.evaluator(),(*lp).name,(*lp).len as i32){argument_error(h, 9,start);break 'translate;}
            if !skip && flags&2==0 && flags&8==0 {
                let mut colon=ptr::null();for i in (0..(*lp).len).rev(){let key=(*lp).name.add(i);if *key==b':'{colon=key;break;}}
                if !colon.is_null() && colon<end{argument_error(h, 10,start);break 'translate;}
            }
            output=crate::allocation::xmalloc((length+lead+1) as usize).cast::<u8>();
            if !skip && lead>0{*output=128;*output.add(1)=253;*output.add(2)=82;if sid_len>0{ptr::copy_nonoverlapping(sid.as_ptr(),output.add(3),sid_len);}}
            ptr::copy((*lp).name,output.add(lead as usize),length as usize);*output.add((lead+length) as usize)=0;*cursor=end;
        }
        lvalue::reovim_lvalue_clear(h.lvalue(),lp);output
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
function!(do_return,reovim_user_do_return,(h,command:*mut core::ffi::c_void,reanimate:bool,is_cmd:bool,value:*mut core::ffi::c_void)->bool,{
    unsafe {
        let stack=(*command.cast::<ExCommand>()).stack;let mut value=value.cast::<Value>();
        if reanimate{(**h.current()).returned=0;}
        let index=crate::ex_eval::cleanup::reovim_cleanup_conditionals(stack.cast(), 0, 1, lifecycle::ex_cleanup_host());
        if index>=0{
            let i=index as usize;(*stack).pending[i]=24;
            if !is_cmd && !reanimate{(*stack).values[i]=value.cast();}
            else{
                if reanimate{value=(**h.current()).result;}
                if !value.is_null(){
                    let saved=crate::allocation::xcalloc(1,size_of::<Value>()).cast::<Value>();
                    ptr::copy_nonoverlapping(value,saved,1);(*stack).values[i]=saved.cast();
                }else{(*stack).values[i]=ptr::null_mut();}
                if reanimate{let result=(**h.current()).result;(*result).kind=NUMBER;(*result).data.number=0;}
            }
            retired::report_make_pending(24,value.cast());
        }else{
            (**h.current()).returned=1;
            if !reanimate && !value.is_null(){
                let result=(**h.current()).result;crate::value::typval_retired::entry_tv_clear(result);ptr::copy(value,result,1);
                if !is_cmd{crate::allocation::xfree(value.cast());}
            }
        }
        index<0
    }
});
function!(get_return_cmd,reovim_user_get_return_cmd,(h,value:*mut core::ffi::c_void)->*mut u8,{
    unsafe {
        let encoded=if value.is_null(){ptr::null_mut()}else{parser::reovim_encode_tv2echo(h.evaluator(),value.cast(),ptr::null_mut())};
        let length=if encoded.is_null(){0}else{garray::string_len(encoded)};
        ptr::copy_nonoverlapping(b":return ".as_ptr(),h.io_buffer(),8);
        let copied=length.min(crate::value::expression::evaluator::userfunc::retired::IOSIZE-9);
        if copied>0{ptr::copy_nonoverlapping(encoded,h.io_buffer().add(8),copied);}
        *h.io_buffer().add(8+copied)=0;
        let total=8+length;
        let saved_len=if total>=crate::value::expression::evaluator::userfunc::retired::IOSIZE {
            ptr::copy_nonoverlapping(c"...".as_ptr().cast::<u8>(),h.io_buffer().add(crate::value::expression::evaluator::userfunc::retired::IOSIZE-4),4);crate::value::expression::evaluator::userfunc::retired::IOSIZE-1
        }else{total};
        crate::allocation::xfree(encoded.cast());duplicate(h,h.io_buffer(),saved_len)
    }
});
function!(callback_call_retnr,reovim_user_callback_call_retnr,(h,callback:*mut Callback,count:i32,args:*mut Value)->i64,{
    unsafe {
        let mut result=core::mem::MaybeUninit::<Value>::uninit();
        if !reovim_callback_call(h.evaluator(),callback,count,args,result.as_mut_ptr()){return -2;}
        let number=crate::value::reovim_tv_get_number_chk(h.values(),result.as_mut_ptr(),ptr::null_mut());
        crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());number
    }
});

function!(ex_defer_inner,reovim_user_ex_defer_inner,(h,key:*mut u8,cursor:*mut *mut u8,partial:*const Partial,context:*mut EvalArg)->i32,{
    unsafe {
        if !can_add_defer(h){return 0;}
        let mut storage=core::mem::MaybeUninit::<[Value;21]>::uninit();let args=storage.as_mut_ptr().cast::<Value>();
        let mut bound=0;
        if !partial.is_null(){
            if !(*partial).dict.is_null(){argument_error(h, 12,key);return 0;}
            if (*partial).argc>0 {
                bound=(*partial).argc;
                for i in 0..bound{crate::value::reovim_tv_copy(h.values(),(*partial).argv.add(i as usize),args.add(i as usize));}
            }
        }
        let mut count=0;let mut success=parser::reovim_get_func_arguments(h.evaluator(),cursor,context,0,args.add(bound as usize),&mut count);count+=bound;
        if success==1 {
            if parser::reovim_builtin_function(h.evaluator(),key,-1){
                let function=crate::value::expression::evaluator::vars::retired::builtin_lookup(key);
                if function.is_null(){user_func_error(h,0,key,false);success=0;}
                else if reovim_check_internal_func(h.evaluator(),function,count)==-1{success=0;}
            }else{
                let fp=find_func(h,key);
                if !fp.is_null(){let error=check_user_func_argcount(h,fp,count);if error!=0{user_func_error(h,error,key,false);success=0;}}
            }
        }
        if success==0{while count>0{count-=1;crate::value::typval_retired::entry_tv_clear(args.add(count as usize));}return 0;}
        add_defer(h,key,count,args);1
    }
});

function!(free_all_functions,reovim_user_free_all_functions,(h)->(),{
    unsafe {
        while !(*h.current()).is_null(){
            crate::value::typval_retired::entry_tv_clear((**h.current()).result);cleanup_function_call(h,*h.current());
            if (*h.current()).is_null() && !(*h.stack()).is_null(){restore_funccal(h);}
        }
        let mut remaining=1;
        while remaining>0{
            remaining=(*h.table()).used;let mut item=(*h.table()).array;
            while remaining>0{
                if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {
                    let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if !func_name_refcount(h,name(fp)){
                        let changed=(*h.table()).changed;func_clear(h,fp,true);
                        if changed!=(*h.table()).changed{break;}
                    }
                    remaining-=1;
                }
                item=item.add(1);
            }
        }
        let mut skipped=0;
        while (*h.table()).used>skipped{
            let mut remaining=(*h.table()).used;let mut item=(*h.table()).array;
            while remaining>0{
                if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {
                    remaining-=1;let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if func_name_refcount(h,name(fp)){skipped+=1;}
                    else{func_free(h,fp);skipped=0;break;}
                }
                item=item.add(1);
            }
        }
        if skipped==0{crate::hashtab::reovim_hash_clear(h.table(),h.hash());}
    }
});

function!(emsg_funcname,reovim_user_emsg_funcname,(h,message:*const u8,key:*const u8)->(),{
    unsafe {
        let mut owned=ptr::null_mut();let mut display=key;
        if *key==128 && *key.add(1)!=0 && *key.add(2)!=0 {
            let suffix=key.add(3);let len=garray::string_len(suffix);
            owned=crate::allocation::xmalloc(len+6).cast::<u8>();
            ptr::copy_nonoverlapping(b"<SNR>".as_ptr(),owned,5);ptr::copy_nonoverlapping(suffix,owned.add(5),len+1);display=owned;
        }
        (crate::value::typval_retired::reovim_value_string_error)(message,display);if !owned.is_null(){crate::allocation::xfree(owned.cast());}
    }
});
function!(user_func_error,reovim_user_user_func_error,(h,error:i32,key:*const u8,found_var:bool)->(),{
    unsafe {
        let e=&*h.evaluator();
        if error==0 && found_var{(crate::value::typval_retired::reovim_value_string_error)(c"E1085: Not a callable type: %s".as_ptr().cast(),key);return;}
        let message=match error{
            0=>e.unknown_func(),
            1=>crate::value::typval_retired::reovim_value_translate(e.too_many_args()),
            2=>crate::value::typval_retired::reovim_value_translate(e.too_few_args()),
            3=>c"E120: Using <SID> not in a script context: %s".as_ptr().cast(),
            4=>c"E725: Calling dict function without Dictionary: %s".as_ptr().cast(),
            7=>c"E933: Function was deleted: %s".as_ptr().cast(),
            8=>c"E276: Cannot use function as a method: %s".as_ptr().cast(),
            _=>return,
        };
        emsg_funcname(h,message,key);
    }
});

#[repr(C)]
pub struct ExCommand {
    pub(crate) arg: *mut u8,
    pub(crate) args: *mut *mut u8,
    pub(crate) arg_lengths: *mut usize,
    pub(crate) argc: usize,
    pub(super) next: *mut u8,
    pub(super) command: *mut u8,
    pub(super) command_line: *mut *mut u8,
    pub(super) command_line_free: *mut u8,
    pub(crate) index: i32,
    pub(super) argument_flags: u32,
    pub(crate) skip: i32,
    pub(crate) force: i32,
    pub(crate) address_count: i32,
    pub(crate) firstline: i32,
    pub(crate) lastline: i32,
    address_type: i32,
    flags: i32,
    edit_command: *mut u8,
    edit_line: i32,
    append: i32,
    filter: i32,
    amount: i32,
    pub(crate) register: i32,
    pub(super) force_binary: i32,
    pub(super) read_edit: i32,
    pub(super) mkdir: i32,
    pub(super) file_format: i32,
    pub(super) encoding: i32,
    pub(super) bad_char: i32,
    user_index: i32,
    error: *mut u8,
    pub(super) getline:
        Option<unsafe extern "C" fn(i32, *mut core::ffi::c_void, i32, bool) -> *mut u8>,
    pub(super) cookie: *mut core::ffi::c_void,
    stack: *mut ConditionalStack,
}
function!(ex_return,reovim_user_ex_return,(h,command:*mut ExCommand)->(),{
    unsafe {
        let e=&*h.evaluator();let arg=(*command).arg;let mut returning=false;
        if (*h.current()).is_null(){(crate::value::typval_retired::reovim_value_message)(c"E133: :return not inside a function".as_ptr().cast());return;}
        let mut context=EvalArg::parsing();context.flags=if (*command).skip!=0{0}else{1};
        if (*command).skip!=0{*e.emsg_skip()+=1;}
        (*command).next=ptr::null_mut();let mut result=core::mem::MaybeUninit::<Value>::uninit();
        if !matches!(*arg,0|b'|'|b'\n') && reovim_eval0(h.evaluator(),arg,result.as_mut_ptr(),command.cast(),&mut context)!=0{
            if (*command).skip==0{returning=do_return(h,command.cast(),false,true,result.as_mut_ptr().cast());}
            else{crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());}
        }else if (*command).skip==0{
            retired::update_force_abort();if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){returning=do_return(h,command.cast(),false,true,ptr::null_mut());}
        }
        if returning{(*command).next=ptr::null_mut();}else if (*command).next.is_null(){(*command).next=e.next_command(arg);}
        if (*command).skip!=0{*e.emsg_skip()-=1;}
        reovim_clear_evalarg(h.evaluator(),&mut context,command.cast());
    }
});
function!(ex_delfunction,reovim_user_ex_delfunction,(h,command:*mut ExCommand)->(),{
    unsafe {
        let e=&*h.evaluator();let _v=&*h.values();let mut cursor=(*command).arg;
        let mut dict=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dict.as_mut_ptr();
        let owned=trans_function_name(h,&mut cursor,(*command).skip!=0,0,dp,ptr::null_mut());crate::allocation::xfree((*dp).new_key.cast());
        if owned.is_null(){if !(*dp).dict.is_null() && (*command).skip==0{argument_error(h, 7,(*command).arg);}return;}
        if !e.ends_command(i32::from(*crate::text::reovim_text_skipwhite(cursor))){crate::allocation::xfree(owned.cast());(crate::value::typval_retired::reovim_value_string_error)(e.trailing_arg(),cursor);return;}
        (*command).next=e.next_command(cursor);if !(*command).next.is_null(){*cursor=0;}
        if (*owned).is_ascii_digit() && (*dp).dict.is_null(){if (*command).skip==0{argument_error(h, 4,(*command).arg);}crate::allocation::xfree(owned.cast());return;}
        let fp=if (*command).skip==0{find_func(h,owned)}else{ptr::null_mut()};crate::allocation::xfree(owned.cast());
        if (*command).skip!=0{return;}
        if fp.is_null(){if (*command).force==0{(crate::value::typval_retired::reovim_value_string_error)(c"E130: Unknown function: %s".as_ptr().cast(),(*command).arg);}return;}
        if (*fp).calls>0{(crate::value::typval_retired::reovim_value_string_error)(c"E131: Cannot delete function %s: It is in use".as_ptr().cast(),(*command).arg);return;}
        if (*fp).refs>2{(crate::value::typval_retired::reovim_value_string_error)(c"Cannot delete function %s: It is being used internally".as_ptr().cast(),(*command).arg);return;}
        if !(*dp).dict.is_null(){crate::value::reovim_tv_dict_item_remove(h.values(),(*dp).dict,(*dp).item);}
        else if (*fp).refs>if func_name_refcount(h,name(fp)){0}else{1}{if func_remove(h,fp){(*fp).refs-=1;}(*fp).flags|=0x10;}
        else{func_clear_free(h,fp,false);}
    }
});

function!(ex_call_inner,reovim_user_ex_call_inner,(h,command:*mut ExCommand,key:*mut u8,cursor:*mut *mut u8,start:*mut u8,initial:*const FuncExec,context:*mut EvalArg)->i32,{
    unsafe {
        let mut line=(*command).firstline;let mut failed=0;
        while line<=(*command).lastline {
            if (*command).address_count>0{
                if line>*(*(*h.evaluator()).current_buffer()).byte_add(crate::value::window::BUF_LINES).cast::<i32>(){(crate::value::typval_retired::reovim_value_message)(c"E16: Invalid range".as_ptr().cast());break;}
                *(*(*h.evaluator()).current_window()).byte_add((*(*h.evaluator()).window_owner()).win_cursor()).cast::<crate::value::mbyte::Position>() = crate::value::mbyte::Position { line, col: 0, extra: 0 };
            }
            *cursor=start;let mut range=false;let mut execution=ptr::read(initial);execution.doesrange=&mut range;
            let mut result=core::mem::MaybeUninit::<Value>::uninit();ptr::write(ptr::addr_of_mut!((*result.as_mut_ptr()).kind),UNKNOWN);
            if parser::reovim_get_func_tv(h.evaluator(),key,-1,result.as_mut_ptr(),cursor,context,&mut execution)==0{failed=1;break;}
            let mut evaluate=EvalArg::parsing();evaluate.flags=1;
            if parser::reovim_handle_subscript(h.evaluator(),cursor.cast(),result.as_mut_ptr(),&mut evaluate,true)==0{failed=1;break;}
            crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());if range || crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){break;}line+=1;
        }
        failed
    }
});
function!(ex_call,reovim_user_ex_call,(h,command:*mut ExCommand)->(),{
    unsafe {
        let e=&*h.evaluator();let _v=&*h.values();let mut cursor=(*command).arg;
        let mut context=EvalArg::parsing();reovim_fill_evalarg_from_eap(h.evaluator(),&mut context,command.cast(),(*command).skip!=0);
        if (*command).skip!=0{
            let mut result=core::mem::MaybeUninit::<Value>::uninit();*e.emsg_skip()+=1;
            if reovim_eval0(h.evaluator(),(*command).arg,result.as_mut_ptr(),command.cast(),&mut context)!=0{crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());}
            *e.emsg_skip()-=1;reovim_clear_evalarg(h.evaluator(),&mut context,command.cast());return;
        }
        let mut dict=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dict.as_mut_ptr();let mut partial=ptr::null_mut();
        let owned=trans_function_name(h,&mut cursor,false,1,dp,&mut partial);
        if !(*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),(*dp).new_key);crate::allocation::xfree((*dp).new_key.cast());}
        if owned.is_null(){return;}
        if !(*dp).dict.is_null(){(*(*dp).dict).refs+=1;}
        let mut len=garray::string_len(owned) as i32;let mut found=false;
        let key=parser::reovim_deref_func_name(h.evaluator(),owned,&mut len,if partial.is_null(){&mut partial}else{ptr::null_mut()},false,&mut found);
        let start=crate::text::reovim_text_skipwhite(cursor);
        'execute: {
            if *start!=b'('{(crate::value::typval_retired::reovim_value_string_error)(c"E107: Missing parentheses: %s".as_ptr().cast(),(*command).arg);break 'execute;}

            let failed = if (*command).index==crate::value::expression::evaluator::userfunc::retired::CMD_DEFER{cursor=start;ex_defer_inner(h,key,&mut cursor,partial,&mut context)==0}
            else{
                let mut execution=FuncExec::evaluated();execution.partial=partial;execution.selfdict=(*dp).dict;
                execution.firstline=(*command).firstline;execution.lastline=(*command).lastline;execution.found_var=found;
                ex_call_inner(h,command,key,&mut cursor,start,&execution,&mut context)!=0
            };
            if (!crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() || *h.thrown()) && (!failed || (*(*command).stack).try_level>0){
                if !e.ends_command(i32::from(*cursor)){
                    if !failed && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){*h.severe()=true;(crate::value::typval_retired::reovim_value_string_error)(e.trailing_arg(),cursor);}
                }else{(*command).next=e.next_command(cursor);}
            }
            reovim_clear_evalarg(h.evaluator(),&mut context,command.cast());
        }
        crate::value::reovim_tv_dict_unref(h.values(),(*dp).dict);crate::allocation::xfree(owned.cast());
    }
});

#[inline]
unsafe fn prefix(key: *const u8, word: &[u8]) -> bool {
    unsafe {
        for (i, byte) in word.iter().enumerate() {
            if *key.add(i) != *byte {
                return false;
            }
        }
        true
    }
}
#[inline]
unsafe fn body_white(key: *const u8) -> *mut u8 {
    unsafe { crate::text::reovim_text_skipwhite(key) }
}
#[inline]
unsafe fn body_command(
    _h: &UserFunctionHost,
    p: *mut *mut u8,
    key: &core::ffi::CStr,
    min: i32,
) -> bool {
    unsafe { crate::command::arguments::reovim_cmd_checkforcmd(p, key.as_ptr().cast(), min) }
}
#[inline]
unsafe fn heredoc_language(p: *const u8) -> bool {
    unsafe {
        (prefix(p, b"py")
            && (!(*p.add(2)).is_ascii_alphanumeric()
                || *p.add(2) == b't'
                || (matches!(*p.add(2), b'3' | b'x') && !(*p.add(3)).is_ascii_alphabetic())))
            || (prefix(p, b"pe") && (!(*p.add(2)).is_ascii_alphabetic() || *p.add(2) == b'r'))
            || (prefix(p, b"tc") && (!(*p.add(2)).is_ascii_alphabetic() || *p.add(2) == b'l'))
            || (prefix(p, b"lua") && !(*p.add(3)).is_ascii_alphabetic())
            || (prefix(p, b"rub") && (!(*p.add(3)).is_ascii_alphabetic() || *p.add(3) == b'y'))
            || (prefix(p, b"mz") && (!(*p.add(2)).is_ascii_alphabetic() || *p.add(2) == b's'))
    }
}
function!(get_function_body,reovim_user_get_function_body,(h,command:*mut ExCommand,lines:*mut GArray,input:*mut u8,to_free:*mut *mut u8,show:bool)->i32,{
    unsafe {
        let v=&*h.values();let mut wait=*h.wait_return();let mut input=input;let mut indent=2;let mut nesting=0;
        let mut marker:*mut u8=ptr::null_mut();let mut trimmed:*mut u8=ptr::null_mut();let mut trim_len=0;let mut heredoc=false;let mut concatenate=true;let mut result=0;
        'body: loop {
            if *h.key_typed(){*h.message_scroll()=1;wait=false;}*h.wait_return()=false;
            let line;
            if !input.is_null(){
                line=input;let mut end=input;while !matches!(*end,0|b'\n'){end=end.add(1);}
                if *end==0{input=end;}else{*end=0;input=end.add(1);}
            }else{
                crate::allocation::xfree((*to_free).cast());
                line=if let Some(get)=(*command).getline{get(i32::from(b':'),(*command).cookie,indent,concatenate)}else{retired::getcmdline(i32::from(b':'),0,indent,concatenate)};
                *to_free=line;
            }
            if *h.key_typed(){*h.lines_left()=*h.rows()-1;}
            if line.is_null(){
                if !marker.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E1145: Missing heredoc end marker: %s".as_ptr().cast(),marker);}
                else{(crate::value::typval_retired::reovim_value_message)(c"E126: Missing :endfunction".as_ptr().cast());}
                break 'body;
            }
            if show{retired::ui_ext_cmdline_block_append(indent as usize,line);}
            let sourced=retired::get_sourced_lnum((*command).getline,(*command).cookie);let current=*retired::reovim_userfunc_source_line();let offset=if current<sourced{sourced-current}else{0};
            if !marker.is_null(){
                if trimmed.is_null() || (heredoc && body_white(line)==line) || prefix(line,core::slice::from_raw_parts(trimmed,trim_len)){
                    let p=if trimmed.is_null() || (heredoc && body_white(line)==line){line}else{line.add(trim_len)};
                    if core::ffi::CStr::from_ptr(p.cast())==core::ffi::CStr::from_ptr(marker.cast()){
                        crate::allocation::xfree(marker.cast());marker=ptr::null_mut();crate::allocation::xfree(trimmed.cast());trimmed=ptr::null_mut();trim_len=0;concatenate=true;heredoc=false;
                    }
                }
            }else{
                let mut p=line;while matches!(*p,b' '|b'\t'|b':'){p=p.add(1);}
                if body_command(h,&mut p,c"endfunction",4){
                    let outer=nesting==0;nesting-=1;
                    if outer{
                        if *p==b'!'{p=p.add(1);}
                        let next=if *p==b'|'{p.add(1)}else if !input.is_null() && *body_white(input)!=0{input}else{ptr::null_mut()};
                        if next.is_null() && !matches!(*p,0|b'"') && *h.verbose()>0{end_warning(h, p);}
                        if !next.is_null(){(*command).next=next;if !(*to_free).is_null(){crate::allocation::xfree((*(*command).command_line).cast());*(*command).command_line= *to_free;*to_free=ptr::null_mut();}}
                        if *h.did_emsg()==0{result=1;}break 'body;
                    }
                }
                if indent>2 && prefix(p,b"end"){indent-=2;}
                else if prefix(p,b"if") || prefix(p,b"wh") || prefix(p,b"for") || prefix(p,b"try"){indent+=2;}
                if body_command(h,&mut p,c"function",2){
                    if *p==b'!'{p=body_white(p.add(1));}
                    p=p.add(parser::reovim_eval_fname_script(h.evaluator(),p) as usize);
                    let key=trans_function_name(h,&mut p,true,0,ptr::null_mut(),ptr::null_mut());crate::allocation::xfree(key.cast());
                    if *body_white(p)==b'('{
                        if nesting==49{(crate::value::typval_retired::reovim_value_message)(c"E1058: Function nesting too deep".as_ptr().cast());}
                        else{nesting+=1;indent+=2;}
                    }
                }
                p=crate::command::reovim_ex_range(p, ptr::null_mut(), 0);let saved=p;
                if (body_command(h,&mut p,c"append",1) || body_command(h,&mut p,c"change",1) || body_command(h,&mut p,c"insert",1)) && matches!(*p,0|b' '|b'\t'|b'\n'|b'!'|b'|'){
                    marker=duplicate(h,b".".as_ptr(),1);
                }else{p=saved;}
                let mut arg=body_white(crate::text::reovim_text_skiptowhite(p));
                if prefix(arg,b"<<") && heredoc_language(p){
                    p=body_white(arg.add(2));
                    if prefix(p,b"trim") && matches!(*p.add(4),0|b' '|b'\t'){
                        p=body_white(p.add(4));trim_len=body_white(line).offset_from(line) as usize;trimmed=duplicate(h,line,trim_len);
                    }
                    marker=if *p==0{duplicate(h,b".".as_ptr(),1)}else{duplicate(h,p,crate::text::reovim_text_skiptowhite(p).offset_from(p) as usize)};
                    concatenate=false;heredoc=true;
                }
                if !heredoc{
                    arg=p;
                    if body_command(h,&mut arg,c"let",2) || body_command(h,&mut p,c"const",5){
                        let mut count=0;let mut semicolon=0;
                        arg=reovim_skip_var_list(h.evaluator(),arg,&mut count,&mut semicolon,true).cast_mut();
                        if !arg.is_null(){arg=body_white(arg);}
                        if !arg.is_null() && prefix(arg,b"=<<"){
                            p=body_white(arg.add(3));let mut has_trim=false;
                            loop{
                                if prefix(p,b"trim") && matches!(*p.add(4),0|b' '|b'\t'){p=body_white(p.add(4));has_trim=true;continue;}
                                if prefix(p,b"eval") && matches!(*p.add(4),0|b' '|b'\t'){p=body_white(p.add(4));continue;}break;
                            }
                            if has_trim{trim_len=body_white(line).offset_from(line) as usize;trimmed=duplicate(h,line,trim_len);}
                            crate::allocation::xfree(marker.cast());marker=duplicate(h,p,crate::text::reovim_text_skiptowhite(p).offset_from(p) as usize);concatenate=false;heredoc=true;
                        }
                    }
                }
            }
            garray::reovim_ga_grow(v.array(),lines,1+offset);
            let copy=duplicate(h,line,garray::string_len(line));let data=(*lines).data.cast::<*mut u8>();*data.add((*lines).len as usize)=copy;(*lines).len+=1;
            for _ in 0..offset{*data.add((*lines).len as usize)=ptr::null_mut();(*lines).len+=1;}
            if !input.is_null() && *input==0{input=ptr::null_mut();}
        }
        crate::allocation::xfree(marker.cast());crate::allocation::xfree(trimmed.cast());*h.wait_return()|=wait;result
    }
});

function!(list_func_head,reovim_user_list_func_head,(h,fp:*mut Function,indent:bool,force:bool)->i32,{
    unsafe {
        let changed=(*h.table()).changed;crate::message::reovim_msg_start(lifecycle::message_host());if function_list_modified(h,changed)!=0{return 0;}
        if indent{crate::message::reovim_msg_puts(c"   ".as_ptr().cast(), lifecycle::message_host());}
        crate::message::reovim_msg_puts(if force{c"function! ".as_ptr().cast()}else{c"function ".as_ptr().cast()}, lifecycle::message_host());
        crate::message::reovim_msg_puts(printable_func_name(h,fp), lifecycle::message_host());crate::message::reovim_msg_putchar(i32::from(b'('), lifecycle::message_host());let mut index=0;
        while index<(*fp).args.len {
            if index!=0{crate::message::reovim_msg_puts(c", ".as_ptr().cast(), lifecycle::message_host());}
            crate::message::reovim_msg_puts(*(*fp).args.data.cast::<*mut u8>().add(index as usize), lifecycle::message_host());
            if index>=(*fp).args.len-(*fp).defaults.len {
                crate::message::reovim_msg_puts(c" = ".as_ptr().cast(), lifecycle::message_host());crate::message::reovim_msg_puts(*(*fp).defaults.data.cast::<*mut u8>().add((index-(*fp).args.len+(*fp).defaults.len) as usize), lifecycle::message_host());
            }
            index+=1;
        }
        if (*fp).varargs!=0{if index!=0{crate::message::reovim_msg_puts(c", ".as_ptr().cast(), lifecycle::message_host());}crate::message::reovim_msg_puts(c"...".as_ptr().cast(), lifecycle::message_host());}
        crate::message::reovim_msg_putchar(i32::from(b')'), lifecycle::message_host());
        for (flag,word) in [(1,c" abort"),(2,c" range"),(4,c" dict"),(8,c" closure")]{if (*fp).flags&flag!=0{crate::message::reovim_msg_puts(word.as_ptr().cast(), lifecycle::message_host());}}
        crate::message::reovim_msg_clr_eos(lifecycle::message_host());if *h.verbose()>0{retired::last_set_msg(ptr::read(ptr::addr_of!((*fp).script)));}1
    }
});
function!(list_functions,reovim_user_list_functions,(h,regexp:*mut RegMatch)->(),{
    unsafe {
        let changed=(*h.table()).changed;let mut todo=(*h.table()).used;let mut item=(*h.table()).array;crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), lifecycle::message_host());
        while todo>0 && !*(*h.values()).got_int(){
            if !(*item).key.is_null() && (*item).key!=(*h.hash()).removed() {
                let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();todo-=1;
                let show=if regexp.is_null(){!crate::message::reovim_message_filtered(name(fp), lifecycle::message_host()) && !func_name_refcount(h,name(fp))}else{!(*name(fp)).is_ascii_digit() && crate::regex::boundaries::reovim_regex_exec(regexp.cast(), name(fp), 0, lifecycle::regex_boundary_host())};
                if show && (list_func_head(h,fp,false,false)==0 || function_list_modified(h,changed)!=0){return;}
            }
            item=item.add(1);
        }
    }
});
function!(list_one_function,reovim_user_list_one_function,(h,command:*mut ExCommand,key:*mut u8,cursor:*mut u8)->*mut Function,{
    unsafe {
        let e=&*h.evaluator();
        if !e.ends_command(i32::from(*body_white(cursor))){(crate::value::typval_retired::reovim_value_string_error)(e.trailing_arg(),cursor);return ptr::null_mut();}
        (*command).next=e.next_command(cursor);if !(*command).next.is_null(){*cursor=0;}
        if (*command).skip!=0 || *(*h.values()).got_int(){return ptr::null_mut();}
        let fp=find_func(h,key);if fp.is_null(){emsg_funcname(h,c"E123: Undefined function: %s".as_ptr().cast(),key);return ptr::null_mut();}
        let changed=(*h.table()).changed;crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), lifecycle::message_host());
        if list_func_head(h,fp,(*command).force==0,(*command).force!=0)==0{return fp;}
        let mut index=0;
        while index<(*fp).lines.len && !*(*h.values()).got_int(){
            if !(*(*fp).lines.data.cast::<*mut u8>().add(index as usize)).is_null(){
                crate::message::reovim_msg_putchar(i32::from(b'\n'), lifecycle::message_host());
                if (*command).force==0 {
                    crate::message::reovim_msg_outnum(index+1, lifecycle::message_host());if index<9{crate::message::reovim_msg_putchar(i32::from(b' '), lifecycle::message_host());}
if index<99{crate::message::reovim_msg_putchar(i32::from(b' '), lifecycle::message_host());}
                    if function_list_modified(h,changed)!=0{break;}
                }
                crate::message::reovim_msg_prt_line(*(*fp).lines.data.cast::<*mut u8>().add(index as usize), false, lifecycle::message_host());crate::input::os::reovim_line_breakcheck(lifecycle::os_input_host());
            }
            index+=1;
        }
        if !*(*h.values()).got_int(){crate::message::reovim_msg_putchar(i32::from(b'\n'), lifecycle::message_host());if function_list_modified(h,changed)==0{crate::message::reovim_msg_puts(if (*command).force!=0{c"endfunction".as_ptr().cast()}else{c"   endfunction".as_ptr().cast()}, lifecycle::message_host());}}
        fp
    }
});
function!(get_scriptlocal_funcname,reovim_user_get_scriptlocal_funcname,(h,key:*mut u8)->*mut u8,{
    unsafe {
        if key.is_null() || (!prefix(key,b"s:") && !prefix(key,b"<SID>")){return ptr::null_mut();}
        let id=*h.script_id();if id<=0 || id>*h.script_count(){argument_error(h, 8,key);return ptr::null_mut();}
        let suffix=key.add(if *key==b's'{2}else{5});let len=garray::string_len(suffix);
        let mut number=id as u32;let mut digits=[0u8;10];let mut count=0;
        loop{digits[count]=b'0'+(number%10) as u8;count+=1;number/=10;if number==0{break;}}
        let result=crate::allocation::xmalloc(len+count+7).cast::<u8>();ptr::copy_nonoverlapping(b"<SNR>".as_ptr(),result,5);let mut pos=5;
        while count>0{count-=1;*result.add(pos)=digits[count];pos+=1;}*result.add(pos)=b'_';pos+=1;ptr::copy_nonoverlapping(suffix,result.add(pos),len+1);result
    }
});

function!(get_lambda_tv,reovim_user_get_lambda_tv,(h,cursor:*mut *mut u8,result:*mut Value,context:*mut EvalArg)->i32,{
    unsafe {
        let evaluate=!context.is_null() && (*context).flags&1!=0;let mut args:GArray=core::mem::zeroed();
        let previous=*h.local_usage();let mut used=false;let mut retained=ptr::null_mut();
        let mut probe=body_white((*cursor).add(1));
        if get_function_args(h,&mut probe,b'-',ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),true)==0 || *probe!=b'>'{return 2;}
        *cursor=body_white((*cursor).add(1));let mut varargs=0;let mut success=0;
        'parse: {
            if get_function_args(h,cursor,b'-',if evaluate{&mut args}else{ptr::null_mut()},&mut varargs,ptr::null_mut(),false)==0 || **cursor!=b'>'{break 'parse;}
            if evaluate{*h.local_usage()=&mut used;}
            *cursor=body_white((*cursor).add(1));let start=*cursor;
            if reovim_skip_expr(h.evaluator(),cursor,context)==0{break 'parse;}
            let end=*cursor;
            if !context.is_null(){retained=(*context).tofree;(*context).tofree=ptr::null_mut();}
            *cursor=body_white(*cursor);
            if **cursor!=b'}'{(crate::value::typval_retired::reovim_value_string_error)(c"E451: Expected }: %s".as_ptr().cast(),*cursor);break 'parse;}
            *cursor=(*cursor).add(1);
            if evaluate{
                let key=get_lambda_name(h);let fp=alloc_ufunc(h,key.data,key.len);
                let partial=crate::allocation::xcalloc(1,size_of::<Partial>()).cast::<Partial>();
                let mut lines:GArray=core::mem::zeroed();garray::reovim_ga_init((*h.values()).array(),&mut lines,size_of::<*mut u8>() as i32,1);garray::reovim_ga_grow((*h.values()).array(),&mut lines,1);
                let len=end.offset_from(start) as usize;let line=crate::allocation::xmalloc(len+8).cast::<u8>();
                *lines.data.cast::<*mut u8>()=line;lines.len+=1;ptr::copy_nonoverlapping(b"return ".as_ptr(),line,7);ptr::copy_nonoverlapping(start,line.add(7),len);*line.add(7+len)=0;
                let mut flags=if core::slice::from_raw_parts(line.add(7),garray::string_len(line.add(7))).windows(2).any(|v|v==b"a:"){0}else{0x200};
                (*fp).refs=1;crate::hashtab::reovim_hash_add(h.table(),name(fp),h.hash());ptr::copy_nonoverlapping(&args,ptr::addr_of_mut!((*fp).args),1);
                garray::reovim_ga_init((*h.values()).array(),ptr::addr_of_mut!((*fp).defaults),size_of::<*mut u8>() as i32,1);ptr::copy_nonoverlapping(&lines,ptr::addr_of_mut!((*fp).lines),1);
                if !(*h.current()).is_null() && used{flags|=8;register_closure(h,fp);}else{(*fp).scoped=ptr::null_mut();}
                if retired::prof_def_func(){crate::profile::reovim_profile_function_init(fp.cast(), lifecycle::profile_host());}
                if *(*h.evaluator()).sandbox()!=0{flags|=0x40;}
                (*fp).varargs=1;(*fp).flags=flags;(*fp).calls=0;ptr::copy_nonoverlapping(h.script_context(),ptr::addr_of_mut!((*fp).script),1);
                (*fp).script.line+=*retired::reovim_userfunc_source_line()-lines.len;
                (*partial).func=fp.cast();(*partial).refs=1;(*result).data.pointer=partial.cast();(*result).kind=PARTIAL;
            }
            success=1;
        }
        if success==0{garray::reovim_ga_clear_strings((*h.values()).array(),&mut args);crate::allocation::xfree(ptr::null_mut());}
        if success!=0{*h.local_usage()=previous;}
        if !context.is_null() && (*context).tofree.is_null(){(*context).tofree=retained;}else{crate::allocation::xfree(retained.cast());}
        if success==0{*h.local_usage()=previous;}
        success
    }
});

function!(save_function_name,reovim_user_save_function_name,(h,cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict)->*mut u8,{
    unsafe{
        let mut p=*cursor;let saved;
        if prefix(p,b"<lambda>"){
            p=p.add(8);crate::value::expression::text::reovim_getdigits(h.text(),&mut p,false,0);
            saved=duplicate(h,*cursor,p.offset_from(*cursor) as usize);if !dict.is_null(){ptr::write_bytes(dict,0,1);}
        }else{saved=trans_function_name(h,&mut p,skip,flags,dict,ptr::null_mut());}
        *cursor=p;saved
    }
});
function!(list_functions_matching_pat,reovim_user_list_functions_matching_pat,(h,command:*mut ExCommand)->*mut u8,{
    unsafe {
        let mut cursor=crate::regex::boundaries::reovim_regex_skip((*command).arg.add(1), i32::from(b'/'), 1, lifecycle::regex_boundary_host());
        if (*command).skip==0 {
            let saved=*cursor;*cursor=0;let program=crate::regex::reovim_vim_regcomp((*command).arg.add(1), 1, lifecycle::regex_host()).cast::<core::ffi::c_void>();*cursor=saved;
            if !program.is_null(){
                let mut regexp=core::mem::MaybeUninit::<RegMatch>::uninit();
                ptr::write(ptr::addr_of_mut!((*regexp.as_mut_ptr()).program),program);
                ptr::write(ptr::addr_of_mut!((*regexp.as_mut_ptr()).ignorecase),*(*h.evaluator()).ignorecase()!=0);
                list_functions(h,regexp.as_mut_ptr());crate::regex::boundaries::reovim_regex_free_program(program.cast(), lifecycle::regex_boundary_host());
            }
        }
        if *cursor==b'/'{cursor=cursor.add(1);}cursor
    }
});
function!(add_nr_var,reovim_user_add_nr_var,(h,dict:*mut Dict,item:*mut DictItem,key:*mut u8,number:i64)->(),{
    unsafe {
        let target=ptr::addr_of_mut!((*item).key).cast::<u8>();ptr::copy(key,target,garray::string_len(key)+1);(*item).flags=5;
        crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*dict).table),target,h.hash());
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
    nesting: *mut i32,
    redraw_disabled: *mut i32,
    try_level: *const i32,
    no_wait: *mut i32,
}
unsafe fn verbose_value(h: &UserFunctionHost, value: *mut Value, returning: bool) {
    unsafe {
        let e = &*h.evaluator();
        *e.emsg_off() += 1;
        let owned = parser::reovim_encode_tv2string(h.evaluator(), value, ptr::null_mut());
        *e.emsg_off() -= 1;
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
                crate::message::reovim_msg_puts(display, lifecycle::message_host());
            }
            crate::allocation::xfree(owned.cast());
        }
    }
}
unsafe fn argument_slot(
    h: &UserFunctionHost,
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
            let item = crate::value::reovim_tv_dict_item_alloc_len(h.values(), key, len);
            (*item).flags |= 5;
            item
        }
    }
}
function!(call_user_func,reovim_user_call_user_func,(h,fp:*mut Function,count:i32,args:*mut Value,result:*mut Value,firstline:i32,lastline:i32,selfdict:*mut Dict)->(),{
    unsafe {
        let r=&*h.runtime();let e=&*h.evaluator();let v=&*h.values();
        if i64::from(*r.depth)>=*r.max_depth{(crate::value::typval_retired::reovim_value_message)(c"E132: Function call depth is higher than 'maxfuncdepth'".as_ptr().cast());(*result).kind=NUMBER;(*result).data.number= -1;return;}
        *r.depth+=1;crate::search::patterns::retired::entry_save_search_patterns();let mut redo=core::mem::MaybeUninit::<SavedRedo>::uninit();let saved_redo=!retired::ins_compl_active();
        if saved_redo{retired::saveRedobuff(redo.as_mut_ptr());}
        (*fp).calls+=1;crate::input::os::reovim_line_breakcheck(lifecycle::os_input_host());let fc=create_funccal(h,fp,result);
        (*fc).level= *r.nesting;(*fc).breakpoint=retired::reovim_userfunc_find_breakpoint(name(fp),0);(*fc).debug_tick= *h.debug_tick();
        garray::reovim_ga_init(v.array(),ptr::addr_of_mut!((*fc).functions),size_of::<*mut Function>() as i32,1);
        let lambda=prefix(name(fp),b"<lambda>");let mut fixed=0;
        reovim_init_var_dict(h.evaluator(),ptr::addr_of_mut!((*fc).locals),ptr::addr_of_mut!((*fc).local_scope).cast(),2);
        if !selfdict.is_null(){
            let item=argument_slot(h,fc,&mut fixed,c"self".as_ptr().cast(),4);
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast(),h.hash());
            (*item).value.kind=DICT;(*item).value.lock=0;(*item).value.data.dict=selfdict;(*selfdict).refs+=1;
        }
        reovim_init_var_dict(h.evaluator(),ptr::addr_of_mut!((*fc).args),ptr::addr_of_mut!((*fc).arg_scope).cast(),1);
        if (*fp).flags&0x200==0{
            let item=ptr::addr_of_mut!((*fc).fixed).cast::<FixedItem<21>>().add(fixed).cast::<DictItem>();fixed+=1;
            add_nr_var(h,ptr::addr_of_mut!((*fc).args),item,c"0".as_ptr().cast_mut().cast(),i64::from((count-(*fp).args.len).max(0)));
        }
        (*fc).args.lock=2;
        if (*fp).flags&0x200==0{
            let item=argument_slot(h,fc,&mut fixed,c"000".as_ptr().cast(),3);
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast(),h.hash());
            (*item).value.kind=LIST;(*item).value.lock=2;(*item).value.data.list=ptr::addr_of_mut!((*fc).varargs);
        }
        crate::value::reovim_tv_list_init_static(h.values(),ptr::addr_of_mut!((*fc).varargs));(*fc).varargs.lock=2;
        if (*fp).flags&0x200==0{
            for (key,value) in [(c"firstline",firstline),(c"lastline",lastline)]{
                let item=ptr::addr_of_mut!((*fc).fixed).cast::<FixedItem<21>>().add(fixed).cast::<DictItem>();fixed+=1;
                add_nr_var(h,ptr::addr_of_mut!((*fc).args),item,key.as_ptr().cast_mut().cast(),i64::from(value));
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
                    if reovim_eval1(h.evaluator(),&mut expression,default.as_mut_ptr(),&mut context)==0{failed_default=true;break;}
                }
                len=garray::string_len(key);
            }else{
                if (*fp).flags&0x200!=0{break;}local=false;
                let mut n=(argument+1) as u32;let mut digits=[0u8;10];let mut length=0;
                loop{digits[length]=b'0'+(n%10) as u8;length+=1;n/=10;if n==0{break;}}
                len=length;for j in 0..length{number[j]=digits[length-1-j];}number[length]=0;key=number.as_mut_ptr();
            }
            let item=argument_slot(h,fc,&mut fixed,key,len);let tv=ptr::addr_of_mut!((*item).value);
            ptr::copy_nonoverlapping(if is_default{default.as_ptr()}else{args.add(index as usize)},tv,1);(*tv).lock=2;
            if is_default{defaults[defaults_len]=tv;defaults_len+=1;}
            if local{crate::value::reovim_tv_copy(h.values(),tv,tv);crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast(),h.hash());}
            else{crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast(),h.hash());}
            if (0..20).contains(&argument){
                let item=ptr::addr_of_mut!((*fc).arg_items).cast::<ListItem>().add(argument as usize);
                ptr::copy_nonoverlapping(args.add(index as usize),ptr::addr_of_mut!((*item).value),1);(*item).value.lock=2;
                crate::value::reovim_tv_list_append(h.values(),ptr::addr_of_mut!((*fc).varargs),item);
            }
            index+=1;
        }
        *r.redraw_disabled+=1;let sandbox=(*fp).flags&0x40!=0;if sandbox{*e.sandbox().cast_mut()+=1;}
        retired::estack_push_ufunc(fp.cast(),1);let stack_length=retired::reovim_userfunc_stack_length();
        if *h.verbose()>=12{
            *r.no_wait+=1;retired::verbose_enter_scroll();retired::reovim_userfunc_print_message(0,ptr::null(),0);
            if *h.verbose()>=14{crate::message::reovim_msg_puts(c"(".as_ptr().cast(), lifecycle::message_host());for i in 0..count{if i>0{crate::message::reovim_msg_puts(c", ".as_ptr().cast(), lifecycle::message_host());}let value=args.add(i as usize);if (*value).kind==NUMBER{crate::message::reovim_msg_outnum((*value).data.number as i32, lifecycle::message_host());}else{verbose_value(h,value,false);}}crate::message::reovim_msg_puts(c")".as_ptr().cast(), lifecycle::message_host());}
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast(), lifecycle::message_host());retired::verbose_leave_scroll();*r.no_wait-=1;
        }
        let profiling=*h.profiling()==1;let start_profile=profiling && (*fp).profiling==0 && retired::reovim_userfunc_profile_match(name(fp));
        if start_profile{crate::profile::reovim_profile_function_init(fp.cast(), lifecycle::profile_host());}
        let profile_call=profiling && ((*fp).profiling!=0 || (!(*fc).caller.is_null() && (*(*(*fc).caller).function).profiling!=0));
        let mut call_start=0;if profile_call{(*fp).time_count+=1;call_start=retired::profile_start();(*fp).time_children=0;}
        let mut wait_start=core::mem::MaybeUninit::<u64>::uninit();if profiling{retired::script_prof_save(wait_start.as_mut_ptr());}
        let context=ptr::read(h.script_context());ptr::copy_nonoverlapping(ptr::addr_of!((*fp).script),h.script_context().cast_mut(),1);
        let saved_error=*h.did_emsg();*h.did_emsg().cast_mut()=0;
        if failed_default && ((*fp).flags&1!=0 || *r.try_level>0){*h.did_emsg().cast_mut()=1;}
        else if lambda{let mut expression=(*(*fp).lines.data.cast::<*mut u8>()).add(7);*r.nesting+=1;let mut eval=EvalArg::parsing();eval.flags=1;reovim_eval1(h.evaluator(),&mut expression,result,&mut eval);*r.nesting-=1;}
        else if !vm::try_run(h,fc,fp,args){retired::reovim_userfunc_run_lines(fc);}
        handle_defer_one(h,*h.current());*r.redraw_disabled-=1;
        if (*h.did_emsg()!=0 && (*fp).flags&1!=0) || (*result).kind==UNKNOWN{crate::value::typval_retired::entry_tv_clear(result);(*result).kind=NUMBER;(*result).data.number= -1;}
        if profile_call{
            let elapsed=retired::profile_sub_wait(wait_start.assume_init(),retired::profile_end(call_start));(*fp).time_total=(*fp).time_total.wrapping_add(elapsed);
            if elapsed>(*fp).time_children{(*fp).time_self=(*fp).time_self.wrapping_add(elapsed).wrapping_sub((*fp).time_children);}
            if !(*fc).caller.is_null(){let caller=(*(*fc).caller).function;if (*caller).profiling!=0{(*caller).time_children=(*caller).time_children.wrapping_add(elapsed);(*caller).line_children=(*caller).line_children.wrapping_add(elapsed);}}
            if start_profile{(*fp).profiling=0;}
        }
        if *h.verbose()>=12{
            *r.no_wait+=1;retired::verbose_enter_scroll();
            if crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){retired::reovim_userfunc_print_message(1,ptr::null(),0);}else if (*(*fc).result).kind==NUMBER{retired::reovim_userfunc_print_message(2,ptr::null(),(*(*fc).result).data.number);}else{verbose_value(h,(*fc).result,true);}
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast(), lifecycle::message_host());retired::verbose_leave_scroll();*r.no_wait-=1;
        }
        retired::reovim_userfunc_stack_check(stack_length);retired::estack_pop();ptr::write(h.script_context().cast_mut(),context);
        if profiling{retired::script_prof_restore(wait_start.as_mut_ptr());}
if sandbox{*e.sandbox().cast_mut()-=1;}
        if *h.verbose()>=12 && !retired::reovim_userfunc_source_name().is_null(){*r.no_wait+=1;retired::verbose_enter_scroll();retired::reovim_userfunc_print_message(4,ptr::null(),0);crate::message::reovim_msg_puts(c"\n".as_ptr().cast(), lifecycle::message_host());retired::verbose_leave_scroll();*r.no_wait-=1;}
        *h.did_emsg().cast_mut()|=saved_error;*r.depth-=1;for value in &defaults[..defaults_len]{crate::value::typval_retired::entry_tv_clear(*value);}cleanup_function_call(h,fc);
        (*fp).calls-=1;if (*fp).calls<=0 && (*fp).refs<=0{func_clear_free(h,fp,false);}
        if saved_redo{retired::restoreRedobuff(redo.as_mut_ptr());}crate::search::patterns::retired::entry_restore_search_patterns();
    }
});

#[repr(C)]
pub struct DefinitionHost(pub u8);
unsafe fn find_byte(mut p: *mut u8, byte: u8) -> *mut u8 {
    unsafe {
        loop {
            if *p == byte {
                return p;
            }
            if *p == 0 {
                return ptr::null_mut();
            }
            p = p.add(1);
        }
    }
}
function!(ex_function,reovim_user_ex_function,(h,command:*mut ExCommand)->(),{
    unsafe {
        let e=&*h.evaluator();let v=&*h.values();let d=&*h.definition();
        if e.ends_command(i32::from(*(*command).arg)){if (*command).skip==0{list_functions(h,ptr::null_mut());}(*command).next=e.next_command((*command).arg);return;}
        if *(*command).arg==b'/'{let cursor=list_functions_matching_pat(h,command);(*command).next=e.next_command(cursor);return;}
        let mut cursor=(*command).arg;let mut dictionary=core::mem::MaybeUninit::<FunctionDict>::uninit();let dp=dictionary.as_mut_ptr();
        let mut key=save_function_name(h,&mut cursor,(*command).skip!=0,4,dp);let paren=!find_byte(cursor,b'(').is_null();
        if key.is_null() && ((*dp).dict.is_null() || !paren) && (*command).skip==0 {
            if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting(){if !(*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),(*dp).new_key);}crate::allocation::xfree((*dp).new_key.cast());return;}
            (*command).skip=1;
        }
        let saved_error=*h.did_emsg();*h.did_emsg().cast_mut()=0;
        let mut fp=ptr::null_mut();let mut free_fp=false;let mut overwrite=false;let mut show=false;let mut line_free=ptr::null_mut();
        let mut args:GArray=core::mem::zeroed();let mut defaults:GArray=core::mem::zeroed();let mut lines:GArray=core::mem::zeroed();
        let mut cleanup=0;
        'define: {
            if !paren{list_one_function(h,command,key,cursor);break 'define;}
            cursor=body_white(cursor);
            if *cursor!=b'('{
                if (*command).skip==0{(crate::value::typval_retired::reovim_value_string_error)(c"E124: Missing '(': %s".as_ptr().cast(),(*command).arg);break 'define;}
                let found=find_byte(cursor,b'(');if !found.is_null(){cursor=found;}
            }
            cursor=body_white(cursor.add(1));garray::reovim_ga_init(v.array(),&mut args,size_of::<*mut u8>() as i32,3);garray::reovim_ga_init(v.array(),&mut lines,size_of::<*mut u8>() as i32,3);
            if (*command).skip==0{
                let arg=if !key.is_null(){key}else{(*dp).new_key};
                if !arg.is_null() && ((*dp).item.is_null() || !matches!((*(*dp).item).value.kind,FUNC|PARTIAL))
                    && arg!=(*dp).new_key{
                        let mut base=arg;if *arg==128{let found=find_byte(arg,b'_');base=if found.is_null(){arg.add(3)}else{found.add(1)};}
                        let mut index=0;
                        while *base.add(index)!=0 && if index==0{crate::value::expression::reovim_eval_isnamec1(e.expression(),i32::from(*base.add(index) as i8))}else{crate::value::expression::reovim_eval_isnamec(e.expression(),i32::from(*base.add(index) as i8))}{index+=1;}
                        if *base.add(index)!=0{emsg_funcname(h,e.invarg(),arg);break 'define;}
                    }
                if !(*dp).dict.is_null() && (*(*dp).dict).scope==2{(crate::value::typval_retired::reovim_value_message)(c"E862: Cannot use g: here".as_ptr().cast());break 'define;}
            }
            let mut varargs=0;
            if get_function_args(h,&mut cursor,b')',&mut args,&mut varargs,&mut defaults,(*command).skip!=0)==0{cleanup=2;break 'define;}
            if *h.key_typed() && retired::reovim_userfunc_command_ui(){show=true;retired::ui_ext_cmdline_block_append(0,(*command).command);}
            let mut flags=0;
            loop{
                cursor=body_white(cursor);
                if prefix(cursor,b"range"){flags|=2;cursor=cursor.add(5);}
                else if prefix(cursor,b"dict"){flags|=4;cursor=cursor.add(4);}
                else if prefix(cursor,b"abort"){flags|=1;cursor=cursor.add(5);}
                else if prefix(cursor,b"closure"){
                    flags|=8;cursor=cursor.add(7);
                    if (*h.current()).is_null(){emsg_funcname(h,c"E932: Closure function should not be at top level: %s".as_ptr().cast(),if key.is_null(){c"".as_ptr().cast()}else{key});cleanup=1;break 'define;}
                }else{break;}
            }
            let input=if *cursor==b'\n'{cursor.add(1)}else{ptr::null_mut()};
            if input.is_null() && !matches!(*cursor,0|b'"') && (*command).skip==0 && *h.did_emsg()==0{(crate::value::typval_retired::reovim_value_string_error)(e.trailing_arg(),cursor);}
            if *h.key_typed(){
                if (*command).skip==0 && (*command).force==0{
                    if !(*dp).dict.is_null() && (*dp).new_key.is_null(){(crate::value::typval_retired::reovim_value_message)(c"E717: Dictionary entry already exists".as_ptr().cast());}
                    else if !key.is_null() && !find_func(h,key).is_null(){emsg_funcname(h,c"E122: Function %s already exists, add ! to replace it".as_ptr().cast(),key);}
                }
                if (*command).skip==0 && *h.did_emsg()!=0{cleanup=1;break 'define;}
                if !retired::reovim_userfunc_command_ui(){crate::message::reovim_msg_putchar(i32::from(b'\n'), lifecycle::message_host());}*d.command_row()= *d.message_row();
            }
            let top=*retired::reovim_userfunc_source_line();
            if get_function_body(h,command,&mut lines,input,&mut line_free,show)==0 || (*command).skip!=0{cleanup=1;break 'define;}
            let mut name_len=0;
            if (*dp).dict.is_null(){
                let mut table=ptr::null_mut();let value=reovim_find_var(h.evaluator(),key,garray::string_len(key),&mut table,0);
                if !value.is_null() && (*value).value.kind==FUNC{emsg_funcname(h,c"E707: Function name conflicts with variable: %s".as_ptr().cast(),key);cleanup=1;break 'define;}
                fp=find_func(h,key);
                if !fp.is_null(){
                    if (*command).force==0 && ((*fp).script.id!=(*h.script_context()).id || (*fp).script.sequence==(*h.script_context()).sequence){emsg_funcname(h,c"E122: Function %s already exists, add ! to replace it".as_ptr().cast(),key);cleanup=3;break 'define;}
                    if (*fp).calls>0{emsg_funcname(h,c"E127: Cannot redefine function %s: It is in use".as_ptr().cast(),key);cleanup=3;break 'define;}
                    if (*fp).refs>1{(*fp).refs-=1;(*fp).flags|=0x20;fp=ptr::null_mut();overwrite=true;}
                    else{
                        let expanded=(*fp).expanded_name;crate::allocation::xfree(key.cast());key=ptr::null_mut();(*fp).expanded_name=ptr::null_mut();func_clear_items(h,fp);(*fp).expanded_name=expanded;(*fp).profiling=0;(*fp).profile_initialized=0;
                    }
                }
            }else{
                if (*dp).new_key.is_null() && (*command).force==0{(crate::value::typval_retired::reovim_value_message)(c"E717: Dictionary entry already exists".as_ptr().cast());cleanup=1;break 'define;}
                let lock=if (*dp).item.is_null(){(*(*dp).dict).lock}else{(*(*dp).item).value.lock};
                if (crate::value::typval_retired::reovim_value_lock)(lock,(*command).arg,crate::value::TV_CSTRING){cleanup=1;break 'define;}
                crate::allocation::xfree(key.cast());*d.number()=(*d.number()).wrapping_add(1);
                let value=i64::from(*d.number());let mut magnitude=value.unsigned_abs();let mut digits=[0u8;10];let mut n=0;
                loop{digits[n]=b'0'+(magnitude%10) as u8;n+=1;magnitude/=10;if magnitude==0{break;}}
                let mut buffer=[0u8;65];let mut index=0;if value<0{buffer[index]=b'-';index+=1;}
                while n>0{n-=1;buffer[index]=digits[n];index+=1;}name_len=index;key=duplicate(h,buffer.as_ptr(),name_len);
            }
            if fp.is_null(){
                if (*dp).dict.is_null() && !find_byte(key,b'#').is_null(){
                    let source=retired::reovim_userfunc_source_name();let mut matches=false;
                    if !source.is_null(){
                        let script=crate::runtime::reovim_autoload_name(key,garray::string_len(key));let suffix=find_byte(script,b'/');let suffix_len=garray::string_len(suffix);let source_len=garray::string_len(source);
                        if source_len>suffix_len && crate::paths::retired::entry_path_fnamecmp(suffix,source.add(source_len-suffix_len))==0{matches=true;}crate::allocation::xfree(script.cast());
                    }
                    if !matches{(crate::value::typval_retired::reovim_value_string_error)(c"E746: Function name does not match script file name: %s".as_ptr().cast(),key);cleanup=1;break 'define;}
                }
                if name_len==0{name_len=garray::string_len(key);}fp=alloc_ufunc(h,key,name_len);
                if !(*dp).dict.is_null(){
                    if (*dp).item.is_null(){
                        (*dp).item=crate::value::reovim_tv_dict_item_alloc_len(h.values(),(*dp).new_key,garray::string_len((*dp).new_key));
                        if crate::value::reovim_tv_dict_add(h.values(),(*dp).dict,(*dp).item)==0{crate::allocation::xfree((*dp).item.cast());crate::allocation::xfree(fp.cast());fp=ptr::null_mut();cleanup=1;break 'define;}
                    }else{crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*(*dp).item).value));}
                    (*(*dp).item).value.kind=FUNC;(*(*dp).item).value.data.string=duplicate(h,key,name_len);flags|=4;
                }
                if overwrite{let item=find_item(h,key);(*item).key=name(fp);}
                else if crate::hashtab::reovim_hash_add(h.table(),name(fp),h.hash())==0{free_fp=true;cleanup=1;break 'define;}
                (*fp).refs=1;
            }
            ptr::copy_nonoverlapping(&args,ptr::addr_of_mut!((*fp).args),1);ptr::copy_nonoverlapping(&defaults,ptr::addr_of_mut!((*fp).defaults),1);ptr::copy_nonoverlapping(&lines,ptr::addr_of_mut!((*fp).lines),1);
            if flags&8!=0{register_closure(h,fp);}else{(*fp).scoped=ptr::null_mut();}
            if retired::prof_def_func(){crate::profile::reovim_profile_function_init(fp.cast(), lifecycle::profile_host());}
            (*fp).varargs=varargs;if *e.sandbox()!=0{flags|=0x40;}(*fp).flags=flags;(*fp).calls=0;
            ptr::copy_nonoverlapping(h.script_context(),ptr::addr_of_mut!((*fp).script),1);(*fp).script.line+=top;retired::reovim_userfunc_lua_context(ptr::addr_of_mut!((*fp).script));
        }
        if cleanup!=0{
            if cleanup==1 && !fp.is_null(){garray::reovim_ga_init(v.array(),ptr::addr_of_mut!((*fp).args),size_of::<*mut u8>() as i32,1);garray::reovim_ga_init(v.array(),ptr::addr_of_mut!((*fp).defaults),size_of::<*mut u8>() as i32,1);}
            if cleanup<=2{if !fp.is_null(){crate::allocation::xfree((*fp).expanded_name.cast());(*fp).expanded_name=ptr::null_mut();}
if free_fp{crate::allocation::xfree(fp.cast());}}
            for array in [&mut args,&mut defaults,&mut lines]{garray::reovim_ga_clear_strings(v.array(),array);}
        }
        crate::allocation::xfree(line_free.cast());crate::allocation::xfree((*dp).new_key.cast());crate::allocation::xfree(key.cast());*h.did_emsg().cast_mut()|=saved_error;if show{crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_leave();}
    }
});

#[repr(C)]
pub struct CompletionCursor {
    done: usize,
    changed: i32,
    item: *mut HashItem,
}
function!(get_user_func_name,reovim_user_get_user_func_name,(h,context:*mut core::ffi::c_void,index:i32)->*mut u8,{
    unsafe {
        let cursor=h.completion();
        if index==0{(*cursor).done=0;(*cursor).item=(*h.table()).array;(*cursor).changed=(*h.table()).changed;}
        if (*cursor).changed!=(*h.table()).changed || (*cursor).done>=(*h.table()).used{return ptr::null_mut();}
        if (*cursor).done>0{(*cursor).item=(*cursor).item.add(1);}(*cursor).done+=1;
        while (*(*cursor).item).key.is_null() || (*(*cursor).item).key==(*h.hash()).removed(){(*cursor).item=(*cursor).item.add(1);}
        let fp=(*(*cursor).item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
        if (*fp).flags&4!=0 || prefix(name(fp),b"<lambda>"){return c"".as_ptr().cast_mut().cast();}
        if (*fp).name_len+4>=crate::value::expression::evaluator::userfunc::retired::IOSIZE{return name(fp);}
        let mut len=cat_func_name(h,h.io_buffer(),crate::value::expression::evaluator::userfunc::retired::IOSIZE,fp) as usize;
        if retired::reovim_userfunc_completion_context(context)!=crate::value::expression::evaluator::userfunc::retired::EXPAND_USER_FUNC {
            *h.io_buffer().add(len)=b'(';*h.io_buffer().add(len+1)=0;
            if (*fp).varargs==0 && (*fp).args.len==0{len+=1;*h.io_buffer().add(len)=b')';*h.io_buffer().add(len+1)=0;}
        }
        h.io_buffer()
    }
});
function!(list_func_vars,reovim_user_list_func_vars,(h,first:*mut i32)->(),{
    unsafe {if !(*h.current()).is_null() && (**h.current()).locals.refs>0{vars::reovim_vars_list_table(ptr::addr_of_mut!((**h.current()).locals.table), c"l:".as_ptr().cast(), 0, first, lifecycle::var_runtime_host());}}
});
function!(eval_fname_sid,reovim_user_eval_fname_sid,(h,key:*const u8)->bool,{
    unsafe {script_sid(key)}
});

pub(crate) mod direct {
    use super::{
        HashTable, SavedCall, reovim_user_func_tbl_get, reovim_user_restore_funccal,
        reovim_user_save_funccal,
    };

    pub(crate) unsafe fn func_tbl_get() -> *mut HashTable {
        unsafe { reovim_user_func_tbl_get(crate::host_tables::user_function()) }
    }

    pub(crate) unsafe fn restore_funccal() {
        unsafe { reovim_user_restore_funccal(crate::host_tables::user_function()) }
    }

    pub(crate) unsafe fn save_funccal(entry: *mut SavedCall) {
        unsafe { reovim_user_save_funccal(crate::host_tables::user_function(), entry) }
    }
}
