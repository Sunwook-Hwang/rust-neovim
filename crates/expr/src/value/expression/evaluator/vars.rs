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

fn slot(index: i32) -> *mut Value {
    // SAFETY: `index` is a valid `VimVar` table index (`0..VIMVAR_COUNT`) on the editor main thread.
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
        let mut old = lvalue::OwnedValue::empty();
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
                reovim_tv_copy(ptr::addr_of!((*item).value), old.as_mut_ptr());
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
            *input = userfunc::empty_value();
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
/// # Safety
/// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
pub unsafe extern "C" fn reovim_vars_get_global_dict() -> *mut Dict {
    crate::value::expression::evaluator::eval_host::global_dict()
}
variable!(reovim_vars_get_global_table,()->*mut HashTable,{
    ptr::addr_of_mut!((*crate::value::expression::evaluator::eval_host::global_dict()).table)
});
/// # Safety
/// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
pub unsafe extern "C" fn reovim_vars_get_vim_dict() -> *mut Dict {
    crate::value::expression::evaluator::eval_host::vim_dict()
}
variable!(reovim_vars_get_name,(index:i32)->*mut u8,{
    (*retired::var_runtime_host::vimvars().add(index as usize)).name
});
/// # Safety
/// Native variable indices, pointers and host layouts are valid for the pinned evaluator.
pub unsafe extern "C" fn reovim_vars_get_value(index: i32) -> *mut Value {
    slot(index)
}
/// Reads the numeric value of a `v:` variable by bounds-checked table index.
#[inline]
pub(crate) fn vim_var_number(index: i32) -> i64 {
    let Ok(idx) = usize::try_from(index) else {
        return 0;
    };
    if idx >= retired::VIMVAR_COUNT {
        return 0;
    }
    // SAFETY: `idx < retired::VIMVAR_COUNT`, so `slot(index)` points to a live `VimVar` `Value`.
    unsafe { (*slot(index)).data.number }
}
/// # Safety
/// Native variable index is valid for the pinned evaluator.
pub unsafe extern "C" fn reovim_vars_get_number(index: i32) -> i64 {
    vim_var_number(index)
}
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

use self::reovim_vars_set_number as number;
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
        (*variable).item.flags = vimvar_item_flags(flags);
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
    (crate::value::typval_retired::reovim_value_partial_unref)(
        (*slot(VV_LUA_INDEX)).data.pointer,
    );
    (*slot(VV_LUA_INDEX)).data.pointer = ptr::null_mut();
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

variable!(reovim_vars_let_one,(arg:*mut u8,input:*mut Value,copy:bool,constant:bool,endchars:*const u8,op:*const u8)->*mut u8,{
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
    let mut local = lvalue::OwnedLValue::new();
    let end = lvalue::get_lval(arg, input, local.as_mut_ptr(), false, false, 0, 2);
    let mut result = ptr::null_mut();
    if !end.is_null() && !local.as_ref().name.is_null() {
        if !endchars.is_null()
            && !core::ffi::CStr::from_ptr(endchars.cast())
                .to_bytes_with_nul()
                .contains(&*whitespace(end))
        {
            (crate::value::typval_retired::reovim_value_message)(
                c"E18: Unexpected characters in :let".as_ptr().cast(),
            );
        } else {
            lvalue::set_var_lval(local.as_mut_ptr(), end, input, copy, constant, op);
            result = end;
        }
    }
    result
});
variable!(reovim_vars_let_vars,(start:*mut u8,input:*mut Value,copy:i32,semicolon:i32,count:i32,constant:i32,op:*const u8)->i32,{
    if *start != b'[' {
        return i32::from(!reovim_vars_let_one(start, input, copy != 0, constant != 0, op, op).is_null());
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
        arg = reovim_vars_let_one(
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
            arg = reovim_vars_let_one(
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
    // SAFETY: Caller guarantees `value`, `end`, and `command` satisfy the unlet/lock callback ABI.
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
    // SAFETY: Caller guarantees `command` and `start` satisfy the `:unlet`/`:lockvar` ABI.
    unsafe {
        let mut arg = start;
        let mut error = false;
        let mut local = LValue::default();
        let lp: *mut LValue = &mut local;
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
                end = lvalue::get_lval(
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
                        lvalue::clear_lval(&mut *lp);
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
                    lvalue::clear_lval(&mut *lp);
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
    let expr = whitespace(end.cast_mut());
    let expr_bytes = core::ffi::CStr::from_ptr(expr.cast()).to_bytes();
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
    let mut remaining = (*table).used as i32;
    let mut slot = (*table).array;
    let prefix_bytes = core::ffi::CStr::from_ptr(prefix.cast()).to_bytes();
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
        let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let _ = format_filter_key(prefix_bytes, key_bytes, &mut filter);
        if crate::message::reovim_message_filtered(filter.as_ptr()) {
            continue;
        }
        if empty != 0 || (*item).value.kind != STRING || !(*item).value.data.string.is_null() {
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
});

variable!(reovim_vars_list_arguments,(command:*mut userfunc::ExCommand,arg:*const u8,first:*mut i32)->*const u8,{
    let mut arg = arg;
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
                let mut owned = userfunc::OwnedXString::null();
                let length = reovim_get_name_len(&mut arg, owned.slot_mut(), true, true);
                if length <= 0 {
                    if length < 0 && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                        reovim_base::editor_globals::set_emsg_severe(1);
                        (crate::value::typval_retired::reovim_value_string_error)(super::eval_host::invarg(), arg);
                        break;
                    }
                    error = true;
                } else {
                    if !owned.is_null() {
                        name = owned.as_ptr();
                    }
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
                        if parser::reovim_handle_subscript(
                            &mut arg,
                            value.as_mut_ptr(),
                            super::eval_host::evaluate_context(),
                            true,
                        ) == 0
                        {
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
                            let name_length = if used == owned.as_ptr() {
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
                    let alen = garray::string_len(a);
                    let blen = garray::string_len(b);
                    let combined = crate::allocation::xmalloc(alen + blen + 1).cast::<u8>();
                    ptr::copy_nonoverlapping(a, combined, alen);
                    ptr::copy_nonoverlapping(b, combined.add(alen), blen + 1);
                    let mut replacement = new.0;
                    replacement.data.string = NativeString {
                        data: combined,
                        len: alen + blen,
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
        let indices = [2, if patch { 5 } else { 4 }, 3];
        for (index, text) in indices
            .into_iter()
            .zip([raw(input), raw(other), raw(output)])
        {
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
    let mut cursor = whitespace(expression);
    let _sctx_guard = ScriptContextGuard::new(ptr::read(retired::var_runtime_host::script_context()));
    let index = *retired::var_runtime_host::expr_indices().add(6);
    let mut old = userfunc::empty_value();
    reovim_prepare_vimvar(index, &mut old);
    reovim_set_vim_var_string(index, word, -1);
    let list = {
        let _emsg_guard = EmsgOffGuard::new(*retired::var_runtime_host::verbose() == 0);
        adopt_option_context(3);
        let mut result = userfunc::empty_value();
        let mut status = reovim_may_call_simple_func(cursor, &mut result);
        if status == 2 {
            status = reovim_eval1(
                &mut cursor,
                &mut result,
                super::eval_host::evaluate_context(),
            );
        }
        if status == 1 {
            if result.kind != LIST {
                crate::value::typval_retired::entry_tv_clear(&mut result);
                ptr::null_mut()
            } else {
                result.data.list
            }
        } else {
            ptr::null_mut()
        }
    };
    crate::value::typval_retired::entry_tv_clear(slot(index));
    reovim_restore_vimvar(index, &old);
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
    let _lock = HashTableLockGuard(table);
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
pub(crate) fn completion_table(a0: i32) -> *mut HashTable {
    use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};
    // SAFETY: Current window, buffer, and tabpage globals are initialized on the editor main thread.
    unsafe {
        let dict = if a0 == 1 || a0 == 2 {
            let win_ref = WindowRef::from_raw_unchecked(
                crate::value::window::control::reovim_prevwin_curwin().cast(),
            );
            if a0 == 1 {
                let buf_ref = BufferRef::from_raw_unchecked(win_ref.read(win::BUFFER));
                buf_ref.read(buf::VARS).cast::<Dict>()
            } else {
                win_ref.read(win::VARS).cast::<Dict>()
            }
        } else {
            let tab_ref =
                TabpageRef::from_raw_unchecked((*crate::value::window::host::current_tab()).cast());
            tab_ref.read(tab::VARS).cast::<Dict>()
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
}
