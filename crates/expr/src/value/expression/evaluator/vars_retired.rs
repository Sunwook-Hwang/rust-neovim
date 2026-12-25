//! Retired `eval/vars.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_evaluator_host`, `reovim_variable_host`, `reovim_var_runtime_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::funcs_retired::Data;
use super::*;
use crate::decoration::{ApiArray, ApiString};
use crate::startup::globals_retired;
use crate::value::expression::evaluator::{Builtin, MpackParser, RandomState};

use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name;

#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
use crate::runtime::retired::c_new_script_item as new_script_item;
use crate::runtime::retired::c_sourcing_a_script as sourcing_a_script;
use crate::runtime::retired::script_items;
pub(crate) unsafe extern "C" fn builtin_lookup(name: *const u8) -> *const Builtin {
    // SAFETY: Caller supplies a valid NUL-terminated builtin name on the editor main thread.
    unsafe { crate::value::expression::evaluator::funcs_retired::find_internal_func(name).cast() }
}
/// `mpack_parser_init()` over the evaluator's parser view.
pub(crate) use crate::mpack::parser_init as mpack_parser_init;
pub(super) use crate::options::option_retired::c_get_option as get_option;
pub(super) use crate::options::option_retired::c_is_option_hidden as is_option_hidden;
use crate::options::option_retired::c_is_tty_option as is_tty_option;
use crate::options::option_retired::c_option_has_type as option_has_type;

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

const fn zero_dict() -> Dict {
    Dict {
        lock: 0,
        scope: 0,
        refs: 0,
        copy_id: 0,
        table: HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: ptr::null_mut(),
            smallarray: [const {
                HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }
            }; 16],
        },
        copy_dict: ptr::null_mut(),
        used_next: ptr::null_mut(),
        used_prev: ptr::null_mut(),
        watchers: Queue {
            next: ptr::null_mut(),
            prev: ptr::null_mut(),
        },
        lua_ref: 0,
    }
}

const fn vim_var(name: *const u8, kind: i32, flags: i8) -> VimVar {
    VimVar {
        name: name.cast_mut(),
        item: VimItem {
            value: zero_value(kind),
            flags: 0,
            key: [0; 17],
        },
        flags,
    }
}

thread_local! {
    static GLOBVARS_VAR: core::cell::UnsafeCell<ScopeItem> =
        const { core::cell::UnsafeCell::new(ScopeItem::EMPTY) };
    static GLOBVARDICT: core::cell::UnsafeCell<Dict> =
        const { core::cell::UnsafeCell::new(zero_dict()) };
    static COMPAT_HASHTAB: core::cell::UnsafeCell<HashTable> = const {
        core::cell::UnsafeCell::new(HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: ptr::null_mut(),
            smallarray: [const {
                HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }
            }; 16],
        })
    };
    static VIMVARS_VAR: core::cell::UnsafeCell<ScopeItem> =
        const { core::cell::UnsafeCell::new(ScopeItem::EMPTY) };
    static VIMVARDICT: core::cell::UnsafeCell<Dict> =
        const { core::cell::UnsafeCell::new(zero_dict()) };
    static REOVIM_RANDOM_STATE: core::cell::UnsafeCell<RandomState> = const {
        core::cell::UnsafeCell::new(RandomState {
            words: [0; 4],
            initialized: false,
        })
    };
    static REOVIM_VARS_COMPLETION: core::cell::UnsafeCell<VarCompletion> = const {
        core::cell::UnsafeCell::new(VarCompletion {
            done: [0; 5],
            item: ptr::null_mut(),
        })
    };
    static VARNAMEBUF: core::cell::UnsafeCell<*mut u8> =
        const { core::cell::UnsafeCell::new(ptr::null_mut()) };
    static VARNAMEBUFLEN: core::cell::UnsafeCell<usize> = const { core::cell::UnsafeCell::new(0) };
}

pub(super) const VIMVAR_COUNT: usize = 107;
thread_local! {
    static VIMVARS: core::cell::UnsafeCell<[VimVar; VIMVAR_COUNT]> = const {
        core::cell::UnsafeCell::new([
    vim_var(c"count".as_ptr().cast(), 1, 2),
    vim_var(c"count1".as_ptr().cast(), 1, 2),
    vim_var(c"prevcount".as_ptr().cast(), 1, 2),
    vim_var(c"errmsg".as_ptr().cast(), 2, 0),
    vim_var(c"warningmsg".as_ptr().cast(), 2, 0),
    vim_var(c"statusmsg".as_ptr().cast(), 2, 0),
    vim_var(c"shell_error".as_ptr().cast(), 1, 2),
    vim_var(c"this_session".as_ptr().cast(), 2, 0),
    vim_var(c"version".as_ptr().cast(), 1, 3),
    vim_var(c"lnum".as_ptr().cast(), 1, 4),
    vim_var(c"termrequest".as_ptr().cast(), 2, 2),
    vim_var(c"termresponse".as_ptr().cast(), 2, 2),
    vim_var(c"fname".as_ptr().cast(), 2, 2),
    vim_var(c"lang".as_ptr().cast(), 2, 2),
    vim_var(c"lc_time".as_ptr().cast(), 2, 2),
    vim_var(c"ctype".as_ptr().cast(), 2, 2),
    vim_var(c"charconvert_from".as_ptr().cast(), 2, 2),
    vim_var(c"charconvert_to".as_ptr().cast(), 2, 2),
    vim_var(c"fname_in".as_ptr().cast(), 2, 2),
    vim_var(c"fname_out".as_ptr().cast(), 2, 2),
    vim_var(c"fname_new".as_ptr().cast(), 2, 2),
    vim_var(c"fname_diff".as_ptr().cast(), 2, 2),
    vim_var(c"cmdarg".as_ptr().cast(), 2, 2),
    vim_var(c"foldstart".as_ptr().cast(), 1, 4),
    vim_var(c"foldend".as_ptr().cast(), 1, 4),
    vim_var(c"folddashes".as_ptr().cast(), 2, 4),
    vim_var(c"foldlevel".as_ptr().cast(), 1, 4),
    vim_var(c"progname".as_ptr().cast(), 2, 2),
    vim_var(c"servername".as_ptr().cast(), 2, 2),
    vim_var(c"dying".as_ptr().cast(), 1, 2),
    vim_var(c"exception".as_ptr().cast(), 2, 2),
    vim_var(c"throwpoint".as_ptr().cast(), 2, 2),
    vim_var(c"register".as_ptr().cast(), 2, 2),
    vim_var(c"cmdbang".as_ptr().cast(), 1, 2),
    vim_var(c"insertmode".as_ptr().cast(), 2, 2),
    vim_var(c"val".as_ptr().cast(), 0, 2),
    vim_var(c"key".as_ptr().cast(), 0, 2),
    vim_var(c"profiling".as_ptr().cast(), 1, 2),
    vim_var(c"fcs_reason".as_ptr().cast(), 2, 2),
    vim_var(c"fcs_choice".as_ptr().cast(), 2, 0),
    vim_var(c"beval_bufnr".as_ptr().cast(), 1, 2),
    vim_var(c"beval_winnr".as_ptr().cast(), 1, 2),
    vim_var(c"beval_winid".as_ptr().cast(), 1, 2),
    vim_var(c"beval_lnum".as_ptr().cast(), 1, 2),
    vim_var(c"beval_col".as_ptr().cast(), 1, 2),
    vim_var(c"beval_text".as_ptr().cast(), 2, 2),
    vim_var(c"scrollstart".as_ptr().cast(), 2, 0),
    vim_var(c"swapname".as_ptr().cast(), 2, 2),
    vim_var(c"swapchoice".as_ptr().cast(), 2, 0),
    vim_var(c"swapcommand".as_ptr().cast(), 2, 2),
    vim_var(c"char".as_ptr().cast(), 2, 0),
    vim_var(c"mouse_win".as_ptr().cast(), 1, 0),
    vim_var(c"mouse_winid".as_ptr().cast(), 1, 0),
    vim_var(c"mouse_lnum".as_ptr().cast(), 1, 0),
    vim_var(c"mouse_col".as_ptr().cast(), 1, 0),
    vim_var(c"operator".as_ptr().cast(), 2, 2),
    vim_var(c"searchforward".as_ptr().cast(), 1, 0),
    vim_var(c"hlsearch".as_ptr().cast(), 1, 0),
    vim_var(c"oldfiles".as_ptr().cast(), 4, 0),
    vim_var(c"windowid".as_ptr().cast(), 1, 4),
    vim_var(c"progpath".as_ptr().cast(), 2, 2),
    vim_var(c"completed_item".as_ptr().cast(), 5, 0),
    vim_var(c"option_new".as_ptr().cast(), 2, 2),
    vim_var(c"option_old".as_ptr().cast(), 2, 2),
    vim_var(c"option_oldlocal".as_ptr().cast(), 2, 2),
    vim_var(c"option_oldglobal".as_ptr().cast(), 2, 2),
    vim_var(c"option_command".as_ptr().cast(), 2, 2),
    vim_var(c"option_type".as_ptr().cast(), 2, 2),
    vim_var(c"errors".as_ptr().cast(), 4, 0),
    vim_var(c"false".as_ptr().cast(), 7, 2),
    vim_var(c"true".as_ptr().cast(), 7, 2),
    vim_var(c"null".as_ptr().cast(), 8, 2),
    vim_var(c"numbermax".as_ptr().cast(), 1, 2),
    vim_var(c"numbermin".as_ptr().cast(), 1, 2),
    vim_var(c"numbersize".as_ptr().cast(), 1, 2),
    vim_var(c"vim_did_enter".as_ptr().cast(), 1, 2),
    vim_var(c"testing".as_ptr().cast(), 1, 0),
    vim_var(c"t_number".as_ptr().cast(), 1, 2),
    vim_var(c"t_string".as_ptr().cast(), 1, 2),
    vim_var(c"t_func".as_ptr().cast(), 1, 2),
    vim_var(c"t_list".as_ptr().cast(), 1, 2),
    vim_var(c"t_dict".as_ptr().cast(), 1, 2),
    vim_var(c"t_float".as_ptr().cast(), 1, 2),
    vim_var(c"t_bool".as_ptr().cast(), 1, 2),
    vim_var(c"t_blob".as_ptr().cast(), 1, 2),
    vim_var(c"event".as_ptr().cast(), 5, 2),
    vim_var(c"versionlong".as_ptr().cast(), 1, 2),
    vim_var(c"echospace".as_ptr().cast(), 1, 2),
    vim_var(c"argf".as_ptr().cast(), 4, 2),
    vim_var(c"argv".as_ptr().cast(), 4, 2),
    vim_var(c"collate".as_ptr().cast(), 2, 2),
    vim_var(c"exiting".as_ptr().cast(), 1, 2),
    vim_var(c"maxcol".as_ptr().cast(), 1, 2),
    vim_var(c"stacktrace".as_ptr().cast(), 4, 2),
    vim_var(c"vim_did_init".as_ptr().cast(), 1, 2),
    vim_var(c"stderr".as_ptr().cast(), 1, 2),
    vim_var(c"msgpack_types".as_ptr().cast(), 5, 2),
    vim_var(c"_null_string".as_ptr().cast(), 2, 2),
    vim_var(c"_null_list".as_ptr().cast(), 4, 2),
    vim_var(c"_null_dict".as_ptr().cast(), 5, 2),
    vim_var(c"_null_blob".as_ptr().cast(), 10, 2),
    vim_var(c"lua".as_ptr().cast(), 9, 2),
    vim_var(c"relnum".as_ptr().cast(), 1, 2),
    vim_var(c"virtnum".as_ptr().cast(), 1, 2),
    vim_var(c"starttime".as_ptr().cast(), 1, 2),
    vim_var(c"exitreason".as_ptr().cast(), 2, 2),
    vim_var(c"startreason".as_ptr().cast(), 2, 2),
        ])
    };
}

static msgpack_type_names: [SyncConstU8; 8] = [
    SyncConstU8(c"nil".as_ptr().cast()),
    SyncConstU8(c"boolean".as_ptr().cast()),
    SyncConstU8(c"integer".as_ptr().cast()),
    SyncConstU8(c"float".as_ptr().cast()),
    SyncConstU8(c"string".as_ptr().cast()),
    SyncConstU8(c"array".as_ptr().cast()),
    SyncConstU8(c"map".as_ptr().cast()),
    SyncConstU8(c"ext".as_ptr().cast()),
];

pub use crate::value::abi_types::eval_msgpack_type_lists;

static reovim_variable_indices: [i32; 6] = [32, 30, 31, 2, 0, 1];
/// `v:option_new` to `v:option_type`.
pub(super) const OPTION_VARIABLES: [i32; 6] = [62, 63, 64, 65, 66, 67];
static reovim_vars_init_indices: [i32; 12] = [8, 86, 96, 61, 85, 68, 106, 72, 73, 74, 92, 87];
static reovim_vars_init_seeds: [InitSeed; 16] = [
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
static reovim_vars_expr_indices: [i32; 7] = [16, 17, 18, 19, 20, 21, 35];
static reovim_vars_expr_options: [i32; 4] = [36, 72, 215, 288];

#[inline]
fn script_item_slot(id: i32) -> *mut *mut ScriptVars {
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
pub(super) fn current_script_dict() -> *mut Dict {
    // SAFETY: a global of the editor thread, read once.
    let id = unsafe { (*var_runtime_host::script_context()).id };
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

pub(crate) unsafe extern "C" fn reovim_evaluator_new_script(sid: *mut i32) {
    // SAFETY: Caller supplies a writable `sid` out-pointer on the editor main thread.
    unsafe {
        new_script_item(ptr::null_mut(), sid);
    }
}

pub(crate) fn reovim_evaluator_redraw_some() {
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(UPD_SOME_VALID)
}

pub(crate) use crate::upcalls_features::reovim_upcall_feat_ex_aborting as reovim_evaluator_aborting;

pub(crate) fn reovim_evaluator_lua_callback(ref_id: i32) -> bool {
    // SAFETY: Invokes a zero-arg Lua callback ref on the editor main thread.
    unsafe {
        let rv = crate::upcalls::reovim_lua_call_ref(
            ref_id,
            ptr::null(),
            ApiArray {
                items: ptr::null_mut(),
                size: 0,
                capacity: 0,
            },
            1,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        rv.kind == 1 && rv.data.boolean
    }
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
pub(crate) use crate::value::control::reovim_value_item_lock as reovim_evaluator_item_lock;

pub(crate) fn reovim_evaluator_option_func(opt_idx: i32) -> bool {
    get_option(opt_idx).flags() & OPT_FLAG_FUNC != 0
}

pub(crate) use crate::environment::expand::expand_env_save as reovim_evaluator_expand_env;
pub(crate) use crate::search::patterns::retired::entry_set_search_direction as reovim_evaluator_search_direction;

pub(super) unsafe extern "C" fn reovim_vars_store_script(id: i32, script: *mut ScriptVars) {
    // SAFETY: `id` is a valid 1-based script id in `script_items` on the editor main thread.
    unsafe {
        *script_item_slot(id) = script;
    }
}

pub mod var_host_fns {
    use super::*;

    #[inline(always)]
    pub(crate) fn indices() -> *const i32 {
        (&raw const reovim_variable_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn prefix_buffer() -> *mut *mut u8 {
        VARNAMEBUF.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn prefix_capacity() -> *mut usize {
        VARNAMEBUFLEN.with(core::cell::UnsafeCell::get)
    }
}

pub mod eval_host_fns {
    use super::*;

    #[inline(always)]
    pub(crate) fn compat_table() -> *mut HashTable {
        COMPAT_HASHTAB.with(core::cell::UnsafeCell::get)
    }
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
    pub(crate) fn script_count() -> *const i32 {
        script_items.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn illvar() -> *const u8 {
        c"E461: Illegal variable name: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn fixed_var() -> *const u8 {
        c"E795: Cannot delete variable %.*s".as_ptr().cast()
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
    pub(crate) fn callback_depth() -> *mut i32 {
        super::super::super::retired::reovim_callback_depth_ptr()
    }
    #[inline(always)]
    pub(crate) fn empty_func() -> *const u8 {
        c"E1192: Empty function name".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn command_recursive() -> *const u8 {
        c"E169: Command too recursive".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn too_many_args() -> *const u8 {
        c"E118: Too many arguments for function: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn too_few_args() -> *const u8 {
        c"E119: Not enough arguments for function: %s"
            .as_ptr()
            .cast()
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
    pub(crate) fn first_window() -> *mut *mut c_void {
        globals_retired::firstwin.get().cast()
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
    pub(crate) fn vimvars() -> *mut VimVar {
        VIMVARS.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn locals_used() -> *mut *mut bool {
        super::super::super::retired::eval_lavars_used_ptr()
    }
    #[inline(always)]
    pub(crate) fn global_scope() -> *mut DictItem {
        GLOBVARS_VAR.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn vim_scope() -> *mut DictItem {
        VIMVARS_VAR.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn msgpack_names() -> *const *const u8 {
        (&raw const msgpack_type_names).cast()
    }
    #[inline(always)]
    pub(crate) fn msgpack_lists() -> *mut *const List {
        eval_msgpack_type_lists.get().cast()
    }
    #[inline(always)]
    pub(crate) fn init_indices() -> *const i32 {
        (&raw const reovim_vars_init_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn seeds() -> *const InitSeed {
        (&raw const reovim_vars_init_seeds).cast()
    }
    #[inline(always)]
    pub(crate) fn completion() -> *mut VarCompletion {
        REOVIM_VARS_COMPLETION.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn prefix_buffer() -> *mut *mut u8 {
        VARNAMEBUF.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn prefix_capacity() -> *mut usize {
        VARNAMEBUFLEN.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn script_context() -> *mut parser::ScriptContext {
        globals_retired::current_sctx.get().cast()
    }
    #[inline(always)]
    pub(crate) fn expr_indices() -> *const i32 {
        (&raw const reovim_vars_expr_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn expr_options() -> *const i32 {
        (&raw const reovim_vars_expr_options).cast()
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

pub fn reovim_gc_script_table(index: i32) -> *mut HashTable {
    // SAFETY: `index` is in `1..=reovim_gc_script_count()` on the editor main thread.
    unsafe { ptr::addr_of_mut!((**script_item_slot(index)).dict.table) }
}

pub fn reovim_gc_global_table() -> *mut HashTable {
    // SAFETY: `GLOBVARDICT` is a live thread-local `Dict` on the editor main thread.
    unsafe { ptr::addr_of_mut!((*GLOBVARDICT.with(core::cell::UnsafeCell::get)).table) }
}

pub fn reovim_gc_vim_table() -> *mut HashTable {
    // SAFETY: `VIMVARDICT` is a live thread-local `Dict` on the editor main thread.
    unsafe { ptr::addr_of_mut!((*VIMVARDICT.with(core::cell::UnsafeCell::get)).table) }
}

/// `ex_let()`: `:let` and `:const`.
///
/// # Safety
/// `command` is the live command record.
#[unsafe(export_name = "ex_let")]
pub unsafe extern "C-unwind" fn ex_let(command: *mut crate::value::abi_types::Exarg) {
    // SAFETY: the caller's contract is that of the callee.
    unsafe { super::reovim_vars_ex_let(command) }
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
