//! Retired `eval/vars.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_evaluator_host`, `reovim_variable_host`, `reovim_var_runtime_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::funcs_retired::Data;
use super::*;
use crate::decoration::{ApiArray, ApiString};
use crate::script::{Call, Keep};
use crate::startup::globals_retired;
use crate::value::expression::evaluator::{MpackParser, RandomState};

use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name;

#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
/// `mpack_parser_init()` over the evaluator's parser view.
pub(crate) use crate::mpack::parser_init as mpack_parser_init;
pub(super) use crate::options::option_retired::c_get_option as get_option;
pub(super) use crate::options::option_retired::c_is_option_hidden as is_option_hidden;
use crate::options::option_retired::c_is_tty_option as is_tty_option;
use crate::options::option_retired::c_option_has_type as option_has_type;
use crate::runtime::retired::c_new_script_item as new_script_item;
use crate::runtime::retired::script_items;
use crate::value::dict_item::OwnedItem;
use core::cell::Cell;

#[repr(transparent)]
pub struct SyncConstU8(*const u8);
unsafe impl Sync for SyncConstU8 {}

const UPD_SOME_VALID: i32 = 35;
pub(crate) const SID_STR: i32 = -10;
pub(crate) const SID_LUA: i32 = -8;
pub(super) const CMD_LOCKVAR: i32 = 256;
pub(crate) const CMD_CONST: i32 = 99;
const OPT_FLAG_FUNC: u32 = 16777216;
pub(crate) const GLV_QUIET: i32 = 2;

const fn zero_value(kind: i32) -> Value {
    Value::new(TypedPayload::empty(kind))
}

const fn vim_var(name: &'static CStr, kind: i32, flags: i8) -> VimVar {
    VimVar { name, kind, flags }
}

thread_local! {
    static GLOBVARDICT: core::cell::UnsafeCell<Dict> =
        const { core::cell::UnsafeCell::new(Dict::empty()) };
    static VIMVARDICT: core::cell::UnsafeCell<Dict> =
        const { core::cell::UnsafeCell::new(Dict::empty()) };
    static REOVIM_RANDOM_STATE: core::cell::UnsafeCell<RandomState> = const {
        core::cell::UnsafeCell::new(RandomState {
            words: [0; 4],
            initialized: false,
        })
    };
    static REOVIM_VARS_COMPLETION: core::cell::Cell<VarCompletion> =
        core::cell::Cell::new(VarCompletion::default());
    /// The last name that [`prefixed_name`] made.
    static PREFIXED_NAME: core::cell::Cell<Vec<u8>> = const { core::cell::Cell::new(Vec::new()) };
}

pub(super) fn completion_state() -> VarCompletion {
    REOVIM_VARS_COMPLETION.get()
}
pub(super) fn set_completion_state(state: VarCompletion) {
    REOVIM_VARS_COMPLETION.set(state);
}
/// `cat_prefix_varname()`: `name` in the scope `prefix`, valid until the next call.
pub(in crate::value::expression) fn prefixed_name(prefix: u8, name: &CStr) -> *mut u8 {
    let mut text = PREFIXED_NAME.take();
    text.resize(name.count_bytes() + 3, 0);
    parser::write_prefixed_varname(prefix, name.to_bytes(), &mut text);
    let start = text.as_mut_ptr();
    PREFIXED_NAME.set(text);
    start
}
pub(super) fn drop_prefixed_name() {
    PREFIXED_NAME.take();
}
/// The name of the `v:` variable at `index`.
pub(in crate::value::expression) fn vim_name(index: usize) -> &'static CStr {
    VIMVARS[index].name
}

pub(in crate::value::expression) const VIMVAR_COUNT: usize = 107;
thread_local! {
    /// The items of the `v:` variables, which keep their addresses from the start to the end.
    static VIM_ITEMS: [Cell<*mut DictItem>; VIMVAR_COUNT] =
        const { [const { Cell::new(ptr::null_mut()) }; VIMVAR_COUNT] };
    /// Those that `v:` does not have now.
    static PARKED: [Cell<Option<OwnedItem>>; VIMVAR_COUNT] =
        const { [const { Cell::new(None) }; VIMVAR_COUNT] };
}

/// The item of the `v:` variable at `index`; `None` when the table has no such index.
#[inline(always)]
pub(in crate::value::expression) fn vim_item(index: i32) -> Option<*mut DictItem> {
    let index = usize::try_from(index).ok()?;
    VIM_ITEMS.with(|items| items.get(index).map(Cell::get))
}
/// Takes the item of the variable at `index`, which `v:` does not have.
pub(in crate::value::expression) fn unpark(index: i32) -> Option<OwnedItem> {
    PARKED.with(|parked| parked[index as usize].take())
}
/// Keeps the item of the variable at `index` while `v:` does not have it.
pub(in crate::value::expression) fn park(index: i32, item: OwnedItem) {
    PARKED.with(|parked| parked[index as usize].set(Some(item)));
}
/// Makes all `v:` variables.
pub(super) fn init_vim_items(vim: &mut Dict) {
    for (index, variable) in (0..).zip(&VIMVARS) {
        let flags = super::vimvar_item_flags(variable.flags);
        let value = zero_value(variable.kind);
        let mut item = OwnedItem::new(variable.name.to_bytes(), value, flags);
        VIM_ITEMS.with(|items| items[index as usize].set(&raw mut *item));
        if variable.kind == UNKNOWN {
            park(index, item);
        } else {
            let _ = vim.add_owned(item);
        }
    }
}

static VIMVARS: [VimVar; VIMVAR_COUNT] = [
    vim_var(c"count", 1, 2),
    vim_var(c"count1", 1, 2),
    vim_var(c"prevcount", 1, 2),
    vim_var(c"errmsg", 2, 0),
    vim_var(c"warningmsg", 2, 0),
    vim_var(c"statusmsg", 2, 0),
    vim_var(c"shell_error", 1, 2),
    vim_var(c"this_session", 2, 0),
    vim_var(c"version", 1, 2),
    vim_var(c"lnum", 1, 4),
    vim_var(c"termrequest", 2, 2),
    vim_var(c"termresponse", 2, 2),
    vim_var(c"fname", 2, 2),
    vim_var(c"lang", 2, 2),
    vim_var(c"lc_time", 2, 2),
    vim_var(c"ctype", 2, 2),
    vim_var(c"charconvert_from", 2, 2),
    vim_var(c"charconvert_to", 2, 2),
    vim_var(c"fname_in", 2, 2),
    vim_var(c"fname_out", 2, 2),
    vim_var(c"fname_new", 2, 2),
    vim_var(c"fname_diff", 2, 2),
    vim_var(c"cmdarg", 2, 2),
    vim_var(c"foldstart", 1, 4),
    vim_var(c"foldend", 1, 4),
    vim_var(c"folddashes", 2, 4),
    vim_var(c"foldlevel", 1, 4),
    vim_var(c"progname", 2, 2),
    vim_var(c"servername", 2, 2),
    vim_var(c"dying", 1, 2),
    vim_var(c"exception", 2, 2),
    vim_var(c"throwpoint", 2, 2),
    vim_var(c"register", 2, 2),
    vim_var(c"cmdbang", 1, 2),
    vim_var(c"insertmode", 2, 2),
    vim_var(c"val", 0, 2),
    vim_var(c"key", 0, 2),
    vim_var(c"profiling", 1, 2),
    vim_var(c"fcs_reason", 2, 2),
    vim_var(c"fcs_choice", 2, 0),
    vim_var(c"beval_bufnr", 1, 2),
    vim_var(c"beval_winnr", 1, 2),
    vim_var(c"beval_winid", 1, 2),
    vim_var(c"beval_lnum", 1, 2),
    vim_var(c"beval_col", 1, 2),
    vim_var(c"beval_text", 2, 2),
    vim_var(c"scrollstart", 2, 0),
    vim_var(c"swapname", 2, 2),
    vim_var(c"swapchoice", 2, 0),
    vim_var(c"swapcommand", 2, 2),
    vim_var(c"char", 2, 0),
    vim_var(c"mouse_win", 1, 0),
    vim_var(c"mouse_winid", 1, 0),
    vim_var(c"mouse_lnum", 1, 0),
    vim_var(c"mouse_col", 1, 0),
    vim_var(c"operator", 2, 2),
    vim_var(c"searchforward", 1, 0),
    vim_var(c"hlsearch", 1, 0),
    vim_var(c"oldfiles", 4, 0),
    vim_var(c"windowid", 1, 4),
    vim_var(c"progpath", 2, 2),
    vim_var(c"completed_item", 5, 0),
    vim_var(c"option_new", 2, 2),
    vim_var(c"option_old", 2, 2),
    vim_var(c"option_oldlocal", 2, 2),
    vim_var(c"option_oldglobal", 2, 2),
    vim_var(c"option_command", 2, 2),
    vim_var(c"option_type", 2, 2),
    vim_var(c"errors", 4, 0),
    vim_var(c"false", 7, 2),
    vim_var(c"true", 7, 2),
    vim_var(c"null", 8, 2),
    vim_var(c"numbermax", 1, 2),
    vim_var(c"numbermin", 1, 2),
    vim_var(c"numbersize", 1, 2),
    vim_var(c"vim_did_enter", 1, 2),
    vim_var(c"testing", 1, 0),
    vim_var(c"t_number", 1, 2),
    vim_var(c"t_string", 1, 2),
    vim_var(c"t_func", 1, 2),
    vim_var(c"t_list", 1, 2),
    vim_var(c"t_dict", 1, 2),
    vim_var(c"t_float", 1, 2),
    vim_var(c"t_bool", 1, 2),
    vim_var(c"t_blob", 1, 2),
    vim_var(c"event", 5, 2),
    vim_var(c"versionlong", 1, 2),
    vim_var(c"echospace", 1, 2),
    vim_var(c"argf", 4, 2),
    vim_var(c"argv", 4, 2),
    vim_var(c"collate", 2, 2),
    vim_var(c"exiting", 1, 2),
    vim_var(c"maxcol", 1, 2),
    vim_var(c"stacktrace", 4, 2),
    vim_var(c"vim_did_init", 1, 2),
    vim_var(c"stderr", 1, 2),
    vim_var(c"msgpack_types", 5, 2),
    vim_var(c"_null_string", 2, 2),
    vim_var(c"_null_list", 4, 2),
    vim_var(c"_null_dict", 5, 2),
    vim_var(c"_null_blob", 10, 2),
    vim_var(c"lua", 9, 2),
    vim_var(c"relnum", 1, 2),
    vim_var(c"virtnum", 1, 2),
    vim_var(c"starttime", 1, 2),
    vim_var(c"exitreason", 2, 2),
    vim_var(c"startreason", 2, 2),
];

pub(super) static msgpack_type_names: [&CStr; 8] = [
    c"nil", c"boolean", c"integer", c"float", c"string", c"array", c"map", c"ext",
];

pub use crate::value::abi_types::eval_msgpack_type_lists;

/// `v:option_new` to `v:option_type`.
pub(super) const OPTION_VARIABLES: [i32; 6] = [62, 63, 64, 65, 66, 67];
pub(in crate::value::expression) static reovim_vars_init_indices: [i32; 12] =
    [8, 86, 96, 61, 85, 68, 106, 72, 73, 74, 92, 87];
pub(super) static reovim_vars_init_seeds: [InitSeed; 16] = [
    InitSeed {
        index: 95,
        kind: 1,
        value: 2,
    },
    InitSeed {
        index: 56,
        kind: 1,
        value: 1,
    },
    InitSeed {
        index: 57,
        kind: 1,
        value: 1,
    },
    InitSeed {
        index: 1,
        kind: 1,
        value: 1,
    },
    InitSeed {
        index: 91,
        kind: 8,
        value: 0,
    },
    InitSeed {
        index: 77,
        kind: 1,
        value: 0,
    },
    InitSeed {
        index: 78,
        kind: 1,
        value: 1,
    },
    InitSeed {
        index: 79,
        kind: 1,
        value: 2,
    },
    InitSeed {
        index: 80,
        kind: 1,
        value: 3,
    },
    InitSeed {
        index: 81,
        kind: 1,
        value: 4,
    },
    InitSeed {
        index: 82,
        kind: 1,
        value: 5,
    },
    InitSeed {
        index: 83,
        kind: 1,
        value: 6,
    },
    InitSeed {
        index: 84,
        kind: 1,
        value: 10,
    },
    InitSeed {
        index: 69,
        kind: 7,
        value: 0,
    },
    InitSeed {
        index: 70,
        kind: 7,
        value: 1,
    },
    InitSeed {
        index: 71,
        kind: 8,
        value: 0,
    },
];
/// The `v:` variables that the file and spell expressions read.
pub(super) const EXPR_VARIABLES: [i32; 7] = [16, 17, 18, 19, 20, 21, 35];
/// 'charconvert', 'diffexpr', 'patchexpr' and 'spellsuggest'.
pub(super) const EXPR_OPTIONS: [i32; 4] = [36, 72, 215, 288];

#[inline]
pub(super) fn script_item_slot(id: i32) -> *mut *mut ScriptVars {
    // SAFETY: `id` is a valid 1-based script id in `script_items` on the editor main thread.
    unsafe {
        let items = (*script_items.get()).data.cast::<*mut *mut ScriptVars>();
        *items.add((id - 1) as usize)
    }
}

pub(crate) fn reovim_evaluator_script_dict(id: i32) -> *mut Dict {
    // SAFETY: `script_item_slot(id)` points to an initialized `ScriptVars` entry.
    unsafe { ptr::addr_of_mut!((**script_item_slot(id)).dict) }
}

/// The `s:` dictionary of the running script, null outside a script.
pub(in super::super) fn current_script_dict() -> *mut Dict {
    let id = var_runtime_host::script_context().get().id;
    if id > 0 && id <= reovim_gc_script_count() {
        reovim_evaluator_script_dict(id)
    } else {
        ptr::null_mut()
    }
}

pub(crate) fn reovim_evaluator_resolve_context() {
    // SAFETY: `current_sctx` is live on the editor main thread.
    unsafe { crate::upcalls::reovim_lua_set_sctx(globals_retired::current_sctx.get().cast()) }
}

/// Gives the running script, which has none, an ID and an `s:` scope.
pub(in super::super) fn new_context_script() {
    let mut id = 0;
    // SAFETY: a script without a name; `id` is written during the call.
    unsafe { new_script_item(ptr::null_mut(), &mut id) };
    let context = var_runtime_host::script_context();
    let mut running = context.get();
    running.id = id;
    context.set(running);
}

pub(crate) fn reovim_evaluator_redraw_some() {
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(UPD_SOME_VALID)
}

pub(crate) use crate::upcalls_features::reovim_upcall_feat_ex_aborting as reovim_evaluator_aborting;

pub(crate) fn reovim_evaluator_lua_callback(ref_id: i32) -> bool {
    Call::new(&[], Keep::Truth).is_true(ref_id, None)
}

pub(crate) use crate::upcalls::reovim_lua_func_exists as reovim_evaluator_lua_exists;
pub(crate) use crate::upcalls::reovim_lua_is_table as reovim_evaluator_lua_table;
pub(crate) use crate::upcalls::reovim_lua_table_callable as reovim_evaluator_lua_register_table;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_exists as reovim_evaluator_command_exists;

pub(crate) unsafe extern "C-unwind" fn reovim_evaluator_lua_eval(
    text: *const u8,
    len: usize,
    argvars: *mut Value,
    rettv: *mut Value,
) {
    // SAFETY: Caller supplies valid `(text, len)`, `argvars`, and `rettv` on the main thread.
    unsafe {
        crate::upcalls::reovim_lua_typval_eval(
            ApiString {
                data: text.cast_mut(),
                size: len,
            },
            argvars,
            rettv,
        )
    }
}

pub(crate) use crate::value::decode::json::reovim_json_decode as reovim_evaluator_json_decode;
pub(crate) use crate::value::decode::msgpack::reovim_mpack_unpack as reovim_evaluator_unpack_value;

pub(crate) use crate::value::decode::msgpack::reovim_mpack_parse as reovim_evaluator_parse_value;

pub(crate) use crate::value::decode::msgpack::reovim_mpack_error_free as reovim_evaluator_parser_error_free;

pub(crate) use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name as reovim_evaluator_function_completion;

pub(crate) use crate::options::option_retired::c_is_tty_option as reovim_evaluator_option_tty;
pub(crate) use crate::options::option_retired::c_option_has_type as reovim_evaluator_option_type;

pub(crate) fn reovim_evaluator_option_func(opt_idx: i32) -> bool {
    get_option(opt_idx).flags() & OPT_FLAG_FUNC != 0
}

pub(crate) use crate::environment::expand::expand_env_save as reovim_evaluator_expand_env;
pub(crate) use crate::search::patterns::retired::entry_set_search_direction as reovim_evaluator_search_direction;

pub mod eval_host_fns {
    use super::*;

    #[inline(always)]
    pub fn global_dict() -> *mut Dict {
        GLOBVARDICT.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub fn vim_dict() -> *mut Dict {
        VIMVARDICT.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn script_id() -> *mut i32 {
        globals_retired::current_sctx.get().cast()
    }
    #[inline(always)]
    pub(crate) fn illvar() -> *const u8 {
        c"E461: Illegal variable name: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn textlock() -> *mut i32 {
        globals_retired::textlock.get().cast()
    }
    #[inline(always)]
    pub(crate) fn invexpr() -> *const u8 {
        c"E15: Invalid expression: \"%s\"".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn trailing_arg() -> *const u8 {
        c"E488: Trailing characters: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_funcref() -> *const u8 {
        c"E695: Cannot index a Funcref".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_float() -> *const u8 {
        c"E806: Using a Float as a String".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_special() -> *const u8 {
        c"E909: Cannot index a special variable".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn stray_curly() -> *const u8 {
        c"E1278: Stray '}' without a matching '{': %s"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn evaluate_context() -> *mut EvalArg {
        globals_retired::EVALARG_EVALUATE.get().cast()
    }
    #[inline(always)]
    pub(crate) fn list_end() -> *const u8 {
        c"E697: Missing end of List ']': %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn empty_option() -> *mut u8 {
        globals_retired::empty_string_option.get().cast()
    }
    #[inline(always)]
    pub fn gc() -> *const gc::GcHost {
        reovim_gc_host()
    }
    #[inline(always)]
    pub(crate) fn invarg() -> *const u8 {
        c"E475: Invalid argument: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn empty_func() -> *const u8 {
        c"E1192: Empty function name".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn too_many_args() -> *const u8 {
        c"E118: Too many arguments for function: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unknown_func() -> *const u8 {
        c"E117: Unknown function: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn random() -> *mut RandomState {
        REOVIM_RANDOM_STATE.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn unknown_option() -> *const u8 {
        c"E355: Unknown option: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn string_required() -> *const u8 {
        c"E928: String required".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn current_buffer() -> *mut *mut c_void {
        globals_retired::curbuf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *mut *mut c_void {
        globals_retired::curwin.get().cast()
    }
    #[inline(always)]
    pub(crate) fn list_argument() -> *const u8 {
        c"E686: Argument of %s must be a List".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn list_blob_argument() -> *const u8 {
        c"E899: Argument of %s must be a List or Blob"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn list_dict_blob() -> *const u8 {
        c"E896: Argument of %s must be a List, Dictionary or Blob"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument_value() -> *const u8 {
        c"E475: Invalid value for argument %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_buffer_name() -> *const u8 {
        c"E158: Invalid buffer name: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn buffer_not_loaded() -> *const u8 {
        c"E681: Buffer is not loaded".as_ptr().cast()
    }
}

pub mod var_runtime_host {
    use super::*;

    #[inline(always)]
    pub(crate) fn locals_used() -> *mut *mut bool {
        super::super::super::retired::eval_lavars_used_ptr()
    }
    #[inline(always)]
    pub(crate) fn script_context() -> &'static core::cell::Cell<crate::options::OptionContext> {
        // SAFETY: the storage has the size and alignment of the four fields, which are integers, and
        // only the editor thread uses it.
        unsafe { &*globals_retired::current_sctx.get().cast() }
    }
    #[inline(always)]
    pub(crate) fn invalid_argument() -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn lvalue() -> *const lvalue::LValueHost {
        reovim_lvalue_host()
    }
}

pub fn reovim_gc_script_count() -> i32 {
    // SAFETY: `script_items` is live on the editor main thread during GC.
    unsafe { (*script_items.get()).len }
}

pub fn reovim_gc_script_dict(index: i32) -> *mut Dict {
    // SAFETY: `index` is in `1..=reovim_gc_script_count()` on the editor main thread.
    unsafe { ptr::addr_of_mut!((**script_item_slot(index)).dict) }
}

pub fn reovim_gc_global_dict() -> *mut Dict {
    GLOBVARDICT.with(core::cell::UnsafeCell::get)
}

pub fn reovim_gc_vim_dict() -> *mut Dict {
    VIMVARDICT.with(core::cell::UnsafeCell::get)
}

/// `set_vim_var_string()`: stores a copy of a text in a `v:` variable.
///
/// # Safety
/// `string` is null, a C string when `len` is -1, or readable up to its first NUL or `len` bytes.
#[unsafe(export_name = "set_vim_var_string")]
pub unsafe extern "C-unwind" fn set_vim_var_string(index: i32, string: *const u8, len: isize) {
    let text = (!string.is_null()).then(|| {
        // SAFETY: the caller's contract.
        unsafe {
            let length = if len == -1 {
                crate::value::garray::string_len(string)
            } else {
                crate::ffi::libc_ext::strnlen(string.cast(), len as usize)
            };
            core::slice::from_raw_parts(string, length)
        }
    });
    super::set_vim_string(index, text);
}
