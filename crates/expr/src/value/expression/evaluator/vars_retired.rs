//! Retired `eval/vars.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_evaluator_host`, `reovim_variable_host`, `reovim_var_runtime_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::funcs_retired::Data;
use super::*;
use crate::decoration::{ApiArray, ApiString};
use crate::script::{Call, Keep};
use crate::startup::globals_retired;

use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name;

#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
pub(super) use crate::options::option_retired::c_get_option as get_option;
pub(super) use crate::options::option_retired::c_is_option_hidden as is_option_hidden;
use crate::options::option_retired::c_option_has_type as option_has_type;
use crate::value::dict_item::OwnedItem;
use core::cell::Cell;

const UPD_SOME_VALID: i32 = 35;
pub(crate) const SID_STR: i32 = -10;
pub(crate) const SID_LUA: i32 = -8;
pub(super) const CMD_LOCKVAR: i32 = 256;
pub(crate) const CMD_CONST: i32 = 99;
const OPT_FLAG_FUNC: u32 = 16777216;
pub(crate) const GLV_QUIET: i32 = 2;

const fn zero_value(kind: i32) -> Value {
    Value::empty(kind)
}

const fn vim_var(name: &'static CStr, kind: i32, flags: i8) -> VimVar {
    VimVar {
        name,
        hash: reovim_base::hash::hash_const(name.to_bytes()),
        kind,
        flags,
    }
}

/// `v:`, and the slot of the item of the variable at each index, or [`NOWHERE`]. From the start of the
/// editor on the table keeps its slots, whatever comes and goes.
struct VimScope {
    dict: ManuallyDrop<OwnedDict>,
    /// Has the items of the variables that `v:` does not have now.
    hidden: ManuallyDrop<OwnedDict>,
    places: [Cell<u16>; VIMVAR_COUNT],
    /// The name in `v:register`, while nothing else can have written there.
    register: Cell<Option<u8>>,
}

/// More slots than `v:` has.
const NOWHERE: u16 = u16::MAX;

fn new_editor_scope(kind: i32) -> ManuallyDrop<OwnedDict> {
    ManuallyDrop::new(Dict::permanent_scope(kind))
}

thread_local! {
    /// `g:` and `v:`. They count as shared for good, so they are never freed.
    static GLOBALS: ManuallyDrop<OwnedDict> = new_editor_scope(2);
    static VIM_VARIABLES: VimScope = VimScope {
        dict: new_editor_scope(1),
        hidden: new_editor_scope(1),
        places: [const { Cell::new(NOWHERE) }; VIMVAR_COUNT],
        register: Cell::new(None),
    };
    static REOVIM_VARS_COMPLETION: core::cell::Cell<VarCompletion> =
        core::cell::Cell::new(VarCompletion::default());
    /// The room in which [`give_prefixed_name`] makes its names.
    static PREFIXED_NAME: core::cell::Cell<Vec<u8>> = const { core::cell::Cell::new(Vec::new()) };
}

pub(super) fn completion_state() -> VarCompletion {
    REOVIM_VARS_COMPLETION.get()
}
pub(super) fn set_completion_state(state: VarCompletion) {
    REOVIM_VARS_COMPLETION.set(state);
}
/// `cat_prefix_varname()`: gives `name` with the scope `prefix` in front to `take`.
pub(in crate::value::expression) fn give_prefixed_name(
    prefix: u8,
    name: &CStr,
    take: &mut reovim_base::expand::TakeName<'_>,
) {
    let mut text = PREFIXED_NAME.take();
    text.resize(name.count_bytes() + 3, 0);
    parser::write_prefixed_varname(prefix, name.to_bytes(), &mut text);
    take(CStr::from_bytes_until_nul(&text).unwrap_or_default());
    PREFIXED_NAME.set(text);
}
pub(super) fn drop_prefixed_name() {
    PREFIXED_NAME.take();
}
/// The name of the `v:` variable at `index`.
pub(in crate::value::expression) fn vim_name(index: usize) -> &'static CStr {
    VIMVARS[index].name
}

pub(in crate::value::expression) const VIMVAR_COUNT: usize = 107;
pub(in crate::value::expression) const VIM_REGISTER: i32 = 32;

impl VimScope {
    /// The dictionary and the slot in it of the item of the `v:` variable at `index`. `None` when the table
    /// has no such index.
    #[inline(always)]
    fn slot(&self, index: i32) -> Option<(&Dict, usize)> {
        match self.places.get(index as usize)?.get() {
            NOWHERE => self.hidden_slot(index),
            place => Some((&self.dict, usize::from(place))),
        }
    }

    #[cold]
    #[inline(never)]
    fn hidden_slot(&self, index: i32) -> Option<(&Dict, usize)> {
        let VimVar { name, hash, .. } = VIMVARS[index as usize];
        let at = self.hidden.place_of_hashed(name.to_bytes(), hash)?;
        Some((&self.hidden, at))
    }

    /// [`Self::slot`] for a change of the value.
    #[inline(always)]
    fn slot_to_change(&self, index: i32) -> Option<(&Dict, usize)> {
        if index == VIM_REGISTER {
            self.register.set(None);
        }
        self.slot(index)
    }
}

/// A copy of the value of the `v:` variable at `index`, also when `v:` does not have it now. `None` when the
/// table has no such index.
#[inline]
pub(in crate::value::expression) fn vim_value(index: i32) -> Option<Value> {
    VIM_VARIABLES.with(|scope| scope.slot(index).and_then(|(dict, at)| dict.value_at(at)))
}

/// The number in the `v:` variable at `index`; `None` when it holds none.
#[inline(always)]
pub(in crate::value::expression) fn vim_number(index: i32) -> Option<i64> {
    VIM_VARIABLES.with(|scope| scope.slot(index).and_then(|(dict, at)| dict.number_at(at)))
}

/// Puts `value` into the `v:` variable at `index`, which keeps its lock, and gives the old value; gives
/// `value` back when the table has no such index.
#[inline]
#[must_use = "a value is released when nobody looks at the variables"]
pub(in crate::value::expression) fn put_vim_value(index: i32, value: Value) -> Value {
    VIM_VARIABLES.with(|scope| match scope.slot_to_change(index) {
        Some((dict, at)) => dict.put_at(at, value),
        None => value,
    })
}

/// As [`put_vim_value`], but the variable gets the lock of `value`.
#[inline]
#[must_use = "a value is released when nobody looks at the variables"]
pub(in crate::value::expression) fn replace_vim_value(index: i32, value: Value) -> Value {
    VIM_VARIABLES.with(|scope| match scope.slot_to_change(index) {
        Some((dict, at)) => dict.replace_at(at, value),
        None => value,
    })
}

/// Takes the value of the `v:` variable at `index`, which keeps its type and its lock.
pub(in crate::value::expression) fn take_vim_value(index: i32) -> Option<Value> {
    VIM_VARIABLES.with(|scope| {
        let (dict, at) = scope.slot_to_change(index)?;
        dict.take_value_at(at)
    })
}

/// Makes the `v:` variable at `index` the String `text`, and gives the old value unless that is the same.
pub(in crate::value::expression) fn set_vim_text(index: i32, text: Option<&[u8]>) -> Option<Value> {
    VIM_VARIABLES.with(|scope| {
        let (dict, at) = scope.slot_to_change(index)?;
        dict.set_text_at(at, text)
    })
}

/// Whether `v:register` holds `name`, as [`note_register_name`] was told.
pub(in crate::value::expression) fn has_register_name(name: u8) -> bool {
    VIM_VARIABLES.with(|scope| scope.register.get() == Some(name))
}

/// Says that `name` was written to `v:register`.
pub(in crate::value::expression) fn note_register_name(name: u8) {
    VIM_VARIABLES.with(|scope| scope.register.set(Some(name)));
}

/// Gives the variable at `index`, which `v:` does not have, to `v:`.
pub(in crate::value::expression) fn show_vim_variable(index: i32) {
    let VimVar { name, hash, .. } = VIMVARS[index as usize];
    VIM_VARIABLES.with(|scope| {
        let place = &scope.places[index as usize];
        if place.get() != NOWHERE {
            return;
        }
        let item = scope
            .hidden_slot(index)
            .and_then(|(hidden, at)| hidden.take_item_at(at));
        if let Some(item) = item
            && scope.dict.add_owned(item).is_ok()
            && let Some(at) = scope.dict.place_of_hashed(name.to_bytes(), hash)
        {
            place.set(at as u16);
        }
    });
}

/// Takes the variable at `index` out of `v:`. False when it is not there.
pub(in crate::value::expression) fn hide_vim_variable(index: i32) -> bool {
    VIM_VARIABLES.with(|scope| {
        let at = scope.places[index as usize].replace(NOWHERE);
        let item = scope.dict.take_item_at(usize::from(at));
        item.is_some_and(|item| scope.hidden.add_owned(item).is_ok())
    })
}

/// Makes all `v:` variables.
pub(super) fn init_vim_items(vim: &Dict) {
    for variable in &VIMVARS {
        let flags = super::vimvar_item_flags(variable.flags);
        let value = zero_value(variable.kind);
        let item = OwnedItem::new(variable.name.to_bytes(), value, flags);
        let _ = if variable.kind == UNKNOWN {
            VIM_VARIABLES.with(|scope| scope.hidden.add_owned(item))
        } else {
            vim.add_owned(item)
        };
    }
    vim.lock_table();
    VIM_VARIABLES.with(|scope| {
        for (variable, place) in VIMVARS.iter().zip(&scope.places) {
            let at = vim.place_of_hashed(variable.name.to_bytes(), variable.hash);
            place.set(at.map_or(NOWHERE, |at| at as u16));
        }
    });
}

/// The slot of the variable at `index`, for as long as `v:` has it.
pub(in crate::value::expression) fn vim_place(index: i32) -> usize {
    VIM_VARIABLES.with(|scope| usize::from(scope.places[index as usize].get()))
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

/// The `s:` dictionary of the running script, none outside a script.
pub(in super::super) fn current_script_dict() -> Option<OwnedDict> {
    script_table::variables(reovim_base::editor_globals::CURRENT_SCRIPT.id())
}

pub(crate) fn reovim_evaluator_resolve_context() {
    let mut script = reovim_base::editor_globals::CURRENT_SCRIPT.get();
    crate::upcalls::reovim_lua_set_sctx(&mut script);
    reovim_base::editor_globals::CURRENT_SCRIPT.set(script);
}

/// Gives the running script, which has none, an ID and an `s:` scope.
pub(in super::super) fn new_context_script() {
    let id = script_table::add(None, false);
    reovim_base::editor_globals::CURRENT_SCRIPT.set_id(id);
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

pub(crate) use crate::value::expression::evaluator::remaining_builtins::remaining_builtins_funcs_retired::get_function_name as reovim_evaluator_function_completion;

pub(crate) use crate::options::option_retired::c_option_has_type as reovim_evaluator_option_type;

pub(crate) fn reovim_evaluator_option_func(opt_idx: i32) -> bool {
    get_option(opt_idx).flags() & OPT_FLAG_FUNC != 0
}

pub(crate) use crate::search::patterns::retired::entry_set_search_direction as reovim_evaluator_search_direction;

pub mod eval_host_fns {
    use super::*;

    /// `g:`.
    #[inline(always)]
    pub fn global_scope() -> OwnedDict {
        GLOBALS.with(|scope| OwnedDict::clone(scope))
    }
    /// Runs `read`, which runs no script code and shows no message, on `v:`.
    #[inline(always)]
    pub fn read_vim_scope<R>(read: impl FnOnce(&Dict) -> R) -> R {
        VIM_VARIABLES.with(|scope| read(&scope.dict))
    }
    /// `v:`.
    #[inline(always)]
    pub fn vim_scope() -> OwnedDict {
        VIM_VARIABLES.with(|scope| OwnedDict::clone(&scope.dict))
    }
    #[inline(always)]
    pub fn is_global_scope(dict: &Dict) -> bool {
        GLOBALS.with(|scope| ptr::eq(&***scope, dict))
    }
    #[inline(always)]
    pub fn is_vim_scope(dict: &OwnedDict) -> bool {
        VIM_VARIABLES.with(|scope| scope.dict.same(dict))
    }
    #[inline(always)]
    pub(crate) fn illvar() -> *const u8 {
        c"E461: Illegal variable name: %s".as_ptr().cast()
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
    pub(crate) fn string_required() -> *const u8 {
        c"E928: String required".as_ptr().cast()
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
    pub(crate) fn invalid_argument() -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn lvalue() -> *const lvalue::LValueHost {
        reovim_lvalue_host()
    }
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
                core::ffi::CStr::from_ptr(string.cast()).count_bytes()
            } else {
                crate::ffi::libc_ext::strnlen(string.cast(), len as usize)
            };
            core::slice::from_raw_parts(string, length)
        }
    });
    super::set_vim_string(index, text);
}

#[cfg(test)]
mod vim_items_tests {
    use super::*;

    #[test]
    fn every_index_finds_its_own_variable() {
        let vim = crate::value::expression::evaluator::eval_host::vim_scope();
        init_vim_items(&vim);
        for (index, variable) in (0..).zip(&VIMVARS) {
            let name = VIM_VARIABLES.with(|scope| {
                let (dict, at) = scope.slot(index)?;
                dict.name_at(at)
            });
            assert_eq!(name.as_deref(), Some(variable.name));
            assert_eq!(
                vim_place(index) == usize::from(NOWHERE),
                variable.kind == UNKNOWN
            );
        }
        assert!(vim_value(-1).is_none() && vim_number(VIMVAR_COUNT as i32).is_none());
        let refused = put_vim_value(VIMVAR_COUNT as i32, Value::number(1));
        assert_eq!(refused.as_number(), Some(1));
        assert_eq!(VIMVARS[VIM_REGISTER as usize].name, c"register");
    }

    #[test]
    fn a_variable_that_comes_and_goes_leaves_the_others_in_place() {
        let vim = crate::value::expression::evaluator::eval_host::vim_scope();
        init_vim_items(&vim);
        let before: Vec<_> = (0..VIMVAR_COUNT as i32).map(vim_place).collect();
        let hidden: Vec<_> = (0..VIMVAR_COUNT as i32)
            .filter(|&i| VIMVARS[i as usize].kind == UNKNOWN)
            .collect();
        for _ in 0..300 {
            for &index in &hidden {
                show_vim_variable(index);
                assert_eq!(
                    vim.place_of_hashed(
                        VIMVARS[index as usize].name.to_bytes(),
                        VIMVARS[index as usize].hash
                    ),
                    Some(vim_place(index))
                );
            }
            for &index in &hidden {
                assert!(hide_vim_variable(index));
                assert!(!hide_vim_variable(index));
            }
        }
        let after: Vec<_> = (0..VIMVAR_COUNT as i32).map(vim_place).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn the_name_of_the_register_is_forgotten_when_its_variable_changes() {
        note_register_name(b'a');
        assert!(has_register_name(b'a') && !has_register_name(b'b'));
        let old = put_vim_value(VIM_REGISTER, Value::string(Some(b"b")));
        drop(put_vim_value(VIM_REGISTER, old));
        assert!(!has_register_name(b'a'));
    }
}
