//! Variable assignment preserves diagnostic order and watcher ownership.
use super::iteration::{ListItemRef, ListWalk, idle_watch};
use super::lvalue::{LValue, LvalueError};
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
const VV_LUA_INDEX: i32 = 101;

/// Vimscript variable scope namespaces (`g:`, `b:`, `w:`, `t:`, `s:`, `l:`, `v:`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarScope {
    Global,
    Buffer,
    Window,
    Tab,
    Script,
    Func,
    Vim,
}

impl VarScope {
    const ALL: [Self; 7] = [
        Self::Global,
        Self::Buffer,
        Self::Window,
        Self::Tab,
        Self::Script,
        Self::Func,
        Self::Vim,
    ];

    /// Parses a two-byte scope prefix such as `b"g:"` or `b"v:"`.
    #[inline]
    fn from_scope_prefix(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"g:" => Some(Self::Global),
            b"b:" => Some(Self::Buffer),
            b"w:" => Some(Self::Window),
            b"t:" => Some(Self::Tab),
            b"s:" => Some(Self::Script),
            b"l:" => Some(Self::Func),
            b"v:" => Some(Self::Vim),
            _ => None,
        }
    }

    #[inline]
    fn completion_prefix(scope_index: usize) -> u8 {
        match scope_index {
            0 => b'g',
            1 => b'b',
            2 => b'w',
            _ => b't',
        }
    }
}

/// Parsed `:let` / `:const` assignment operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Concat,
    Heredoc,
}

impl AssignOp {
    /// Parses an assignment operator at the start of `bytes`, returning `(op, consumed_bytes)`.
    #[inline]
    fn parse_ex_let(bytes: &[u8]) -> Option<(Self, usize)> {
        if bytes.starts_with(b"=<<") {
            return Some((Self::Heredoc, 3));
        }
        if bytes.starts_with(b"..=") {
            return Some((Self::Concat, 3));
        }
        if bytes.first() == Some(&b'=') {
            return Some((Self::Assign, 1));
        }
        if bytes.get(1) == Some(&b'=') {
            let op = match bytes[0] {
                b'+' => Self::Add,
                b'-' => Self::Sub,
                b'*' => Self::Mul,
                b'/' => Self::Div,
                b'%' => Self::Mod,
                b'.' => Self::Concat,
                _ => return None,
            };
            return Some((op, 2));
        }
        None
    }

    #[inline]
    const fn op_cstr(self) -> [u8; 2] {
        match self {
            Self::Assign | Self::Heredoc => [b'=', 0],
            Self::Add => [b'+', 0],
            Self::Sub => [b'-', 0],
            Self::Mul => [b'*', 0],
            Self::Div => [b'/', 0],
            Self::Mod => [b'%', 0],
            Self::Concat => [b'.', 0],
        }
    }
}

/// Returns the single-byte type marker printed before a variable value by `:let`.
#[inline]
const fn value_list_marker(kind: i32) -> u8 {
    match kind {
        NUMBER => b'#',
        FUNC | PARTIAL => b'*',
        LIST => b'[',
        DICT => b'{',
        _ => b' ',
    }
}

/// Maps a raw `VimVar.flags` bitfield to its `DictItem.flags` byte.
#[inline]
const fn vimvar_item_flags(raw_flags: i8) -> u8 {
    if raw_flags & 2 != 0 {
        1 | 4
    } else if raw_flags & 4 != 0 {
        2 | 4
    } else {
        4
    }
}

/// Returns `true` when `__NVIM_STARTREASON` indicates a restart.
#[inline]
fn is_restart_reason(bytes: &[u8]) -> bool {
    bytes == b"restart" || bytes == b"restart!"
}

/// Formats `prefix + key` into a NUL-terminated filter buffer, truncating to 1024 bytes.
#[inline]
fn format_filter_key(prefix: &[u8], key: &[u8], buf: &mut [u8; 1025]) -> usize {
    let prefix_len = prefix.len().min(1024);
    buf[..prefix_len].copy_from_slice(&prefix[..prefix_len]);
    let key_len = key.len().min(1024 - prefix_len);
    buf[prefix_len..prefix_len + key_len].copy_from_slice(&key[..key_len]);
    buf[prefix_len + key_len] = 0;
    prefix_len + key_len
}

/// Clamps a numeric result into Vim's tri-state boolean option encoding (`0`, `1`, `-1`).
#[inline]
const fn clamp_bool_option(value: i64) -> i32 {
    if value == 0 {
        0
    } else if value >= 1 {
        1
    } else {
        -1
    }
}

/// RAII guard that restores `current_sctx` on drop.
struct ScriptContextGuard {
    saved: parser::ScriptContext,
}

impl ScriptContextGuard {
    #[inline]
    const fn new(saved: parser::ScriptContext) -> Self {
        Self { saved }
    }
}

impl Drop for ScriptContextGuard {
    fn drop(&mut self) {
        // SAFETY: `script_context()` remains valid for the lifetime of this guard.
        unsafe {
            ptr::write(retired::var_runtime_host::script_context(), self.saved);
        }
    }
}

/// RAII guard that increments `emsg_skip` when active and decrements it on drop.
struct EmsgSkipGuard {
    active: bool,
}

impl EmsgSkipGuard {
    fn new(active: bool) -> Self {
        if active {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        Self { active }
    }
}

impl Drop for EmsgSkipGuard {
    fn drop(&mut self) {
        if self.active {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
    }
}

/// RAII guard that increments `emsg_off` when active and decrements it on drop.
struct EmsgOffGuard {
    active: bool,
}

impl EmsgOffGuard {
    fn new(active: bool) -> Self {
        if active {
            reovim_base::editor_globals::add_emsg_off(1);
        }
        Self { active }
    }
}

impl Drop for EmsgOffGuard {
    fn drop(&mut self) {
        if self.active {
            reovim_base::editor_globals::add_emsg_off(-1);
        }
    }
}

/// RAII guard that unlocks a locked `HashTable` on drop.
struct HashTableLockGuard(*mut HashTable);

impl Drop for HashTableLockGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was locked before creating this guard and remains valid until drop.
        unsafe {
            crate::hashtab::reovim_hash_unlock_full(self.0);
        }
    }
}

/// RAII guard that restores a temporarily overwritten byte on drop.
struct ByteRestoreGuard {
    ptr: *mut u8,
    saved: u8,
}

impl Drop for ByteRestoreGuard {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` remains valid for writes for the lifetime of this guard.
        unsafe {
            *self.ptr = self.saved;
        }
    }
}

/// RAII wrapper around `OptionValue` that frees its owned payload on drop.
struct OwnedOptionValue(OptionValue);

impl OwnedOptionValue {
    const fn empty() -> Self {
        Self(OptionValue {
            kind: -1,
            data: OptionData {
                string: NativeString {
                    data: ptr::null_mut(),
                    len: 0,
                },
            },
        })
    }

    const fn from_raw(val: OptionValue) -> Self {
        Self(val)
    }

    fn replace(&mut self, next: OptionValue) {
        *self = Self::from_raw(next);
    }
}

impl Drop for OwnedOptionValue {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid `OptionValue` with identical layout to `crate::options::OptionValue`.
        unsafe {
            crate::options::reovim_optval_free(core::mem::transmute::<
                super::OptionValue,
                crate::options::OptionValue,
            >(self.0));
        }
    }
}

#[inline]
const fn dict_table(dict: *mut Dict) -> *mut HashTable {
    dict.wrapping_byte_add(offset_of!(Dict, table)).cast()
}

#[inline]
const fn dict_item_from_key(key: *const u8) -> *mut DictItem {
    key.wrapping_byte_sub(offset_of!(DictItem, key))
        .cast_mut()
        .cast()
}

#[inline]
fn dict_is_watched(dict: &Dict) -> bool {
    !ptr::eq(dict.watchers.next, &dict.watchers)
}

#[inline]
fn is_ws_or_cmd_end(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t') || super::eval_host::ends_command(i32::from(byte))
}

#[inline]
fn slot(index: i32) -> *mut Value {
    retired::var_runtime_host::vimvars()
        .wrapping_add(index as usize)
        .wrapping_byte_add(offset_of!(VimVar, item) + offset_of!(VimItem, value))
        .cast()
}
#[path = "vars_retired.rs"]
pub mod retired;

macro_rules! variable {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
        pub unsafe extern "C" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Caller upholds the native variable ABI and evaluator host contract.
            unsafe { $body }
        }
    };
}
variable!(reovim_vars_set_const,(name:*const u8,length:usize,input:*mut Value,copy:bool,is_const:bool)->(),{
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
        let watched = dict
            .as_ref()
            .is_some_and(dict_is_watched);
        let key_length = length - key.offset_from(name) as usize;
        let mut item = find_var_in_ht(e, table, 0, key, key_length, 1);
        if item.is_null() {
            item = userfunc::reovim_user_find_var_in_scoped_ht(name, length, 1);
        }
        if matches!((*input).kind, FUNC | PARTIAL) && var_wrong_func_name(e, name, item.is_null()) {
            return;
        }
        let mut old = lvalue::OwnedValue::empty();
        if !item.is_null() {
            if is_const {
                safe_tv::emit_error(c"E995: Cannot modify existing variable");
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
            if table == dict_table(super::eval_host::vim_dict())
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
                (*item).value.clone_into(&mut *old.as_mut_ptr());
            }
            (*item).value.clear();
        } else {
            if table == dict_table(super::eval_host::vim_dict())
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
            (*input).clone_into(&mut (*item).value);
        } else {
            (*item).value = *input;
            (*item).value.lock = 0;
            *input = Value::unknown();
        }
        if watched {
            crate::value::expression::reovim_tv_dict_watcher_notify(
                dict,
                ptr::addr_of!((*item).key).cast(),
                ptr::addr_of_mut!((*item).value),
                old.as_mut_ptr(),
            );
        }
        if is_const {
            crate::value::typval_retired::entry_tv_item_lock(
                ptr::addr_of_mut!((*item).value),
                100,
                true,
                true,
            );
        }
});
variable!(reovim_vars_set,(name:*const u8,length:usize,input:*mut Value,copy:bool)->(),{
    reovim_vars_set_const(name, length, input, copy, false)
});
variable!(reovim_vars_internal_string,(name:*const u8,text:*mut u8)->(),{
    let mut input = Value {
        kind: STRING,
        lock: 0,
        data: Payload { string: text },
    };
    reovim_vars_set_const(name, garray::string_len(name), &mut input, true, false)
});

/// Returns `true` when `g:` is locked or watched, or when `g:actual_curbuf` / `g:actual_curwin`
/// carries any lock/read-only flag, so deferred `do_unlet` in statusline evaluation must fall back
/// to immediate per-item unlet for exact C parity.
pub fn global_actual_cur_needs_immediate_unlet() -> bool {
    // SAFETY: Caller guarantees `host`, its evaluator, and the global `g:` dict/hashtab are valid
    // on the main thread.
    let Some(dict) =
        (unsafe { crate::value::expression::evaluator::eval_host::global_dict().as_ref() })
    else {
        return true;
    };
    if dict.lock != 0 || dict_is_watched(dict) {
        return true;
    }
    [b"actual_curbuf".as_slice(), b"actual_curwin".as_slice()]
        .into_iter()
        .filter_map(|name| dict.find_item(name))
        // Normal allocated dict entries have flags == DI_FLAGS_ALLOC (16).
        .any(|item| item.value.lock != 0 || (item.flags & !16) != 0)
}
pub extern "C" fn reovim_vars_get_global_dict() -> *mut Dict {
    crate::value::expression::evaluator::eval_host::global_dict()
}
pub extern "C" fn reovim_vars_get_global_table() -> *mut HashTable {
    dict_table(crate::value::expression::evaluator::eval_host::global_dict())
}
pub extern "C" fn reovim_vars_get_vim_dict() -> *mut Dict {
    crate::value::expression::evaluator::eval_host::vim_dict()
}
variable!(reovim_vars_get_name,(index:i32)->*mut u8,{
    (*retired::var_runtime_host::vimvars().add(index as usize)).name
});
pub extern "C" fn reovim_vars_get_value(index: i32) -> *mut Value {
    slot(index)
}
/// Reads the numeric value of a `v:` variable by bounds-checked table index.
#[inline]
pub fn vim_var_number(index: i32) -> i64 {
    let Ok(idx) = usize::try_from(index) else {
        return 0;
    };
    if idx >= retired::VIMVAR_COUNT {
        return 0;
    }
    // SAFETY: `idx < retired::VIMVAR_COUNT`, so `slot(index)` points to a live `VimVar` `Value`.
    unsafe { (*slot(index)).data.number }
}
pub extern "C" fn reovim_vars_get_number(index: i32) -> i64 {
    vim_var_number(index)
}
variable!(reovim_vars_get_list,(index:i32)->*mut List,{
    (*slot(index)).data.list
});
variable!(reovim_vars_get_dict,(index:i32)->*mut Dict,{
    (*slot(index)).data.dict
});
/// The partial that `v:lua` holds, which stands for "a Lua function".
pub(super) fn lua_partial() -> *mut Partial {
    // SAFETY: `v:lua` has its slot from the start, and always holds a partial.
    unsafe { (*slot(VV_LUA_INDEX)).data.pointer.cast() }
}
variable!(reovim_vars_set_value,(index:i32,input:*mut Value)->(),{
    let output = &mut *slot(index);
    output.clear();
    (*input).clone_into(output);
});
variable!(reovim_vars_set_type,(index:i32,kind:i32)->(),{
    (*slot(index)).kind = kind
});
variable!(reovim_vars_set_number,(index:i32,value:i64)->(),{
    let output = &mut *slot(index);
    output.clear();
    output.data.number = value;
});
variable!(reovim_vars_set_bool,(index:i32,value:i32)->(),{
    let output = &mut *slot(index);
    output.clear();
    output.kind = BOOL;
    output.data.small = value;
});
variable!(reovim_vars_set_special,(index:i32,value:i32)->(),{
    let output = &mut *slot(index);
    output.clear();
    output.kind = SPECIAL;
    output.data.small = value;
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
    let indices = core::slice::from_raw_parts(retired::var_runtime_host::reset_indices(), 6);
    for &idx in indices {
        reovim_set_vim_var_string(idx, ptr::null(), -1);
    }
});

fn list_scope_vars(scope: VarScope, first: &mut i32) {
    // SAFETY: `first` is a valid mutable `i32` reference on the editor main thread.
    unsafe {
        match scope {
            VarScope::Global => reovim_vars_list_global(first),
            VarScope::Buffer => reovim_vars_list_buffer(first),
            VarScope::Window => reovim_vars_list_window(first),
            VarScope::Tab => reovim_vars_list_tab(first),
            VarScope::Script => reovim_vars_list_script(first),
            VarScope::Func => userfunc::reovim_user_list_func_vars(first),
            VarScope::Vim => reovim_vars_list_vim(first),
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
    let value = dict_item_from_key((*item).key);
    crate::hashtab::reovim_hash_remove_full(table, item);
    (*value).value.clear();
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
        safe_tv::emit_error(
            c"E5700: Expression from 'spellsuggest' must yield lists with exactly two values",
        );
        return -1;
    }
    *word = reovim_tv_list_find_str(list, 0);
    if (*word).is_null() {
        return -1;
    }
    reovim_tv_list_find_nr(list, -1, ptr::null_mut()) as i32
});

use self::reovim_vars_set_number as number;
variable!(reovim_vars_init,()->(),{
    reovim_init_var_dict(super::eval_host::global_dict(), retired::var_runtime_host::global_scope(), 2);
    reovim_init_var_dict(super::eval_host::vim_dict(), retired::var_runtime_host::vim_scope(), 1);
    (*super::eval_host::vim_dict()).lock = 2;
    crate::hashtab::reovim_hash_init(super::eval_host::compat_table());
    let vimvars = core::slice::from_raw_parts_mut(
        retired::var_runtime_host::vimvars(),
        retired::VIMVAR_COUNT,
    );
    let vim_table = dict_table(super::eval_host::vim_dict());
    for variable in vimvars {
        let name_bytes = core::ffi::CStr::from_ptr(variable.name.cast()).to_bytes_with_nul();
        debug_assert!(name_bytes.len() <= variable.item.key.len());
        variable.item.key[..name_bytes.len()].copy_from_slice(name_bytes);
        let flags = variable.flags;
        variable.item.flags = vimvar_item_flags(flags);
        if variable.item.value.kind != UNKNOWN {
            crate::hashtab::reovim_hash_add(vim_table, variable.item.key.as_mut_ptr());
        }
        if flags & 1 != 0 {
            crate::hashtab::reovim_hash_add(super::eval_host::compat_table(), variable.item.key.as_mut_ptr());
        }
    }
    let indices = core::slice::from_raw_parts(retired::var_runtime_host::init_indices(), 12);
    let version = crate::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version();
    number(indices[0], i64::from(version));
    number(
        indices[1],
        i64::from(
            version
                .wrapping_mul(10000)
                .wrapping_add(crate::upcalls_l4_eval::reovim_upcall_l4e_highest_patch()),
        ),
    );
    let Some(types) = Dict::alloc_new(0) else {
        std::process::abort();
    };
    let msgpack_names =
        core::slice::from_raw_parts(retired::var_runtime_host::msgpack_names(), 8);
    let msgpack_lists =
        core::slice::from_raw_parts_mut(retired::var_runtime_host::msgpack_lists(), 8);
    for (&key, list_slot) in msgpack_names.iter().zip(msgpack_lists.iter_mut()) {
        let Some(list) = List::alloc_new(0) else {
            std::process::abort();
        };
        list.lock = 2;
        list.refs += 1;
        let item = reovim_tv_dict_item_alloc_len(key, garray::string_len(key));
        (*item).flags |= 1 | 4;
        (*item).value = Value {
            kind: LIST,
            lock: 0,
            data: Payload { list },
        };
        *list_slot = list;
        if reovim_tv_dict_add(types, item) == 0 {
            std::process::abort();
        }
    }
    types.lock = 2;
    reovim_set_vim_var_dict(indices[2], types);
    for &idx in &indices[3..=4] {
        let Some(dict) = Dict::alloc_with_lock(2) else {
            std::process::abort();
        };
        reovim_set_vim_var_dict(idx, dict);
    }
    reovim_set_vim_var_list(indices[5], reovim_tv_list_alloc(-1));
    // Data-only seed descriptors retain the original initialization order and tags.
    let seeds = core::slice::from_raw_parts(retired::var_runtime_host::seeds(), 16);
    for (index, seed) in seeds.iter().enumerate() {
        if index == 4 {
            reovim_set_vim_var_string(indices[6], c"normal".as_ptr().cast(), 6);
        }
        let output = &mut *slot(seed.index);
        output.clear();
        if seed.kind == NUMBER {
            output.set_number(seed.value);
        } else {
            output.kind = seed.kind;
            output.data.small = seed.value as i32;
        }
    }
    number(indices[7], i64::MAX);
    number(indices[8], i64::MIN);
    number(indices[9], 64);
    number(indices[10], i64::from(i32::MAX));
    number(
        indices[11],
        i64::from((reovim_base::editor_globals::sc_col()).wrapping_sub(1)),
    );
    let partial = crate::allocation::xcalloc(1, core::mem::size_of::<Partial>()).cast::<Partial>();
    (*partial).name = crate::allocation::xcalloc(1, 1).cast();
    (*partial).refs = 1;
    (*slot(VV_LUA_INDEX)).data.pointer = partial.cast();
    parser::reovim_set_reg_var(0);
    let env = c"__NVIM_STARTREASON".as_ptr().cast();
    let reason = crate::environment::reovim_os_getenv_noalloc(env).cast_const();
    if !reason.is_null() {
        let reason_bytes = core::ffi::CStr::from_ptr(reason.cast()).to_bytes();
        if is_restart_reason(reason_bytes) {
            reovim_set_vim_var_string(indices[6], reason, -1);
        }
    }
    if crate::environment::reovim_os_env_exists(env, false) {
        crate::environment::reovim_os_unsetenv(env);
    }
});
variable!(reovim_vars_clear_all,()->(),{
    let vimvars = core::slice::from_raw_parts_mut(
        retired::var_runtime_host::vimvars(),
        retired::VIMVAR_COUNT,
    );
    for variable in vimvars {
        let value = &mut variable.item.value;
        if value.kind == STRING {
            crate::allocation::xfree(value.data.string.cast());
            value.data.string = ptr::null_mut();
        } else if value.kind == LIST {
            reovim_tv_list_unref(value.data.list);
            value.data.list = ptr::null_mut();
        }
    }
    (crate::value::typval_retired::reovim_value_partial_unref)(
        (*slot(VV_LUA_INDEX)).data.pointer,
    );
    (*slot(VV_LUA_INDEX)).data.pointer = ptr::null_mut();
    let vim_table = dict_table(super::eval_host::vim_dict());
    crate::hashtab::reovim_hash_clear(vim_table);
    crate::hashtab::reovim_hash_init(vim_table);
    crate::hashtab::reovim_hash_clear(super::eval_host::compat_table());
    reovim_vars_clear_ext(dict_table(super::eval_host::global_dict()), true);
    for id in 1..=*super::eval_host::script_count() {
        let dict = crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id);
        reovim_vars_clear_ext(dict_table(dict), true);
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
    let output = crate::value::duplicate_bytes(&formatted);
    (*value).data.string = output;
    old
});

// `origin` is the List item that `input` is a copy of.
variable!(reovim_vars_let_one,(arg:*mut u8,input:*mut Value,origin:Option<&ListItemRef<'_>>,copy:bool,constant:bool,endchars:*const u8,op:*const u8,command:Option<&userfunc::ExCommand>)->*mut u8,{
    match *arg {
        b'$' => {
            return parser::reovim_ex_let_env(arg, input, constant, endchars, op);
        }
        b'&' => return reovim_vars_let_option(arg, input, constant, endchars, op),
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
    let mut cursor = Cursor::new(
command_text(command, arg).unwrap_or_else(|| CStr::from_ptr(arg.cast())));
    let Ok(target) = lvalue::get_lval(&mut cursor, lvalue::Purpose::Assign(&*input), 0, 2) else {
        return ptr::null_mut();
    };
    if !endchars.is_null()
        && !core::ffi::CStr::from_ptr(endchars.cast())
            .to_bytes_with_nul()
            .contains(&cursor.peek_after_white())
    {
        safe_tv::emit_error(c"E18: Unexpected characters in :let");
        return ptr::null_mut();
    }
    // What the script in an index left in the item is what gets assigned.
    if target.ran_script && let Some(value) = origin.and_then(|origin| origin.value()) {
        safe_tv::clear_val(&mut *input);
        safe_tv::copy_temporary(value, &mut *input);
    }
    let op = (!op.is_null()).then(|| core::ffi::CStr::from_ptr(op.cast()));
    target.assign(&mut *input, copy, constant, op);
    arg.add(cursor.pos())
});
variable!(reovim_vars_let_vars,(start:*mut u8,input:*mut Value,copy:i32,semicolon:i32,count:i32,constant:i32,op:*const u8,command:Option<&userfunc::ExCommand>)->i32,{
    reovim_vars_let_from(start, input, None, copy, semicolon, count, constant, op, command)
});
variable!(reovim_vars_let_from,(start:*mut u8,input:*mut Value,origin:Option<&ListItemRef<'_>>,copy:i32,semicolon:i32,count:i32,constant:i32,op:*const u8,command:Option<&userfunc::ExCommand>)->i32,{
    if *start != b'[' {
        return i32::from(!reovim_vars_let_one(start, input, origin, copy != 0, constant != 0, op, op, command).is_null());
    }
    if (*input).kind != LIST {
        safe_tv::emit_error(c"E714: List required");
        return 0;
    }
    let list = (*input).data.list;
    let length = if list.is_null() { 0 } else { (*list).len };
    if semicolon == 0 && count < length {
        safe_tv::emit_error(c"E687: Less targets than List items");
        return 0;
    }
    if count - semicolon > length {
        safe_tv::emit_error(c"E688: More targets than List items");
        return 0;
    }
    // The index of a target can run a script that removes items from the List.
    let mut watch = idle_watch();
    let mut walk = ListWalk::new(lvalue::OwnedValue::copy_of(&*input), &mut watch);
    let mut remaining = length as usize;
    let mut arg = start;
    while *arg != b']' {
        let current = walk.as_ref().and_then(|walk| Some((walk.position(), walk.current()?)));
        let Some((position, (mut value, item))) = current else {
            safe_tv::emit_error(c"E688: More targets than List items");
            return 0;
        };
        arg = reovim_vars_let_one(
            whitespace(arg.add(1)),
            value.as_mut_ptr(),
            Some(&item),
            false,
            constant != 0,
            c",;]".as_ptr().cast(),
            op,
            command,
        );
        if arg.is_null() {
            return 0;
        }
        remaining = remaining.saturating_sub(1);
        if let Some(walk) = &mut walk {
            walk.advance_from(position);
        }
        arg = whitespace(arg);
        if *arg == b';' {
            let Some(rest) = List::alloc_new(remaining as isize) else {
                return 0;
            };
            if let Some(walk) = &mut walk {
                while let Some((item, _)) = walk.current() {
                    rest.append_clone(item.as_ref());
                    walk.advance_from(walk.position());
                }
            }
            rest.refs += 1;
            let mut tail = Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: rest },
            };
            arg = reovim_vars_let_one(
                whitespace(arg.add(1)),
                &mut tail,
                None,
                false,
                constant != 0,
                c"]".as_ptr().cast(),
                op,
                command,
            );
            safe_tv::clear_val(&mut tail);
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

#[derive(Clone, Copy)]
enum VarAction {
    Unlet { force: bool },
    Lock { lock: bool, deep: i32 },
}
/// Applies `action` to every name in `text` and returns the offset where the command ends: that of
/// the name that is wrong after an error, `None` when a `$` has no name, after which no other
/// command runs. With `skip` the names are only passed over.
fn unletlock(text: &CStr, skip: bool, flags: i32, action: VarAction) -> Option<usize> {
    let mut cursor = Cursor::new(text);
    let mut failed = skip;
    loop {
        let start = cursor;
        let target = if cursor.peek() == b'$' {
            cursor.advance(1);
            let len = crate::value::expression::env_name_len(cursor.bytes());
            if len == 0 {
                safe_tv::emit_string_error(reovim_base::errors::E_INVARG2, start.rest());
                return None;
            }
            cursor.advance(len);
            let text = start.rest();
            let name = Name::Source { text, len: len + 1 };
            Some(LValue {
                name,
                target: lvalue::Target::Environment,
                ran_script: false,
            })
        } else {
            let resolved = if failed {
                lvalue::skip_lval(&mut cursor, 2);
                None
            } else {
                match lvalue::get_lval(&mut cursor, lvalue::Purpose::Unlet, flags, 2) {
                    Ok(target) => Some(target),
                    Err(LvalueError::NameExpansion) => {
                        failed = true;
                        None
                    }
                    Err(LvalueError::Invalid) => {
                        return Some(start.pos());
                    }
                }
            };
            if !is_ws_or_cmd_end(cursor.peek()) {
                reovim_base::editor_globals::set_emsg_severe(1);
                safe_tv::emit_string_error(reovim_base::errors::E_TRAILING_ARG, cursor.rest());
                return Some(start.pos());
            }
            resolved
        };
        if let Some(target) = target
            && !failed
        {
            // SAFETY: the target was resolved just now.
            let done = unsafe {
                match action {
                    VarAction::Unlet { force } => {
                        parser::unlet_lvalue(&EvaluatorFrame::new(), &target, force)
                    }
                    VarAction::Lock { lock, deep } => lock_lvalue(&target, lock, deep),
                }
            };
            failed = !done;
        }
        cursor.skip_white();
        if super::eval_host::ends_command(i32::from(cursor.peek())) {
            return Some(cursor.pos());
        }
    }
}
variable!(reovim_vars_ex_let,(command:*mut userfunc::ExCommand)->(),{
    let constant = (*command).index == crate::value::expression::evaluator::vars::retired::CMD_CONST;
    let mut arg = (*command).arg;
    let mut count = 0;
    let mut semicolon = 0;
    let text = command_text(command.as_ref(), arg).unwrap_or_else(|| CStr::from_ptr(arg.cast()));
    let Some(end) = super::skip_var_list_text(text, &mut count, &mut semicolon, false) else {
        return;
    };
    let expr = whitespace(arg.add(end));
    let expr_bytes = command_text(command.as_ref(), expr).unwrap_or_else(|| CStr::from_ptr(expr.cast())).to_bytes();
    let Some((assign_op, consumed)) = AssignOp::parse_ex_let(expr_bytes) else {
        let mut first = 1;
        if *arg == b'[' {
            (crate::value::typval_retired::reovim_value_message)(retired::var_runtime_host::invalid_argument());
        } else if !super::eval_host::ends_command(i32::from(*arg)) {
            arg = reovim_vars_list_arguments(command, arg, &mut first).cast_mut();
        } else if (*command).skip == 0 {
            for scope in VarScope::ALL {
                list_scope_vars(scope, &mut first);
            }
        }
        (*command).next = super::eval_host::next_command(arg);
        return;
    };
    if assign_op == AssignOp::Heredoc {
        let list = reovim_vars_heredoc(command, expr.add(consumed), false);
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
                    command.as_ref(),
                );
            }
            crate::value::typval_retired::entry_tv_clear(&mut value);
        }
        return;
    }
    let mut value = userfunc::empty_value();
    let op = assign_op.op_cstr();
    let expr = whitespace(expr.add(consumed));
    let mut context = EvalArg::parsing();
    reovim_fill_evalarg_from_eap(
        &mut context,
        command.cast(),
        (*command).skip != 0,
    );
    let result = {
        let _skip_guard = EmsgSkipGuard::new((*command).skip != 0);
        reovim_eval0(expr, &mut value, command.cast(), &mut context)
    };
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
                    command.as_ref(),
        );
    }
    if result != 0 {
        crate::value::typval_retired::entry_tv_clear(&mut value);
    }
});

variable!(reovim_vars_list_value,(prefix:*const u8,name:*const u8,length:isize,kind:i32,text:*const u8,first:*mut i32)->(),{
    let mut text = text;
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
    let marker = value_list_marker(kind);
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
});
variable!(reovim_vars_list_item,(item:*mut DictItem,prefix:*const u8,first:*mut i32)->(),{
    let value = ptr::addr_of_mut!((*item).value);
    let text =
        userfunc::OwnedXString::from_raw(parser::reovim_encode_tv2echo(value, ptr::null_mut()));
    let key = ptr::addr_of!((*item).key).cast::<u8>();
    reovim_vars_list_value(
        prefix,
        key,
        garray::string_len(key) as isize,
        (*value).kind,
        if text.is_null() {
            c"".as_ptr().cast()
        } else {
            text.as_ptr()
        },
        first,
    );
});
variable!(reovim_vars_list_table,(table:*mut HashTable,prefix:*const u8,empty:i32,first:*mut i32)->(),{
    let mut remaining = (*table).used;
    let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
    let removed = crate::hashtab::removed();
    let prefix_bytes = core::ffi::CStr::from_ptr(prefix.cast()).to_bytes();
    for slot in slots {
        if remaining == 0 || reovim_base::editor_globals::got_int() {
            break;
        }
        if !slot.is_live(removed) {
            continue;
        }
        remaining -= 1;
        let key = slot.key;
        let item = dict_item_from_key(key);
        let mut filter = [0u8; 1025];
        let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let _ = format_filter_key(prefix_bytes, key_bytes, &mut filter);
        if crate::message::reovim_message_filtered(filter.as_ptr()) {
            continue;
        }
        if empty != 0
            || (*item).value.scalar_snapshot()
                != Some(crate::value::ScalarSnapshot::NullContainer(STRING))
        {
            reovim_vars_list_item(item, prefix, first);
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

variable!(reovim_vars_heredoc,(command:*mut userfunc::ExCommand,cmd:*mut u8,script:bool)->*mut List,{
    let mut line_arg = ptr::null_mut();
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        let inline = if let Some(nl_off) = cmd_bytes.iter().position(|&b| b == b'\n') {
            line_arg = cmd.add(nl_off + 1);
            *cmd.add(nl_off) = 0;
            // The command ends here now.
            (*command).line_end = ptr::null_mut();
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
                let text = core::ffi::CStr::from_ptr(text.cast());
                let Some(expanded) = parser::eval_all_expr_in_str(text) else {
                    failed = true;
                    continue;
                };
                reovim_tv_list_append_allocated_string(
                    list,
                    crate::value::duplicate_bytes(&expanded),
                );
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
});

variable!(reovim_vars_list_arguments,(command:*mut userfunc::ExCommand,arg:*const u8,first:*mut i32)->*const u8,{
    let mut arg = arg;
        let mut error = false;
        while !super::eval_host::ends_command(i32::from(*arg)) && !reovim_base::editor_globals::got_int() {
            if error || (*command).skip != 0 {
                arg = reovim_find_name_end(arg, ptr::null_mut(), ptr::null_mut(), 3);
                if !is_ws_or_cmd_end(*arg) {
                    reovim_base::editor_globals::set_emsg_severe(1);
                    (crate::value::typval_retired::reovim_value_string_error)(
                        super::eval_host::trailing_arg(),
                        arg,
                    );
                    break;
                }
            } else {
                let start = arg;
                let frame = super::EvaluatorFrame::new();
                let mut cursor = Cursor::new(core::ffi::CStr::from_ptr(start.cast()));
                let parsed = read_name(&frame, &mut cursor, true, true);
                arg = start.add(cursor.pos());
                if let Err(reason) = &parsed {
                    if *reason == NameError::Expansion && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                        reovim_base::editor_globals::set_emsg_severe(1);
                        (crate::value::typval_retired::reovim_value_string_error)(super::eval_host::invarg(), arg);
                        break;
                    }
                    error = true;
                }
                if let Ok(found) = parsed {
                    let expanded = found.is_expanded();
                    let length = found.len() as i32;
                    let name: *const u8 = found.as_cstr().as_ptr().cast();
                    let mut value = lvalue::OwnedValue::empty();
                    if reovim_eval_variable(
                        name,
                        length,
                        value.as_mut_ptr(),
                        ptr::null_mut(),
                        true,
                        false,
                    ) == 0
                    {
                        error = true;
                    } else {
                        let subscript = arg;
                        let read = super::with_evaluate_context(|context| {
                            let value = &mut *value.as_mut_ptr();
                            parser::handle_subscript(&frame, &mut cursor, value, Some(context), true)
                        });
                        arg = start.add(cursor.pos());
                        if !read {
                            error = true;
                        } else if arg == subscript && length == 2 && *name.add(1) == b':' {
                            let scope_bytes = core::slice::from_raw_parts(name, 2);
                            if let Some(scope) = VarScope::from_scope_prefix(scope_bytes) {
                                list_scope_vars(scope, &mut *first);
                            } else {
                                (crate::value::typval_retired::reovim_value_string_error)(
                                    c"E738: Can't list variables for %s".as_ptr().cast(),
                                    name,
                                );
                            }
                        } else {
                            let text = userfunc::OwnedXString::from_raw(
                                parser::reovim_encode_tv2echo(value.as_mut_ptr(), ptr::null_mut()),
                            );
                            let used = if arg == subscript { name } else { start };
                            let name_length = if expanded && used == name {
                                garray::string_len(used) as isize
                            } else {
                                arg.offset_from(used)
                            };
                            reovim_vars_list_value(
                                c"".as_ptr().cast(),
                                used,
                                name_length,
                                (*value.as_ptr()).kind,
                                if text.is_null() {
                                    c"".as_ptr().cast()
                                } else {
                                    text.as_ptr()
                                },
                                first,
                            );
                        }
                    }
                }
            }
            arg = whitespace(arg.cast_mut());
        }
        arg
});

variable!(reovim_vars_let_option,(arg:*mut u8,input:*mut Value,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
    let mut arg = arg;
    if constant {
        safe_tv::emit_error(c"E996: Cannot lock an option");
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
        safe_tv::emit_error(c"E18: Unexpected characters in :let");
        return ptr::null_mut();
    }
    let saved_end = *end;
    *end = 0;
    let _end_guard = ByteRestoreGuard {
        ptr: end,
        saved: saved_end,
    };
        let tty =
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_tty(arg);
        let hidden = retired::is_option_hidden(index);
        let current = OwnedOptionValue::from_raw(if tty {
            core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                crate::options::reovim_get_tty_option(arg),
            )
        } else {
            core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                crate::options::reovim_get_option_value(index, flags),
            )
        });
        let mut new = OwnedOptionValue::empty();
        if current.0.kind == -1 {
            (crate::value::typval_retired::reovim_value_string_error)(
                super::eval_host::unknown_option(),
                arg,
            );
            return ptr::null_mut();
        }
        if !op.is_null()
            && *op != b'='
            && ((current.0.kind != 2 && *op == b'.') || (current.0.kind == 2 && *op != b'.'))
        {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E734: Wrong variable type for %s=".as_ptr().cast(),
                op,
            );
            return ptr::null_mut();
        }
        let mut error = false;
        new.replace(reovim_tv_to_optval(input, index, arg, &mut error));
        if error {
            return ptr::null_mut();
        }
        assert_eq!(current.0.kind, new.0.kind);
        if !op.is_null() && *op != b'=' {
            if !hidden && matches!(current.0.kind, 0 | 1) {
                let old = if current.0.kind == 1 {
                    current.0.data.number
                } else {
                    i64::from(current.0.data.boolean)
                };
                let number = if new.0.kind == 1 {
                    new.0.data.number
                } else {
                    i64::from(new.0.data.boolean)
                };
                let changed = match *op {
                    b'+' => old.wrapping_add(number),
                    b'-' => old.wrapping_sub(number),
                    b'*' => old.wrapping_mul(number),
                    b'/' => crate::value::expression::reovim_num_divide(old, number),
                    b'%' => crate::value::expression::reovim_num_modulus(old, number),
                    _ => number,
                };
                if current.0.kind == 1 {
                    new.0.data.number = changed;
                } else {
                    new.0.data.boolean = clamp_bool_option(changed);
                }
            } else if !hidden && current.0.kind == 2 {
                let a = current.0.data.string.data;
                let b = new.0.data.string.data;
                if !a.is_null() && !b.is_null() {
                    let abytes = core::ffi::CStr::from_ptr(a.cast()).to_bytes();
                    let bbytes = core::ffi::CStr::from_ptr(b.cast()).to_bytes();
                    let total_len = abytes.len() + bbytes.len();
                    let combined = crate::allocation::xmalloc(total_len + 1).cast::<u8>();
                    let dst = core::slice::from_raw_parts_mut(combined, total_len + 1);
                    dst[..abytes.len()].copy_from_slice(abytes);
                    dst[abytes.len()..total_len].copy_from_slice(bbytes);
                    dst[total_len] = 0;
                    let mut replacement = new.0;
                    replacement.data.string = NativeString {
                        data: combined,
                        len: total_len,
                    };
                    new.replace(replacement);
                }
            }
        }
        let error = crate::options::reovim_set_option_value_handle_tty(
            arg,
            index,
            core::mem::transmute::<OptionValue, crate::options::OptionValue>(new.0),
            flags,
        );
        if !error.is_null() {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
        end
});

fn adopt_option_context(which: usize) {
    // SAFETY: `which` is a valid index into `expr_options()` on the editor main thread.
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
    let _sctx_guard = ScriptContextGuard::new(ptr::read(retired::var_runtime_host::script_context()));
    let expr_indices = core::slice::from_raw_parts(retired::var_runtime_host::expr_indices(), 7);
    for (&idx, text) in expr_indices[..4].iter().zip([from, to, input, output]) {
        reovim_set_vim_var_string(idx, text, -1);
    }
    adopt_option_context(0);
    let mut error = false;
    if reovim_eval_to_bool(
        reovim_base::option_values::CHARCONVERT.read().as_ptr().cast_mut().cast(),
        &mut error,
        ptr::null_mut(),
        false,
        true,
    ) {
        error = true;
    }
    for &idx in &expr_indices[..4] {
        reovim_set_vim_var_string(idx, ptr::null(), -1);
    }
    i32::from(!error)
});
fn file_expression(
    input: Option<&core::ffi::CStr>,
    other: Option<&core::ffi::CStr>,
    output: Option<&core::ffi::CStr>,
    patch: bool,
) {
    let raw = |s: Option<&core::ffi::CStr>| s.map_or(ptr::null(), |c| c.as_ptr().cast::<u8>());
    // SAFETY: `input`, `other`, and `output` are null or valid NUL-terminated path strings on the main thread.
    unsafe {
        let _sctx_guard =
            ScriptContextGuard::new(ptr::read(retired::var_runtime_host::script_context()));
        let expr_indices =
            core::slice::from_raw_parts(retired::var_runtime_host::expr_indices(), 7);
        let indices = [
            expr_indices[2],
            expr_indices[if patch { 5 } else { 4 }],
            expr_indices[3],
        ];
        for (idx, text) in indices
            .into_iter()
            .zip([raw(input), raw(other), raw(output)])
        {
            reovim_set_vim_var_string(idx, text, -1);
        }
        adopt_option_context(if patch { 2 } else { 1 });
        let expression = if patch {
            &reovim_base::option_values::PATCHEXPR
        } else {
            &reovim_base::option_values::DIFFEXPR
        }
        .read();
        let result = parser::reovim_eval_expr_ext(
            expression.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            true,
        );
        if !result.is_null() {
            safe_tv::clear_val(&mut *result);
            crate::allocation::xfree(result.cast());
        }
        for idx in indices {
            reovim_set_vim_var_string(idx, ptr::null(), -1);
        }
    }
}
variable!(reovim_vars_diff,(input:*const u8,other:*const u8,output:*const u8)->(),{
    let as_cstr = |p: *const u8| (!p.is_null()).then(|| core::ffi::CStr::from_ptr(p.cast()));
    file_expression(as_cstr(input), as_cstr(other), as_cstr(output), false)
});
variable!(reovim_vars_patch,(input:*const u8,other:*const u8,output:*const u8)->(),{
    let as_cstr = |p: *const u8| (!p.is_null()).then(|| core::ffi::CStr::from_ptr(p.cast()));
    file_expression(as_cstr(input), as_cstr(other), as_cstr(output), true)
});
variable!(reovim_vars_spell_expr,(word:*const u8,expression:*mut u8)->*mut List,{
    let cursor = whitespace(expression);
    let _sctx_guard = ScriptContextGuard::new(ptr::read(retired::var_runtime_host::script_context()));
    let index = core::slice::from_raw_parts(retired::var_runtime_host::expr_indices(), 7)[6];
    let mut old = Value::unknown();
    reovim_prepare_vimvar(index, &mut old);
    reovim_set_vim_var_string(index, word, -1);
    let list = {
        let _emsg_guard = EmsgOffGuard::new(reovim_base::option_values::VERBOSE.get() == 0);
        adopt_option_context(3);
        let mut result = Value::unknown();
        let frame = super::EvaluatorFrame::new();
        let text = core::ffi::CStr::from_ptr(cursor.cast());
        let evaluated = super::simple_func_call(&frame, text, &mut result).unwrap_or_else(|| {
            super::with_evaluate_context(|context| {
                super::eval1(&frame, &mut Cursor::new(text), &mut result, Some(context))
            })
        });
        if evaluated {
            if result.kind != LIST {
                safe_tv::clear_val(&mut result);
                ptr::null_mut()
            } else {
                result.data.list
            }
        } else {
            ptr::null_mut()
        }
    };
    safe_tv::clear_val(&mut *slot(index));
    reovim_restore_vimvar(index, &old);
    list
});

variable!(reovim_vars_complete,(expand:*const c_void,index:i32)->*mut u8,{
    let state = &mut *retired::var_runtime_host::completion();
    if index == 0 {
        state.done = [0; 5];
    }
    let global = dict_table(crate::value::expression::evaluator::eval_host::global_dict());
    let removed = crate::hashtab::removed();
    let context = reovim_features::completion::boundary::command_context_window();
    for scope in 0..4 {
        let table = if scope == 0 {
            global
        } else {
            completion_table(scope as i32, context)
        };
        if !table.is_null() && state.done[scope] < (*table).used {
            let done = state.done[scope];
            state.done[scope] = done + 1;
            let mut item = if done == 0 {
                (*table).array
            } else {
                state.item.add(1)
            };
            while !(*item).is_live(removed) {
                item = item.add(1);
            }
            state.item = item;
            let key = (*item).key;
            let prefix = VarScope::completion_prefix(scope);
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
    if state.done[4] < retired::VIMVAR_COUNT {
        let vimvars = core::slice::from_raw_parts(
            retired::var_runtime_host::vimvars(),
            retired::VIMVAR_COUNT,
        );
        let idx = state.done[4];
        state.done[4] = idx + 1;
        return parser::reovim_cat_prefix_varname(i32::from(b'v'), vimvars[idx].name);
    }
    crate::allocation::xfree((*retired::var_runtime_host::prefix_buffer()).cast());
    *retired::var_runtime_host::prefix_buffer() = ptr::null_mut();
    *retired::var_runtime_host::prefix_capacity() = 0;
    ptr::null_mut()
});
variable!(reovim_vars_delete_menutrans,()->(),{
    let table = dict_table(crate::value::expression::evaluator::eval_host::global_dict());
    crate::hashtab::reovim_hash_lock(table);
    let _lock = HashTableLockGuard(table);
    let mut remaining = (*table).used;
    let removed = crate::hashtab::removed();
    let len = (*table).mask + 1;
    for idx in 0..len {
        if remaining == 0 {
            break;
        }
        let item = (*table).array.add(idx);
        if (*item).is_live(removed) {
            remaining -= 1;
            if core::ffi::CStr::from_ptr((*item).key.cast())
                .to_bytes()
                .starts_with(b"menutrans_")
            {
                reovim_vars_delete(table, item);
            }
        }
    }
});

variable!(reovim_vars_new_script,(index:i32)->(),{
    let script = crate::allocation::xcalloc(1, core::mem::size_of::<ScriptVars>()).cast::<ScriptVars>();
    reovim_init_var_dict(
        ptr::addr_of_mut!((*script).dict),
        ptr::addr_of_mut!((*script).item).cast(),
        1,
    );
    retired::reovim_vars_store_script(index, script);
});
variable!(reovim_vars_assert_error,(array:*const GArray)->(),{
    let index = core::slice::from_raw_parts(retired::var_runtime_host::init_indices(), 12)[5];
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
    let force = (*command).force != 0;
    let flags = if force { retired::GLV_QUIET } else { 0 };
    let arg = (*command).arg;
    let skip = (*command).skip != 0;
    let text = command_text(command.as_ref(), arg).unwrap_or_else(|| CStr::from_ptr(arg.cast()));
    if let Some(end) = unletlock(text, skip, flags, VarAction::Unlet { force }) {
        (*command).next = super::eval_host::next_command(arg.add(end));
    }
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
    let lock = retired::reovim_evaluator_command_lock(command.cast());
    let skip = (*command).skip != 0;
    let text = command_text(command.as_ref(), arg).unwrap_or_else(|| CStr::from_ptr(arg.cast()));
    if let Some(end) = unletlock(text, skip, 0, VarAction::Lock { lock, deep }) {
        (*command).next = super::eval_host::next_command(arg.add(end));
    }
});
variable!(reovim_vars_list_global,(first:*mut i32)->(),{
    reovim_vars_list_table(
        dict_table(crate::value::expression::evaluator::eval_host::global_dict()),
        c"".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_vim,(first:*mut i32)->(),{
    reovim_vars_list_table(
        dict_table(crate::value::expression::evaluator::eval_host::vim_dict()),
        c"v:".as_ptr().cast(),
        0,
        first,
    )
});
variable!(reovim_vars_list_script,(first:*mut i32)->(),{
    let id = (*retired::var_runtime_host::script_context()).id;
    if id > 0 && id <= *super::eval_host::script_count() {
        reovim_vars_list_table(
            dict_table(crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(id)),
            c"s:".as_ptr().cast(),
            0,
            first,
        );
    }
});
variable!(reovim_vars_list_buffer,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b'b'));
    reovim_vars_list_table(
        dict_table(dict),
        c"b:".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_window,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b'w'));
    reovim_vars_list_table(
        dict_table(dict),
        c"w:".as_ptr().cast(),
        1,
        first,
    )
});
variable!(reovim_vars_list_tab,(first:*mut i32)->(),{
    let dict = crate::value::expression::evaluator::eval_host::scope_dict(i32::from(b't'));
    reovim_vars_list_table(
        dict_table(dict),
        c"t:".as_ptr().cast(),
        1,
        first,
    )
});
/// Variable table completed for scope `a0` (1 = `b:`, 2 = `w:`, 3 = `t:`); `b:` and `w:` come
/// from `context`, the command line's context window.
#[inline]
pub(crate) fn completion_table(
    a0: i32,
    context: Option<reovim_base::typed_refs::LiveWindow<'_>>,
) -> *mut HashTable {
    use reovim_state::typed_refs::{buf, tab, win};
    let dict = if a0 == 1 || a0 == 2 {
        context.map_or(ptr::null_mut(), |w| {
            if a0 == 1 {
                w.buffer()
                    .map_or(ptr::null_mut(), |b| b.read(buf::VARS).cast::<Dict>())
            } else {
                w.read(win::VARS).cast::<Dict>()
            }
        })
    } else {
        crate::value::window::host::curtab_live()
            .map_or(ptr::null_mut(), |t| t.read(tab::VARS).cast::<Dict>())
    };
    if dict.is_null() {
        ptr::null_mut()
    } else {
        dict_table(dict)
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
        AssignOp, CmdArgOpts, DICT, FUNC, HeredocHeader, HeredocHeaderError, LIST, NUMBER, PARTIAL,
        STRING, VarScope, clamp_bool_option, common_prefix_len, format_cmdarg_bytes,
        format_filter_key, is_restart_reason, leading_ws_len, parse_heredoc_header_bytes,
        value_list_marker, vimvar_item_flags,
    };

    #[test]
    fn assign_op_and_scope_helpers_match_vimscript_rules() {
        assert_eq!(AssignOp::parse_ex_let(b"= 1"), Some((AssignOp::Assign, 1)));
        assert_eq!(
            AssignOp::parse_ex_let(b"=<< END"),
            Some((AssignOp::Heredoc, 3))
        );
        assert_eq!(
            AssignOp::parse_ex_let(b"..= 'a'"),
            Some((AssignOp::Concat, 3))
        );
        assert_eq!(
            AssignOp::parse_ex_let(b".= 'a'"),
            Some((AssignOp::Concat, 2))
        );
        assert_eq!(AssignOp::parse_ex_let(b"+= 2"), Some((AssignOp::Add, 2)));
        assert_eq!(AssignOp::parse_ex_let(b"-= 2"), Some((AssignOp::Sub, 2)));
        assert_eq!(AssignOp::parse_ex_let(b"*= 2"), Some((AssignOp::Mul, 2)));
        assert_eq!(AssignOp::parse_ex_let(b"/= 2"), Some((AssignOp::Div, 2)));
        assert_eq!(AssignOp::parse_ex_let(b"%= 2"), Some((AssignOp::Mod, 2)));
        assert_eq!(AssignOp::parse_ex_let(b"foo"), None);
        assert_eq!(AssignOp::Concat.op_cstr(), [b'.', 0]);
        assert_eq!(AssignOp::Heredoc.op_cstr(), [b'=', 0]);

        assert_eq!(VarScope::from_scope_prefix(b"g:"), Some(VarScope::Global));
        assert_eq!(VarScope::from_scope_prefix(b"b:"), Some(VarScope::Buffer));
        assert_eq!(VarScope::from_scope_prefix(b"w:"), Some(VarScope::Window));
        assert_eq!(VarScope::from_scope_prefix(b"t:"), Some(VarScope::Tab));
        assert_eq!(VarScope::from_scope_prefix(b"s:"), Some(VarScope::Script));
        assert_eq!(VarScope::from_scope_prefix(b"l:"), Some(VarScope::Func));
        assert_eq!(VarScope::from_scope_prefix(b"v:"), Some(VarScope::Vim));
        assert_eq!(VarScope::from_scope_prefix(b"a:"), None);
        assert_eq!(VarScope::completion_prefix(0), b'g');
        assert_eq!(VarScope::completion_prefix(3), b't');
    }

    #[test]
    fn vimvar_flags_markers_and_filter_key_helpers() {
        assert_eq!(value_list_marker(NUMBER), b'#');
        assert_eq!(value_list_marker(FUNC), b'*');
        assert_eq!(value_list_marker(PARTIAL), b'*');
        assert_eq!(value_list_marker(LIST), b'[');
        assert_eq!(value_list_marker(DICT), b'{');
        assert_eq!(value_list_marker(STRING), b' ');

        assert_eq!(vimvar_item_flags(2), 1 | 4);
        assert_eq!(vimvar_item_flags(4), 2 | 4);
        assert_eq!(vimvar_item_flags(0), 4);

        assert!(is_restart_reason(b"restart"));
        assert!(is_restart_reason(b"restart!"));
        assert!(!is_restart_reason(b"normal"));

        assert_eq!(clamp_bool_option(0), 0);
        assert_eq!(clamp_bool_option(5), 1);
        assert_eq!(clamp_bool_option(-3), -1);

        let mut buf = [0xAAu8; 1025];
        let len = format_filter_key(b"v:", b"progname", &mut buf);
        assert_eq!(len, 10);
        assert_eq!(&buf[..11], b"v:progname\0");
    }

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

    #[test]
    fn dict_helpers_inspect_watchers_and_table_offset() {
        let mut dict = super::Dict {
            lock: 0,
            scope: 0,
            refs: 0,
            copy_id: 0,
            table: super::HashTable {
                mask: 0,
                used: 0,
                filled: 0,
                changed: 0,
                locked: 0,
                array: core::ptr::null_mut(),
                smallarray: [const {
                    super::HashItem {
                        hash: 0,
                        key: core::ptr::null_mut(),
                    }
                }; 16],
            },
            copy_dict: core::ptr::null_mut(),
            used_next: core::ptr::null_mut(),
            used_prev: core::ptr::null_mut(),
            watchers: super::Queue {
                next: core::ptr::null_mut(),
                prev: core::ptr::null_mut(),
            },
            lua_ref: 0,
        };
        dict.watchers.next = &raw mut dict.watchers;
        dict.watchers.prev = &raw mut dict.watchers;
        assert!(!super::dict_is_watched(&dict));

        let mut other = super::Queue {
            next: core::ptr::null_mut(),
            prev: core::ptr::null_mut(),
        };
        dict.watchers.next = &raw mut other;
        assert!(super::dict_is_watched(&dict));

        let dict_ptr = &raw mut dict;
        assert_eq!(super::dict_table(dict_ptr), &raw mut dict.table);
    }
}
