//! Variable assignment preserves diagnostic order and watcher ownership.
use super::lvalue::{LValue, LvalueError};
use super::option_value::OptionRef;
use super::*;
use crate::value::list_walk::ListWalk;
use core::ffi::CStr;
use core::mem::offset_of;
use reovim_features::ex_command::ExCommand;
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
pub struct ScriptVars {
    pub(super) item: ScopeItem,
    pub(super) dict: Dict,
}
/// How far the completion of variable names is.
#[derive(Clone, Copy, Default)]
pub struct VarCompletion {
    /// The names given of `g:`, `b:`, `w:`, `t:` and `v:`.
    done: [usize; 5],
    /// The table slot of the last one.
    slot: usize,
}
const VV_LUA_INDEX: i32 = 101;
const VV_CMDARG_INDEX: i32 = 22;
const E_ILLVAR: &CStr = c"E461: Illegal variable name: %s";
/// Item flag of a variable with storage of its own, the only one that a plain variable has.
const DI_FLAGS_ALLOC: u8 = 16;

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
    const fn op_cstr(self) -> &'static CStr {
        match self {
            Self::Assign | Self::Heredoc => c"=",
            Self::Add => c"+",
            Self::Sub => c"-",
            Self::Mul => c"*",
            Self::Div => c"/",
            Self::Mod => c"%",
            Self::Concat => c".",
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

/// RAII guard that restores `current_sctx` on drop.
struct ScriptContextGuard {
    saved: crate::options::OptionContext,
}

impl ScriptContextGuard {
    #[inline]
    fn save() -> Self {
        Self {
            saved: retired::var_runtime_host::script_context().get(),
        }
    }
}

impl Drop for ScriptContextGuard {
    fn drop(&mut self) {
        retired::var_runtime_host::script_context().set(self.saved);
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

#[inline]
pub(super) const fn dict_table(dict: *mut Dict) -> *mut HashTable {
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

/// The scope that a variable name leads to.
struct VarPlace<'n> {
    table: *mut HashTable,
    /// The dictionary of `table`; null for the names that `v:` variables have without the `v:`.
    dict: *mut Dict,
    is_vim: bool,
    watched: bool,
    /// The name without its scope.
    key: &'n CStr,
}
/// A variable that `find_place` found or `add_variable` made. The functions here drop it before
/// they run anything that can remove the variable.
#[derive(Clone, Copy)]
struct Variable(ptr::NonNull<DictItem>);
impl Variable {
    /// Runs `f`, which runs no script code and shows no message, on the item of the variable.
    #[inline]
    fn with<R>(mut self, f: impl FnOnce(&mut DictItem) -> R) -> R {
        // SAFETY: the item is live, see the type, and nothing else reaches it while `f` runs.
        f(unsafe { self.0.as_mut() })
    }
}
/// Finds the scope of `name` and the variable, if there is one. `None` when no variable can have
/// this name.
#[inline]
fn find_place(name: &CStr) -> Option<(VarPlace<'_>, Option<Variable>)> {
    let (text, len) = (name.as_ptr().cast::<u8>(), name.count_bytes());
    let (mut key, mut dict) = (ptr::null(), ptr::null_mut());
    // SAFETY: `name` is NUL-terminated and `key` points into it when a table is found, which is that
    // of a live scope.
    unsafe {
        let table = reovim_find_var_ht_dict(text, len, &mut key, &mut dict);
        if table.is_null() || *key == 0 {
            return None;
        }
        let key = &name[key.offset_from(text) as usize..];
        let mut item = reovim_find_var_in_ht(table, 0, key.as_ptr().cast(), key.count_bytes(), 1);
        if item.is_null() {
            item = userfunc::reovim_user_find_var_in_scoped_ht(text, len, 1);
        }
        let place = VarPlace {
            table,
            dict,
            is_vim: table == dict_table(super::eval_host::vim_dict()),
            watched: dict.as_ref().is_some_and(dict_is_watched),
            key,
        };
        Some((place, ptr::NonNull::new(item).map(Variable)))
    }
}
/// Reports a variable that cannot get another value: it is read-only or locked.
fn reports_fixed(item: Variable, name: &CStr) -> bool {
    let (flags, lock) = item.with(|item| (i32::from(item.flags), item.value.lock));
    let report = |message| variable_error(message, VarErrName::Bytes(name.to_bytes()));
    if let Some(message) = read_only_error(flags) {
        report(message);
        return true;
    }
    if crate::value::expression::check_value_lock(lock, name.to_bytes()) {
        return true;
    }
    locked_error(flags).map(report).is_some()
}
/// Adds a variable without a value to the scope; `None` when the scope has the name already.
fn add_variable(place: &VarPlace<'_>, constant: bool) -> Option<Variable> {
    let key = place.key.to_bytes_with_nul();
    // SAFETY: the item has room for the key and its NUL, which the table refers to from now on.
    unsafe {
        let item: *mut DictItem =
            crate::allocation::xmalloc(offset_of!(DictItem, key) + key.len()).cast();
        let destination = ptr::addr_of_mut!((*item).key).cast::<u8>();
        ptr::copy_nonoverlapping(key.as_ptr(), destination, key.len());
        if crate::hashtab::reovim_hash_add(place.table, destination) == 0 {
            crate::allocation::xfree(item.cast());
            return None;
        }
        ptr::addr_of_mut!((*item).value).write(Value::unknown());
        (*item).flags = DI_FLAGS_ALLOC | if constant { 8 } else { 0 };
        ptr::NonNull::new(item).map(Variable)
    }
}
/// What became of a value for a `v:` variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimStore {
    /// The variable is a String or a Number and holds the converted value.
    Stored,
    /// The value has the type of the variable: the caller stores it.
    Assignable,
    WrongType,
}
/// `before_set_vvar()`: stores `input` in the `v:` variable `name` when that is a String or a Number,
/// which keeps its type. `input` is moved out unless `copy`.
pub fn store_vim_variable(
    item: &mut DictItem,
    name: &[u8],
    input: &mut Value,
    copy: bool,
) -> VimStore {
    store_vim_item(Variable(ptr::NonNull::from(item)), name, input, copy)
}
fn store_vim_item(item: Variable, name: &[u8], input: &mut Value, copy: bool) -> VimStore {
    let kind = item.with(|item| item.value.kind);
    match kind {
        STRING => store_vim_text(item, input, copy),
        NUMBER => {
            let number = safe_tv::number_or_zero(input);
            item.with(|item| item.value.set_number(number));
            match classify_vvar_side_effect(name, number) {
                VVarSideEffect::SearchForward(dir) => {
                    retired::reovim_evaluator_search_direction(dir);
                }
                VVarSideEffect::HlSearch { no_hlsearch } => {
                    reovim_base::editor_globals::set_no_hlsearch(no_hlsearch);
                    retired::reovim_evaluator_redraw_some();
                }
                VVarSideEffect::None => {}
            }
        }
        _ if kind == input.kind => return VimStore::Assignable,
        _ => return VimStore::WrongType,
    }
    VimStore::Stored
}
fn store_vim_text(item: Variable, input: &mut Value, copy: bool) {
    item.with(|item| {
        item.value.clear();
        item.value.set_empty_string();
    });
    if !copy && input.kind == STRING {
        let text = input.text_ptr();
        input.set_empty_string();
        return item.with(|item| item.value.set_owned_string(text));
    }
    let mut buffer = [0; 65];
    let text = safe_tv::get_string_buf(input, &mut buffer).unwrap_or(c"");
    item.with(|item| {
        // The message about an `input` without a text may have set this very variable, v:errmsg.
        if item.value.text_ptr().is_null() {
            item.value.set_bytes(text.to_bytes());
        }
    });
}
/// `set_var_const()`: gives the variable `name` the value `input`, which is moved out unless `copy`.
/// `constant` is for `:const`: the variable must be new and gets locked.
pub fn set_variable(name: &CStr, input: &mut Value, copy: bool, constant: bool) {
    let illegal = || safe_tv::emit_string_error(E_ILLVAR, name);
    let Some((place, found)) = find_place(name) else {
        return illegal();
    };
    if matches!(input.kind, FUNC | PARTIAL) && wrong_func_name(name, found.is_none()) {
        return;
    }
    let mut old = lvalue::OwnedValue::empty();
    let mut stored = false;
    let item = if let Some(item) = found {
        if constant {
            return safe_tv::emit_error(c"E995: Cannot modify existing variable");
        }
        if reports_fixed(item, name) {
            return;
        }
        if place.watched {
            item.with(|item| item.value.clone_into(old.as_mut()));
        }
        if place.is_vim {
            match store_vim_item(item, place.key.to_bytes(), input, copy) {
                VimStore::Stored => stored = true,
                VimStore::Assignable => {}
                VimStore::WrongType => {
                    let message = c"E963: Setting v:%s to value with wrong type";
                    return safe_tv::emit_string_error(message, place.key);
                }
            }
        }
        if !stored {
            item.with(|item| item.value.clear());
        }
        item
    } else {
        if place.is_vim || place.table == userfunc::reovim_user_get_funccal_args_ht() {
            return illegal();
        }
        if !valid_varname_cstr(place.key) {
            return;
        }
        let Some(item) = add_variable(&place, constant) else {
            return;
        };
        item
    };
    if !stored {
        item.with(|item| {
            if copy || matches!(input.kind, NUMBER | FLOAT) {
                input.clone_into(&mut item.value);
            } else {
                item.value = core::mem::replace(input, Value::unknown());
                item.value.lock = 0;
            }
        });
    }
    if place.watched || constant {
        let item = item.0.as_ptr();
        // SAFETY: the variable is live, and a watcher gets the live dictionary, key and value.
        unsafe {
            let value = ptr::addr_of_mut!((*item).value);
            if place.watched {
                crate::value::expression::reovim_tv_dict_watcher_notify(
                    place.dict,
                    ptr::addr_of!((*item).key).cast(),
                    value,
                    old.as_mut_ptr(),
                );
            }
            if constant {
                crate::value::control::reovim_value_item_lock(value, 100, true, true);
            }
        }
    }
}
/// `set_internal_string_var()`: gives the variable `name` a copy of `text`.
pub fn set_variable_text(name: &CStr, text: &CStr) {
    let mut input = lvalue::OwnedValue::empty();
    input.as_mut().set_bytes(text.to_bytes());
    set_variable(name, input.as_mut(), false, false);
}
/// Applies the operator of `:let name op= right` to the variable itself. False, with nothing done,
/// when that takes more than a store: `name` is no variable, is read-only, locked, a `v:` variable
/// or watched, or the operator may report an error. The caller then works on a copy, which costs a
/// walk over the whole text of a string.
pub(super) fn modify_variable(name: &CStr, right: &Value, op: &CStr) -> bool {
    let Some((place, item)) = find_place(name) else {
        return false;
    };
    if place.dict.is_null() || place.is_vim || place.watched {
        return false;
    }
    item.is_some_and(|item| {
        item.with(|item| {
            item.flags & !DI_FLAGS_ALLOC == 0
                && item.value.lock == 0
                && executor::mod_op_in_place(&mut item.value, right, op)
        })
    })
}

/// Returns `true` when `g:` is locked or watched, or when `g:actual_curbuf` / `g:actual_curwin`
/// carries any lock/read-only flag, so deferred `do_unlet` in statusline evaluation must fall back
/// to immediate per-item unlet for exact C parity.
pub fn global_actual_cur_needs_immediate_unlet() -> bool {
    with_scope_dict(VarScope::Global, |dict| {
        dict.lock != 0
            || dict_is_watched(dict)
            || [b"actual_curbuf".as_slice(), b"actual_curwin".as_slice()]
                .into_iter()
                .filter_map(|name| dict.find_item(name))
                .any(|item| item.value.lock != 0 || item.flags & !DI_FLAGS_ALLOC != 0)
    })
    .unwrap_or(true)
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
pub extern "C" fn reovim_vars_get_value(index: i32) -> *mut Value {
    slot(index)
}
/// Runs `f` on the value of the `v:` variable at `index`; `None` when the table has no such index.
#[inline]
fn with_vim_value<R>(index: i32, f: impl FnOnce(&Value) -> R) -> Option<R> {
    usize::try_from(index)
        .ok()
        .filter(|&index| index < retired::VIMVAR_COUNT)?;
    // SAFETY: the table has this index, and every variable in it has a value from the start.
    Some(f(unsafe { &*slot(index) }))
}
/// Runs `f`, which runs no script code, on the `v:` variable at `index` to change it; `None` when
/// the table has no such index.
#[inline]
fn with_vim_value_mut<R>(index: i32, f: impl FnOnce(&mut Value) -> R) -> Option<R> {
    let index = usize::try_from(index)
        .ok()
        .filter(|&index| index < retired::VIMVAR_COUNT)?;
    // SAFETY: the table has this index. The callers are the functions of this module that store one
    // value; none of them reaches the table again while `f` runs.
    Some(f(unsafe { &mut *slot(index as i32) }))
}
/// The number that a `v:` variable holds, 0 when it holds none.
#[inline]
pub fn vim_var_number(index: i32) -> i64 {
    with_vim_value(index, Value::as_number)
        .flatten()
        .unwrap_or(0)
}
pub extern "C" fn reovim_vars_get_number(index: i32) -> i64 {
    vim_var_number(index)
}
/// The List that a `v:` variable holds, null when it holds none.
pub fn vim_var_list(index: i32) -> *mut List {
    with_vim_value(index, Value::list_ptr).unwrap_or(ptr::null_mut())
}
/// The Dict that a `v:` variable holds, null when it holds none.
pub(super) fn vim_var_dict(index: i32) -> *mut Dict {
    with_vim_value(index, Value::dict_ptr).unwrap_or(ptr::null_mut())
}
/// The partial that `v:lua` holds, which stands for "a Lua function".
pub(super) fn lua_partial() -> *mut Partial {
    with_vim_value(VV_LUA_INDEX, Value::partial_ptr).unwrap_or(ptr::null_mut())
}
/// Stores a copy of `input` in the `v:` variable at `index`.
pub fn set_vim_value(index: i32, input: &Value) {
    with_vim_value_mut(index, |output| {
        output.clear();
        input.clone_into(output);
    });
}
/// Gives the `v:` variable at `index` the type `kind`, without a value. The old value is not released.
pub fn set_vim_type(index: i32, kind: i32) {
    with_vim_value_mut(index, |output| {
        output.set_payload(TypedPayload::empty(kind))
    });
}
/// Stores a number in the `v:` variable at `index`.
pub fn set_vim_number(index: i32, value: i64) {
    with_vim_value_mut(index, |output| {
        output.clear();
        output.set_payload(TypedPayload::Number(value));
    });
}
/// Stores a copy of `text`, up to its first NUL, in the `v:` variable at `index`. `None` unsets it.
pub fn set_vim_string(index: i32, text: Option<&[u8]>) {
    let text = text.map_or(ptr::null_mut(), |text| {
        let end = memchr::memchr(0, text).unwrap_or(text.len());
        crate::value::duplicate_bytes(&text[..end])
    });
    with_vim_value_mut(index, |output| {
        output.clear();
        output.set_payload(TypedPayload::Text(text));
    });
}
/// Sets `v:char` to `character`.
pub fn set_vim_char(character: i32) {
    let mut buffer = [0u8; 22];
    let length = crate::unicode::char2bytes_slice(character, &mut buffer);
    set_vim_string(StringVariable::Char as i32, Some(&buffer[..length]));
}
/// Unsets the `v:option_*` variables, after the `OptionSet` autocommands ran.
pub fn reset_option_variables() {
    for index in retired::OPTION_VARIABLES {
        set_vim_string(index, None);
    }
}

/// Runs `f` on the dictionary of `scope`; `None` when it has none now. The locals of a function are
/// not reached this way.
fn with_scope_dict<R>(scope: VarScope, f: impl FnOnce(&Dict) -> R) -> Option<R> {
    let host_dict = |name: u8| super::eval_host::scope_dict(i32::from(name));
    let dict = match scope {
        VarScope::Global => super::eval_host::global_dict(),
        VarScope::Buffer => host_dict(b'b'),
        VarScope::Window => host_dict(b'w'),
        VarScope::Tab => host_dict(b't'),
        VarScope::Script => retired::current_script_dict(),
        VarScope::Vim => super::eval_host::vim_dict(),
        VarScope::Func => return None,
    };
    // SAFETY: the dictionary of a scope is null or lives as long as the buffer, window, tab page,
    // script or editor it belongs to, none of which goes away while `f` reads its variables.
    unsafe { dict.as_ref() }.map(f)
}

fn list_scope_vars(scope: VarScope, first: &mut i32) {
    let (prefix, unset) = match scope {
        VarScope::Global => (c"", true),
        VarScope::Buffer => (c"b:", true),
        VarScope::Window => (c"w:", true),
        VarScope::Tab => (c"t:", true),
        VarScope::Script => (c"s:", false),
        VarScope::Vim => (c"v:", false),
        VarScope::Func => return userfunc::list_func_vars(first),
    };
    with_scope_dict(scope, |dict| list_dict_vars(dict, prefix, unset, first));
}

/// `get_vim_var_str()`: the text of a `v:` variable, up to the next text made from a number.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn get_vim_var_str(index: i32) -> *mut u8 {
    with_vim_value(index, |value| safe_tv::get_string(value).as_ptr())
        .unwrap_or(c"".as_ptr())
        .cast_mut()
        .cast()
}
/// A `v:` variable that holds a string.
#[derive(Clone, Copy)]
pub enum StringVariable {
    InsertMode = 34,
    Char = 50,
    Operator = 55,
}
/// The text of a `v:` string.
pub fn string_variable(variable: StringVariable) -> Vec<u8> {
    with_vim_value(variable as i32, |value| {
        safe_tv::get_string_buf(value, &mut [0; 65])
            .map_or_else(Vec::new, |text| text.to_bytes().to_vec())
    })
    .unwrap_or_default()
}
/// Sets a `v:` string to `text`, which holds no NUL. `None` unsets it.
pub fn set_string_variable(variable: StringVariable, text: Option<&[u8]>) {
    set_vim_string(variable as i32, text);
}
/// `get_var_value()`: the text of the variable `name`, valid until the next text made from a value;
/// null when there is no such variable.
pub fn variable_text(name: &CStr) -> *mut u8 {
    let (text, len) = (name.as_ptr().cast(), name.count_bytes());
    // SAFETY: `name` is NUL-terminated, and the variable that was found is live.
    unsafe { reovim_find_var(text, len, ptr::null_mut(), 0).as_ref() }
        .map_or(ptr::null_mut(), |item| {
            safe_tv::get_string(&item.value).as_ptr().cast_mut().cast()
        })
}
/// Tells the lambda being parsed, if any, that its body names the variable or function in the first
/// `length` bytes of `text`.
pub(super) fn note_local_use(text: &CStr, length: usize) {
    if length > text.count_bytes() {
        return;
    }
    let name = text.as_ptr().cast::<u8>();
    let (mut key, mut dict) = (ptr::null(), ptr::null_mut());
    // SAFETY: `text` is NUL-terminated and has `length` bytes; the flag belongs to the lambda whose
    // body is being parsed.
    unsafe {
        let used = *retired::var_runtime_host::locals_used();
        if used.is_null() {
            return;
        }
        let table = reovim_find_var_ht_dict(name, length, &mut key, &mut dict);
        if (table == userfunc::reovim_user_get_funccal_local_ht()
            || table == userfunc::reovim_user_get_funccal_args_ht())
            && !reovim_find_var(name, length, ptr::null_mut(), 1).is_null()
        {
            *used = true;
        }
    }
}
/// `get_spellword()`: the word, valid until the next text made from a value, and the score of one item
/// that 'spellsuggest' gave.
pub fn spellword(pair: Option<&List>) -> Option<(*const u8, i32)> {
    let Some((word, score)) = pair
        .filter(|pair| pair.len() == 2)
        .and_then(|pair| pair.front().zip(pair.find(1)))
    else {
        safe_tv::emit_error(
            c"E5700: Expression from 'spellsuggest' must yield lists with exactly two values",
        );
        return None;
    };
    safe_tv::get_string_buf(word, &mut [0; 65])?;
    let word = safe_tv::get_string(word).as_ptr().cast();
    Some((word, score.get_number(None) as i32))
}

/// `evalvars_init()`: fills `g:` and `v:`.
pub(super) fn init() {
    let vim_dict = super::eval_host::vim_dict();
    // SAFETY: the scopes and the table of `v:` variables are statics that nothing refers to yet; every
    // name in the table is a NUL-terminated literal.
    unsafe {
        reovim_init_var_dict(
            super::eval_host::global_dict(),
            retired::var_runtime_host::global_scope(),
            2,
        );
        reovim_init_var_dict(vim_dict, retired::var_runtime_host::vim_scope(), 1);
        (*vim_dict).lock = 2;
        let compat_table = super::eval_host::compat_table();
        crate::hashtab::reovim_hash_init(compat_table);
        let vimvars = core::slice::from_raw_parts_mut(
            retired::var_runtime_host::vimvars(),
            retired::VIMVAR_COUNT,
        );
        for variable in vimvars {
            let name = CStr::from_ptr(variable.name.cast()).to_bytes_with_nul();
            variable.item.key[..name.len()].copy_from_slice(name);
            variable.item.flags = vimvar_item_flags(variable.flags);
            let key = variable.item.key.as_mut_ptr();
            if variable.item.value.kind != UNKNOWN {
                crate::hashtab::reovim_hash_add(dict_table(vim_dict), key);
            }
            if variable.flags & 1 != 0 {
                crate::hashtab::reovim_hash_add(compat_table, key);
            }
        }
    }
    let indices = &retired::reovim_vars_init_indices;
    let version = crate::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version();
    let patch = crate::upcalls_l4_eval::reovim_upcall_l4e_highest_patch();
    set_vim_number(indices[0], i64::from(version));
    let long_version = version.wrapping_mul(10000).wrapping_add(patch);
    set_vim_number(indices[1], i64::from(long_version));
    init_msgpack_types(indices[2]);
    for &index in &indices[3..=4] {
        with_vim_value_mut(index, |value| {
            value.clear();
            let dict = Dict::alloc_with_lock(2).unwrap_or_else(|| std::process::abort());
            dict.refs += 1;
            value.set_payload(TypedPayload::Dict(dict));
        });
    }
    with_vim_value_mut(indices[5], |value| {
        value.clear();
        value.alloc_list(-1);
    });
    set_vim_string(indices[6], Some(b"normal"));
    for seed in &retired::reovim_vars_init_seeds {
        with_vim_value_mut(seed.index, |value| {
            value.clear();
            value.set_payload(match seed.kind {
                NUMBER => TypedPayload::Number(seed.value),
                BOOL => TypedPayload::Bool(seed.value as i32),
                SPECIAL => TypedPayload::Special(seed.value as i32),
                kind => TypedPayload::empty(kind),
            });
        });
    }
    set_vim_number(indices[7], i64::MAX);
    set_vim_number(indices[8], i64::MIN);
    set_vim_number(indices[9], 64);
    set_vim_number(indices[10], i64::from(i32::MAX));
    let echo_space = reovim_base::editor_globals::sc_col().wrapping_sub(1);
    set_vim_number(indices[11], i64::from(echo_space));
    // SAFETY: a partial of zeros is one without a function; it gets its name and its owner, `v:lua`.
    let partial = unsafe {
        let partial: *mut Partial =
            crate::allocation::xcalloc(1, core::mem::size_of::<Partial>()).cast();
        (*partial).name = crate::allocation::xcalloc(1, 1).cast();
        (*partial).refs.set(1);
        partial
    };
    with_vim_value_mut(VV_LUA_INDEX, |value| {
        value.set_payload(TypedPayload::Partial(partial))
    });
    parser::reovim_set_reg_var(0);
    init_start_reason(indices[6]);
}
/// Sets `v:msgpack_types`, whose lists the decoder compares by address.
fn init_msgpack_types(index: i32) {
    let Some(types) = Dict::alloc_with_lock(2) else {
        std::process::abort();
    };
    let lists = retired::msgpack_type_names.map(|name| {
        let Some(list) = List::alloc_new(0) else {
            std::process::abort();
        };
        list.lock = 2;
        list.refs += 1;
        let list: *mut List = list;
        types.add_owned(name.to_bytes(), Value::new(TypedPayload::List(list)));
        list.cast_const()
    });
    // SAFETY: nothing reads the lists before the end of the start, and the dictionary is live.
    unsafe {
        retired::eval_msgpack_type_lists.get().write(lists);
        reovim_set_vim_var_dict(index, types);
    }
}
/// Takes `v:startreason` from the environment when `:restart` started this process.
fn init_start_reason(index: i32) {
    let Some(reason) = std::env::var_os("__NVIM_STARTREASON") else {
        return;
    };
    let reason = std::os::unix::ffi::OsStrExt::as_bytes(reason.as_os_str());
    if is_restart_reason(reason) {
        set_vim_string(index, Some(reason));
    }
    // SAFETY: the name is a literal, and no other thread runs yet.
    unsafe { crate::environment::reovim_os_unsetenv(c"__NVIM_STARTREASON".as_ptr().cast()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CmdArgOpts<'a> {
    force_binary: i32,
    read_edit: bool,
    file_format: i32,
    encoding: Option<&'a [u8]>,
    bad_char: i32,
    mkdir: bool,
}

/// Pure Safe Rust formatter for `v:cmdarg`.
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

/// The value that `v:cmdarg` had before `set_cmdarg`.
pub struct SavedCmdarg(userfunc::OwnedXString);
fn replace_cmdarg(text: userfunc::OwnedXString) -> SavedCmdarg {
    let old = with_vim_value_mut(VV_CMDARG_INDEX, |value| {
        let old = value.text_ptr();
        value.set_payload(TypedPayload::Text(text.into_raw()));
        old
    });
    SavedCmdarg(userfunc::OwnedXString::from_raw(
        old.unwrap_or(ptr::null_mut()),
    ))
}
/// `set_cmdarg()`: `v:cmdarg` tells the `++opt` arguments of `command` from now on.
pub fn set_cmdarg(command: &userfunc::ExCommand) -> SavedCmdarg {
    let encoding = (command.encoding != 0).then(|| {
        // SAFETY: the offset is that of a NUL-terminated name in the text of the live command.
        unsafe { CStr::from_ptr(command.command.offset(command.encoding as isize).cast()) }
            .to_bytes()
    });
    let text = format_cmdarg_bytes(CmdArgOpts {
        force_binary: command.force_binary,
        read_edit: command.read_edit != 0,
        file_format: command.file_format,
        encoding,
        bad_char: command.bad_char,
        mkdir: command.mkdir != 0,
    });
    replace_cmdarg(userfunc::OwnedXString::from_bytes(&text))
}
/// Gives `v:cmdarg` its value from before `set_cmdarg` again.
pub fn restore_cmdarg(saved: SavedCmdarg) {
    replace_cmdarg(saved.0);
}

/// What a `:let` command says about each of its targets.
#[derive(Clone, Copy)]
pub(super) struct LetMode<'o> {
    /// `:const`: the variable is locked.
    pub(super) constant: bool,
    /// The bytes that may come after the target; `None` allows any.
    pub(super) endchars: Option<&'o [u8]>,
    /// The operator before the `=`, or `=` itself.
    pub(super) op: Option<&'o CStr>,
}

impl<'o> LetMode<'o> {
    /// For a command that is not `:let` and just assigns.
    pub(super) const PLAIN: Self = Self {
        constant: false,
        endchars: None,
        op: None,
    };

    /// The mode for a target in `[...]`.
    const fn within_list(self, endchars: &'o [u8]) -> Self {
        Self {
            endchars: Some(endchars),
            ..self
        }
    }

    /// Whether a target may end at the cursor, which is reported otherwise.
    pub(super) fn may_end_at(&self, cursor: &Cursor<'_>) -> bool {
        let allowed = parser::is_allowed_let_endchar(self.endchars, cursor.peek_after_white());
        if !allowed {
            safe_tv::emit_error(c"E18: Unexpected characters in :let");
        }
        allowed
    }

    /// The operator of a compound assignment.
    fn compound(&self) -> Option<(u8, &'o CStr)> {
        let op = self.op?;
        let first = *op.to_bytes().first()?;
        (first != b'=').then_some((first, op))
    }
}

/// Assigns `input` to the target at the cursor, moving it out unless `copy`. `origin` is a
/// walk that stands on the value that `input` is a copy of.
fn let_one(
    cursor: &mut Cursor<'_>,
    input: &mut Value,
    origin: Option<&ListWalk>,
    copy: bool,
    mode: &LetMode<'_>,
) -> bool {
    match cursor.peek() {
        b'$' => return parser::let_env(cursor, input, mode),
        b'&' => return let_option(cursor, input, mode),
        b'@' => return parser::let_register(cursor, input, mode),
        first => {
            if first != b'{' && !crate::value::expression::reovim_eval_isnamec1(i32::from(first)) {
                safe_tv::emit_string_error(reovim_base::errors::E_INVARG2, cursor.rest());
                return false;
            }
        }
    }
    let Ok(target) = lvalue::get_lval(cursor, lvalue::Purpose::Assign(input), 0, 2) else {
        return false;
    };
    if !mode.may_end_at(cursor) {
        return false;
    }
    // What the script in an index left in the item is what gets assigned.
    if target.ran_script
        && let Some(value) = origin.and_then(|origin| origin.current(lvalue::OwnedValue::copy_of))
    {
        safe_tv::clear_val(input);
        *input = value.into_inner();
    }
    // SAFETY: the target was resolved just now.
    unsafe { target.assign(input, copy, mode.constant, mode.op) };
    true
}

/// The `[a, b; c]` of `:let` and `:for`: how many names there are, and whether the last one takes
/// the rest of the List.
#[derive(Clone, Copy, Default)]
pub(super) struct TargetCount {
    pub(super) names: i32,
    pub(super) rest: bool,
}

/// Assigns `input` to the one target in `text`, or its items to those in `[...]`.
pub(super) fn let_vars(
    text: &CStr,
    input: &mut Value,
    origin: Option<&ListWalk>,
    copy: bool,
    count: TargetCount,
    mode: &LetMode<'_>,
) -> bool {
    let mut cursor = Cursor::new(text);
    if cursor.peek() == b'[' {
        return let_each(cursor, input, count, mode);
    }
    let_one(&mut cursor, input, origin, copy, mode)
}

/// Assigns the items of `input` to the targets in the `[...]` that `cursor` is at. On its own, so
/// that a single target does not pay for the frame.
#[inline(never)]
fn let_each(
    mut cursor: Cursor<'_>,
    input: &mut Value,
    count: TargetCount,
    mode: &LetMode<'_>,
) -> bool {
    if input.kind != LIST {
        safe_tv::emit_error(c"E714: List required");
        return false;
    }
    let length = input.as_list().map_or(0, List::len);
    if !count.rest && count.names < length {
        safe_tv::emit_error(c"E687: Less targets than List items");
        return false;
    }
    if count.names - i32::from(count.rest) > length {
        safe_tv::emit_error(c"E688: More targets than List items");
        return false;
    }
    // The index of a target can run a script that removes items from the List.
    let Some(mut walk) = ListWalk::new(input) else {
        // No value, which only `[; rest]` would get here with: that does not parse.
        return true;
    };
    while cursor.peek() != b']' {
        let Some(mut value) = walk.step_to_new(lvalue::OwnedValue::copy_of) else {
            safe_tv::emit_error(c"E688: More targets than List items");
            return false;
        };
        cursor.advance_white(1);
        let within = mode.within_list(b",;]");
        if !let_one(&mut cursor, value.as_mut(), Some(&walk), false, &within) {
            return false;
        }
        cursor.skip_white();
        match cursor.peek() {
            b',' | b']' => {}
            b';' => {
                let mut tail = lvalue::OwnedValue::empty();
                let Some(mut rest) = tail.as_mut().alloc_list(-1) else {
                    return false;
                };
                while let Some(value) = walk.step_to_new(lvalue::OwnedValue::copy_of) {
                    rest.append_value(value.into_inner());
                }
                cursor.advance_white(1);
                let within = mode.within_list(b"]");
                return let_one(&mut cursor, tail.as_mut(), None, false, &within);
            }
            _ => {
                safe_tv::emit_internal_error(c"ex_let_vars()");
                return false;
            }
        }
    }
    true
}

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
/// `ex_let()`: `:let` and `:const`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_let(mut command: ExCommand<'_>) {
    let constant = command.cmdidx == retired::CMD_CONST;
    let skip = command.skip != 0;
    let text = command.arg_cstr();
    let Some((count, end)) = skip_targets(text, false) else {
        return;
    };
    let mut cursor = Cursor::new(text);
    cursor.advance_white(end);
    let Some((assign_op, consumed)) = AssignOp::parse_ex_let(cursor.bytes()) else {
        let next = list_variables(text, skip);
        command.set_next_in_arg(next);
        return;
    };
    let mut value = lvalue::OwnedValue::empty();
    let mode = if assign_op == AssignOp::Heredoc {
        cursor.advance(consumed);
        let marker = cursor.pos();
        let Some(lines) = heredoc(&mut command, marker, false) else {
            return;
        };
        value = lines;
        LetMode {
            constant,
            endchars: Some(b"="),
            op: Some(c"="),
        }
    } else {
        cursor.advance_white(consumed);
        let _skip_guard = EmsgSkipGuard::new(skip);
        let mut context = EvalArg::for_command(skip);
        let frame = EvaluatorFrame::new();
        let (complete, next) =
            eval0_of_command(&frame, cursor.rest(), value.as_mut(), Some(&mut context));
        if let Some(next) = next {
            let next = next.map(|next| text.count_bytes() - next.count_bytes());
            command.set_next_in_arg(next);
        }
        if !complete {
            return;
        }
        let op = assign_op.op_cstr();
        LetMode {
            constant,
            endchars: Some(op.to_bytes()),
            op: Some(op),
        }
    };
    if !skip {
        let_vars(
            command.arg_cstr(),
            value.as_mut(),
            None,
            false,
            count,
            &mode,
        );
    }
}

/// `:let` without an assignment lists the variables it names, or all of them. Returns where in `text`
/// the next command starts.
fn list_variables(text: &CStr, skip: bool) -> Option<usize> {
    let mut first = 1;
    let mut end = 0;
    let kind = text.to_bytes_with_nul()[0];
    if kind == b'[' {
        safe_tv::emit_error(c"E474: Invalid argument");
    } else if !super::eval_host::ends_command(i32::from(kind)) {
        end = list_arguments(text, skip, &mut first);
    } else if !skip {
        for scope in VarScope::ALL {
            list_scope_vars(scope, &mut first);
        }
    }
    next_offset(text, end)
}

/// Shows one line of `:let`: the name, a mark for the type and the text of the value.
fn list_value(prefix: &CStr, name: &[u8], kind: i32, text: &CStr, first: &mut i32) {
    if *first != 0 {
        crate::message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
        crate::message::reovim_msg_start();
    } else {
        crate::message::reovim_msg_putchar(10);
    }
    // An empty text is a message of its own ("empty") for an ext_messages UI.
    if !prefix.is_empty() {
        crate::message::msg_puts_bytes(prefix.to_bytes());
    }
    crate::message::msg_puts_part(name, 0, false, name.is_empty());
    crate::message::reovim_msg_putchar(32);
    crate::message::reovim_msg_advance(22);
    let marker = value_list_marker(kind);
    crate::message::reovim_msg_putchar(i32::from(marker));
    let text = text.to_bytes();
    let shown = match text {
        [open, rest @ ..] if matches!(kind, LIST | DICT) && *open == marker => rest,
        _ => text,
    };
    crate::message::msg_outtrans_bytes(shown, 0, false);
    if matches!(kind, FUNC | PARTIAL) {
        crate::message::msg_puts_bytes(b"()");
    }
    if *first != 0 {
        crate::message::reovim_msg_clr_eos();
        *first = 0;
    }
}
/// The text that `:echo` shows for `value`.
fn echo_text(value: &Value) -> userfunc::OwnedXString {
    // SAFETY: the encoder only reads the value and returns a text that the caller owns.
    userfunc::OwnedXString::from_raw(unsafe {
        parser::reovim_encode_tv2echo(ptr::from_ref(value).cast_mut(), ptr::null_mut())
    })
}
/// The first used slot of `table` from `at` on, with its key and value.
fn next_entry(table: &HashTable, at: usize) -> Option<(usize, &CStr, &Value)> {
    let removed = crate::hashtab::removed();
    // SAFETY: a table has `mask + 1` slots, and the key of a live one is the NUL-terminated `key` of
    // an item of a Dict: the tables here are those of scopes.
    unsafe {
        let slots = core::slice::from_raw_parts(table.array, table.mask + 1);
        let at = at
            + slots
                .get(at..)?
                .iter()
                .position(|slot| slot.is_live(removed))?;
        let item = &*dict_item_from_key(slots[at].key);
        Some((at, CStr::from_ptr(slots[at].key.cast()), &item.value))
    }
}
/// Keys and values of `dict` in the order of its table.
fn dict_entries(dict: &Dict) -> impl Iterator<Item = (&CStr, &Value)> {
    let mut next = 0;
    core::iter::from_fn(move || {
        let (at, key, value) = next_entry(&dict.table, next)?;
        next = at + 1;
        Some((key, value))
    })
    .take(dict.table.used)
}
/// Lists the variables of `dict` that `:filter` lets through; a String that was never set only when
/// `unset` is true.
pub(super) fn list_dict_vars(dict: &Dict, prefix: &CStr, unset: bool, first: &mut i32) {
    for (key, value) in dict_entries(dict) {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        let mut filter = [0u8; 1025];
        let _ = format_filter_key(prefix.to_bytes(), key.to_bytes(), &mut filter);
        if crate::message::filtered_cstr(CStr::from_bytes_until_nul(&filter).unwrap_or(c"")) {
            continue;
        }
        if unset
            || value.scalar_snapshot() != Some(crate::value::ScalarSnapshot::NullContainer(STRING))
        {
            let text = echo_text(value);
            list_value(
                prefix,
                key.to_bytes(),
                value.kind,
                text.as_cstr().unwrap_or(c""),
                first,
            );
        }
    }
}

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

/// The next line of the script or the command line that `command` comes from.
fn source_line(command: &mut ExCommand<'_>) -> userfunc::OwnedXString {
    type Source = unsafe extern "C-unwind" fn(i32, *mut core::ffi::c_void, i32, bool) -> *mut u8;
    // SAFETY: `ea_getline` is null or the line source of the live command, which takes its `cookie`
    // and returns null or a text that the caller owns.
    userfunc::OwnedXString::from_raw(unsafe {
        core::mem::transmute::<*const core::ffi::c_void, Option<Source>>(command.ea_getline)
            .map_or(ptr::null_mut(), |source| {
                source(0, command.cookie, 0, false)
            })
    })
}
/// `heredoc_get()`: the lines after `=<<`, whose header starts at `at` of the argument of `command`.
/// `None` after an error. `script` is for `:lua << marker`.
pub fn heredoc(command: &mut ExCommand<'_>, at: usize, script: bool) -> Option<lvalue::OwnedValue> {
    // With line breaks in the command itself, the lines come from there.
    let inline = memchr::memchr(b'\n', &command.arg()[at..])
        .map(|line_break| command.split_arg_at(at + line_break).to_vec());
    if inline.is_none() && command.ea_getline.is_null() {
        safe_tv::emit_error(c"E991: Cannot use =<< here");
        return None;
    }
    let header = &command.arg_cstr()[at..];
    let parsed = match parse_heredoc_header_bytes(header.to_bytes(), script) {
        Ok(parsed) => parsed,
        Err(error) => {
            match error {
                HeredocHeaderError::TrailingArg(offset) => safe_tv::emit_string_error(
                    reovim_base::errors::E_TRAILING_ARG,
                    &header[offset..],
                ),
                HeredocHeaderError::LowercaseMarker => {
                    safe_tv::emit_error(c"E221: Marker cannot start with lower case letter")
                }
                HeredocHeaderError::MissingMarker => {
                    safe_tv::emit_error(c"E172: Missing marker");
                }
            }
            return None;
        }
    };
    let line = if parsed.trim { command.line() } else { b"" };
    let mut reader = HeredocReader {
        marker: parsed.marker.to_vec(),
        marker_indent: line[..leading_ws_len(line)].to_vec(),
        text_indent: (!parsed.trim).then(Vec::new),
        evaluate: parsed.evaluate && command.skip == 0,
        failed: false,
        lines: lvalue::OwnedValue::empty(),
    };
    reader.lines.as_mut().alloc_list(0);
    let mut ended = false;
    if let Some(tail) = inline {
        let mut next = 0;
        while !ended && next < tail.len() {
            let rest = &tail[next..];
            let len = memchr::memchr(b'\n', rest).unwrap_or(rest.len());
            ended = reader.ends_at(&rest[..len]);
            next = (next + len + 1).min(tail.len());
        }
        command.set_next_after_split(Some(next));
    } else {
        while !ended {
            let line = source_line(command);
            let Some(line) = line.as_cstr() else {
                break;
            };
            ended = reader.ends_at(line.to_bytes());
        }
    }
    if !ended && !script {
        lvalue::with_terminated(&reader.marker, |marker| {
            safe_tv::emit_string_error(c"E990: Missing end marker '%s'", marker);
        });
    }
    (!reader.failed).then_some(reader.lines)
}
/// Collects the lines of a heredoc.
struct HeredocReader {
    marker: Vec<u8>,
    /// What may stand before the marker: the indent of the command, with "trim".
    marker_indent: Vec<u8>,
    /// What is taken off every line; `None` until the first line with a text shows it.
    text_indent: Option<Vec<u8>>,
    evaluate: bool,
    /// An expression failed; the lines up to the marker are only skipped.
    failed: bool,
    lines: lvalue::OwnedValue,
}
impl HeredocReader {
    /// Takes one line; true when it is the marker.
    fn ends_at(&mut self, line: &[u8]) -> bool {
        let text = line.strip_prefix(&self.marker_indent[..]).unwrap_or(line);
        if text == self.marker {
            return true;
        }
        if self.failed {
            return false;
        }
        if self.text_indent.is_none() && !line.is_empty() {
            self.text_indent = Some(line[..leading_ws_len(line)].to_vec());
        }
        let indent = self.text_indent.as_deref().unwrap_or_default();
        let text = &line[common_prefix_len(line, indent)..];
        if self.evaluate {
            match lvalue::with_terminated(text, parser::eval_all_expr_in_str) {
                Some(text) => self.append(&text),
                None => self.failed = true,
            }
        } else {
            self.append(text);
        }
        false
    }
    fn append(&mut self, text: &[u8]) {
        append_text(self.lines.as_mut(), text);
    }
}
/// Adds a String to the List that `value` holds.
fn append_text(value: &mut Value, text: &[u8]) {
    // SAFETY: the list is live, and nothing else refers to its values while one is added.
    if let Some(list) = unsafe { value.list_ptr().as_mut() } {
        list.append_bytes(text);
    }
}

/// `list_arg_vars()`: lists the variables that `text` names. Returns where in `text` it stopped.
fn list_arguments(text: &CStr, skip: bool, first: &mut i32) -> usize {
    let frame = EvaluatorFrame::new();
    let mut cursor = Cursor::new(text);
    let mut error = false;
    while !super::eval_host::ends_command(i32::from(cursor.peek()))
        && !reovim_base::editor_globals::got_int()
    {
        if error || skip {
            let name = super::find_name_end_bytes(cursor.rest().to_bytes_with_nul(), 3);
            cursor.advance(name.end);
            if !is_ws_or_cmd_end(cursor.peek()) {
                reovim_base::editor_globals::set_emsg_severe(1);
                safe_tv::emit_string_error(reovim_base::errors::E_TRAILING_ARG, cursor.rest());
                break;
            }
        } else {
            let start = cursor.pos();
            match read_name(&frame, &mut cursor, true, true) {
                Err(NameError::Expansion) if !retired::reovim_evaluator_aborting() => {
                    reovim_base::editor_globals::set_emsg_severe(1);
                    safe_tv::emit_string_error(reovim_base::errors::E_INVARG2, cursor.rest());
                    break;
                }
                Err(_) => error = true,
                Ok(name) => {
                    error = !list_argument(&frame, &mut cursor, (text, start), &name, first);
                }
            }
        }
        cursor.skip_white();
    }
    cursor.pos()
}
/// Lists the variable `found`, which `text` has at `start`, or the scope of that name, with the
/// subscript at the cursor. False when it has no value.
fn list_argument(
    frame: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    (text, start): (&CStr, usize),
    found: &Name<'_>,
    first: &mut i32,
) -> bool {
    let (name, length) = (found.as_cstr(), found.len());
    let mut value = lvalue::OwnedValue::empty();
    if !parser::variable_value(frame, (name, length), value.as_mut(), true, false) {
        return false;
    }
    let subscript = cursor.pos();
    let read = super::with_evaluate_context(|context| {
        parser::handle_subscript(frame, cursor, value.as_mut(), Some(context), true)
    });
    if !read {
        return false;
    }
    let end = cursor.pos();
    if end == subscript && length == 2 && name.to_bytes()[1] == b':' {
        match VarScope::from_scope_prefix(&name.to_bytes()[..2]) {
            Some(scope) => list_scope_vars(scope, first),
            None => safe_tv::emit_string_error(c"E738: Can't list variables for %s", name),
        }
        return true;
    }
    let shown = if end == subscript && found.is_expanded() {
        name.to_bytes()
    } else {
        &text.to_bytes()[start..end]
    };
    let value = value.as_ref();
    let echoed = echo_text(value);
    list_value(
        c"",
        shown,
        value.kind,
        echoed.as_cstr().unwrap_or(c""),
        first,
    );
    true
}

/// `:let &option = value`, with the cursor at the `&`.
pub(super) fn let_option(cursor: &mut Cursor<'_>, value: &Value, mode: &LetMode<'_>) -> bool {
    if mode.constant {
        safe_tv::emit_error(c"E996: Cannot lock an option");
        return false;
    }
    let Some(found) = parser::read_option_name(cursor) else {
        safe_tv::emit_error(c"E18: Unexpected characters in :let");
        return false;
    };
    if !mode.may_end_at(cursor) {
        return false;
    }
    lvalue::with_terminated(found.name, |name| {
        let option = OptionRef::new(name, found.index, found.scope);
        let Some(current) = option.current() else {
            safe_tv::emit_string_error(c"E355: Unknown option: %s", name);
            return false;
        };
        let compound = mode.compound();
        if let Some((first, op)) = compound
            && !current.takes_operator(first)
        {
            safe_tv::emit_string_error(c"E734: Wrong variable type for %s=", op);
            return false;
        }
        let Ok(new) = option.convert(value) else {
            return false;
        };
        match (new, compound) {
            (None, _) => {}
            (Some(new), Some((op, _))) if !retired::is_option_hidden(found.index) => {
                option.set(&current.combine(op, new));
            }
            (Some(new), _) => option.set(&new),
        }
        true
    })
}

fn adopt_option_context(which: usize) {
    let option = retired::get_option(retired::EXPR_OPTIONS[which]);
    retired::var_runtime_host::script_context().set(option.context.get());
}
/// Evaluates the text of an option; false after an error.
fn evaluate_option(expression: &CStr, value: &mut Value) -> bool {
    super::with_evaluate_context(|context| {
        super::eval0_simple(&EvaluatorFrame::new(), expression, value, Some(context))
    })
}
/// `eval_charconvert()`: whether 'charconvert' converted the file `input` to `output`.
pub fn charconvert(from: &CStr, to: &CStr, input: &CStr, output: &CStr) -> bool {
    let _sctx_guard = ScriptContextGuard::save();
    let indices = &retired::EXPR_VARIABLES[..4];
    for (&index, text) in indices.iter().zip([from, to, input, output]) {
        set_vim_string(index, Some(text.to_bytes()));
    }
    adopt_option_context(0);
    let expression = reovim_base::option_values::CHARCONVERT.read();
    let mut error = false;
    let mut value = lvalue::OwnedValue::empty();
    let failed = if evaluate_option(&expression, value.as_mut()) {
        value.as_ref().get_number(Some(&mut error)) != 0
    } else {
        true
    };
    for &index in indices {
        set_vim_string(index, None);
    }
    !(failed || error)
}
/// `eval_diff()`, or `eval_patch()` with `patch`: evaluates 'diffexpr' or 'patchexpr' for the files.
pub fn file_expression(
    input: Option<&CStr>,
    other: Option<&CStr>,
    output: Option<&CStr>,
    patch: bool,
) {
    let _sctx_guard = ScriptContextGuard::save();
    let variables = &retired::EXPR_VARIABLES;
    let indices = [
        variables[2],
        variables[if patch { 5 } else { 4 }],
        variables[3],
    ];
    for (index, text) in indices.into_iter().zip([input, other, output]) {
        set_vim_string(index, text.map(CStr::to_bytes));
    }
    adopt_option_context(if patch { 2 } else { 1 });
    let expression = if patch {
        &reovim_base::option_values::PATCHEXPR
    } else {
        &reovim_base::option_values::DIFFEXPR
    }
    .read();
    evaluate_option(&expression, lvalue::OwnedValue::empty().as_mut());
    for index in indices {
        set_vim_string(index, None);
    }
}
/// `eval_spell_expr()`: the list, which the caller owns, that `expression` gives with `v:val` set to
/// `word`; null when it gives none.
pub fn spell_expr(word: &CStr, expression: &CStr) -> *mut List {
    let _sctx_guard = ScriptContextGuard::save();
    let index = retired::EXPR_VARIABLES[6];
    let mut old = Value::unknown();
    reovim_prepare_vimvar(index, &mut old);
    set_vim_string(index, Some(word.to_bytes()));
    let mut result = Value::unknown();
    let evaluated = {
        let _emsg_guard = EmsgOffGuard::new(reovim_base::option_values::VERBOSE.get() == 0);
        adopt_option_context(3);
        let frame = EvaluatorFrame::new();
        let mut cursor = Cursor::new(expression);
        cursor.skip_white();
        super::simple_func_call(&frame, cursor.rest(), &mut result).unwrap_or_else(|| {
            super::with_evaluate_context(|context| {
                super::eval1(&frame, &mut cursor, &mut result, Some(context))
            })
        })
    };
    let list = match result.payload() {
        TypedPayload::List(list) if evaluated => list,
        _ => {
            result.clear();
            ptr::null_mut()
        }
    };
    set_vim_string(index, None);
    reovim_restore_vimvar(index, &old);
    list
}

/// `get_user_var_name()`: the name of the next variable to complete, null after the last one. It is
/// valid until the next call.
pub fn variable_completion(expand: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    let mut state = retired::completion_state();
    if index == 0 {
        state = VarCompletion::default();
    }
    let context = reovim_features::completion::boundary::command_context_window();
    let mut found = None;
    for scope in 0..4 {
        let table = if scope == 0 {
            reovim_vars_get_global_table()
        } else {
            completion_table(scope as i32, context)
        };
        // SAFETY: the table is null or that of a live scope, and no script runs here.
        let Some(table) = (unsafe { table.as_ref() }) else {
            continue;
        };
        if state.done[scope] < table.used {
            let start = if state.done[scope] == 0 {
                0
            } else {
                state.slot + 1
            };
            state.done[scope] += 1;
            let Some((at, key, _)) = next_entry(table, start) else {
                continue;
            };
            state.slot = at;
            found = Some((VarScope::completion_prefix(scope), key));
            break;
        }
    }
    if found.is_none() && state.done[4] < retired::VIMVAR_COUNT {
        found = Some((b'v', retired::vim_name(state.done[4])));
        state.done[4] += 1;
    }
    retired::set_completion_state(state);
    let Some((prefix, key)) = found else {
        retired::drop_prefixed_name();
        return ptr::null_mut();
    };
    // SAFETY: the pattern is null or a NUL-terminated part of the text being completed.
    let pattern = unsafe {
        let pattern = expand.pattern.get().cast::<core::ffi::c_char>();
        (!pattern.is_null()).then(|| CStr::from_ptr(pattern))
    };
    if prefix == b'g' && !pattern.is_some_and(|text| text.to_bytes().starts_with(b"g:")) {
        return key.as_ptr().cast_mut().cast();
    }
    retired::prefixed_name(prefix, key)
}
/// `del_menutrans_vars()`: removes the `g:menutrans_` variables.
pub fn delete_menu_translations() {
    let dict = super::eval_host::global_dict();
    let found: Vec<*mut DictItem> = with_scope_dict(VarScope::Global, |dict| {
        dict_entries(dict)
            .filter(|(key, _)| key.to_bytes().starts_with(b"menutrans_"))
            .map(|(key, _)| dict_item_from_key(key.as_ptr().cast()))
            .collect()
    })
    .unwrap_or_default();
    // SAFETY: the items are in the live dictionary, each once, and no script runs in between.
    unsafe {
        crate::hashtab::reovim_hash_lock(dict_table(dict));
        for item in found {
            reovim_tv_dict_item_remove(dict, item);
        }
        crate::hashtab::reovim_hash_unlock_full(dict_table(dict));
    }
}

/// `new_script_vars()`: makes the `s:` scope of the script `index`, which has none yet.
pub fn reovim_vars_new_script(index: i32) {
    assert!((1..=retired::reovim_gc_script_count()).contains(&index));
    // SAFETY: the script exists, and its scope is never released, like the script.
    unsafe {
        let script: *mut ScriptVars =
            crate::allocation::xcalloc(1, core::mem::size_of::<ScriptVars>()).cast();
        let item = ptr::addr_of_mut!((*script).item).cast();
        reovim_init_var_dict(ptr::addr_of_mut!((*script).dict), item, 1);
        *retired::script_item_slot(index) = script;
    }
}
/// `assert_error()`: adds `text` to `v:errors`, which becomes a List when it is none.
pub fn assert_error(text: &[u8]) {
    with_vim_value_mut(retired::reovim_vars_init_indices[5], |errors| {
        if errors.list_ptr().is_null() {
            errors.clear();
            errors.alloc_list(1);
        }
        append_text(errors, text);
    });
}

/// `ex_unlet()`: `:unlet`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_unlet(mut command: ExCommand<'_>) {
    let force = command.forceit != 0;
    let flags = if force { retired::GLV_QUIET } else { 0 };
    let skip = command.skip != 0;
    let arg = command.arg_cstr();
    if let Some(end) = unletlock(arg, skip, flags, VarAction::Unlet { force }) {
        let next = next_offset(arg, end);
        command.set_next_in_arg(next);
    }
}
/// Where in `arg` the command after the bar at `end` starts, if there is one.
fn next_offset(arg: &CStr, end: usize) -> Option<usize> {
    super::next_command(&arg[end..]).map(|next| arg.count_bytes() - next.count_bytes())
}
/// `ex_lockvar()`: `:lockvar` and `:unlockvar`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_lockvar(mut command: ExCommand<'_>) {
    let arg = command.arg_cstr();
    let mut cursor = Cursor::new(arg);
    let deep = if command.forceit != 0 {
        -1
    } else if cursor.peek().is_ascii_digit() {
        let (deep, digits) = reovim_base::text::getdigits_i32_bytes(cursor.bytes(), false, -1);
        cursor.advance_white(digits);
        deep
    } else {
        2
    };
    let start = cursor.pos();
    let lock = command.cmdidx == retired::CMD_LOCKVAR;
    let skip = command.skip != 0;
    if let Some(end) = unletlock(cursor.rest(), skip, 0, VarAction::Lock { lock, deep }) {
        let next = next_offset(arg, start + end);
        command.set_next_in_arg(next);
    }
}
/// Variable table completed for scope `a0` (1 = `b:`, 2 = `w:`, 3 = `t:`); `b:` and `w:` come
/// from `context`, the command line's context window.
#[inline]
pub(crate) fn completion_table(
    a0: i32,
    context: Option<reovim_base::typed_refs::LiveWindow<'_>>,
) -> *mut HashTable {
    use reovim_state::typed_refs::{buf, win};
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
        crate::value::window::tab_scope::current_dict()
    };
    if dict.is_null() {
        ptr::null_mut()
    } else {
        dict_table(dict)
    }
}

pub use self::{
    reovim_vars_get_global_dict as get_globvar_dict,
    reovim_vars_get_global_table as get_globvar_ht, set_vim_number as set_vim_var_nr,
    vim_var_list as get_vim_var_list,
};

#[cfg(test)]
mod vars_safe_tests {
    use super::{
        AssignOp, CmdArgOpts, DICT, FUNC, HeredocHeader, HeredocHeaderError, LIST, NUMBER, PARTIAL,
        STRING, VarScope, common_prefix_len, format_cmdarg_bytes, format_filter_key,
        is_restart_reason, leading_ws_len, next_offset, parse_heredoc_header_bytes,
        value_list_marker, vimvar_item_flags,
    };

    #[test]
    fn the_next_command_starts_after_the_bar() {
        assert_eq!(next_offset(c"x | y", 2), Some(3));
        assert_eq!(next_offset(c"x\ny", 1), Some(2));
        assert_eq!(next_offset(c"x", 1), None);
        assert_eq!(next_offset(c"x \" note", 2), None);
    }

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
        assert_eq!(AssignOp::Concat.op_cstr(), c".");
        assert_eq!(AssignOp::Heredoc.op_cstr(), c"=");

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

    fn heredoc_lines(
        marker: &[u8],
        indent: &[u8],
        trim: bool,
        text: &[&[u8]],
    ) -> (Vec<Vec<u8>>, bool) {
        let mut reader = super::HeredocReader {
            marker: marker.to_vec(),
            marker_indent: indent.to_vec(),
            text_indent: (!trim).then(Vec::new),
            evaluate: false,
            failed: false,
            lines: super::lvalue::OwnedValue::empty(),
        };
        reader.lines.as_mut().alloc_list(0);
        let ended = text.iter().any(|line| reader.ends_at(line));
        let list = reader.lines.as_ref().as_list().expect("a list");
        let lines = list.iter().filter_map(|value| value.as_text());
        (lines.map(|line| line.to_bytes().to_vec()).collect(), ended)
    }

    #[test]
    fn a_heredoc_ends_at_its_marker() {
        let (lines, ended) =
            heredoc_lines(b"END", b"", false, &[b" a", b"", b" END", b"END", b"b"]);
        assert_eq!(lines, [b" a".to_vec(), Vec::new(), b" END".to_vec()]);
        assert!(ended);
        assert!(!heredoc_lines(b"END", b"", false, &[b"a"]).1);
    }

    #[test]
    fn trim_takes_the_indent_of_the_first_text_off_every_line() {
        let text: [&[u8]; 6] = [b"", b"    a", b"      b", b"  c", b"  END", b"d"];
        let (lines, ended) = heredoc_lines(b"END", b"  ", true, &text);
        assert_eq!(
            lines,
            [b"".to_vec(), b"a".to_vec(), b"  b".to_vec(), b"c".to_vec()]
        );
        assert!(ended);
    }
}
