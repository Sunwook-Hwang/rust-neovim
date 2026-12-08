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
unsafe fn slot(index: i32) -> *mut Value {
    unsafe {
        ptr::addr_of_mut!(
            (*retired::var_runtime_host::vimvars().add(index as usize))
                .item
                .value
        )
    }
}
#[path = "vars_retired.rs"]
pub mod retired;

macro_rules! variable{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
 #[allow(unused_variables, unused_unsafe)]
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
macro_rules! variable_abi{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
unsafe fn set_var_const(
    name: *const u8,
    length: usize,
    input: *mut Value,
    copy: bool,
    is_const: bool,
) {
    unsafe {
        let frame = EvaluatorFrame {
            expression: ExpressionFrame {
                variables: [
                    std::cell::Cell::new(ptr::null_mut()),
                    std::cell::Cell::new(ptr::null_mut()),
                ],
            },
        };
        let e = &frame;
        let mut key = ptr::null();
        let mut dict = ptr::null_mut();
        let table = find_var_ht_dict(e, name, length, &mut key, &mut dict);
        if table.is_null() || *key == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(
                super::eval_host::illvar(),
                name,
            );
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
            item = userfunc::reovim_user_find_var_in_scoped_ht(name, length, 1);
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
            if table == ptr::addr_of_mut!((*super::eval_host::vim_dict()).table)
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
                reovim_tv_copy(ptr::addr_of!((*item).value), &mut old);
            }
            crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));
        } else {
            if table == ptr::addr_of_mut!((*super::eval_host::vim_dict()).table)
                || table == userfunc::reovim_user_get_funccal_args_ht()
            {
                (crate::value::typval_retired::reovim_value_string_error)(
                    super::eval_host::illvar(),
                    name,
                );
                return;
            }
            if !valid_varname(e, key) {
                return;
            }
            item = crate::allocation::xmalloc(offset_of!(DictItem, key) + key_length + 1).cast();
            let destination = ptr::addr_of_mut!((*item).key).cast::<u8>();
            ptr::copy_nonoverlapping(key, destination, key_length + 1);
            if crate::hashtab::reovim_hash_add(table, destination) == 0 {
                crate::allocation::xfree(item.cast());
                return;
            }
            (*item).flags = 16 | if is_const { 8 } else { 0 };
        }
        if copy || matches!((*input).kind, NUMBER | FLOAT) {
            reovim_tv_copy(input, ptr::addr_of_mut!((*item).value));
        } else {
            (*item).value = *input;
            (*item).value.lock = 0;
            ptr::write_bytes(input, 0, 1);
        }
        if watched {
            crate::value::expression::reovim_tv_dict_watcher_notify(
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
variable!(reovim_vars_set_const,(name:*const u8,length:usize,input:*mut Value,copy:bool,is_const:bool)->(),{
    set_var_const(name, length, input, copy, is_const)
});
variable!(reovim_vars_set,(name:*const u8,length:usize,input:*mut Value,copy:bool)->(),{
    set_var_const(name, length, input, copy, false)
});
variable!(reovim_vars_internal_string,(name:*const u8,text:*mut u8)->(),{
    let mut input = Value {
        kind: STRING,
        lock: 0,
        data: Payload { string: text },
    };
    set_var_const(name, garray::string_len(name), &mut input, true, false)
});

/// Returns `true` when `g:` is locked or watched, or when `g:actual_curbuf` / `g:actual_curwin`
/// carries any lock/read-only flag, so deferred `do_unlet` in statusline evaluation must fall back
/// to immediate per-item unlet for exact C parity.
///
/// # Safety
/// `host` must be a valid initialized [`VarRuntimeHost`] pointer on Neovim's main thread whose
/// evaluator and global dictionary (`g:`) hash table are live and not concurrently mutated.
pub unsafe fn global_actual_cur_needs_immediate_unlet() -> bool {
    // SAFETY: Caller guarantees `host`, its evaluator, and the global `g:` dict/hashtab are valid
    // on the main thread; every non-null, non-tombstone `HashItem.key` in `g:.table` points to the
    // `key` field of a live `DictItem`.
    unsafe {
        let dict = crate::value::expression::evaluator::eval_host::global_dict();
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
        let removed = crate::hashtab::removed();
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
variable!(reovim_vars_get_global_dict,()->*mut Dict,{
    crate::value::expression::evaluator::eval_host::global_dict()
});
variable!(reovim_vars_get_global_table,()->*mut HashTable,{
    ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::global_dict()).table)
});
variable!(reovim_vars_get_vim_dict,()->*mut Dict,{
    crate::value::expression::evaluator::eval_host::vim_dict()
});
variable!(reovim_vars_get_name,(index:i32)->*mut u8,{
    (*retired::var_runtime_host::vimvars().add(index as usize)).name
});
variable!(reovim_vars_get_value,(index:i32)->*mut Value,{
    slot(index)
});
variable!(reovim_vars_get_number,(index:i32)->i64,{
    (*slot(index)).data.number
});
variable!(reovim_vars_get_list,(index:i32)->*mut List,{
    (*slot(index)).data.list
});
variable!(reovim_vars_get_dict,(index:i32)->*mut Dict,{
    (*slot(index)).data.dict
});
variable!(reovim_vars_get_partial,(index:i32)->*mut Partial,{
    (*slot(index)).data.pointer.cast()
});
variable!(reovim_vars_set_value,(index:i32,input:*mut Value)->(),{
    let output = slot(index);
    crate::value::typval_retired::entry_tv_clear(output);
    reovim_tv_copy(input, output);
});
variable!(reovim_vars_set_type,(index:i32,kind:i32)->(),{
    (*slot(index)).kind = kind
});
variable!(reovim_vars_set_number,(index:i32,value:i64)->(),{
    let output = slot(index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).data.number = value;
});
variable!(reovim_vars_set_bool,(index:i32,value:i32)->(),{
    let output = slot(index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).kind = BOOL;
    (*output).data.small = value;
});
variable!(reovim_vars_set_special,(index:i32,value:i32)->(),{
    let output = slot(index);
    crate::value::typval_retired::entry_tv_clear(output);
    (*output).kind = SPECIAL;
    (*output).data.small = value;
});
variable!(reovim_vars_set_partial,(index:i32,value:*mut Partial)->(),{
    (*slot(index)).data.pointer = value.cast();
});
variable!(reovim_vars_set_char,(character:i32)->(),{
    let mut buffer = [0u8; 22];
    let length = crate::unicode::reovim_utf_char2bytes(character, buffer.as_mut_ptr());
    buffer[length as usize] = 0;
    reovim_set_vim_var_string(50_i32, buffer.as_ptr(), length as isize);
});
variable!(reovim_vars_reset_options,()->(),{
    for index in 0..6_usize {
        reovim_set_vim_var_string(*retired::var_runtime_host::reset_indices().add(index), ptr::null(), -1);
    }
});

unsafe fn list_scope_vars(scope: usize, first: *mut i32) {
    unsafe {
        match scope {
            0 => reovim_vars_list_global(first),
            1 => reovim_vars_list_buffer(first),
            2 => reovim_vars_list_window(first),
            3 => reovim_vars_list_tab(first),
            4 => reovim_vars_list_script(first),
            5 => userfunc::reovim_user_list_func_vars(first),
            _ => reovim_vars_list_vim(first),
        }
    }
}

variable!(reovim_vars_get_string,(index:i32)->*mut u8,{
    crate::value::control::reovim_value_get_string(slot(index)).cast_mut()
});
variable!(reovim_vars_find_table,(name:*const u8,length:usize,key:*mut *const u8)->*mut HashTable,{
    let mut dict = ptr::null_mut();
    reovim_find_var_ht_dict(name, length, key, &mut dict)
});
variable!(reovim_vars_get_var_value,(name:*const u8)->*mut u8,{
    let item = reovim_find_var(
        name,
        garray::string_len(name),
        ptr::null_mut(),
        0,
    );
    if item.is_null() {
        ptr::null_mut()
    } else {
        crate::value::control::reovim_value_get_string(ptr::addr_of!((*item).value),
        )
        .cast_mut()
    }
});
variable!(reovim_vars_clear,(table:*mut HashTable)->(),{
    reovim_vars_clear_ext(table, true)
});
variable!(reovim_vars_unref_dict,(dict:*mut Dict)->(),{
    (*dict).refs = (*dict).refs.wrapping_sub(i32::MAX / 2 - 1);
    reovim_tv_dict_unref(dict);
});
variable!(reovim_vars_delete,(table:*mut HashTable,item:*mut HashItem)->(),{
    let value = (*item)
        .key
        .byte_sub(offset_of!(DictItem, key))
        .cast_mut()
        .cast::<DictItem>();
    crate::hashtab::reovim_hash_remove_full(table, item);
    crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*value).value));
    crate::allocation::xfree(value.cast());
});
variable!(reovim_vars_check,(name:*const u8,length:usize)->(),{
    if (*retired::var_runtime_host::locals_used()).is_null() {
        return;
    }
    let mut key = ptr::null();
    let mut dict = ptr::null_mut();
    let table = reovim_find_var_ht_dict(name, length, &mut key, &mut dict);
    if (table == userfunc::reovim_user_get_funccal_local_ht()
        || table == userfunc::reovim_user_get_funccal_args_ht())
        && !reovim_find_var(name, length, ptr::null_mut(), 1).is_null()
    {
        **retired::var_runtime_host::locals_used() = true;
    }
});
variable!(reovim_vars_spellword,(list:*mut List,word:*mut *const u8)->i32,{
    if list.is_null() || (*list).len != 2 {
        (crate::value::typval_retired::reovim_value_message)(
            c"E5700: Expression from 'spellsuggest' must yield lists with exactly two values"
                .as_ptr()
                .cast(),
        );
        return -1;
    }
    *word = reovim_tv_list_find_str(list, 0);
    if (*word).is_null() {
        return -1;
    }
    reovim_tv_list_find_nr(list, -1, ptr::null_mut()) as i32
});

unsafe fn number(index: i32, value: i64) {
    unsafe {
        let output = slot(index);
        crate::value::typval_retired::entry_tv_clear(output);
        (*output).data.number = value;
    }
}
variable!(reovim_vars_init,()->(),{
    reovim_init_var_dict(super::eval_host::global_dict(), retired::var_runtime_host::global_scope(), 2);
    reovim_init_var_dict(super::eval_host::vim_dict(), retired::var_runtime_host::vim_scope(), 1);
    (*super::eval_host::vim_dict()).lock = 2;
    crate::hashtab::reovim_hash_init(super::eval_host::compat_table());
    for index in 0..retired::VIMVAR_COUNT {
        let variable = retired::var_runtime_host::vimvars().add(index);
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
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*super::eval_host::vim_dict()).table), key);
        }
        if flags & 1 != 0 {
            crate::hashtab::reovim_hash_add(super::eval_host::compat_table(), key);
        }
    }
    let indices = retired::var_runtime_host::init_indices();
    let version = crate::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version();
    number(*indices, i64::from(version));
    number(
        *indices.add(1),
        i64::from(
            version
                .wrapping_mul(10000)
                .wrapping_add(crate::upcalls_l4_eval::reovim_upcall_l4e_highest_patch()),
        ),
    );
    let types = reovim_tv_dict_alloc();
    for index in 0..8_usize {
        let list = reovim_tv_list_alloc(0);
        (*list).lock = 2;
        (*list).refs += 1;
        let key = *retired::var_runtime_host::msgpack_names().add(index);
        let item = reovim_tv_dict_item_alloc_len(key, garray::string_len(key));
        (*item).flags |= 1 | 4;
        (*item).value = Value {
            kind: LIST,
            lock: 0,
            data: Payload { list },
        };
        *retired::var_runtime_host::msgpack_lists().add(index) = list;
        if reovim_tv_dict_add(types, item) == 0 {
            std::process::abort();
        }
    }
    (*types).lock = 2;
    reovim_set_vim_var_dict(*indices.add(2), types);
    for index in [3, 4] {
        let dict = reovim_tv_dict_alloc();
        (*dict).lock = 2;
        reovim_set_vim_var_dict(*indices.add(index), dict);
    }
    reovim_set_vim_var_list(*indices.add(5), reovim_tv_list_alloc(-1));
    // Data-only seed descriptors retain the original initialization order and tags.
    let mut index = 0;
    while index < 16_usize {
        if index == 4 {
            reovim_set_vim_var_string(*indices.add(6), c"normal".as_ptr().cast(), 6);
        }
        let seed = &*retired::var_runtime_host::seeds().add(index);
        let output = slot(seed.index);
        crate::value::typval_retired::entry_tv_clear(output);
        if seed.kind == NUMBER {
            (*output).data.number = seed.value;
        } else {
            (*output).kind = seed.kind;
            (*output).data.small = seed.value as i32;
        }
        index += 1;
    }
    number(*indices.add(7), i64::MAX);
    number(*indices.add(8), i64::MIN);
    number(*indices.add(9), 64);
    number(*indices.add(10), i64::from(i32::MAX));
    number(
        *indices.add(11),
        i64::from((reovim_base::editor_globals::sc_col()).wrapping_sub(1)),
    );
    #[allow(clippy::single_element_loop)]
    for index in [101_i32] {
        let partial = crate::allocation::xcalloc(1, core::mem::size_of::<Partial>()).cast::<Partial>();
        (*partial).name = crate::allocation::xcalloc(1, 1).cast();
        (*partial).refs = 1;
        (*slot(index)).data.pointer = partial.cast();
    }
    parser::reovim_set_reg_var(0);
    let env = c"__NVIM_STARTREASON".as_ptr().cast();
    let reason = crate::environment::reovim_os_getenv_noalloc(env).cast_const();
    if !reason.is_null() {
        let reason_bytes = core::ffi::CStr::from_ptr(reason.cast()).to_bytes();
        if reason_bytes == b"restart" || reason_bytes == b"restart!" {
            reovim_set_vim_var_string(*indices.add(6), reason, -1);
        }
    }
    if crate::environment::reovim_os_env_exists(env, false) {
        crate::environment::reovim_os_unsetenv(env);
    }
});
variable!(reovim_vars_clear_all,()->(),{
    for index in 0..retired::VIMVAR_COUNT {
        let value = slot(index as i32);
        if (*value).kind == STRING {
            crate::allocation::xfree((*value).data.string.cast());
            (*value).data.string = ptr::null_mut();
        } else if (*value).kind == LIST {
            reovim_tv_list_unref((*value).data.list);
            (*value).data.list = ptr::null_mut();
        }
    }
    #[allow(clippy::single_element_loop)]
    for index in [101_i32] {
        (crate::value::typval_retired::reovim_value_partial_unref)((*slot(index)).data.pointer);
        (*slot(index)).data.pointer = ptr::null_mut();
    }
    crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*super::eval_host::vim_dict()).table));
    crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*super::eval_host::vim_dict()).table));
    crate::hashtab::reovim_hash_clear(super::eval_host::compat_table());
    reovim_vars_clear_ext(ptr::addr_of_mut!((*super::eval_host::global_dict()).table), true);
    for id in 1..=*super::eval_host::script_count() {
        let dict = crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id);
        reovim_vars_clear_ext(ptr::addr_of_mut!((*dict).table), true);
    }
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CmdArgOpts<'a> {
    force_binary: i32,
    read_edit: bool,
    file_format: i32,
    encoding: Option<&'a [u8]>,
    bad_char: i32,
    mkdir: bool,
}

/// Pure Safe Rust formatter for `v:cmdarg` (`reovim_vars_cmdarg`).
fn format_cmdarg_bytes(opts: CmdArgOpts<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    match opts.force_binary {
        1 => out.extend_from_slice(b" ++bin"),
        2 => out.extend_from_slice(b" ++nobin"),
        _ => {}
    }
    if opts.read_edit {
        out.extend_from_slice(b" ++edit");
    }
    if opts.file_format != 0 {
        out.extend_from_slice(b" ++ff=");
        out.extend_from_slice(match opts.file_format {
            117 => b"unix",
            100 => b"dos",
            _ => b"mac",
        });
    }
    if let Some(enc) = opts.encoding {
        out.extend_from_slice(b" ++enc=");
        out.extend_from_slice(enc);
    }
    if opts.bad_char != 0 {
        out.extend_from_slice(b" ++bad=");
        match opts.bad_char {
            -1 => out.extend_from_slice(b"keep"),
            -2 => out.extend_from_slice(b"drop"),
            _ => out.push(opts.bad_char as u8),
        }
    }
    if opts.mkdir {
        out.extend_from_slice(b" ++p");
    }
    out
}

variable!(reovim_vars_cmdarg,(command:*mut userfunc::ExCommand,oldarg:*mut u8)->*mut u8,{
    let value = slot(22_i32);
    let old = (*value).data.string;
    if command.is_null() {
        crate::allocation::xfree(old.cast());
        (*value).data.string = oldarg;
        return ptr::null_mut();
    }
    let encoding = if (*command).encoding != 0 {
        let p = (*command).command.offset((*command).encoding as isize);
        Some(core::ffi::CStr::from_ptr(p.cast()).to_bytes())
    } else {
        None
    };
    let formatted = format_cmdarg_bytes(CmdArgOpts {
        force_binary: (*command).force_binary,
        read_edit: (*command).read_edit != 0,
        file_format: (*command).file_format,
        encoding,
        bad_char: (*command).bad_char,
        mkdir: (*command).mkdir != 0,
    });
    let output = crate::allocation::xmalloc(formatted.len() + 1).cast::<u8>();
    ptr::copy_nonoverlapping(formatted.as_ptr(), output, formatted.len());
    *output.add(formatted.len()) = 0;
    (*value).data.string = output;
    old
});

unsafe fn let_one(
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
                return parser::reovim_ex_let_env(arg, input, constant, endchars, op);
            }
            b'&' => return let_option(arg, input, constant, endchars, op),
            b'@' => {
                return parser::reovim_ex_let_register(arg, input, constant, endchars, op);
            }
            _ => {}
        }
        if *arg != b'{' && !crate::value::expression::reovim_eval_isnamec1(i32::from(*arg as i8)) {
            (crate::value::typval_retired::reovim_value_string_error)(
                crate::value::expression::evaluator::eval_host::invarg(),
                arg,
            );
            return ptr::null_mut();
        }
        let mut local = core::mem::MaybeUninit::<LValue>::uninit();
        let lp = local.as_mut_ptr();
        let end = lvalue::reovim_lvalue_get(
            retired::var_runtime_host::lvalue(),
            arg,
            input,
            lp,
            false,
            false,
            0,
            2,
        );
        let mut result = ptr::null_mut();
        if !end.is_null() && !(*lp).name.is_null() {
            if !endchars.is_null()
                && !core::ffi::CStr::from_ptr(endchars.cast())
                    .to_bytes_with_nul()
                    .contains(&*whitespace(end))
            {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E18: Unexpected characters in :let".as_ptr().cast(),
                );
            } else {
                lvalue::reovim_lvalue_set(
                    retired::var_runtime_host::lvalue(),
                    lp,
                    end,
                    input,
                    copy,
                    constant,
                    op,
                );
                result = end;
            }
        }
        lvalue::reovim_lvalue_clear(retired::var_runtime_host::lvalue(), lp);
        result
    }
}
variable!(reovim_vars_let_one,(arg:*mut u8,input:*mut Value,copy:bool,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
    let_one(arg, input, copy, constant, endchars, op)
});
variable!(reovim_vars_let_vars,(start:*mut u8,input:*mut Value,copy:i32,semicolon:i32,count:i32,constant:i32,op:*const u8)->i32,{
    if *start != b'[' {
        return i32::from(!let_one(start, input, copy != 0, constant != 0, op, op).is_null());
    }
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
            let rest = reovim_tv_list_alloc(remaining as isize);
            while !item.is_null() {
                reovim_tv_list_append_tv(rest, ptr::addr_of!((*item).value));
                item = (*item).next;
            }
            (*rest).refs += 1;
            let mut tail = Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: rest },
            };
            arg = let_one(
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
    action: &VarAction,
    value: *mut LValue,
    end: *mut u8,
    command: *mut userfunc::ExCommand,
    deep: i32,
) -> i32 {
    unsafe {
        match action {
            VarAction::Native(callback) => callback(value, end, command, deep),
            VarAction::Unlet => parser::reovim_do_unlet_var(value, end, command.cast(), deep),
            VarAction::Lock => reovim_do_lock_var(value, end, command.cast(), deep),
        }
    }
}
unsafe fn unletlock(
    command: *mut userfunc::ExCommand,
    start: *mut u8,
    deep: i32,
    flags: i32,
    action: VarAction,
) {
    unsafe {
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
                if crate::value::expression::reovim_get_env_len((&mut arg as *mut *mut u8).cast())
                    == 0
                {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        super::eval_host::invarg(),
                        arg.sub(1),
                    );
                    return;
                }
                if !error
                    && (*command).skip == 0
                    && apply_action(&action, lp, arg, command, deep) == 0
                {
                    error = true;
                }
                end = arg;
            } else {
                end = lvalue::reovim_lvalue_get(
                    retired::var_runtime_host::lvalue(),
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
                    || (!matches!(*end, b' ' | b'\t')
                        && !super::eval_host::ends_command(i32::from(*end)))
                {
                    if !end.is_null() {
                        reovim_base::editor_globals::set_emsg_severe(1);
                        (crate::value::typval_retired::reovim_value_string_error)(
                            super::eval_host::trailing_arg(),
                            end,
                        );
                    }
                    if (*command).skip == 0 && !error {
                        lvalue::reovim_lvalue_clear(retired::var_runtime_host::lvalue(), lp);
                    }
                    break;
                }
                if !error
                    && (*command).skip == 0
                    && apply_action(&action, lp, end, command, deep) == 0
                {
                    error = true;
                }
                if (*command).skip == 0 {
                    lvalue::reovim_lvalue_clear(retired::var_runtime_host::lvalue(), lp);
                }
            }
            arg = whitespace(end);
            if super::eval_host::ends_command(i32::from(*arg)) {
                break;
            }
        }
        (*command).next = super::eval_host::next_command(arg);
    }
}
variable!(reovim_vars_unletlock,(command:*mut userfunc::ExCommand,start:*mut u8,deep:i32,flags:i32,callback:UnletCallback)->(),{
    unletlock(command, start, deep, flags, VarAction::Native(callback))
});

variable!(reovim_vars_ex_let,(command:*mut userfunc::ExCommand)->(),{
    let constant = (*command).index == crate::value::expression::evaluator::vars::retired::CMD_CONST;
    let mut arg = (*command).arg;
    let mut count = 0;
    let mut semicolon = 0;
    let end = reovim_skip_var_list(arg, &mut count, &mut semicolon, false);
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
            (crate::value::typval_retired::reovim_value_message)(retired::var_runtime_host::invalid_argument());
        } else if !super::eval_host::ends_command(i32::from(*arg)) {
            arg = list_arguments(command, arg, &mut first).cast_mut();
        } else if (*command).skip == 0 {
            for scope in 0..7 {
                list_scope_vars(scope, &mut first);
            }
        }
        (*command).next = super::eval_host::next_command(arg);
        return;
    }
    if *expr == b'=' && *expr.add(1) == b'<' && *expr.add(2) == b'<' {
        let list = heredoc(command, expr.add(3), false);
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
        reovim_base::editor_globals::add_emsg_skip(1);
    }
    let mut context = EvalArg::parsing();
    reovim_fill_evalarg_from_eap(
        &mut context,
        command.cast(),
        (*command).skip != 0,
    );
    let result = reovim_eval0(expr, &mut value, command.cast(), &mut context);
    if (*command).skip != 0 {
        reovim_base::editor_globals::add_emsg_skip(-1);
    }
    reovim_clear_evalarg(&mut context, command.cast());
    if (*command).skip == 0 && result != 0 {
        reovim_vars_let_vars(
            (*command).arg,
            &mut value,
            0,
            semicolon,
            count,
            i32::from(constant),
            op.as_ptr(),
        );
    }
    if result != 0 {
        crate::value::typval_retired::entry_tv_clear(&mut value);
    }
});

unsafe fn list_value(
    prefix: *const u8,
    name: *const u8,
    length: isize,
    kind: i32,
    mut text: *const u8,
    first: *mut i32,
) {
    unsafe {
        if *first != 0 {
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
            crate::message::reovim_msg_start();
        } else {
            crate::message::reovim_msg_putchar(10);
        }
        if *prefix != 0 {
            crate::message::reovim_msg_puts(prefix);
        }
        if !name.is_null() {
            crate::message::reovim_msg_puts_len(name, length, 0, false);
        }
        crate::message::reovim_msg_putchar(32);
        crate::message::reovim_msg_advance(22);
        let marker = match kind {
            NUMBER => b'#',
            FUNC | PARTIAL => b'*',
            LIST => b'[',
            DICT => b'{',
            _ => b' ',
        };
        crate::message::reovim_msg_putchar(i32::from(marker));
        if matches!(kind, LIST | DICT) && *text == marker {
            text = text.add(1);
        }
        crate::message::reovim_msg_outtrans(text, 0, false);
        if matches!(kind, FUNC | PARTIAL) {
            crate::message::reovim_msg_puts(c"()".as_ptr().cast());
        }
        if *first != 0 {
            crate::message::reovim_msg_clr_eos();
            *first = 0;
        }
    }
}
variable!(reovim_vars_list_value,(prefix:*const u8,name:*const u8,length:isize,kind:i32,text:*const u8,first:*mut i32)->(),{
    list_value(prefix, name, length, kind, text, first)
});
unsafe fn list_item(item: *mut DictItem, prefix: *const u8, first: *mut i32) {
    unsafe {
        let value = ptr::addr_of_mut!((*item).value);
        let text = parser::reovim_encode_tv2echo(value, ptr::null_mut());
        let key = ptr::addr_of!((*item).key).cast::<u8>();
        list_value(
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
variable!(reovim_vars_list_item,(item:*mut DictItem,prefix:*const u8,first:*mut i32)->(),{
    list_item(item, prefix, first)
});
variable!(reovim_vars_list_table,(table:*mut HashTable,prefix:*const u8,empty:i32,first:*mut i32)->(),{
    let mut remaining = (*table).used as i32;
    let mut slot = (*table).array;
    while remaining > 0 && !*crate::value::host::got_int() {
        let key = (*slot).key;
        slot = slot.add(1);
        if key.is_null() || key == crate::hashtab::removed() {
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
        if crate::message::reovim_message_filtered(filter.as_ptr()) {
            continue;
        }
        if empty != 0 || (*item).value.kind != STRING || !(*item).value.data.string.is_null() {
            list_item(item, prefix, first);
        }
    }
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeredocHeader<'a> {
    trim: bool,
    evaluate: bool,
    marker: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeredocHeaderError {
    TrailingArg(usize),
    LowercaseMarker,
    MissingMarker,
}

#[inline]
fn skip_ws_offset(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .position(|b| !matches!(b, b' ' | b'\t'))
            .unwrap_or(bytes.len() - start)
}

#[inline]
fn leading_ws_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

#[inline]
fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

/// Pure Safe Rust parser for `:let var =<< [trim] [eval] {marker}` heredoc headers.
fn parse_heredoc_header_bytes(
    header: &[u8],
    script: bool,
) -> Result<HeredocHeader<'_>, HeredocHeaderError> {
    let mut pos = skip_ws_offset(header, 0);
    let mut trim = false;
    let mut evaluate = false;
    loop {
        if header[pos..].starts_with(b"trim")
            && matches!(header.get(pos + 4), None | Some(b' ' | b'\t'))
        {
            pos = skip_ws_offset(header, pos + 4);
            trim = true;
            continue;
        }
        if header[pos..].starts_with(b"eval")
            && matches!(header.get(pos + 4), None | Some(b' ' | b'\t'))
        {
            pos = skip_ws_offset(header, pos + 4);
            evaluate = true;
            continue;
        }
        break;
    }
    let marker = if !matches!(header.get(pos), None | Some(b'"')) {
        let marker_start = skip_ws_offset(header, pos);
        let marker_end = marker_start
            + header[marker_start..]
                .iter()
                .position(|b| matches!(b, b' ' | b'\t'))
                .unwrap_or(header.len() - marker_start);
        let after_ws = skip_ws_offset(header, marker_end);
        if !matches!(header.get(after_ws), None | Some(b'"')) {
            return Err(HeredocHeaderError::TrailingArg(marker_end));
        }
        let m = &header[marker_start..marker_end];
        if !script && m.first().is_some_and(u8::is_ascii_lowercase) {
            return Err(HeredocHeaderError::LowercaseMarker);
        }
        m
    } else if script {
        b"."
    } else {
        return Err(HeredocHeaderError::MissingMarker);
    };
    Ok(HeredocHeader {
        trim,
        evaluate,
        marker,
    })
}

unsafe fn heredoc(command: *mut userfunc::ExCommand, cmd: *mut u8, script: bool) -> *mut List {
    // SAFETY: `command` and `cmd` obey the Native Ex heredoc ABI contract.
    unsafe {
        let mut line_arg = ptr::null_mut();
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        let inline = if let Some(nl_off) = cmd_bytes.iter().position(|&b| b == b'\n') {
            line_arg = cmd.add(nl_off + 1);
            *cmd.add(nl_off) = 0;
            true
        } else if (*command).getline.is_none() {
            (crate::value::typval_retired::reovim_value_message)(
                c"E991: Cannot use =<< here".as_ptr().cast(),
            );
            return ptr::null_mut();
        } else {
            false
        };
        let header_slice = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        let header = match parse_heredoc_header_bytes(header_slice, script) {
            Ok(h) => h,
            Err(HeredocHeaderError::TrailingArg(off)) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    super::eval_host::trailing_arg(),
                    cmd.add(off),
                );
                return ptr::null_mut();
            }
            Err(HeredocHeaderError::LowercaseMarker) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E221: Marker cannot start with lower case letter"
                        .as_ptr()
                        .cast(),
                );
                return ptr::null_mut();
            }
            Err(HeredocHeaderError::MissingMarker) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E172: Missing marker".as_ptr().cast(),
                );
                return ptr::null_mut();
            }
        };
        let mut marker_cstr = Vec::with_capacity(header.marker.len() + 1);
        marker_cstr.extend_from_slice(header.marker);
        marker_cstr.push(0);
        let cmdline_bytes = if header.trim {
            core::ffi::CStr::from_ptr((*(*command).command_line).cast()).to_bytes()
        } else {
            &[]
        };
        let marker_indent = if header.trim {
            leading_ws_len(cmdline_bytes)
        } else {
            0
        };
        let mut text_indent: Option<Vec<u8>> = None;
        let mut need_text_indent = header.trim;
        let mut failed = false;
        let mut line = ptr::null_mut::<u8>();
        let list = reovim_tv_list_alloc(0);
        loop {
            if inline {
                if *line_arg == 0 {
                    if !script {
                        (crate::value::typval_retired::reovim_value_string_error)(
                            c"E990: Missing end marker '%s'".as_ptr().cast(),
                            marker_cstr.as_ptr(),
                        );
                    }
                    break;
                }
                line = line_arg;
                let line_tail = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
                if let Some(nl_off) = line_tail.iter().position(|&b| b == b'\n') {
                    *line.add(nl_off) = 0;
                    line_arg = line.add(nl_off + 1);
                } else {
                    line_arg = line.add(line_tail.len());
                }
            } else {
                crate::allocation::xfree(line.cast());
                line = ((*command).getline.unwrap())(0, (*command).cookie, 0, false);
                if line.is_null() {
                    if !script {
                        (crate::value::typval_retired::reovim_value_string_error)(
                            c"E990: Missing end marker '%s'".as_ptr().cast(),
                            marker_cstr.as_ptr(),
                        );
                    }
                    break;
                }
            }
            let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
            let marker_offset =
                if marker_indent > 0 && line_bytes.starts_with(&cmdline_bytes[..marker_indent]) {
                    marker_indent
                } else {
                    0
                };
            if &line_bytes[marker_offset..] == header.marker {
                break;
            }
            if failed {
                continue;
            }
            if need_text_indent && !line_bytes.is_empty() {
                let indent_len = leading_ws_len(line_bytes);
                text_indent = Some(line_bytes[..indent_len].to_vec());
                need_text_indent = false;
            }
            let trim = text_indent
                .as_deref()
                .map_or(0, |indent| common_prefix_len(line_bytes, indent));
            let text = line.add(trim);
            if header.evaluate && (*command).skip == 0 {
                let expanded = parser::reovim_eval_all_expr_in_str(text);
                if expanded.is_null() {
                    failed = true;
                    continue;
                }
                reovim_tv_list_append_allocated_string(list, expanded);
            } else {
                reovim_tv_list_append_string(list, text, -1);
            }
        }
        if inline {
            (*command).next = line_arg;
        } else {
            crate::allocation::xfree(line.cast());
        }
        if failed {
            reovim_tv_list_free(list);
            ptr::null_mut()
        } else {
            list
        }
    }
}
variable!(reovim_vars_heredoc,(command:*mut userfunc::ExCommand,cmd:*mut u8,script:bool)->*mut List,{
    heredoc(command, cmd, script)
});

unsafe fn list_arguments(
    command: *mut userfunc::ExCommand,
    mut arg: *const u8,
    first: *mut i32,
) -> *const u8 {
    unsafe {
        let mut error = false;
        while !super::eval_host::ends_command(i32::from(*arg)) && !*crate::value::host::got_int() {
            if error || (*command).skip != 0 {
                arg = reovim_find_name_end(arg, ptr::null_mut(), ptr::null_mut(), 3);
                if !matches!(*arg, b' ' | b'\t') && !super::eval_host::ends_command(i32::from(*arg))
                {
                    reovim_base::editor_globals::set_emsg_severe(1);
                    (crate::value::typval_retired::reovim_value_string_error)(
                        super::eval_host::trailing_arg(),
                        arg,
                    );
                    break;
                }
            } else {
                let start = arg;
                let mut name = arg;
                let mut owned = ptr::null_mut();
                let length = reovim_get_name_len(&mut arg, &mut owned, true, true);
                if length <= 0 {
                    if length < 0 && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                        reovim_base::editor_globals::set_emsg_severe(1);
                        (crate::value::typval_retired::reovim_value_string_error)(super::eval_host::invarg(), arg);
                        break;
                    }
                    error = true;
                } else {
                    if !owned.is_null() {
                        name = owned;
                    }
                    let mut value = core::mem::MaybeUninit::<Value>::uninit();
                    let vp = value.as_mut_ptr();
                    if reovim_eval_variable(name, length, vp, ptr::null_mut(), true, false) == 0 {
                        error = true;
                    } else {
                        let subscript = arg;
                        if parser::reovim_handle_subscript(
                            &mut arg,
                            vp,
                            super::eval_host::evaluate_context(),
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
                                    list_scope_vars(scope, first);
                                } else {
                                    (crate::value::typval_retired::reovim_value_string_error)(
                                        c"E738: Can't list variables for %s".as_ptr().cast(),
                                        name,
                                    );
                                }
                            } else {
                                let text = parser::reovim_encode_tv2echo(vp, ptr::null_mut());
                                let used = if arg == subscript { name } else { start };
                                let name_length = if used == owned {
                                    garray::string_len(used) as isize
                                } else {
                                    arg.offset_from(used)
                                };
                                list_value(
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
variable!(reovim_vars_list_arguments,(command:*mut userfunc::ExCommand,arg:*const u8,first:*mut i32)->*const u8,{
    list_arguments(command, arg, first)
});

unsafe fn let_option(
    mut arg: *mut u8,
    input: *mut Value,
    constant: bool,
    endchars: *const u8,
    op: *const u8,
) -> *mut u8 {
    unsafe {
        if constant {
            (crate::value::typval_retired::reovim_value_message)(
                c"E996: Cannot lock an option".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        let mut index = 0;
        let mut flags = 0;
        let end = parser::reovim_find_option_var_end(
            (&mut arg as *mut *mut u8).cast(),
            &mut index,
            &mut flags,
        )
        .cast_mut();
        if end.is_null()
            || (!endchars.is_null()
                && !core::ffi::CStr::from_ptr(endchars.cast())
                    .to_bytes_with_nul()
                    .contains(&*whitespace(end)))
        {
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
                crate::options::reovim_get_tty_option(arg),
            )
        } else {
            core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                crate::options::reovim_get_option_value(index, flags),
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
                (crate::value::typval_retired::reovim_value_string_error)(
                    super::eval_host::unknown_option(),
                    arg,
                );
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
            new = reovim_tv_to_optval(input, index, arg, &mut error);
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
                        b'/' => crate::value::expression::reovim_num_divide(old, number),
                        b'%' => crate::value::expression::reovim_num_modulus(old, number),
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
                        crate::options::reovim_optval_free(core::mem::transmute::<
                            super::OptionValue,
                            crate::options::OptionValue,
                        >(old));
                    }
                }
            }
            let error = crate::options::reovim_set_option_value_handle_tty(
                arg,
                index,
                core::mem::transmute::<OptionValue, crate::options::OptionValue>(new),
                flags,
            );
            result = end;
            if !error.is_null() {
                (crate::value::typval_retired::reovim_value_message)(error);
            }
        }
        *end = saved;
        crate::options::reovim_optval_free(core::mem::transmute::<
            super::OptionValue,
            crate::options::OptionValue,
        >(current));
        crate::options::reovim_optval_free(core::mem::transmute::<
            super::OptionValue,
            crate::options::OptionValue,
        >(new));
        result
    }
}
variable!(reovim_vars_let_option,(arg:*mut u8,input:*mut Value,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
    let_option(arg, input, constant, endchars, op)
});

unsafe fn adopt_option_context(which: usize) {
    unsafe {
        let context =
            retired::get_option_sctx(*retired::var_runtime_host::expr_options().add(which));
        if !context.is_null() {
            ptr::copy_nonoverlapping(
                context.cast(),
                retired::var_runtime_host::script_context(),
                1,
            );
        }
    }
}
variable!(reovim_vars_charconvert,(from:*const u8,to:*const u8,input:*const u8,output:*const u8)->i32,{
    let saved = ptr::read(retired::var_runtime_host::script_context());
    for (index, text) in [from, to, input, output].into_iter().enumerate() {
        reovim_set_vim_var_string(*retired::var_runtime_host::expr_indices().add(index), text, -1);
    }
    adopt_option_context(0);
    let mut error = false;
    if reovim_eval_to_bool(
        *retired::var_runtime_host::charconvert_expr(),
        &mut error,
        ptr::null_mut(),
        false,
        true,
    ) {
        error = true;
    }
    for index in 0..4 {
        reovim_set_vim_var_string(*retired::var_runtime_host::expr_indices().add(index), ptr::null(), -1);
    }
    ptr::write(retired::var_runtime_host::script_context(), saved);
    i32::from(!error)
});
unsafe fn file_expression(input: *const u8, other: *const u8, output: *const u8, patch: bool) {
    unsafe {
        let saved = ptr::read(retired::var_runtime_host::script_context());
        let indices = [2, if patch { 5 } else { 4 }, 3];
        for (index, text) in indices.into_iter().zip([input, other, output]) {
            reovim_set_vim_var_string(
                *retired::var_runtime_host::expr_indices().add(index),
                text,
                -1,
            );
        }
        adopt_option_context(if patch { 2 } else { 1 });
        let result = parser::reovim_eval_expr_ext(
            if patch {
                *retired::var_runtime_host::patch_expr()
            } else {
                *retired::var_runtime_host::diff_expr()
            },
            ptr::null_mut(),
            true,
        );
        if !result.is_null() {
            crate::value::typval_retired::entry_tv_clear(result);
            crate::allocation::xfree(result.cast());
        }
        for index in indices {
            reovim_set_vim_var_string(
                *retired::var_runtime_host::expr_indices().add(index),
                ptr::null(),
                -1,
            );
        }
        ptr::write(retired::var_runtime_host::script_context(), saved);
    }
}
variable!(reovim_vars_diff,(input:*const u8,other:*const u8,output:*const u8)->(),{
    file_expression(input, other, output, false)
});
variable!(reovim_vars_patch,(input:*const u8,other:*const u8,output:*const u8)->(),{
    file_expression(input, other, output, true)
});
variable!(reovim_vars_spell_expr,(word:*const u8,expression:*mut u8)->*mut List,{
    let mut cursor = whitespace(expression);
    let saved = ptr::read(retired::var_runtime_host::script_context());
    let index = *retired::var_runtime_host::expr_indices().add(6);
    let mut old = core::mem::MaybeUninit::<Value>::uninit();
    reovim_prepare_vimvar(index, old.as_mut_ptr());
    reovim_set_vim_var_string(index, word, -1);
    if *retired::var_runtime_host::verbose() == 0 {
        reovim_base::editor_globals::add_emsg_off(1);
    }
    adopt_option_context(3);
    let mut result = core::mem::MaybeUninit::<Value>::uninit();
    let mut status = reovim_may_call_simple_func(cursor, result.as_mut_ptr());
    if status == 2 {
        status = reovim_eval1(
            &mut cursor,
            result.as_mut_ptr(),
            super::eval_host::evaluate_context(),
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
    if *retired::var_runtime_host::verbose() == 0 {
        reovim_base::editor_globals::add_emsg_off(-1);
    }
    crate::value::typval_retired::entry_tv_clear(slot(index));
    reovim_restore_vimvar(index, old.as_ptr());
    ptr::write(retired::var_runtime_host::script_context(), saved);
    list
});

variable!(reovim_vars_complete,(expand:*const c_void,index:i32)->*mut u8,{
    let state = retired::var_runtime_host::completion();
    if index == 0 {
        (*state).done = [0; 5];
    }
    let global = ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::global_dict()).table);
    for scope in 0..4 {
        let table = if scope == 0 {
            global
        } else {
            completion_table(scope as i32)
        };
        if (*state).done[scope] < (*table).used {
            let done = (*state).done[scope];
            (*state).done[scope] = done + 1;
            (*state).item = if done == 0 {
                (*table).array
            } else {
                (*state).item.add(1)
            };
            while (*(*state).item).key.is_null() || (*(*state).item).key == crate::hashtab::removed() {
                (*state).item = (*state).item.add(1);
            }
            let key = (*(*state).item).key;
            let prefix = match scope {
                0 => b'g',
                1 => b'b',
                2 => b'w',
                _ => b't',
            };
            if scope == 0
                && !core::ffi::CStr::from_ptr(
                    retired::reovim_vars_completion_pattern(expand).cast(),
                )
                .to_bytes()
                .starts_with(b"g:")
            {
                return key.cast_mut();
            }
            return parser::reovim_cat_prefix_varname(i32::from(prefix), key);
        }
    }
    if (*state).done[4] < retired::VIMVAR_COUNT {
        let index = (*state).done[4];
        (*state).done[4] = index + 1;
        return parser::reovim_cat_prefix_varname(
            i32::from(b'v'),
            (*retired::var_runtime_host::vimvars().add(index)).name,
        );
    }
    crate::allocation::xfree((*retired::var_runtime_host::prefix_buffer()).cast());
    *retired::var_runtime_host::prefix_buffer() = ptr::null_mut();
    *retired::var_runtime_host::prefix_capacity() = 0;
    ptr::null_mut()
});
variable!(reovim_vars_delete_menutrans,()->(),{
    let table = ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::global_dict()).table);
    crate::hashtab::reovim_hash_lock(table);
    let mut remaining = (*table).used;
    let mut item = (*table).array;
    while remaining > 0 {
        let key = (*item).key;
        if !key.is_null() && key != crate::hashtab::removed() {
            remaining -= 1;
            if core::ffi::CStr::from_ptr(key.cast())
                .to_bytes()
                .starts_with(b"menutrans_")
            {
                reovim_vars_delete(table, item);
            }
        }
        item = item.add(1);
    }
    crate::hashtab::reovim_hash_unlock_full(table);
});

variable_abi!(reovim_vars_new_script,(index:i32)->(),{
    let script = crate::allocation::xcalloc(1, core::mem::size_of::<ScriptVars>()).cast::<ScriptVars>();
    reovim_init_var_dict(
        ptr::addr_of_mut!((*script).dict),
        ptr::addr_of_mut!((*script).item).cast(),
        1,
    );
    retired::reovim_vars_store_script(index, script);
});
variable!(reovim_vars_assert_error,(array:*const GArray)->(),{
    let index = *retired::var_runtime_host::init_indices().add(5);
    let value = slot(index);
    if (*value).kind != LIST || (*value).data.list.is_null() {
        reovim_set_vim_var_list(index, reovim_tv_list_alloc(1));
    }
    reovim_tv_list_append_string((*slot(index)).data.list,
        (*array).data,
        (*array).len as isize,
    );
});

variable!(reovim_vars_ex_unlet,(command:*mut userfunc::ExCommand)->(),{
    unletlock(
        command,
        (*command).arg,
        0,
        if (*command).force != 0 { crate::value::expression::evaluator::vars::retired::GLV_QUIET } else { 0 },
        VarAction::Unlet,
    )
});
variable!(reovim_vars_ex_lock,(command:*mut userfunc::ExCommand)->(),{
    let mut arg = (*command).arg;
    let deep = if (*command).force != 0 {
        -1
    } else if (*arg).is_ascii_digit() {
        let value =
            crate::value::expression::text::reovim_getdigits_int(&mut arg, false, -1);
        arg = whitespace(arg);
        value
    } else {
        2
    };
    unletlock(command, arg, deep, 0, VarAction::Lock)
});
variable!(reovim_vars_list_global,(first:*mut i32)->(),{
    reovim_vars_list_table(
        ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::global_dict()).table),
        c"".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_vim,(first:*mut i32)->(),{
    reovim_vars_list_table(
        ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::vim_dict()).table),
        c"v:".as_ptr().cast(),
        0,
        first,
    )
});
variable!(reovim_vars_list_script,(first:*mut i32)->(),{
    let id = (*retired::var_runtime_host::script_context()).id;
    if id > 0 && id <= *super::eval_host::script_count() {
        reovim_vars_list_table(
            ptr::addr_of_mut!((*crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id)).table),
            c"s:".as_ptr().cast(),
            0,
            first,
        );
    }
});
variable!(reovim_vars_list_buffer,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b'b'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"b:".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_window,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b'w'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"w:".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_tab,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b't'));
    reovim_vars_list_table(
        ptr::addr_of_mut!((*dict).table),
        c"t:".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_gettabwinvar,(args:*mut Value,result:*mut Value)->(),{
    reovim_getwinvar(args, result, 1)
});
variable!(reovim_vars_getwinvar,(args:*mut Value,result:*mut Value)->(),{
    reovim_getwinvar(args, result, 0)
});
variable!(reovim_vars_settabwinvar,(args:*mut Value)->(),{
    reovim_setwinvar(args, 1)
});
variable!(reovim_vars_setwinvar,(args:*mut Value)->(),{
    reovim_setwinvar(args, 0)
});
variable!(reovim_vars_getbufvar,(args:*mut Value,result:*mut Value)->(),{
    let mut storage = [0u8; 65];
    let name = reovim_tv_get_string_buf_chk(args.add(1), storage.as_mut_ptr());
    // tv_get_buf_from_arg(): rejects non-number/string arguments and resolves "%", "#", "$" and patterns.
    let buffer = crate::value::buffer::buf_arg(args);
    reovim_get_var_from(
        name,
        result,
        args.add(2),
        i32::from(b'b'),
        *super::eval_host::current_tab(),
        *super::eval_host::current_window(),
        buffer,
    )
});

#[inline]
pub(crate) unsafe fn completion_table(a0: i32) -> *mut HashTable {
    unsafe {
        let dict = if a0 == 1 || a0 == 2 {
            let window = crate::value::window::control::reovim_prevwin_curwin();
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
            *(*crate::value::window::host::current_tab())
                .cast::<u8>()
                .add(crate::value::window::TAB_VARS)
                .cast::<*mut Dict>()
        };
        core::ptr::addr_of_mut!((*dict).table)
    }
}

pub use self::{
    reovim_vars_get_global_dict as get_globvar_dict,
    reovim_vars_get_global_table as get_globvar_ht, reovim_vars_get_list as get_vim_var_list,
    reovim_vars_set_number as set_vim_var_nr,
};

#[cfg(test)]
mod vars_safe_tests {
    use super::{
        CmdArgOpts, HeredocHeader, HeredocHeaderError, common_prefix_len, format_cmdarg_bytes,
        leading_ws_len, parse_heredoc_header_bytes,
    };

    #[test]
    fn format_cmdarg_bytes_encodes_all_flags_in_vim_order() {
        assert_eq!(
            format_cmdarg_bytes(CmdArgOpts {
                force_binary: 1,
                read_edit: true,
                file_format: 117,
                encoding: Some(b"utf-8"),
                bad_char: -1,
                mkdir: true,
            }),
            b" ++bin ++edit ++ff=unix ++enc=utf-8 ++bad=keep ++p"
        );
        assert_eq!(
            format_cmdarg_bytes(CmdArgOpts {
                force_binary: 2,
                read_edit: false,
                file_format: 100,
                encoding: None,
                bad_char: -2,
                mkdir: false,
            }),
            b" ++nobin ++ff=dos ++bad=drop"
        );
        assert_eq!(
            format_cmdarg_bytes(CmdArgOpts {
                force_binary: 0,
                read_edit: false,
                file_format: 109,
                encoding: None,
                bad_char: i32::from(b'?'),
                mkdir: false,
            }),
            b" ++ff=mac ++bad=?"
        );
    }

    #[test]
    fn parse_heredoc_header_handles_flags_comments_and_errors() {
        assert_eq!(
            parse_heredoc_header_bytes(b"  trim eval END \" comment", false),
            Ok(HeredocHeader {
                trim: true,
                evaluate: true,
                marker: b"END",
            })
        );
        assert_eq!(
            parse_heredoc_header_bytes(b"   ", true),
            Ok(HeredocHeader {
                trim: false,
                evaluate: false,
                marker: b".",
            })
        );
        assert_eq!(
            parse_heredoc_header_bytes(b"   ", false),
            Err(HeredocHeaderError::MissingMarker)
        );
        assert_eq!(
            parse_heredoc_header_bytes(b"end", false),
            Err(HeredocHeaderError::LowercaseMarker)
        );
        assert_eq!(
            parse_heredoc_header_bytes(b"END extra", false),
            Err(HeredocHeaderError::TrailingArg(3))
        );
    }

    #[test]
    fn indent_helpers_measure_whitespace_and_common_prefix() {
        assert_eq!(leading_ws_len(b" \t  hello"), 4);
        assert_eq!(leading_ws_len(b"hello"), 0);
        assert_eq!(common_prefix_len(b"  \tfoo", b"  \t "), 3);
        assert_eq!(common_prefix_len(b"foo", b"  "), 0);
    }
}
