//! Retired `eval/vars.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_evaluator_host`, `reovim_variable_host`, `reovim_var_runtime_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::funcs_retired::Data;
use super::*;
use crate::decoration::{ApiArray, ApiString};
use crate::hashtab::HashHost;
use crate::startup::globals_retired;
use crate::value::expression::evaluator::LValue;
use crate::value::expression::evaluator::{Builtin, EvaluatorHost, MpackParser, RandomState};

use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name;

#[inline]
const fn reovim_window_host() -> *const crate::value::window::WindowHost {
    (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
}
use crate::value::expression::reovim_expression_host;
#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_hash_host() -> *const HashHost {
    (&raw const crate::foundations::hashtab_retired::REOVIM_HASH_HOST).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
use crate::runtime::retired::c_new_script_item as new_script_item;
use crate::runtime::retired::c_sourcing_a_script as sourcing_a_script;
use crate::runtime::retired::script_items;
pub(crate) unsafe extern "C" fn builtin_lookup(name: *const u8) -> *const Builtin {
    unsafe { crate::value::expression::evaluator::funcs_retired::find_internal_func(name).cast() }
}
use crate::options::option_retired::c_get_option as get_option;
pub(super) use crate::options::option_retired::c_get_option_sctx as get_option_sctx;
pub(super) use crate::options::option_retired::c_is_option_hidden as is_option_hidden;
use crate::options::option_retired::c_is_tty_option as is_tty_option;
use crate::options::option_retired::c_option_has_type as option_has_type;
use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired::tv_get_buf;
/// `mpack_parser_init()` over the evaluator's parser view.
pub(crate) unsafe extern "C" fn mpack_parser_init(parser: *mut MpackParser, flags: u32) {
    unsafe { crate::mpack::parser_init(parser.cast(), flags) }
}

#[repr(transparent)]
pub struct SyncConstU8(*const u8);
unsafe impl Sync for SyncConstU8 {}

const UPD_SOME_VALID: i32 = 35;
pub(crate) const SID_STR: i32 = -10;
pub(crate) const SID_LUA: i32 = -8;
const CMD_LOCKVAR: i32 = 256;
pub(crate) const CMD_CONST: i32 = 99;
const OPT_FLAG_FUNC: u32 = 16777216;
pub(crate) const GLV_QUIET: i32 = 2;

const fn zero_value(kind: i32) -> Value {
    Value {
        kind,
        lock: 0,
        data: Payload { number: 0 },
    }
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

const fn zero_scope_item() -> ScopeItem {
    ScopeItem {
        value: zero_value(0),
        flags: 0,
        key: 0,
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
        const { core::cell::UnsafeCell::new(zero_scope_item()) };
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
        const { core::cell::UnsafeCell::new(zero_scope_item()) };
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
}

static mut varnamebuf: *mut u8 = ptr::null_mut();
static mut varnamebuflen: usize = 0;
static mut redir_lval: *mut LValue = ptr::null_mut();
static mut redir_endp: *mut u8 = ptr::null_mut();
static mut redir_varname: *mut u8 = ptr::null_mut();
static mut redir_ga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};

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
static reovim_vars_option_reset: [i32; 6] = [62, 63, 64, 65, 66, 67];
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
unsafe fn script_item_slot(id: i32) -> *mut *mut ScriptVars {
    unsafe {
        let items = script_items.data.cast::<*mut *mut ScriptVars>();
        *items.add((id - 1) as usize)
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_script_dict(id: i32) -> *mut Dict {
    unsafe { ptr::addr_of_mut!((**script_item_slot(id)).dict) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_resolve_context() {
    unsafe {
        crate::upcalls::reovim_lua_set_sctx(
            (&raw mut globals_retired::current_sctx).cast(),
            crate::host_tables::lua_runtime(),
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_new_script(sid: *mut i32) {
    unsafe {
        new_script_item(ptr::null_mut(), sid);
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_redraw_some() {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(UPD_SOME_VALID) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_sourcing(eap: *const c_void) -> bool {
    unsafe { sourcing_a_script(eap.cast_mut().cast()) != 0 }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_aborting() -> bool {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_aborting() }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_lua_callback(ref_id: i32) -> bool {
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
            crate::host_tables::lua_runtime(),
        );
        rv.kind == 1 && rv.data.boolean
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_lua_table(arg: *const Value) -> bool {
    unsafe { crate::upcalls::reovim_lua_is_table(arg, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_lua_register_table(arg: *const Value) -> *mut u8 {
    unsafe { crate::upcalls::reovim_lua_table_callable(arg, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_lua_exists(name: *const u8) -> bool {
    unsafe { crate::upcalls::reovim_lua_func_exists(name, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_command_exists(name: *const u8) -> i32 {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_exists(name) }
}

pub(crate) unsafe extern "C-unwind" fn reovim_evaluator_lua_eval(
    text: *const u8,
    len: usize,
    argvars: *mut Value,
    rettv: *mut Value,
) {
    unsafe {
        crate::upcalls::reovim_lua_typval_eval(
            ApiString {
                data: text.cast_mut(),
                size: len,
            },
            argvars,
            rettv,
            crate::host_tables::lua_runtime(),
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_json_decode(
    buf: *const u8,
    buf_len: usize,
    rettv: *mut Value,
) -> i32 {
    unsafe {
        crate::value::decode::json::reovim_json_decode(
            &raw const crate::value::decode::json::retired::reovim_decode_host,
            buf,
            buf_len,
            rettv,
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_unpack_value(
    buf: *mut *const u8,
    len: *mut usize,
    rettv: *mut Value,
) -> i32 {
    unsafe {
        crate::value::decode::msgpack::reovim_mpack_unpack(
            &raw const crate::value::decode::json::retired::reovim_decode_host,
            buf,
            len,
            rettv,
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_parse_value(
    parser: *mut MpackParser,
    buf: *mut *const u8,
    len: *mut usize,
) -> i32 {
    unsafe {
        crate::value::decode::msgpack::reovim_mpack_parse(
            &raw const crate::value::decode::json::retired::reovim_decode_host,
            parser.cast(),
            buf,
            len,
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_parser_error_free(parser: *mut MpackParser) {
    unsafe {
        crate::value::decode::msgpack::reovim_mpack_error_free(
            &raw const crate::value::decode::json::retired::reovim_decode_host,
            parser.cast(),
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_function_completion(
    xp: *mut c_void,
    idx: i32,
) -> *mut u8 {
    unsafe { get_function_name(xp, idx) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_command_lock(eap: *const c_void) -> bool {
    unsafe { *eap.cast::<u8>().add(64).cast::<i32>() == CMD_LOCKVAR }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_item_lock(
    tv: *mut Value,
    deep: i32,
    lock: bool,
    check_refcount: bool,
) {
    unsafe { crate::value::typval_retired::entry_tv_item_lock(tv, deep, lock, check_refcount) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_option_tty(name: *const u8) -> bool {
    unsafe { is_tty_option(name) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_option_type(opt_idx: i32, typ: i32) -> bool {
    unsafe { option_has_type(opt_idx, typ) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_option_func(opt_idx: i32) -> bool {
    unsafe { (*get_option(opt_idx).cast::<u8>().add(16).cast::<u32>() & OPT_FLAG_FUNC) != 0 }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_value_buffer(
    tv: *const Value,
    curtab_only: bool,
) -> *mut c_void {
    unsafe { tv_get_buf(tv.cast_mut(), i32::from(curtab_only)) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_expand_env(s: *const u8) -> *mut u8 {
    unsafe { crate::environment::expand::expand_env_save(s) }
}

pub(crate) unsafe extern "C" fn reovim_evaluator_search_direction(cdir: i32) {
    unsafe { crate::search::patterns::retired::entry_set_search_direction(cdir) }
}

pub(super) unsafe extern "C" fn reovim_vars_store_script(id: i32, script: *mut ScriptVars) {
    unsafe {
        *script_item_slot(id) = script;
    }
}

pub(super) unsafe extern "C" fn reovim_vars_completion_pattern(xp: *const c_void) -> *const u8 {
    unsafe { *xp.cast::<*const u8>() }
}

#[repr(C)]
pub struct RetiredVariableTable {
    indices: *const i32,
    redir_name: *mut *mut u8,
    redir_value: *mut *mut LValue,
    redir_end: *mut *mut u8,
    redir_array: *mut GArray,
    prefix_buffer: *mut *mut u8,
    prefix_capacity: *mut usize,
}

impl parser::VariableHost {
    #[inline(always)]
    pub(crate) fn indices(&self) -> *const i32 {
        (&raw const reovim_variable_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn redir_name(&self) -> *mut *mut u8 {
        &raw mut redir_varname
    }
    #[inline(always)]
    pub(crate) fn redir_value(&self) -> *mut *mut LValue {
        &raw mut redir_lval
    }
    #[inline(always)]
    pub(crate) fn redir_end(&self) -> *mut *mut u8 {
        &raw mut redir_endp
    }
    #[inline(always)]
    pub(crate) fn redir_array(&self) -> *mut GArray {
        &raw mut redir_ga
    }
    #[inline(always)]
    pub(crate) fn prefix_buffer(&self) -> *mut *mut u8 {
        &raw mut varnamebuf
    }
    #[inline(always)]
    pub(crate) fn prefix_capacity(&self) -> *mut usize {
        &raw mut varnamebuflen
    }
}

unsafe impl Sync for RetiredVariableTable {}

pub static reovim_evaluator_host: EvaluatorHost = EvaluatorHost(0);

impl EvaluatorHost {
    #[inline(always)]
    pub(crate) fn window_owner(&self) -> *const crate::value::window::WindowHost {
        reovim_window_host()
    }
    #[inline(always)]
    pub(crate) fn expression(&self) -> *const ExpressionHost {
        &raw const reovim_expression_host
    }
    #[inline(always)]
    pub(crate) fn compat_table(&self) -> *mut HashTable {
        COMPAT_HASHTAB.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub fn global_dict(&self) -> *mut Dict {
        GLOBVARDICT.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub fn vim_dict(&self) -> *mut Dict {
        VIMVARDICT.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn script_id(&self) -> *mut i32 {
        (&raw mut globals_retired::current_sctx).cast()
    }
    #[inline(always)]
    pub(crate) fn script_count(&self) -> *const i32 {
        (&raw const script_items).cast()
    }
    #[inline(always)]
    pub(crate) fn sandbox(&self) -> *const i32 {
        (&raw const globals_retired::sandbox).cast()
    }
    #[inline(always)]
    pub(crate) fn illvar(&self) -> *const u8 {
        c"E461: Illegal variable name: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn fixed_var(&self) -> *const u8 {
        c"E795: Cannot delete variable %.*s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn readonly_var(&self) -> *const u8 {
        c"E46: Cannot change read-only variable \"%.*s\""
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn sandbox_var(&self) -> *const u8 {
        c"E794: Cannot set variable in the sandbox: \"%.*s\""
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn no_hlsearch(&self) -> *mut bool {
        (&raw mut globals_retired::no_hlsearch).cast()
    }
    #[inline(always)]
    pub(crate) fn ignorecase(&self) -> *const i32 {
        (&raw const globals_retired::p_ic).cast()
    }
    #[inline(always)]
    pub(crate) fn emsg_skip(&self) -> *mut i32 {
        (&raw mut globals_retired::emsg_skip).cast()
    }
    #[inline(always)]
    pub(crate) fn textlock(&self) -> *mut i32 {
        (&raw mut globals_retired::textlock).cast()
    }
    #[inline(always)]
    pub(crate) fn invexpr(&self) -> *const u8 {
        c"E15: Invalid expression: \"%s\"".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn trailing_arg(&self) -> *const u8 {
        c"E488: Trailing characters: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_funcref(&self) -> *const u8 {
        c"E695: Cannot index a Funcref".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_float(&self) -> *const u8 {
        c"E806: Using a Float as a String".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn index_special(&self) -> *const u8 {
        c"E909: Cannot index a special variable".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn stray_curly(&self) -> *const u8 {
        c"E1278: Stray '}' without a matching '{': %s"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn emsg_off(&self) -> *mut i32 {
        (&raw mut globals_retired::emsg_off).cast()
    }
    #[inline(always)]
    pub(crate) fn evaluate_context(&self) -> *mut EvalArg {
        (&raw mut globals_retired::EVALARG_EVALUATE).cast()
    }
    #[inline(always)]
    pub(crate) fn list_end(&self) -> *const u8 {
        c"E697: Missing end of List ']': %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn cpoptions(&self) -> *mut *mut u8 {
        (&raw mut globals_retired::p_cpo).cast()
    }
    #[inline(always)]
    pub(crate) fn empty_option(&self) -> *mut u8 {
        (&raw mut globals_retired::empty_string_option).cast()
    }
    #[inline(always)]
    pub fn gc(&self) -> *const gc::GcHost {
        reovim_gc_host()
    }
    #[inline(always)]
    pub(crate) fn double_semicolon(&self) -> *const u8 {
        c"E452: Double ; in list of variables".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn invarg(&self) -> *const u8 {
        c"E475: Invalid argument: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn callback_depth(&self) -> *mut i32 {
        super::super::retired::reovim_callback_depth_ptr()
    }
    #[inline(always)]
    pub(crate) fn max_callback_depth(&self) -> *const i64 {
        (&raw const globals_retired::p_mfd).cast()
    }
    #[inline(always)]
    pub(crate) fn empty_func(&self) -> *const u8 {
        c"E1192: Empty function name".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn command_recursive(&self) -> *const u8 {
        c"E169: Command too recursive".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn too_many_args(&self) -> *const u8 {
        c"E118: Too many arguments for function: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn too_few_args(&self) -> *const u8 {
        c"E119: Not enough arguments for function: %s"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn need_clear_eos(&self) -> *mut bool {
        (&raw mut globals_retired::need_clr_eos).cast()
    }
    #[inline(always)]
    pub(crate) fn unknown_func(&self) -> *const u8 {
        c"E117: Unknown function: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn random(&self) -> *mut RandomState {
        REOVIM_RANDOM_STATE.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn lock_unlock(&self) -> *const u8 {
        c"E940: Cannot lock or unlock variable %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unknown_option(&self) -> *const u8 {
        c"E355: Unknown option: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn string_required(&self) -> *const u8 {
        c"E928: String required".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn current_window(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn current_tab(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curtab).cast()
    }
    #[inline(always)]
    pub(crate) fn last_tab(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::lastused_tabpage).cast()
    }
    #[inline(always)]
    pub(crate) fn first_window(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::firstwin).cast()
    }
    #[inline(always)]
    pub(crate) fn list_argument(&self) -> *const u8 {
        c"E686: Argument of %s must be a List".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn list_blob_argument(&self) -> *const u8 {
        c"E899: Argument of %s must be a List or Blob"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn list_dict_blob(&self) -> *const u8 {
        c"E896: Argument of %s must be a List, Dictionary or Blob"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument_value(&self) -> *const u8 {
        c"E475: Invalid value for argument %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_buffer_name(&self) -> *const u8 {
        c"E158: Invalid buffer name: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn buffer_not_loaded(&self) -> *const u8 {
        c"E681: Buffer is not loaded".as_ptr().cast()
    }
}

#[unsafe(export_name = "reovim_variable_host")]
pub static reovim_variable_host: RetiredVariableTable = RetiredVariableTable {
    indices: (&raw const reovim_variable_indices).cast(),
    redir_name: &raw mut redir_varname,
    redir_value: &raw mut redir_lval,
    redir_end: &raw mut redir_endp,
    redir_array: &raw mut redir_ga,
    prefix_buffer: &raw mut varnamebuf,
    prefix_capacity: &raw mut varnamebuflen,
};

pub static reovim_var_runtime_host: VarRuntimeHost = VarRuntimeHost(0);

impl VarRuntimeHost {
    #[inline(always)]
    pub(crate) fn window_control(&self) -> *const crate::value::window::control::ControlHost {
        &raw const crate::value::window::retired::reovim_window_control_host
    }
    #[inline(always)]
    pub fn evaluator(&self) -> *const EvaluatorHost {
        &raw const reovim_evaluator_host
    }
    #[inline(always)]
    pub fn user(&self) -> *const userfunc::UserFunctionHost {
        &raw const super::super::userfunc::retired::reovim_user_function_host
    }
    #[inline(always)]
    pub(crate) fn hash(&self) -> *const HashHost {
        reovim_hash_host()
    }
    #[inline(always)]
    pub(crate) fn vimvars(&self) -> *mut VimVar {
        VIMVARS.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn reset_indices(&self) -> *const i32 {
        (&raw const reovim_vars_option_reset).cast()
    }
    #[inline(always)]
    pub(crate) fn locals_used(&self) -> *mut *mut bool {
        super::super::retired::eval_lavars_used_ptr()
    }
    #[inline(always)]
    pub(crate) fn global_scope(&self) -> *mut DictItem {
        GLOBVARS_VAR.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn vim_scope(&self) -> *mut DictItem {
        VIMVARS_VAR.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(crate) fn msgpack_names(&self) -> *const *const u8 {
        (&raw const msgpack_type_names).cast()
    }
    #[inline(always)]
    pub(crate) fn msgpack_lists(&self) -> *mut *const List {
        (&raw mut eval_msgpack_type_lists).cast()
    }
    #[inline(always)]
    pub(crate) fn init_indices(&self) -> *const i32 {
        (&raw const reovim_vars_init_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn seeds(&self) -> *const InitSeed {
        (&raw const reovim_vars_init_seeds).cast()
    }
    #[inline(always)]
    pub(crate) fn screen_column(&self) -> *const i32 {
        (&raw const globals_retired::sc_col).cast()
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> *const crate::value::expression::text::TextHost {
        &raw const crate::value::expression::text::retired::reovim_text_host
    }
    #[inline(always)]
    pub(crate) fn completion(&self) -> *mut VarCompletion {
        REOVIM_VARS_COMPLETION.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn prefix_buffer(&self) -> *mut *mut u8 {
        &raw mut varnamebuf
    }
    #[inline(always)]
    pub(crate) fn prefix_capacity(&self) -> *mut usize {
        &raw mut varnamebuflen
    }
    #[inline(always)]
    pub(crate) fn script_context(&self) -> *mut parser::ScriptContext {
        (&raw mut globals_retired::current_sctx).cast()
    }
    #[inline(always)]
    pub(crate) fn expr_indices(&self) -> *const i32 {
        (&raw const reovim_vars_expr_indices).cast()
    }
    #[inline(always)]
    pub(crate) fn expr_options(&self) -> *const i32 {
        (&raw const reovim_vars_expr_options).cast()
    }
    #[inline(always)]
    pub(crate) fn charconvert_expr(&self) -> *mut *mut u8 {
        (&raw mut globals_retired::p_ccv).cast()
    }
    #[inline(always)]
    pub(crate) fn diff_expr(&self) -> *mut *mut u8 {
        (&raw mut globals_retired::p_dex).cast()
    }
    #[inline(always)]
    pub(crate) fn patch_expr(&self) -> *mut *mut u8 {
        (&raw mut globals_retired::p_pex).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        (&raw const globals_retired::p_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn severe(&self) -> *mut bool {
        (&raw mut globals_retired::emsg_severe).cast()
    }
    #[inline(always)]
    pub(crate) fn lvalue(&self) -> *const lvalue::LValueHost {
        reovim_lvalue_host()
    }
}

/// # Safety
/// Retains the GC script count bridge of the retired `eval/vars.c`.
pub unsafe extern "C" fn reovim_gc_script_count() -> i32 {
    unsafe { script_items.len }
}

/// # Safety
/// Retains the GC script table bridge of the retired `eval/vars.c`.
pub unsafe extern "C" fn reovim_gc_script_table(index: i32) -> *mut HashTable {
    unsafe { ptr::addr_of_mut!((**script_item_slot(index)).dict.table) }
}

/// # Safety
/// Retains the GC global table bridge of the retired `eval/vars.c`.
pub unsafe extern "C" fn reovim_gc_global_table() -> *mut HashTable {
    unsafe { ptr::addr_of_mut!((*GLOBVARDICT.with(core::cell::UnsafeCell::get)).table) }
}

/// # Safety
/// Retains the GC vim table bridge of the retired `eval/vars.c`.
pub unsafe extern "C" fn reovim_gc_vim_table() -> *mut HashTable {
    unsafe { ptr::addr_of_mut!((*VIMVARDICT.with(core::cell::UnsafeCell::get)).table) }
}

macro_rules! var_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target($($arg,)* &raw const reovim_var_runtime_host) }
        }
    };
    (internal $c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Internal Rust entry point of the retired `eval/vars.c`.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target($($arg,)* &raw const reovim_var_runtime_host) }
        }
    };
}

macro_rules! eval_entry {
    ($c:literal, $name:ident, $target:path, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target(&raw const reovim_evaluator_host $(, $arg)*) }
        }
    };
    (internal $c:literal, $name:ident, $target:path, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Internal Rust entry point of the retired `eval/vars.c`.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target(&raw const reovim_evaluator_host $(, $arg)*) }
        }
    };
}

macro_rules! gc_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::super::gc::$target(reovim_gc_host() $(, $arg)*) }
        }
    };
    (internal $c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Internal Rust entry point of the retired `eval/vars.c`.
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::super::gc::$target(reovim_gc_host() $(, $arg)*) }
        }
    };
}

var_entry!(internal "evalvars_init", entry_evalvars_init, reovim_vars_init, () -> ());
var_entry!(internal "evalvars_clear", entry_evalvars_clear, reovim_vars_clear_all, () -> ());
gc_entry!(internal "garbage_collect_globvars", entry_garbage_collect_globvars, reovim_gc_globals, (id:i32) -> i32);
gc_entry!(internal "garbage_collect_vimvars", entry_garbage_collect_vimvars, reovim_gc_vimvars, (id:i32) -> bool);
gc_entry!(internal "garbage_collect_scriptvars", entry_garbage_collect_scriptvars, reovim_gc_scripts, (id:i32) -> bool);
var_entry!(internal "set_internal_string_var", entry_set_internal_string_var, reovim_vars_internal_string, (name: *const u8, value: *mut u8) -> ());
var_entry!(internal "eval_charconvert", entry_eval_charconvert, reovim_vars_charconvert, (from:*const u8, to:*const u8, input:*const u8, output:*const u8) -> i32);
var_entry!(internal "eval_diff", entry_eval_diff, reovim_vars_diff, (input:*const u8, other:*const u8, output:*const u8) -> ());
var_entry!(internal "eval_patch", entry_eval_patch, reovim_vars_patch, (input:*const u8, other:*const u8, output:*const u8) -> ());
var_entry!(internal "eval_spell_expr", entry_eval_spell_expr, reovim_vars_spell_expr, (word:*const u8, expression:*mut u8) -> *mut List);
var_entry!(internal "get_spellword", entry_get_spellword, reovim_vars_spellword, (list:*mut List, word:*mut *const u8) -> i32);
eval_entry!(internal "prepare_vimvar", entry_prepare_vimvar, super::super::reovim_prepare_vimvar, (index: i32, saved: *mut Value) -> ());
eval_entry!(internal "restore_vimvar", entry_restore_vimvar, super::super::reovim_restore_vimvar, (index: i32, saved: *const Value) -> ());
eval_entry!(internal "eval_one_expr_in_str", entry_eval_one_expr_in_str, super::super::parser::reovim_eval_one_expr_in_str, (source: *mut u8, array: *mut GArray, evaluate: bool) -> *mut u8);
var_entry!(internal "heredoc_get", entry_heredoc_get, reovim_vars_heredoc, (command:*mut userfunc::ExCommand, cmd:*mut u8, script:bool) -> *mut List);
var_entry!("ex_let", entry_ex_let, reovim_vars_ex_let, (command:*mut userfunc::ExCommand) -> ());
var_entry!(internal "ex_let_vars", entry_ex_let_vars, reovim_vars_let_vars, (start:*mut u8, input:*mut Value, copy:i32, semicolon:i32, count:i32, constant:i32, op:*const u8) -> i32);
eval_entry!(internal "skip_var_list", entry_skip_var_list, super::super::reovim_skip_var_list, (arg: *const u8, count: *mut i32, semicolon: *mut i32, silent: bool) -> *const u8);
var_entry!(internal "list_hashtable_vars", entry_list_hashtable_vars, reovim_vars_list_table, (table:*mut HashTable, prefix:*const u8, empty:i32, first:*mut i32) -> ());
var_entry!("ex_unlet", entry_ex_unlet, reovim_vars_ex_unlet, (command:*mut userfunc::ExCommand) -> ());
var_entry!("ex_lockvar", entry_ex_lockvar, reovim_vars_ex_lock, (command:*mut userfunc::ExCommand) -> ());
eval_entry!(internal "do_unlet", entry_do_unlet, super::super::parser::reovim_do_unlet, (name: *const u8, len: usize, force: bool) -> i32);
var_entry!(internal "del_menutrans_vars", entry_del_menutrans_vars, reovim_vars_delete_menutrans, () -> ());
var_entry!(internal "get_globvar_dict", entry_get_globvar_dict, reovim_vars_get_global_dict, () -> *mut Dict);
var_entry!(internal "get_globvar_ht", entry_get_globvar_ht, reovim_vars_get_global_table, () -> *mut HashTable);
var_entry!(internal "get_vimvar_dict", entry_get_vimvar_dict, reovim_vars_get_vim_dict, () -> *mut Dict);
var_entry!(internal "set_vim_var_tv", entry_set_vim_var_tv, reovim_vars_set_value, (index:i32, input:*mut Value) -> ());
var_entry!(internal "get_vim_var_name", entry_get_vim_var_name, reovim_vars_get_name, (index:i32) -> *mut u8);
var_entry!(internal "get_vim_var_tv", entry_get_vim_var_tv, reovim_vars_get_value, (index:i32) -> *mut Value);
var_entry!(internal "get_vim_var_nr", entry_get_vim_var_nr, reovim_vars_get_number, (index:i32) -> i64);
var_entry!(internal "get_vim_var_list", entry_get_vim_var_list, reovim_vars_get_list, (index:i32) -> *mut List);
var_entry!(internal "get_vim_var_dict", entry_get_vim_var_dict, reovim_vars_get_dict, (index:i32) -> *mut Dict);
var_entry!("get_vim_var_str", entry_get_vim_var_str, reovim_vars_get_string, (index:i32) -> *mut u8);
var_entry!(internal "get_vim_var_partial", entry_get_vim_var_partial, reovim_vars_get_partial, (index:i32) -> *mut Partial);
eval_entry!(internal "cat_prefix_varname", entry_cat_prefix_varname, super::super::parser::reovim_cat_prefix_varname, (prefix: i32, name: *const u8) -> *mut u8);
var_entry!(internal "get_user_var_name", entry_get_user_var_name, reovim_vars_complete, (expand:*const c_void, index:i32) -> *mut u8);
var_entry!(internal "set_vim_var_type", entry_set_vim_var_type, reovim_vars_set_type, (index:i32, kind:i32) -> ());
var_entry!(internal "set_vim_var_nr", entry_set_vim_var_nr, reovim_vars_set_number, (index:i32, value:i64) -> ());
var_entry!(internal "set_vim_var_bool", entry_set_vim_var_bool, reovim_vars_set_bool, (index:i32, value:i32) -> ());
var_entry!(internal "set_vim_var_special", entry_set_vim_var_special, reovim_vars_set_special, (index:i32, value:i32) -> ());
var_entry!(internal "set_vim_var_char", entry_set_vim_var_char, reovim_vars_set_char, (character:i32) -> ());
eval_entry!("set_vim_var_string", entry_set_vim_var_string, super::super::reovim_set_vim_var_string, (index: i32, string: *const u8, len: isize) -> ());
eval_entry!(internal "set_vim_var_list", entry_set_vim_var_list, super::super::reovim_set_vim_var_list, (index: i32, list: *mut List) -> ());
eval_entry!(internal "set_vim_var_dict", entry_set_vim_var_dict, super::super::reovim_set_vim_var_dict, (index: i32, dict: *mut Dict) -> ());
var_entry!(internal "set_vim_var_partial", entry_set_vim_var_partial, reovim_vars_set_partial, (index:i32, value:*mut Partial) -> ());
eval_entry!(internal "set_reg_var", entry_set_reg_var, super::super::parser::reovim_set_reg_var, (register: i32) -> ());
eval_entry!(internal "v_exception", entry_v_exception, super::super::parser::reovim_v_exception, (old: *mut u8) -> *mut u8);
var_entry!(internal "set_cmdarg", entry_set_cmdarg, reovim_vars_cmdarg, (command:*mut userfunc::ExCommand, oldarg:*mut u8) -> *mut u8);
eval_entry!(internal "v_throwpoint", entry_v_throwpoint, super::super::parser::reovim_v_throwpoint, (old: *mut u8) -> *mut u8);
eval_entry!(internal "set_vcount", entry_set_vcount, super::super::parser::reovim_set_vcount, (count: i64, count1: i64, previous: bool) -> ());
eval_entry!(internal "eval_variable", entry_eval_variable, super::super::reovim_eval_variable, (name: *const u8, len: i32, ret: *mut Value, item_out: *mut *mut DictItem, verbose: bool, no_autoload: bool) -> i32);
var_entry!(internal "check_vars", entry_check_vars, reovim_vars_check, (name:*const u8, length:usize) -> ());
eval_entry!(internal "find_var", entry_find_var, super::super::reovim_find_var, (name: *const u8, len: usize, table_out: *mut *mut HashTable, no_autoload: i32) -> *mut DictItem);
eval_entry!(internal "find_var_in_ht", entry_find_var_in_ht, super::super::reovim_find_var_in_ht, (table: *mut HashTable, scope: i32, name: *const u8, len: usize, no_autoload: i32) -> *mut DictItem);
var_entry!(internal "find_var_ht", entry_find_var_ht, reovim_vars_find_table, (name:*const u8, length:usize, key:*mut *const u8) -> *mut HashTable);
var_entry!(internal "get_var_value", entry_get_var_value, reovim_vars_get_var_value, (name:*const u8) -> *mut u8);
var_entry!(internal "new_script_vars", entry_new_script_vars, reovim_vars_new_script, (index:i32) -> ());
eval_entry!(internal "init_var_dict", entry_init_var_dict, super::super::reovim_init_var_dict, (dict: *mut Dict, item: *mut DictItem, scope: i32) -> ());
var_entry!(internal "unref_var_dict", entry_unref_var_dict, reovim_vars_unref_dict, (dict:*mut Dict) -> ());
var_entry!(internal "vars_clear", entry_vars_clear, reovim_vars_clear, (table:*mut HashTable) -> ());
eval_entry!(internal "vars_clear_ext", entry_vars_clear_ext, super::super::reovim_vars_clear_ext, (table: *mut HashTable, free_value: bool) -> ());
eval_entry!(internal "before_set_vvar", entry_before_set_vvar, super::super::reovim_before_set_vvar, (name: *const u8, item: *mut DictItem, tv: *mut Value, copy: bool, watched: bool, type_error: *mut bool) -> bool);
var_entry!(internal "set_var", entry_set_var, reovim_vars_set, (name:*const u8, length:usize, input:*mut Value, copy:bool) -> ());
var_entry!(internal "set_var_const", entry_set_var_const, reovim_vars_set_const, (name:*const u8, length:usize, input:*mut Value, copy:bool, is_const:bool) -> ());
eval_entry!(internal "var_check_ro", entry_var_check_ro, super::super::reovim_var_check_ro, (flags: i32, name: *const u8, len: usize) -> bool);
eval_entry!(internal "var_check_lock", entry_var_check_lock, super::super::reovim_var_check_lock, (flags: i32, name: *const u8, len: usize) -> bool);
eval_entry!(internal "var_check_fixed", entry_var_check_fixed, super::super::reovim_var_check_fixed, (flags: i32, name: *const u8, len: usize) -> bool);
eval_entry!(internal "var_wrong_func_name", entry_var_wrong_func_name, super::super::reovim_var_wrong_func_name, (name: *const u8, new_var: bool) -> bool);
eval_entry!(internal "valid_varname", entry_valid_varname, super::super::reovim_valid_varname, (name: *const u8) -> bool);
eval_entry!(internal "optval_as_tv", entry_optval_as_tv, super::super::reovim_optval_as_tv, (value: OptionValue, numeric_bool: bool) -> Value);
var_entry!(internal "reset_v_option_vars", entry_reset_v_option_vars, reovim_vars_reset_options, () -> ());
var_entry!(internal "assert_error", entry_assert_error, reovim_vars_assert_error, (array:*const GArray) -> ());
eval_entry!(internal "var_exists", entry_var_exists, super::super::parser::reovim_var_exists, (source: *const u8) -> bool);
eval_entry!(internal "var_redir_start", entry_var_redir_start, super::super::parser::reovim_var_redir_start, (name: *mut u8, append_value: bool) -> i32);
eval_entry!(internal "var_redir_str", entry_var_redir_str, super::super::parser::reovim_var_redir_str, (source: *const u8, length: i32) -> ());
eval_entry!(internal "var_redir_stop", entry_var_redir_stop, super::super::parser::reovim_var_redir_stop, () -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_gettabvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::super::reovim_f_gettabvar(&raw const reovim_evaluator_host, argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_gettabwinvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::reovim_vars_gettabwinvar(argvars, rettv, &raw const reovim_var_runtime_host) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_getwinvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::reovim_vars_getwinvar(argvars, rettv, &raw const reovim_var_runtime_host) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_getbufvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::reovim_vars_getbufvar(argvars, rettv, &raw const reovim_var_runtime_host) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_settabvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::super::reovim_f_settabvar(&raw const reovim_evaluator_host, argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_settabwinvar(argvars: *mut Value, _rettv: *mut Value, _fptr: Data) {
    unsafe { super::reovim_vars_settabwinvar(argvars, &raw const reovim_var_runtime_host) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_setwinvar(argvars: *mut Value, _rettv: *mut Value, _fptr: Data) {
    unsafe { super::reovim_vars_setwinvar(argvars, &raw const reovim_var_runtime_host) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/vars.c`; same contract as the C function.
pub unsafe extern "C" fn f_setbufvar(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { super::super::reovim_f_setbufvar(&raw const reovim_evaluator_host, argvars, rettv) }
}
