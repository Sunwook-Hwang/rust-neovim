//! Variable assignment preserves diagnostic order and watcher ownership.
use super::*;
use core::mem::offset_of;
#[repr(C)]
pub struct VimItem {
    value: Value,
    flags: u8,
    key: [u8; 17],
}
#[repr(C)]
pub struct VimVar {
    name: *mut u8,
    pub(super) item: VimItem,
    flags: i8,
}
#[repr(C)]
pub struct InitSeed {
    index: i32,
    kind: i32,
    value: i64,
}
#[repr(C)]
pub struct ScopeItem {
    value: Value,
    flags: u8,
    key: u8,
}
#[repr(C)]
pub struct ScriptVars {
    pub(super) item: ScopeItem,
    pub(super) dict: Dict,
}
#[repr(C)]
pub struct VarCompletion {
    done: [usize; 5],
    item: *mut HashItem,
}
#[repr(C)]
pub struct VarRuntimeHost(pub u8);
unsafe fn slot(h: &VarRuntimeHost, index: i32) -> *mut Value {
    unsafe { ptr::addr_of_mut!((*h.vimvars().add(index as usize)).item.value) }
}
#[path = "vars_retired.rs"]
pub(crate) mod retired;

macro_rules! variable{($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
 #[allow(unused_variables)]
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const VarRuntimeHost)->$ret{unsafe{let $h=&*host;$body}}
};}
macro_rules! variable_abi{($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const VarRuntimeHost)->$ret{unsafe{let $h=&*host;$body}}
};}
unsafe fn set_var_const(
    h: &VarRuntimeHost,
    name: *const u8,
    length: usize,
    input: *mut Value,
    copy: bool,
    is_const: bool,
) {
    unsafe {
        let frame = EvaluatorFrame {
            host: &*h.evaluator(),
            expression: ExpressionFrame {
                host: &*(*h.evaluator()).expression(),
                variables: [
                    std::cell::Cell::new(ptr::null_mut()),
                    std::cell::Cell::new(ptr::null_mut()),
                ],
            },
        };
        let e = &frame;
        let v = e.values();
        let mut key = ptr::null();
        let mut dict = ptr::null_mut();
        let table = find_var_ht_dict(e, name, length, &mut key, &mut dict);
        if table.is_null() || *key == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(e.illvar(), name);
            return;
        }
        let watched = if dict.is_null() {
            false
        } else {
            let head = ptr::addr_of_mut!((*dict).watchers);
            (*head).next != head
        };
        let key_length = length - key.offset_from(name) as usize;
        let mut item = find_var_in_ht(e, table, 0, key, key_length, 1);
        if item.is_null() {
            item = userfunc::reovim_user_find_var_in_scoped_ht(h.user(), name, length, 1);
        }
        if matches!((*input).kind, FUNC | PARTIAL) && var_wrong_func_name(e, name, item.is_null()) {
            return;
        }
        let mut old = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        if !item.is_null() {
            if is_const {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E995: Cannot modify existing variable".as_ptr().cast(),
                );
                return;
            }
            if var_check_ro(e, i32::from((*item).flags), name, length)
                || (crate::value::typval_retired::reovim_value_lock)(
                    (*item).value.lock,
                    name,
                    length,
                )
                || var_check_lock(e, i32::from((*item).flags), name, length)
            {
                return;
            }
            let mut type_error = false;
            if table == ptr::addr_of_mut!((*e.vim_dict()).table)
                && !before_set_vvar(e, key, item, input, copy, watched, &mut type_error)
            {
                if type_error {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E963: Setting v:%s to value with wrong type"
                            .as_ptr()
                            .cast(),
                        key,
                    );
                }
                return;
            }
            if watched {
                reovim_tv_copy(v, ptr::addr_of!((*item).value), &mut old);
            }
            crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));
        } else {
            if table == ptr::addr_of_mut!((*e.vim_dict()).table)
                || table == userfunc::reovim_user_get_funccal_args_ht(h.user())
            {
                (crate::value::typval_retired::reovim_value_string_error)(e.illvar(), name);
                return;
            }
            if !valid_varname(e, key) {
                return;
            }
            item = crate::allocation::xmalloc(offset_of!(DictItem, key) + key_length + 1).cast();
            let destination = ptr::addr_of_mut!((*item).key).cast::<u8>();
            ptr::copy_nonoverlapping(key, destination, key_length + 1);
            if crate::hashtab::reovim_hash_add(table, destination, h.hash()) == 0 {
                crate::allocation::xfree(item.cast());
                return;
            }
            (*item).flags = 16 | if is_const { 8 } else { 0 };
        }
        if copy || matches!((*input).kind, NUMBER | FLOAT) {
            reovim_tv_copy(v, input, ptr::addr_of_mut!((*item).value));
        } else {
            (*item).value = *input;
            (*item).value.lock = 0;
            ptr::write_bytes(input, 0, 1);
        }
        if watched {
            crate::value::expression::reovim_tv_dict_watcher_notify(
                (*h.evaluator()).expression(),
                dict,
                ptr::addr_of!((*item).key).cast(),
                ptr::addr_of_mut!((*item).value),
                &mut old,
            );
            crate::value::typval_retired::entry_tv_clear(&mut old);
        }
        if is_const {
            crate::value::typval_retired::entry_tv_item_lock(
                ptr::addr_of_mut!((*item).value),
                100,
                true,
                true,
            );
        }
    }
}
variable!(reovim_vars_set_const,(h,name:*const u8,length:usize,input:*mut Value,copy:bool,is_const:bool)->(),{
    set_var_const(h, name, length, input, copy, is_const)
});
variable!(reovim_vars_set,(h,name:*const u8,length:usize,input:*mut Value,copy:bool)->(),{
    set_var_const(h, name, length, input, copy, false)
});
variable!(reovim_vars_internal_string,(h,name:*const u8,text:*mut u8)->(),{
    let mut input = Value {
        kind: STRING,
        lock: 0,
        data: Payload { string: text },
    };
    set_var_const(h, name, garray::string_len(name), &mut input, true, false)
});

/// Returns `true` when `g:` is locked or watched, or when `g:actual_curbuf` / `g:actual_curwin`
/// carries any lock/read-only flag, so deferred `do_unlet` in statusline evaluation must fall back
/// to immediate per-item unlet for exact C parity.
///
/// # Safety
/// `host` must be a valid initialized [`VarRuntimeHost`] pointer on Neovim's main thread whose
/// evaluator and global dictionary (`g:`) hash table are live and not concurrently mutated.
pub(crate) unsafe fn global_actual_cur_needs_immediate_unlet(host: *const VarRuntimeHost) -> bool {
    // SAFETY: Caller guarantees `host`, its evaluator, and the global `g:` dict/hashtab are valid
    // on the main thread; every non-null, non-tombstone `HashItem.key` in `g:.table` points to the
    // `key` field of a live `DictItem`.
    unsafe {
        let h = &*host;
        let dict = (*h.evaluator()).global_dict();
        if dict.is_null() {
            return true;
        }
        let head = ptr::addr_of_mut!((*dict).watchers);
        if (*dict).lock != 0 || (*head).next != head {
            return true;
        }
        let table = ptr::addr_of_mut!((*dict).table);
        if (*table).array.is_null() {
            return false;
        }
        let removed = (*h.hash()).removed();
        for name in [b"actual_curbuf".as_slice(), b"actual_curwin".as_slice()] {
            let hi = crate::hashtab::reovim_hash_find_len(
                (*table).array,
                (*table).mask,
                name.as_ptr(),
                name.len(),
                removed,
            );
            if !hi.is_null() && !(*hi).key.is_null() && (*hi).key != removed.cast_mut() {
                let item = (*hi).key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
                // Normal allocated dict entries have flags == DI_FLAGS_ALLOC (16).
                if (*item).value.lock != 0 || ((*item).flags & !16) != 0 {
                    return true;
                }
            }
        }
        false
    }
}
variable!(reovim_vars_get_global_dict,(h)->*mut Dict,{
    (*h.evaluator()).global_dict()
});
variable!(reovim_vars_get_global_table,(h)->*mut HashTable,{
    ptr::addr_of_mut!((*(*h.evaluator()).global_dict()).table)
});
variable!(reovim_vars_get_vim_dict,(h)->*mut Dict,{
    (*h.evaluator()).vim_dict()
});
variable!(reovim_vars_get_name,(h,index:i32)->*mut u8,{
    (*h.vimvars().add(index as usize)).name
});
variable!(reovim_vars_get_value,(h,index:i32)->*mut Value,{
    slot(h, index)
});
variable!(reovim_vars_get_number,(h,index:i32)->i64,{
    (*slot(h, index)).data.number
});
variable!(reovim_vars_get_list,(h,index:i32)->*mut List,{
    (*slot(h, index)).data.list
});
variable!(reovim_vars_get_dict,(h,index:i32)->*mut Dict,{
    (*slot(h, index)).data.dict
});
variable!(reovim_vars_get_partial,(h,index:i32)->*mut Partial,{
    (*slot(h, index)).data.pointer.cast()
});
variable!(reovim_vars_set_value,(h,index:i32,input:*mut Value)->(),{
    let output = slot(h, index);
    let v = &crate::value::typval_retired::reovim_value_host;
    crate::value::typval_retired::entry_tv_clear(output);
    reovim_tv_copy(v, input, output);
});
variable!(reovim_vars_set_type,(h,index:i32,kind:i32)->(),{
    (*slot(h, index)).kind = kind
});
variable!(reovim_vars_set_number,(h,index:i32,value:i64)->(),{
    let output = slot(h, index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).data.number = value;
});
variable!(reovim_vars_set_bool,(h,index:i32,value:i32)->(),{
    let output = slot(h, index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).kind = BOOL;
    (*output).data.small = value;
});
variable!(reovim_vars_set_special,(h,index:i32,value:i32)->(),{
    let output = slot(h, index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).kind = SPECIAL;
    (*output).data.small = value;
});
variable!(reovim_vars_set_partial,(h,index:i32,value:*mut Partial)->(),{
    (*slot(h, index)).data.pointer = value.cast();
});
variable!(reovim_vars_set_char,(h,character:i32)->(),{
    let mut buffer = [0u8; 22];
    let length = crate::unicode::reovim_utf_char2bytes(character, buffer.as_mut_ptr());
    buffer[length as usize] = 0;
    reovim_set_vim_var_string(h.evaluator(), 50_i32, buffer.as_ptr(), length as isize);
});
variable!(reovim_vars_reset_options,(h)->(),{
    for index in 0..6_usize {
        reovim_set_vim_var_string(h.evaluator(), *h.reset_indices().add(index), ptr::null(), -1);
    }
});

unsafe fn list_scope_vars(h: &VarRuntimeHost, scope: usize, first: *mut i32) {
    unsafe {
        match scope {
            0 => reovim_vars_list_global(first, h),
            1 => reovim_vars_list_buffer(first, h),
            2 => reovim_vars_list_window(first, h),
            3 => reovim_vars_list_tab(first, h),
            4 => reovim_vars_list_script(first, h),
            5 => userfunc::reovim_user_list_func_vars(h.user(), first),
            _ => reovim_vars_list_vim(first, h),
        }
    }
}

variable!(reovim_vars_get_string,(h,index:i32)->*mut u8,{
    crate::value::control::reovim_value_get_string(lifecycle::value_control_host(), slot(h, index)).cast_mut()
});
variable!(reovim_vars_find_table,(h,name:*const u8,length:usize,key:*mut *const u8)->*mut HashTable,{
    let mut dict = ptr::null_mut();
    reovim_find_var_ht_dict(h.evaluator(), name, length, key, &mut dict)
});
variable!(reovim_vars_get_var_value,(h,name:*const u8)->*mut u8,{
    let item = reovim_find_var(
        h.evaluator(),
        name,
        garray::string_len(name),
        ptr::null_mut(),
        0,
    );
    if item.is_null() {
        ptr::null_mut()
    } else {
        crate::value::control::reovim_value_get_string(
            lifecycle::value_control_host(),
            ptr::addr_of!((*item).value),
        )
        .cast_mut()
    }
});
variable!(reovim_vars_clear,(h,table:*mut HashTable)->(),{
    reovim_vars_clear_ext(h.evaluator(), table, true)
});
variable!(reovim_vars_unref_dict,(h,dict:*mut Dict)->(),{
    (*dict).refs = (*dict).refs.wrapping_sub(i32::MAX / 2 - 1);
    reovim_tv_dict_unref((&raw const crate::value::typval_retired::reovim_value_host), dict);
});
variable!(reovim_vars_delete,(h,table:*mut HashTable,item:*mut HashItem)->(),{
    let value = (*item)
        .key
        .byte_sub(offset_of!(DictItem, key))
        .cast_mut()
        .cast::<DictItem>();
    crate::hashtab::reovim_hash_remove_full(table, item, h.hash());
    let _v = &crate::value::typval_retired::reovim_value_host;
    crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*value).value));
    crate::allocation::xfree(value.cast());
});
variable!(reovim_vars_check,(h,name:*const u8,length:usize)->(),{
    if (*h.locals_used()).is_null() {
        return;
    }
    let mut key = ptr::null();
    let mut dict = ptr::null_mut();
    let table = reovim_find_var_ht_dict(h.evaluator(), name, length, &mut key, &mut dict);
    if (table == userfunc::reovim_user_get_funccal_local_ht(h.user())
        || table == userfunc::reovim_user_get_funccal_args_ht(h.user()))
        && !reovim_find_var(h.evaluator(), name, length, ptr::null_mut(), 1).is_null()
    {
        **h.locals_used() = true;
    }
});
variable!(reovim_vars_spellword,(h,list:*mut List,word:*mut *const u8)->i32,{
    let v = &crate::value::typval_retired::reovim_value_host;
    if list.is_null() || (*list).len != 2 {
        (crate::value::typval_retired::reovim_value_message)(
            c"E5700: Expression from 'spellsuggest' must yield lists with exactly two values"
                .as_ptr()
                .cast(),
        );
        return -1;
    }
    *word = reovim_tv_list_find_str(v, list, 0);
    if (*word).is_null() {
        return -1;
    }
    reovim_tv_list_find_nr(v, list, -1, ptr::null_mut()) as i32
});

unsafe fn number(h: &VarRuntimeHost, index: i32, value: i64) {
    unsafe {
        let output = slot(h, index);
        let _v = &crate::value::typval_retired::reovim_value_host;
        crate::value::typval_retired::entry_tv_clear(output);
        (*output).data.number = value;
    }
}
variable!(reovim_vars_init,(h)->(),{
    let e = &*h.evaluator();
    let v = &crate::value::typval_retired::reovim_value_host;
    reovim_init_var_dict(h.evaluator(), e.global_dict(), h.global_scope(), 2);
    reovim_init_var_dict(h.evaluator(), e.vim_dict(), h.vim_scope(), 1);
    (*e.vim_dict()).lock = 2;
    crate::hashtab::reovim_hash_init(e.compat_table());
    for index in 0..retired::VIMVAR_COUNT {
        let variable = h.vimvars().add(index);
        let key = ptr::addr_of_mut!((*variable).item.key).cast::<u8>();
        let length = garray::string_len((*variable).name);
        debug_assert!(length <= 16);
        ptr::copy_nonoverlapping((*variable).name, key, length + 1);
        let flags = (*variable).flags;
        (*variable).item.flags = if flags & 2 != 0 {
            1 | 4
        } else if flags & 4 != 0 {
            2 | 4
        } else {
            4
        };
        if (*variable).item.value.kind != UNKNOWN {
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*e.vim_dict()).table), key, h.hash());
        }
        if flags & 1 != 0 {
            crate::hashtab::reovim_hash_add(e.compat_table(), key, h.hash());
        }
    }
    let indices = h.init_indices();
    let version = crate::version::reovim_min_vim_version();
    number(h, *indices, i64::from(version));
    number(
        h,
        *indices.add(1),
        i64::from(
            version
                .wrapping_mul(10000)
                .wrapping_add(crate::version::reovim_highest_patch()),
        ),
    );
    let types = reovim_tv_dict_alloc(v);
    for index in 0..8_usize {
        let list = reovim_tv_list_alloc(v, 0);
        (*list).lock = 2;
        (*list).refs += 1;
        let key = *h.msgpack_names().add(index);
        let item = reovim_tv_dict_item_alloc_len(v, key, garray::string_len(key));
        (*item).flags |= 1 | 4;
        (*item).value = Value {
            kind: LIST,
            lock: 0,
            data: Payload { list },
        };
        *h.msgpack_lists().add(index) = list;
        if reovim_tv_dict_add(v, types, item) == 0 {
            std::process::abort();
        }
    }
    (*types).lock = 2;
    reovim_set_vim_var_dict(h.evaluator(), *indices.add(2), types);
    for index in [3, 4] {
        let dict = reovim_tv_dict_alloc(v);
        (*dict).lock = 2;
        reovim_set_vim_var_dict(h.evaluator(), *indices.add(index), dict);
    }
    reovim_set_vim_var_list(h.evaluator(), *indices.add(5), reovim_tv_list_alloc(v, -1));
    // Data-only seed descriptors retain the original initialization order and tags.
    let mut index = 0;
    while index < 16_usize {
        if index == 4 {
            reovim_set_vim_var_string(h.evaluator(), *indices.add(6), c"normal".as_ptr().cast(), 6);
        }
        let seed = &*h.seeds().add(index);
        let output = slot(h, seed.index);
        crate::value::typval_retired::entry_tv_clear(output);
        if seed.kind == NUMBER {
            (*output).data.number = seed.value;
        } else {
            (*output).kind = seed.kind;
            (*output).data.small = seed.value as i32;
        }
        index += 1;
    }
    number(h, *indices.add(7), i64::MAX);
    number(h, *indices.add(8), i64::MIN);
    number(h, *indices.add(9), 64);
    number(h, *indices.add(10), i64::from(i32::MAX));
    number(
        h,
        *indices.add(11),
        i64::from((*h.screen_column()).wrapping_sub(1)),
    );
    #[allow(clippy::single_element_loop)]
    for index in [101_i32, #[cfg(feature = "steel")] retired::VV_STEEL] {
        let partial = crate::allocation::xcalloc(1, core::mem::size_of::<Partial>()).cast::<Partial>();
        (*partial).name = crate::allocation::xcalloc(1, 1).cast();
        (*partial).refs = 1;
        (*slot(h, index)).data.pointer = partial.cast();
    }
    parser::reovim_set_reg_var(h.evaluator(), 0);
    let env = c"__NVIM_STARTREASON".as_ptr().cast();
    let reason = crate::environment::reovim_os_getenv_noalloc(env).cast_const();
    if !reason.is_null() {
        let reason_bytes = core::ffi::CStr::from_ptr(reason.cast()).to_bytes();
        if reason_bytes == b"restart" || reason_bytes == b"restart!" {
            reovim_set_vim_var_string(h.evaluator(), *indices.add(6), reason, -1);
        }
    }
    if crate::environment::reovim_os_env_exists(env, false) {
        crate::environment::reovim_os_unsetenv(env);
    }
});
variable!(reovim_vars_clear_all,(h)->(),{
    let e = &*h.evaluator();
    let v = &crate::value::typval_retired::reovim_value_host;
    for index in 0..retired::VIMVAR_COUNT {
        let value = slot(h, index as i32);
        if (*value).kind == STRING {
            crate::allocation::xfree((*value).data.string.cast());
            (*value).data.string = ptr::null_mut();
        } else if (*value).kind == LIST {
            reovim_tv_list_unref(v, (*value).data.list);
            (*value).data.list = ptr::null_mut();
        }
    }
    #[allow(clippy::single_element_loop)]
    for index in [101_i32, #[cfg(feature = "steel")] retired::VV_STEEL] {
        (crate::value::typval_retired::reovim_value_partial_unref)((*slot(h, index)).data.pointer);
        (*slot(h, index)).data.pointer = ptr::null_mut();
    }
    crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*e.vim_dict()).table), h.hash());
    crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*e.vim_dict()).table));
    crate::hashtab::reovim_hash_clear(e.compat_table(), h.hash());
    reovim_vars_clear_ext(h.evaluator(), ptr::addr_of_mut!((*e.global_dict()).table), true);
    for id in 1..=*e.script_count() {
        let dict = crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id);
        reovim_vars_clear_ext(h.evaluator(), ptr::addr_of_mut!((*dict).table), true);
    }
});

unsafe fn append_bytes(output: *mut u8, length: &mut usize, bytes: &[u8]) {
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), output.add(*length), bytes.len());
        *length += bytes.len();
    }
}
variable!(reovim_vars_cmdarg,(h,command:*mut userfunc::ExCommand,oldarg:*mut u8)->*mut u8,{
    let value = slot(h, 22_i32);
    let old = (*value).data.string;
    let _v = &crate::value::typval_retired::reovim_value_host;
    if command.is_null() {
        crate::allocation::xfree(old.cast());
        (*value).data.string = oldarg;
        return ptr::null_mut();
    }
    let binary = (*command).force_binary;
    let edit = (*command).read_edit != 0;
    let ff = (*command).file_format;
    let encoding = (*command).encoding;
    let bad = (*command).bad_char;
    let mkdir = (*command).mkdir != 0;
    let encoding_text = if encoding != 0 {
        (*command).command.offset(encoding as isize)
    } else {
        ptr::null_mut()
    };
    let encoding_length = if encoding_text.is_null() {
        0
    } else {
        garray::string_len(encoding_text)
    };
    let capacity =
        1 + match binary {
            1 => 6,
            2 => 8,
            _ => 0,
        } + if edit { 7 } else { 0 }
            + if ff != 0 { 10 } else { 0 }
            + if encoding != 0 {
                encoding_length + 7
            } else {
                0
            }
            + if bad != 0 { 11 } else { 0 }
            + if mkdir { 4 } else { 0 };
    let output = crate::allocation::xmalloc(capacity).cast::<u8>();
    let mut length = 0;
    match binary {
        1 => append_bytes(output, &mut length, b" ++bin"),
        2 => append_bytes(output, &mut length, b" ++nobin"),
        _ => {}
    }
    if edit {
        append_bytes(output, &mut length, b" ++edit");
    }
    if ff != 0 {
        append_bytes(output, &mut length, b" ++ff=");
        append_bytes(
            output,
            &mut length,
            match ff {
                117 => b"unix",
                100 => b"dos",
                _ => b"mac",
            },
        );
    }
    if encoding != 0 {
        append_bytes(output, &mut length, b" ++enc=");
        append_bytes(
            output,
            &mut length,
            core::slice::from_raw_parts(encoding_text, encoding_length),
        );
    }
    if bad != 0 {
        append_bytes(output, &mut length, b" ++bad=");
        match bad {
            -1 => append_bytes(output, &mut length, b"keep"),
            -2 => append_bytes(output, &mut length, b"drop"),
            _ => append_bytes(output, &mut length, &[bad as u8]),
        }
    }
    if mkdir {
        append_bytes(output, &mut length, b" ++p");
    }
    debug_assert!(length < capacity);
    *output.add(length) = 0;
    (*value).data.string = output;
    old
});

unsafe fn contains_char(text: *const u8, byte: u8) -> bool {
    unsafe {
        let mut p = text;
        loop {
            if *p == byte {
                return true;
            }
            if *p == 0 {
                return false;
            }
            p = p.add(1);
        }
    }
}
unsafe fn let_one(
    h: &VarRuntimeHost,
    arg: *mut u8,
    input: *mut Value,
    copy: bool,
    constant: bool,
    endchars: *const u8,
    op: *const u8,
) -> *mut u8 {
    unsafe {
        match *arg {
            b'$' => {
                return parser::reovim_ex_let_env(
                    h.evaluator(),
                    arg,
                    input,
                    constant,
                    endchars,
                    op,
                );
            }
            b'&' => return let_option(h, arg, input, constant, endchars, op),
            b'@' => {
                return parser::reovim_ex_let_register(
                    h.evaluator(),
                    arg,
                    input,
                    constant,
                    endchars,
                    op,
                );
            }
            _ => {}
        }
        let _v = &crate::value::typval_retired::reovim_value_host;
        if *arg != b'{'
            && !crate::value::expression::reovim_eval_isnamec1(
                (*h.evaluator()).expression(),
                i32::from(*arg as i8),
            )
        {
            (crate::value::typval_retired::reovim_value_string_error)(
                (*h.evaluator()).invarg(),
                arg,
            );
            return ptr::null_mut();
        }
        let mut local = core::mem::MaybeUninit::<LValue>::uninit();
        let lp = local.as_mut_ptr();
        let end = lvalue::reovim_lvalue_get(h.lvalue(), arg, input, lp, false, false, 0, 2);
        let mut result = ptr::null_mut();
        if !end.is_null() && !(*lp).name.is_null() {
            if !endchars.is_null() && !contains_char(endchars, *whitespace(end)) {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E18: Unexpected characters in :let".as_ptr().cast(),
                );
            } else {
                lvalue::reovim_lvalue_set(h.lvalue(), lp, end, input, copy, constant, op);
                result = end;
            }
        }
        lvalue::reovim_lvalue_clear(h.lvalue(), lp);
        result
    }
}
variable!(reovim_vars_let_one,(h,arg:*mut u8,input:*mut Value,copy:bool,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
    let_one(h, arg, input, copy, constant, endchars, op)
});
variable!(reovim_vars_let_vars,(h,start:*mut u8,input:*mut Value,copy:i32,semicolon:i32,count:i32,constant:i32,op:*const u8)->i32,{
    if *start != b'[' {
        return i32::from(!let_one(h, start, input, copy != 0, constant != 0, op, op).is_null());
    }
    let v = &crate::value::typval_retired::reovim_value_host;
    if (*input).kind != LIST {
        (crate::value::typval_retired::reovim_value_message)(c"E714: List required".as_ptr().cast());
        return 0;
    }
    let list = (*input).data.list;
    let length = if list.is_null() { 0 } else { (*list).len };
    if semicolon == 0 && count < length {
        (crate::value::typval_retired::reovim_value_message)(c"E687: Less targets than List items".as_ptr().cast());
        return 0;
    }
    if count - semicolon > length {
        (crate::value::typval_retired::reovim_value_message)(c"E688: More targets than List items".as_ptr().cast());
        return 0;
    }
    // The parser rejects an empty target list before this assignment boundary.
    assert!(!list.is_null());
    let mut item = (*list).first;
    let mut remaining = length as usize;
    let mut arg = start;
    while *arg != b']' {
        arg = let_one(
            h,
            whitespace(arg.add(1)),
            ptr::addr_of_mut!((*item).value),
            true,
            constant != 0,
            c",;]".as_ptr().cast(),
            op,
        );
        if arg.is_null() {
            return 0;
        }
        remaining -= 1;
        item = (*item).next;
        arg = whitespace(arg);
        if *arg == b';' {
            let rest = reovim_tv_list_alloc(v, remaining as isize);
            while !item.is_null() {
                reovim_tv_list_append_tv(v, rest, ptr::addr_of!((*item).value));
                item = (*item).next;
            }
            (*rest).refs += 1;
            let mut tail = Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: rest },
            };
            arg = let_one(
                h,
                whitespace(arg.add(1)),
                &mut tail,
                false,
                constant != 0,
                c"]".as_ptr().cast(),
                op,
            );
            crate::value::typval_retired::entry_tv_clear(&mut tail);
            if arg.is_null() {
                return 0;
            }
            break;
        } else if !matches!(*arg, b',' | b']') {
            crate::value::expression::evaluator::retired::hosts::internal_error(
                c"ex_let_vars()".as_ptr().cast(),
            );
            return 0;
        }
    }
    1
});

pub type UnletCallback =
    unsafe extern "C" fn(*mut LValue, *mut u8, *mut userfunc::ExCommand, i32) -> i32;
enum VarAction {
    Native(UnletCallback),
    Unlet,
    Lock,
}
unsafe fn apply_action(
    h: &VarRuntimeHost,
    action: &VarAction,
    value: *mut LValue,
    end: *mut u8,
    command: *mut userfunc::ExCommand,
    deep: i32,
) -> i32 {
    unsafe {
        match action {
            VarAction::Native(callback) => callback(value, end, command, deep),
            VarAction::Unlet => {
                parser::reovim_do_unlet_var(h.evaluator(), value, end, command.cast(), deep)
            }
            VarAction::Lock => reovim_do_lock_var(h.evaluator(), value, end, command.cast(), deep),
        }
    }
}
unsafe fn unletlock(
    h: &VarRuntimeHost,
    command: *mut userfunc::ExCommand,
    start: *mut u8,
    deep: i32,
    flags: i32,
    action: VarAction,
) {
    unsafe {
        let e = &*h.evaluator();
        let _v = &crate::value::typval_retired::reovim_value_host;
        let mut arg = start;
        let mut error = false;
        let mut local = core::mem::MaybeUninit::<LValue>::uninit();
        let lp = local.as_mut_ptr();
        loop {
            let end;
            if *arg == b'$' {
                (*lp).name = arg;
                (*lp).tv = ptr::null_mut();
                arg = arg.add(1);
                if crate::value::expression::reovim_get_env_len(
                    e.expression(),
                    (&mut arg as *mut *mut u8).cast(),
                ) == 0
                {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        e.invarg(),
                        arg.sub(1),
                    );
                    return;
                }
                if !error
                    && (*command).skip == 0
                    && apply_action(h, &action, lp, arg, command, deep) == 0
                {
                    error = true;
                }
                end = arg;
            } else {
                end = lvalue::reovim_lvalue_get(
                    h.lvalue(),
                    arg,
                    ptr::null_mut(),
                    lp,
                    true,
                    (*command).skip != 0 || error,
                    flags,
                    2,
                );
                if (*lp).name.is_null() {
                    error = true;
                }
                if end.is_null()
                    || (!matches!(*end, b' ' | b'\t') && !e.ends_command(i32::from(*end)))
                {
                    if !end.is_null() {
                        *h.severe() = true;
                        (crate::value::typval_retired::reovim_value_string_error)(
                            e.trailing_arg(),
                            end,
                        );
                    }
                    if (*command).skip == 0 && !error {
                        lvalue::reovim_lvalue_clear(h.lvalue(), lp);
                    }
                    break;
                }
                if !error
                    && (*command).skip == 0
                    && apply_action(h, &action, lp, end, command, deep) == 0
                {
                    error = true;
                }
                if (*command).skip == 0 {
                    lvalue::reovim_lvalue_clear(h.lvalue(), lp);
                }
            }
            arg = whitespace(end);
            if e.ends_command(i32::from(*arg)) {
                break;
            }
        }
        (*command).next = e.next_command(arg);
    }
}
variable!(reovim_vars_unletlock,(h,command:*mut userfunc::ExCommand,start:*mut u8,deep:i32,flags:i32,callback:UnletCallback)->(),{
    unletlock(h, command, start, deep, flags, VarAction::Native(callback))
});

variable!(reovim_vars_ex_let,(h,command:*mut userfunc::ExCommand)->(),{
    let e = &*h.evaluator();
    let _v = &crate::value::typval_retired::reovim_value_host;
    let constant = (*command).index == crate::value::expression::evaluator::vars::retired::CMD_CONST;
    let mut arg = (*command).arg;
    let mut count = 0;
    let mut semicolon = 0;
    let end = reovim_skip_var_list(h.evaluator(), arg, &mut count, &mut semicolon, false);
    if end.is_null() {
        return;
    }
    let mut expr = whitespace(end.cast_mut());
    let concat = *expr == b'.' && *expr.add(1) == b'.' && *expr.add(2) == b'=';
    let assignment = *expr == b'='
        || (matches!(*expr, b'+' | b'-' | b'*' | b'/' | b'%' | b'.') && *expr.add(1) == b'=');
    if !assignment && !concat {
        let mut first = 1;
        if *arg == b'[' {
            (crate::value::typval_retired::reovim_value_message)(h.invalid_argument());
        } else if !e.ends_command(i32::from(*arg)) {
            arg = list_arguments(h, command, arg, &mut first).cast_mut();
        } else if (*command).skip == 0 {
            for scope in 0..7 {
                list_scope_vars(h, scope, &mut first);
            }
        }
        (*command).next = e.next_command(arg);
        return;
    }
    if *expr == b'=' && *expr.add(1) == b'<' && *expr.add(2) == b'<' {
        let list = heredoc(h, command, expr.add(3), false);
        if !list.is_null() {
            (*list).refs += 1;
            let mut value = Value {
                kind: LIST,
                lock: 0,
                data: Payload { list },
            };
            if (*command).skip == 0 {
                reovim_vars_let_vars(
                    (*command).arg,
                    &mut value,
                    0,
                    semicolon,
                    count,
                    i32::from(constant),
                    c"=".as_ptr().cast(),
                    h,
                );
            }
            crate::value::typval_retired::entry_tv_clear(&mut value);
        }
        return;
    }
    let mut value = Value {
        kind: UNKNOWN,
        lock: 0,
        data: Payload { number: 0 },
    };
    let mut op = [b'=', 0];
    if *expr != b'=' {
        if matches!(*expr, b'+' | b'-' | b'*' | b'/' | b'%' | b'.') {
            op[0] = *expr;
            if *expr == b'.' && *expr.add(1) == b'.' {
                expr = expr.add(1);
            }
        }
        expr = expr.add(2);
    } else {
        expr = expr.add(1);
    }
    expr = whitespace(expr);
    if (*command).skip != 0 {
        *e.emsg_skip() += 1;
    }
    let mut context = EvalArg::parsing();
    reovim_fill_evalarg_from_eap(
        h.evaluator(),
        &mut context,
        command.cast(),
        (*command).skip != 0,
    );
    let result = reovim_eval0(h.evaluator(), expr, &mut value, command.cast(), &mut context);
    if (*command).skip != 0 {
        *e.emsg_skip() -= 1;
    }
    reovim_clear_evalarg(h.evaluator(), &mut context, command.cast());
    if (*command).skip == 0 && result != 0 {
        reovim_vars_let_vars(
            (*command).arg,
            &mut value,
            0,
            semicolon,
            count,
            i32::from(constant),
            op.as_ptr(),
            h,
        );
    }
    if result != 0 {
        crate::value::typval_retired::entry_tv_clear(&mut value);
    }
});

unsafe fn list_value(
    _h: &VarRuntimeHost,
    prefix: *const u8,
    name: *const u8,
    length: isize,
    kind: i32,
    mut text: *const u8,
    first: *mut i32,
) {
    unsafe {
        let mh = lifecycle::message_host();
        if *first != 0 {
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), mh);
            crate::message::reovim_msg_start(mh);
        } else {
            crate::message::reovim_msg_putchar(10, mh);
        }
        if *prefix != 0 {
            crate::message::reovim_msg_puts(prefix, mh);
        }
        if !name.is_null() {
            crate::message::reovim_msg_puts_len(name, length, 0, false, mh);
        }
        crate::message::reovim_msg_putchar(32, mh);
        crate::message::reovim_msg_advance(22, mh);
        let marker = match kind {
            NUMBER => b'#',
            FUNC | PARTIAL => b'*',
            LIST => b'[',
            DICT => b'{',
            _ => b' ',
        };
        crate::message::reovim_msg_putchar(i32::from(marker), mh);
        if matches!(kind, LIST | DICT) && *text == marker {
            text = text.add(1);
        }
        crate::message::reovim_msg_outtrans(text, 0, false, mh);
        if matches!(kind, FUNC | PARTIAL) {
            crate::message::reovim_msg_puts(c"()".as_ptr().cast(), mh);
        }
        if *first != 0 {
            crate::message::reovim_msg_clr_eos(mh);
            *first = 0;
        }
    }
}
variable!(reovim_vars_list_value,(h,prefix:*const u8,name:*const u8,length:isize,kind:i32,text:*const u8,first:*mut i32)->(),{
    list_value(h, prefix, name, length, kind, text, first)
});
unsafe fn list_item(h: &VarRuntimeHost, item: *mut DictItem, prefix: *const u8, first: *mut i32) {
    unsafe {
        let value = ptr::addr_of_mut!((*item).value);
        let text = parser::reovim_encode_tv2echo(h.evaluator(), value, ptr::null_mut());
        let key = ptr::addr_of!((*item).key).cast::<u8>();
        list_value(
            h,
            prefix,
            key,
            garray::string_len(key) as isize,
            (*value).kind,
            if text.is_null() {
                c"".as_ptr().cast()
            } else {
                text
            },
            first,
        );
        crate::allocation::xfree(text.cast());
    }
}
variable!(reovim_vars_list_item,(h,item:*mut DictItem,prefix:*const u8,first:*mut i32)->(),{
    list_item(h, item, prefix, first)
});
variable!(reovim_vars_list_table,(h,table:*mut HashTable,prefix:*const u8,empty:i32,first:*mut i32)->(),{
    let v = &crate::value::typval_retired::reovim_value_host;
    let mut remaining = (*table).used as i32;
    let mut slot = (*table).array;
    while remaining > 0 && !*v.got_int() {
        let key = (*slot).key;
        slot = slot.add(1);
        if key.is_null() || key == (*h.hash()).removed() {
            continue;
        }
        remaining -= 1;
        let item = key
            .byte_sub(offset_of!(DictItem, key))
            .cast_mut()
            .cast::<DictItem>();
        let mut filter = [0u8; 1025];
        let prefix_len = garray::string_len(prefix).min(1024);
        ptr::copy_nonoverlapping(prefix, filter.as_mut_ptr(), prefix_len);
        let key_len = garray::string_len(key).min(1024 - prefix_len);
        ptr::copy_nonoverlapping(key, filter.as_mut_ptr().add(prefix_len), key_len);
        if crate::message::reovim_message_filtered(filter.as_ptr(), lifecycle::message_host()) {
            continue;
        }
        if empty != 0 || (*item).value.kind != STRING || !(*item).value.data.string.is_null() {
            list_item(h, item, prefix, first);
        }
    }
});

unsafe fn find_byte(mut text: *mut u8, byte: u8) -> *mut u8 {
    unsafe {
        while *text != 0 {
            if *text == byte {
                return text;
            }
            text = text.add(1);
        }
        ptr::null_mut()
    }
}
unsafe fn starts_with(text: *const u8, word: &[u8]) -> bool {
    unsafe {
        for (i, &byte) in word.iter().enumerate() {
            if *text.add(i) != byte {
                return false;
            }
        }
        true
    }
}
unsafe fn equal_string(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
unsafe fn heredoc(
    h: &VarRuntimeHost,
    command: *mut userfunc::ExCommand,
    mut cmd: *mut u8,
    script: bool,
) -> *mut List {
    unsafe {
        let e = &*h.evaluator();
        let v = &crate::value::typval_retired::reovim_value_host;
        let mut marker_indent = 0usize;
        let mut text_indent_len = 0isize;
        let mut text_indent = ptr::null_mut::<u8>();
        let mut line_arg = ptr::null_mut();
        let newline = find_byte(cmd, 10);
        let inline = !newline.is_null();
        if inline {
            line_arg = newline.add(1);
            *newline = 0;
        } else if (*command).getline.is_none() {
            (crate::value::typval_retired::reovim_value_message)(
                c"E991: Cannot use =<< here".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        cmd = whitespace(cmd);
        let mut evaluate = false;
        let mut failed = false;
        loop {
            if starts_with(cmd, b"trim") && matches!(*cmd.add(4), 0 | b' ' | b'\t') {
                cmd = whitespace(cmd.add(4));
                let mut p = *(*command).command_line;
                while matches!(*p, b' ' | b'\t') {
                    p = p.add(1);
                    marker_indent += 1;
                }
                text_indent_len = -1;
                continue;
            }
            if starts_with(cmd, b"eval") && matches!(*cmd.add(4), 0 | b' ' | b'\t') {
                cmd = whitespace(cmd.add(4));
                evaluate = true;
                continue;
            }
            break;
        }
        let marker;
        if !matches!(*cmd, 0 | b'"') {
            marker = whitespace(cmd);
            let mut end = marker;
            while *end != 0 && !matches!(*end, b' ' | b'\t') {
                end = end.add(1);
            }
            if !matches!(*whitespace(end), 0 | b'"') {
                (crate::value::typval_retired::reovim_value_string_error)(e.trailing_arg(), end);
                return ptr::null_mut();
            }
            *end = 0;
            if !script && (*marker).is_ascii_lowercase() {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E221: Marker cannot start with lower case letter"
                        .as_ptr()
                        .cast(),
                );
                return ptr::null_mut();
            }
        } else if script {
            marker = c".".as_ptr().cast_mut().cast();
        } else {
            (crate::value::typval_retired::reovim_value_message)(
                c"E172: Missing marker".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        let mut line = ptr::null_mut::<u8>();
        let list = reovim_tv_list_alloc(v, 0);
        loop {
            if inline {
                if *line_arg == 0 {
                    if !script {
                        (crate::value::typval_retired::reovim_value_string_error)(
                            c"E990: Missing end marker '%s'".as_ptr().cast(),
                            marker,
                        );
                    }
                    break;
                }
                line = line_arg;
                let next = find_byte(line, 10);
                if next.is_null() {
                    line_arg = line_arg.add(garray::string_len(line_arg));
                } else {
                    *next = 0;
                    line_arg = next.add(1);
                }
            } else {
                crate::allocation::xfree(line.cast());
                line = ((*command).getline.unwrap())(0, (*command).cookie, 0, false);
                if line.is_null() {
                    if !script {
                        (crate::value::typval_retired::reovim_value_string_error)(
                            c"E990: Missing end marker '%s'".as_ptr().cast(),
                            marker,
                        );
                    }
                    break;
                }
            }
            let marker_offset = if marker_indent > 0
                && core::slice::from_raw_parts(line, garray::string_len(line).min(marker_indent))
                    .len()
                    == marker_indent
                && core::slice::from_raw_parts(line, marker_indent)
                    == core::slice::from_raw_parts(*(*command).command_line, marker_indent)
            {
                marker_indent
            } else {
                0
            };
            if equal_string(marker, line.add(marker_offset)) {
                break;
            }
            if failed {
                continue;
            }
            if text_indent_len == -1 && *line != 0 {
                let mut p = line;
                while matches!(*p, b' ' | b'\t') {
                    p = p.add(1);
                }
                text_indent_len = p.offset_from(line);
                text_indent = crate::allocation::xmalloc(text_indent_len as usize + 1).cast();
                ptr::copy_nonoverlapping(line, text_indent, text_indent_len as usize);
                *text_indent.add(text_indent_len as usize) = 0;
            }
            let mut trim = 0usize;
            if !text_indent.is_null() {
                while trim < text_indent_len as usize && *line.add(trim) == *text_indent.add(trim) {
                    trim += 1;
                }
            }
            let text = line.add(trim);
            if evaluate && (*command).skip == 0 {
                let expanded = parser::reovim_eval_all_expr_in_str(h.evaluator(), text);
                if expanded.is_null() {
                    failed = true;
                    continue;
                }
                reovim_tv_list_append_allocated_string(v, list, expanded);
            } else {
                reovim_tv_list_append_string(v, list, text, -1);
            }
        }
        if inline {
            (*command).next = line_arg;
        } else {
            crate::allocation::xfree(line.cast());
        }
        crate::allocation::xfree(text_indent.cast());
        if failed {
            reovim_tv_list_free(v, list);
            ptr::null_mut()
        } else {
            list
        }
    }
}
variable!(reovim_vars_heredoc,(h,command:*mut userfunc::ExCommand,cmd:*mut u8,script:bool)->*mut List,{
    heredoc(h, command, cmd, script)
});

unsafe fn list_arguments(
    h: &VarRuntimeHost,
    command: *mut userfunc::ExCommand,
    mut arg: *const u8,
    first: *mut i32,
) -> *const u8 {
    unsafe {
        let e = &*h.evaluator();
        let v = &crate::value::typval_retired::reovim_value_host;
        let mut error = false;
        while !e.ends_command(i32::from(*arg)) && !*v.got_int() {
            if error || (*command).skip != 0 {
                arg = reovim_find_name_end(h.evaluator(), arg, ptr::null_mut(), ptr::null_mut(), 3);
                if !matches!(*arg, b' ' | b'\t') && !e.ends_command(i32::from(*arg)) {
                    *h.severe() = true;
                    (crate::value::typval_retired::reovim_value_string_error)(
                        e.trailing_arg(),
                        arg,
                    );
                    break;
                }
            } else {
                let start = arg;
                let mut name = arg;
                let mut owned = ptr::null_mut();
                let length = reovim_get_name_len(h.evaluator(), &mut arg, &mut owned, true, true);
                if length <= 0 {
                    if length < 0 && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                        *h.severe() = true;
                        (crate::value::typval_retired::reovim_value_string_error)(e.invarg(), arg);
                        break;
                    }
                    error = true;
                } else {
                    if !owned.is_null() {
                        name = owned;
                    }
                    let mut value = core::mem::MaybeUninit::<Value>::uninit();
                    let vp = value.as_mut_ptr();
                    if reovim_eval_variable(
                        h.evaluator(),
                        name,
                        length,
                        vp,
                        ptr::null_mut(),
                        true,
                        false,
                    ) == 0
                    {
                        error = true;
                    } else {
                        let subscript = arg;
                        if parser::reovim_handle_subscript(
                            h.evaluator(),
                            &mut arg,
                            vp,
                            e.evaluate_context(),
                            true,
                        ) == 0
                        {
                            error = true;
                        } else {
                            if arg == subscript && length == 2 && *name.add(1) == b':' {
                                let scope = match *name {
                                    b'g' => Some(0),
                                    b'b' => Some(1),
                                    b'w' => Some(2),
                                    b't' => Some(3),
                                    b's' => Some(4),
                                    b'l' => Some(5),
                                    b'v' => Some(6),
                                    _ => None,
                                };
                                if let Some(scope) = scope {
                                    list_scope_vars(h, scope, first);
                                } else {
                                    (crate::value::typval_retired::reovim_value_string_error)(
                                        c"E738: Can't list variables for %s".as_ptr().cast(),
                                        name,
                                    );
                                }
                            } else {
                                let text = parser::reovim_encode_tv2echo(
                                    h.evaluator(),
                                    vp,
                                    ptr::null_mut(),
                                );
                                let used = if arg == subscript { name } else { start };
                                let name_length = if used == owned {
                                    garray::string_len(used) as isize
                                } else {
                                    arg.offset_from(used)
                                };
                                list_value(
                                    h,
                                    c"".as_ptr().cast(),
                                    used,
                                    name_length,
                                    (*vp).kind,
                                    if text.is_null() {
                                        c"".as_ptr().cast()
                                    } else {
                                        text
                                    },
                                    first,
                                );
                                crate::allocation::xfree(text.cast());
                            }
                            crate::value::typval_retired::entry_tv_clear(vp);
                        }
                    }
                }
                crate::allocation::xfree(owned.cast());
            }
            arg = whitespace(arg.cast_mut());
        }
        arg
    }
}
variable!(reovim_vars_list_arguments,(h,command:*mut userfunc::ExCommand,arg:*const u8,first:*mut i32)->*const u8,{
    list_arguments(h, command, arg, first)
});

unsafe fn let_option(
    h: &VarRuntimeHost,
    mut arg: *mut u8,
    input: *mut Value,
    constant: bool,
    endchars: *const u8,
    op: *const u8,
) -> *mut u8 {
    unsafe {
        let e = &*h.evaluator();
        let _v = &crate::value::typval_retired::reovim_value_host;
        if constant {
            (crate::value::typval_retired::reovim_value_message)(
                c"E996: Cannot lock an option".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        let mut index = 0;
        let mut flags = 0;
        let end = parser::reovim_find_option_var_end(
            h.evaluator(),
            (&mut arg as *mut *mut u8).cast(),
            &mut index,
            &mut flags,
        )
        .cast_mut();
        if end.is_null() || (!endchars.is_null() && !contains_char(endchars, *whitespace(end))) {
            (crate::value::typval_retired::reovim_value_message)(
                c"E18: Unexpected characters in :let".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        let saved = *end;
        *end = 0;
        let tty =
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_tty(arg);
        let hidden = retired::is_option_hidden(index);
        let current: OptionValue = if tty {
            core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                crate::options::reovim_get_tty_option(arg, lifecycle::option_host()),
            )
        } else {
            core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                crate::options::reovim_get_option_value(index, flags, lifecycle::option_host()),
            )
        };
        let mut new = OptionValue {
            kind: -1,
            data: OptionData {
                string: NativeString {
                    data: ptr::null_mut(),
                    len: 0,
                },
            },
        };
        let mut result = ptr::null_mut();
        'assign: {
            if current.kind == -1 {
                (crate::value::typval_retired::reovim_value_string_error)(e.unknown_option(), arg);
                break 'assign;
            }
            if !op.is_null()
                && *op != b'='
                && ((current.kind != 2 && *op == b'.') || (current.kind == 2 && *op != b'.'))
            {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E734: Wrong variable type for %s=".as_ptr().cast(),
                    op,
                );
                break 'assign;
            }
            let mut error = false;
            new = reovim_tv_to_optval(h.evaluator(), input, index, arg, &mut error);
            if error {
                break 'assign;
            }
            assert_eq!(current.kind, new.kind);
            if !op.is_null() && *op != b'=' {
                if !hidden && matches!(current.kind, 0 | 1) {
                    let old = if current.kind == 1 {
                        current.data.number
                    } else {
                        i64::from(current.data.boolean)
                    };
                    let number = if new.kind == 1 {
                        new.data.number
                    } else {
                        i64::from(new.data.boolean)
                    };
                    let changed = match *op {
                        b'+' => old.wrapping_add(number),
                        b'-' => old.wrapping_sub(number),
                        b'*' => old.wrapping_mul(number),
                        b'/' => {
                            crate::value::expression::reovim_num_divide(e.expression(), old, number)
                        }
                        b'%' => crate::value::expression::reovim_num_modulus(
                            e.expression(),
                            old,
                            number,
                        ),
                        _ => number,
                    };
                    if current.kind == 1 {
                        new.data.number = changed;
                    } else {
                        new.data.boolean = if changed == 0 {
                            0
                        } else if changed >= 1 {
                            1
                        } else {
                            -1
                        };
                    }
                } else if !hidden && current.kind == 2 {
                    let a = current.data.string.data;
                    let b = new.data.string.data;
                    if !a.is_null() && !b.is_null() {
                        let alen = garray::string_len(a);
                        let blen = garray::string_len(b);
                        let combined = crate::allocation::xmalloc(alen + blen + 1).cast::<u8>();
                        ptr::copy_nonoverlapping(a, combined, alen);
                        ptr::copy_nonoverlapping(b, combined.add(alen), blen + 1);
                        let old = new;
                        new.data.string = NativeString {
                            data: combined,
                            len: alen + blen,
                        };
                        e.option_free(old);
                    }
                }
            }
            let error = crate::options::reovim_set_option_value_handle_tty(
                arg,
                index,
                core::mem::transmute::<OptionValue, crate::options::OptionValue>(new),
                flags,
                lifecycle::option_host(),
            );
            result = end;
            if !error.is_null() {
                (crate::value::typval_retired::reovim_value_message)(error);
            }
        }
        *end = saved;
        e.option_free(current);
        e.option_free(new);
        result
    }
}
variable!(reovim_vars_let_option,(h,arg:*mut u8,input:*mut Value,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
    let_option(h, arg, input, constant, endchars, op)
});

unsafe fn adopt_option_context(h: &VarRuntimeHost, which: usize) {
    unsafe {
        let context = retired::get_option_sctx(*h.expr_options().add(which));
        if !context.is_null() {
            ptr::copy_nonoverlapping(context.cast(), h.script_context(), 1);
        }
    }
}
variable!(reovim_vars_charconvert,(h,from:*const u8,to:*const u8,input:*const u8,output:*const u8)->i32,{
    let saved = ptr::read(h.script_context());
    for (index, text) in [from, to, input, output].into_iter().enumerate() {
        reovim_set_vim_var_string(h.evaluator(), *h.expr_indices().add(index), text, -1);
    }
    adopt_option_context(h, 0);
    let mut error = false;
    if reovim_eval_to_bool(
        h.evaluator(),
        *h.charconvert_expr(),
        &mut error,
        ptr::null_mut(),
        false,
        true,
    ) {
        error = true;
    }
    for index in 0..4 {
        reovim_set_vim_var_string(h.evaluator(), *h.expr_indices().add(index), ptr::null(), -1);
    }
    ptr::write(h.script_context(), saved);
    i32::from(!error)
});
unsafe fn file_expression(
    h: &VarRuntimeHost,
    input: *const u8,
    other: *const u8,
    output: *const u8,
    patch: bool,
) {
    unsafe {
        let saved = ptr::read(h.script_context());
        let indices = [2, if patch { 5 } else { 4 }, 3];
        for (index, text) in indices.into_iter().zip([input, other, output]) {
            reovim_set_vim_var_string(h.evaluator(), *h.expr_indices().add(index), text, -1);
        }
        adopt_option_context(h, if patch { 2 } else { 1 });
        let result = parser::reovim_eval_expr_ext(
            h.evaluator(),
            if patch {
                *h.patch_expr()
            } else {
                *h.diff_expr()
            },
            ptr::null_mut(),
            true,
        );
        if !result.is_null() {
            let _v = &crate::value::typval_retired::reovim_value_host;
            crate::value::typval_retired::entry_tv_clear(result);
            crate::allocation::xfree(result.cast());
        }
        for index in indices {
            reovim_set_vim_var_string(h.evaluator(), *h.expr_indices().add(index), ptr::null(), -1);
        }
        ptr::write(h.script_context(), saved);
    }
}
variable!(reovim_vars_diff,(h,input:*const u8,other:*const u8,output:*const u8)->(),{
    file_expression(h, input, other, output, false)
});
variable!(reovim_vars_patch,(h,input:*const u8,other:*const u8,output:*const u8)->(),{
    file_expression(h, input, other, output, true)
});
variable!(reovim_vars_spell_expr,(h,word:*const u8,expression:*mut u8)->*mut List,{
    let e = &*h.evaluator();
    let _v = &crate::value::typval_retired::reovim_value_host;
    let mut cursor = whitespace(expression);
    let saved = ptr::read(h.script_context());
    let index = *h.expr_indices().add(6);
    let mut old = core::mem::MaybeUninit::<Value>::uninit();
    reovim_prepare_vimvar(h.evaluator(), index, old.as_mut_ptr());
    reovim_set_vim_var_string(h.evaluator(), index, word, -1);
    if *h.verbose() == 0 {
        *e.emsg_off() += 1;
    }
    adopt_option_context(h, 3);
    let mut result = core::mem::MaybeUninit::<Value>::uninit();
    let mut status = reovim_may_call_simple_func(h.evaluator(), cursor, result.as_mut_ptr());
    if status == 2 {
        status = reovim_eval1(
            h.evaluator(),
            &mut cursor,
            result.as_mut_ptr(),
            e.evaluate_context(),
        );
    }
    let mut list = ptr::null_mut();
    if status == 1 {
        if (*result.as_ptr()).kind != LIST {
            crate::value::typval_retired::entry_tv_clear(result.as_mut_ptr());
        } else {
            list = (*result.as_ptr()).data.list;
        }
    }
    if *h.verbose() == 0 {
        *e.emsg_off() -= 1;
    }
    crate::value::typval_retired::entry_tv_clear(slot(h, index));
    reovim_restore_vimvar(h.evaluator(), index, old.as_ptr());
    ptr::write(h.script_context(), saved);
    list
});

variable!(reovim_vars_complete,(h,expand:*const c_void,index:i32)->*mut u8,{
    let state = h.completion();
    if index == 0 {
        (*state).done = [0; 5];
    }
    let global = ptr::addr_of_mut!((*(*h.evaluator()).global_dict()).table);
    for scope in 0..4 {
        let table = if scope == 0 {
            global
        } else {
            h.completion_table(scope as i32)
        };
        if (*state).done[scope] < (*table).used {
            let done = (*state).done[scope];
            (*state).done[scope] = done + 1;
            (*state).item = if done == 0 {
                (*table).array
            } else {
                (*state).item.add(1)
            };
            while (*(*state).item).key.is_null() || (*(*state).item).key == (*h.hash()).removed() {
                (*state).item = (*state).item.add(1);
            }
            let key = (*(*state).item).key;
            let prefix = match scope {
                0 => b'g',
                1 => b'b',
                2 => b'w',
                _ => b't',
            };
            if scope == 0 && !starts_with(retired::reovim_vars_completion_pattern(expand), b"g:") {
                return key.cast_mut();
            }
            return parser::reovim_cat_prefix_varname(h.evaluator(), i32::from(prefix), key);
        }
    }
    if (*state).done[4] < retired::VIMVAR_COUNT {
        let index = (*state).done[4];
        (*state).done[4] = index + 1;
        return parser::reovim_cat_prefix_varname(
            h.evaluator(),
            i32::from(b'v'),
            (*h.vimvars().add(index)).name,
        );
    }
    let _v = &crate::value::typval_retired::reovim_value_host;
    crate::allocation::xfree((*h.prefix_buffer()).cast());
    *h.prefix_buffer() = ptr::null_mut();
    *h.prefix_capacity() = 0;
    ptr::null_mut()
});
variable!(reovim_vars_delete_menutrans,(h)->(),{
    let table = ptr::addr_of_mut!((*(*h.evaluator()).global_dict()).table);
    crate::hashtab::reovim_hash_lock(table);
    let mut remaining = (*table).used;
    let mut item = (*table).array;
    while remaining > 0 {
        let key = (*item).key;
        if !key.is_null() && key != (*h.hash()).removed() {
            remaining -= 1;
            if starts_with(key, b"menutrans_") {
                reovim_vars_delete(table, item, h);
            }
        }
        item = item.add(1);
    }
    crate::hashtab::reovim_hash_unlock_full(table, h.hash());
});

variable_abi!(reovim_vars_new_script,(h,index:i32)->(),{
    let _v = &crate::value::typval_retired::reovim_value_host;
    let script = crate::allocation::xcalloc(1, core::mem::size_of::<ScriptVars>()).cast::<ScriptVars>();
    reovim_init_var_dict(
        h.evaluator(),
        ptr::addr_of_mut!((*script).dict),
        ptr::addr_of_mut!((*script).item).cast(),
        1,
    );
    retired::reovim_vars_store_script(index, script);
});
variable!(reovim_vars_assert_error,(h,array:*const GArray)->(),{
    let index = *h.init_indices().add(5);
    let value = slot(h, index);
    let v = &crate::value::typval_retired::reovim_value_host;
    if (*value).kind != LIST || (*value).data.list.is_null() {
        reovim_set_vim_var_list(h.evaluator(), index, reovim_tv_list_alloc(v, 1));
    }
    reovim_tv_list_append_string(
        v,
        (*slot(h, index)).data.list,
        (*array).data,
        (*array).len as isize,
    );
});

variable!(reovim_vars_ex_unlet,(h,command:*mut userfunc::ExCommand)->(),{
    unletlock(
        h,
        command,
        (*command).arg,
        0,
        if (*command).force != 0 { crate::value::expression::evaluator::vars::retired::GLV_QUIET } else { 0 },
        VarAction::Unlet,
    )
});
variable!(reovim_vars_ex_lock,(h,command:*mut userfunc::ExCommand)->(),{
    let mut arg = (*command).arg;
    let deep = if (*command).force != 0 {
        -1
    } else if (*arg).is_ascii_digit() {
        let value =
            crate::value::expression::text::reovim_getdigits_int(h.text(), &mut arg, false, -1);
        arg = whitespace(arg);
        value
    } else {
        2
    };
    unletlock(h, command, arg, deep, 0, VarAction::Lock)
});
variable!(reovim_vars_list_global,(h,first:*mut i32)->(),{
    reovim_vars_list_table(
        ptr::addr_of_mut!((*(*h.evaluator()).global_dict()).table),
        c"".as_ptr().cast(),
        1,
        first,
        h,
    )
});
variable!(reovim_vars_list_vim,(h,first:*mut i32)->(),{
    reovim_vars_list_table(
        ptr::addr_of_mut!((*(*h.evaluator()).vim_dict()).table),
        c"v:".as_ptr().cast(),
        0,
        first,
        h,
    )
});
variable!(reovim_vars_list_script,(h,first:*mut i32)->(),{
    let e = &*h.evaluator();
    let id = (*h.script_context()).id;
    if id > 0 && id <= *e.script_count() {
        reovim_vars_list_table(
            ptr::addr_of_mut!((*crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id)).table),
            c"s:".as_ptr().cast(),
            0,
            first,
            h,
        );
    }
});
variable!(reovim_vars_list_buffer,(h,first:*mut i32)->(),{
    let dict = (*h.evaluator()).scope_dict(i32::from(b'b'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"b:".as_ptr().cast(),
        1,
        first,
        h,
    )
});
variable!(reovim_vars_list_window,(h,first:*mut i32)->(),{
    let dict = (*h.evaluator()).scope_dict(i32::from(b'w'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"w:".as_ptr().cast(),
        1,
        first,
        h,
    )
});
variable!(reovim_vars_list_tab,(h,first:*mut i32)->(),{
    let dict = (*h.evaluator()).scope_dict(i32::from(b't'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"t:".as_ptr().cast(),
        1,
        first,
        h,
    )
});
variable!(reovim_vars_gettabwinvar,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_getwinvar(h.evaluator(), args, result, 1)
});
variable!(reovim_vars_getwinvar,(h,args:*mut Value,result:*mut Value)->(),{
    reovim_getwinvar(h.evaluator(), args, result, 0)
});
variable!(reovim_vars_settabwinvar,(h,args:*mut Value)->(),{
    reovim_setwinvar(h.evaluator(), args, 1)
});
variable!(reovim_vars_setwinvar,(h,args:*mut Value)->(),{
    reovim_setwinvar(h.evaluator(), args, 0)
});
variable!(reovim_vars_getbufvar,(h,args:*mut Value,result:*mut Value)->(),{
    let e = &*h.evaluator();
    let v = &crate::value::typval_retired::reovim_value_host;
    let mut storage = [0u8; 65];
    let name = reovim_tv_get_string_buf_chk(v, args.add(1), storage.as_mut_ptr());
    // tv_get_buf_from_arg(): rejects non-number/string arguments and resolves "%", "#", "$" and patterns.
    let buffer = crate::value::buffer::buf_arg(args);
    reovim_get_var_from(
        h.evaluator(),
        name,
        result,
        args.add(2),
        i32::from(b'b'),
        *e.current_tab(),
        *e.current_window(),
        buffer,
    )
});

impl VarRuntimeHost {
    #[inline]
    pub(crate) unsafe fn completion_table(&self, a0: i32) -> *mut HashTable {
        unsafe {
            let w = &*(*self.window_control()).windows();
            let dict = if a0 == 1 || a0 == 2 {
                let window =
                    crate::value::window::control::reovim_prevwin_curwin(self.window_control());
                if a0 == 1 {
                    let buffer = *window
                        .cast::<u8>()
                        .add(crate::value::window::WIN_BUFFER)
                        .cast::<*mut u8>();
                    *buffer
                        .add(crate::value::buffer::BUF_VARS)
                        .cast::<*mut Dict>()
                } else {
                    *window
                        .cast::<u8>()
                        .add(crate::value::window::WIN_VARS)
                        .cast::<*mut Dict>()
                }
            } else {
                *(*w.current_tab())
                    .cast::<u8>()
                    .add(crate::value::window::TAB_VARS)
                    .cast::<*mut Dict>()
            };
            core::ptr::addr_of_mut!((*dict).table)
        }
    }
}

pub(crate) unsafe fn get_globvar_dict() -> *mut Dict {
    unsafe { reovim_vars_get_global_dict(crate::host_tables::var_runtime()) }
}

pub(crate) unsafe fn get_globvar_ht() -> *mut HashTable {
    unsafe { reovim_vars_get_global_table(crate::host_tables::var_runtime()) }
}

pub(crate) unsafe fn get_vim_var_list(index: i32) -> *mut List {
    unsafe { reovim_vars_get_list(index, crate::host_tables::var_runtime()) }
}

pub(crate) unsafe fn set_vim_var_nr(index: i32, value: i64) {
    unsafe { reovim_vars_set_number(index, value, crate::host_tables::var_runtime()) }
}
