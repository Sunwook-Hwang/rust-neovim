//! Editor context stack and function snapshots share Native value ownership.
use super::*;
use crate::allocation::{Arena, HeapText};
use crate::decoration::{ApiArray, ApiDict, ApiError};
use crate::options::{OptionData, OptionString, OptionValue};
use crate::value::expression::evaluator::encode;

/// Editor state as a value: four parts in the bytes of a ShaDa file, and the functions as the
/// commands that define them. A part that was not saved is empty, and restoring it does nothing.
#[derive(Default)]
pub struct Context {
    regs: Vec<u8>,
    jumps: Vec<u8>,
    bufs: Vec<u8>,
    gvars: Vec<u8>,
    /// Texts when the editor saved them. `ctxset()` may bring anything; `ctxget()` shows it again.
    funcs: Vec<OwnedObject>,
}
#[allow(non_upper_case_globals)]
pub static kCtxAll: i32 = 63;

thread_local! {
    static CTX_STACK: core::cell::RefCell<Vec<Context>> = const { core::cell::RefCell::new(Vec::new()) };
}

const OPT_SHADA: i32 = crate::options::ids::K_OPT_SHADA;
const OPT_GLOBAL: i32 = 1;
const SHADA_READ_FLAGS: i32 = 5;
const EXCEPTION_ERROR: i32 = 0;

use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;

use crate::options::option_retired::c_get_option_value as get_option_value;
use crate::options::option_retired::c_optval_free as optval_free;
use crate::options::option_retired::c_set_option_value as set_option_value;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_buflist as shada_encode_buflist;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_gvars as shada_encode_gvars;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_jumps as shada_encode_jumps;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_regs as shada_encode_regs;

use crate::script::{
    api_build::{Slots, lines_of, pair},
    api_own::{OwnedError, OwnedObject, copy_value, set_error},
    api_value::{ApiValue, array_items, dict_pairs, string_bytes, text_bytes},
};
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_execute as ctx_execute,
    reovim_upcall_l6a_reovim_api_object_to_vim_native as object_to_vim,
};
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_string as ctx_read_shada;

fn ctx_get_shada() -> OptionValue {
    get_option_value(OPT_SHADA, OPT_GLOBAL)
}
fn ctx_set_shada(value: OptionValue) {
    // SAFETY: `OPT_SHADA` and `OPT_GLOBAL` are valid option indices.
    unsafe {
        set_option_value(OPT_SHADA, value, OPT_GLOBAL);
    }
}

fn is_saveable_func_name(name: &[u8], script_only: bool) -> bool {
    let lambda = name.starts_with(b"<lambda>");
    let script = name.first() == Some(&128);
    !lambda && (!script_only || script)
}

fn save_functions(script_only: bool) -> Vec<OwnedObject> {
    let mut commands = Vec::new();
    for function in crate::value::function::all() {
        let name = function.name.to_bytes();
        if !is_saveable_func_name(name, script_only) {
            continue;
        }
        let mut error = OwnedError::default();
        let text = ctx_execute(&HeapText::concat(&[b"func! ", name]), error.slot());
        if !error.has_error() {
            commands.push(text.into());
        }
    }
    commands
}

/// The bytes that the list `lines` stands for, as `writefile()` would write them.
fn joined_lines(lines: ApiArray, error: &mut ApiError) -> Vec<u8> {
    let mut value = Value::unknown();
    object_to_vim(lines.into(), &mut value);
    let bytes = value.as_list().and_then(encode::lines_to_bytes);
    bytes.unwrap_or_else(|| {
        let message = b"E474: Failed to convert list to msgpack string buffer";
        set_error(error, EXCEPTION_ERROR, message);
        Vec::new()
    })
}

impl Context {
    /// The parts of the editor's state that `flags` names.
    pub fn save(flags: i32) -> Self {
        let part = |flag: i32, encode: fn() -> Vec<u8>| match flags & flag {
            0 => Vec::new(),
            _ => encode(),
        };
        Self {
            regs: part(1, shada_encode_regs),
            jumps: part(2, shada_encode_jumps),
            bufs: part(4, shada_encode_buflist),
            gvars: part(8, shada_encode_gvars),
            funcs: match (flags & 32, flags & 16) {
                (0, 0) => Vec::new(),
                (all, _) => save_functions(all == 0),
            },
        }
    }

    /// Brings back the parts that `flags` names.
    pub fn restore(&self, flags: i32) {
        let saved = ctx_get_shada();
        ctx_set_shada(OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: c"!,'100,%".as_ptr().cast_mut().cast(),
                    size: 8,
                },
            },
        });
        for (flag, part) in [
            (1, &self.regs),
            (2, &self.jumps),
            (4, &self.bufs),
            (8, &self.gvars),
        ] {
            if flags & flag != 0 {
                ctx_read_shada(part, SHADA_READ_FLAGS);
            }
        }
        if flags & 32 != 0 {
            for function in &self.funcs {
                if let Some(ApiValue::String(command)) = ApiValue::decode(function.get()) {
                    do_cmdline_cmd(&HeapText::copy_of(text_bytes(command)));
                }
            }
        }
        ctx_set_shada(saved);
        // SAFETY: `saved` was returned by `ctx_get_shada()` and is owned here.
        unsafe {
            optval_free(saved);
        }
    }

    /// What the user sees: the texts as lists of lines, and the commands of the functions.
    pub fn to_dict(&self, mut arena: Option<&mut Arena>) -> ApiDict {
        let mut dict = Slots::pairs(arena.as_deref_mut(), 5);
        for (key, text) in [
            (c"regs", &self.regs),
            (c"jumps", &self.jumps),
            (c"bufs", &self.bufs),
            (c"gvars", &self.gvars),
        ] {
            let lines = lines_of(text, false, arena.as_deref_mut());
            dict.push(pair(key, lines.into()));
        }
        let mut funcs = Slots::objects(arena.as_deref_mut(), self.funcs.len());
        for function in &self.funcs {
            funcs.push(copy_value(function.get(), arena.as_deref_mut()));
        }
        dict.push(pair(c"funcs", funcs.into_array().into()));
        dict.into_dict()
    }

    /// The context that [`Context::to_dict`] shows as `dict`. Other keys, and values that are no
    /// list, are ignored; the first list that is not one of lines ends it with an error.
    pub fn from_dict(dict: &ApiDict, error: &mut ApiError) -> Self {
        let mut context = Self::default();
        for item in dict_pairs(dict) {
            let Some(ApiValue::Array(lines)) = ApiValue::decode(&item.value) else {
                continue;
            };
            match text_bytes(&item.key) {
                b"regs" => context.regs = joined_lines(*lines, error),
                b"jumps" => context.jumps = joined_lines(*lines, error),
                b"bufs" => context.bufs = joined_lines(*lines, error),
                b"gvars" => context.gvars = joined_lines(*lines, error),
                b"funcs" => {
                    let functions = array_items(lines).iter();
                    context.funcs = functions.map(OwnedObject::copy_of).collect();
                }
                _ => {}
            }
            if error.kind != -1 {
                break;
            }
        }
        context
    }
}

/// Drops every entry of the context stack.
pub extern "C" fn ctx_free_all() {
    drop(CTX_STACK.take());
}

pub(crate) fn ctx_size() -> usize {
    CTX_STACK.with_borrow(Vec::len)
}

/// The place of the entry `index`, counted from the top, in a stack of `size` entries.
fn position(size: usize, index: usize) -> Option<usize> {
    size.checked_sub(1)?.checked_sub(index)
}

/// What the user sees of the entry `index`, counted from the top; `None` if there is none.
pub(crate) fn ctx_show(index: usize, arena: &mut Arena) -> Option<ApiDict> {
    CTX_STACK.with_borrow(|stack| {
        let place = position(stack.len(), index)?;
        Some(stack[place].to_dict(Some(arena)))
    })
}

/// Puts `context` in the place of the entry `index`, counted from the top.
pub(crate) fn ctx_replace(index: usize, context: Context) {
    let old = CTX_STACK.with_borrow_mut(|stack| {
        let place = position(stack.len(), index)?;
        Some(core::mem::replace(&mut stack[place], context))
    });
    drop(old);
}

/// Saves editor state selected by `flags` onto the thread-local context stack.
pub(crate) fn ctx_push(flags: i32) {
    let context = Context::save(flags);
    CTX_STACK.with_borrow_mut(|stack| stack.push(context));
}

/// Pops and restores the top entry from the thread-local context stack; returns `false` if empty.
pub(crate) fn ctx_pop(flags: i32) -> bool {
    let popped = CTX_STACK.with_borrow_mut(Vec::pop);
    if let Some(context) = &popped {
        context.restore(flags);
    }
    popped.is_some()
}

#[cfg(test)]
mod tests {
    use super::{is_saveable_func_name, position};

    #[test]
    fn entries_are_counted_from_the_top() {
        assert_eq!(position(3, 0), Some(2));
        assert_eq!(position(3, 2), Some(0));
        assert_eq!(position(3, 3), None);
        assert_eq!(position(0, 0), None);
        assert_eq!(position(1, usize::MAX), None);
    }

    #[test]
    fn is_saveable_func_name_filters_lambdas_and_script_locals() {
        assert!(is_saveable_func_name(b"MyGlobalFunc", false));
        assert!(!is_saveable_func_name(b"MyGlobalFunc", true));
        assert!(is_saveable_func_name(b"\x80SNR_1_helper", false));
        assert!(is_saveable_func_name(b"\x80SNR_1_helper", true));
        assert!(!is_saveable_func_name(b"<lambda>42", false));
        assert!(!is_saveable_func_name(b"<lambda>42", true));
    }
}
