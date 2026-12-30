//! Retired `api/private/dispatch.c` (REOVIM_RUST_CORE): all generated `KeyDict_*` layouts,
//! the lookup tables of the ShaDa structs, `handle_*` RPC wrappers,
//! `method_handlers[]`, and `reovim_api_dispatch_host`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    clippy::missing_safety_doc
)]

use super::helpers::{self, array_items};
use crate::{
    allocation::Arena,
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    event::unpacker::{ApiReply, Handler, Role},
};
use core::ffi::CStr;
use reovim_state::script::{api_value::ApiValue, keyset::*};

/// A `redraw` request goes to the UI client; the server refuses it.
pub fn handle_ui_client_redraw(
    _channel_id: u64,
    _args: &ApiArray,
    _arena: &mut Arena,
    error: &mut ApiError,
) -> ApiReply {
    helpers::set_error(error, 1, b"'redraw' cannot be sent as a request");
    nil_object()
}

fn nil_object() -> ApiReply {
    ApiReply::Lent(ApiObject::default())
}

#[cold]
#[inline(never)]
fn handle_arity_err(error: &mut ApiError, expected: usize, got: usize) -> ApiReply {
    let message = format!("Wrong number of arguments: expecting {expected} but got {got}");
    helpers::set_error(error, 0, message.as_bytes());
    nil_object()
}

#[cold]
#[inline(never)]
fn handle_arg_type_err(
    error: &mut ApiError,
    idx: i32,
    api_name: &CStr,
    expected: &CStr,
) -> ApiReply {
    let (api_name, expected) = (api_name.to_string_lossy(), expected.to_string_lossy());
    let message =
        format!("Wrong type for argument {idx} when calling {api_name}, expecting {expected}");
    helpers::set_error(error, 0, message.as_bytes());
    nil_object()
}

#[inline(never)]
fn handle_check_textlock(error: &mut ApiError, allow_cmdwin: bool) -> bool {
    let refusal = helpers::change_refusal(allow_cmdwin);
    if let Some(message) = refusal {
        helpers::set_error(error, 0, message.to_bytes());
    }
    refusal.is_some()
}

/// A buffer, window or tabpage: an object of type `KIND` or a number that is not negative.
fn handle_argument<const KIND: i32>(object: &ApiObject) -> Option<i32> {
    match ApiValue::decode(object)? {
        ApiValue::Buffer(id) | ApiValue::Window(id) | ApiValue::Tabpage(id)
            if object.kind == KIND && id >= 0 =>
        {
            Some(id as i32)
        }
        ApiValue::Integer(id) if id >= 0 => Some(id as i32),
        _ => None,
    }
}

fn boolean_argument(object: &ApiObject) -> Option<bool> {
    match ApiValue::decode(object)? {
        ApiValue::Boolean(value) => Some(value),
        ApiValue::Integer(value) if value >= 0 => Some(value as i32 != 0),
        _ => None,
    }
}

fn integer_argument(object: &ApiObject) -> Option<i64> {
    match ApiValue::decode(object)? {
        ApiValue::Integer(value) => Some(value),
        _ => None,
    }
}

fn float_argument(object: &ApiObject) -> Option<f64> {
    match ApiValue::decode(object)? {
        ApiValue::Float(value) => Some(value),
        ApiValue::Integer(value) => Some(value as f64),
        _ => None,
    }
}

fn string_argument(object: &ApiObject) -> Option<ApiString> {
    match ApiValue::decode(object)? {
        ApiValue::String(value) => Some(*value),
        _ => None,
    }
}

fn array_argument(object: &ApiObject) -> Option<ApiArray> {
    match ApiValue::decode(object)? {
        ApiValue::Array(value) => Some(*value),
        _ => None,
    }
}

/// A dict, or the empty array that a client sends for an empty one.
fn dict_argument(object: &ApiObject) -> Option<ApiDict> {
    match ApiValue::decode(object)? {
        ApiValue::Dict(value) => Some(*value),
        ApiValue::Array(value) if value.size == 0 => Some(ApiDict::default()),
        _ => None,
    }
}

fn reference_argument(object: &ApiObject) -> Option<i32> {
    match ApiValue::decode(object)? {
        ApiValue::LuaRef(reference) => Some(reference),
        _ => None,
    }
}

/// Reads the options in `object` into `options`: `Some(false)` when `error` says what is wrong
/// with one of them, `None` when `object` is not a dict.
fn options_argument(
    object: &ApiObject,
    options: &mut dyn KeyDict,
    error: &mut ApiError,
) -> Option<bool> {
    let dict = dict_argument(object)?;
    Some(helpers::dict_to_key(options, dict, error))
}

include!(concat!(env!("OUT_DIR"), "/api_dispatch_wrappers.rs"));
