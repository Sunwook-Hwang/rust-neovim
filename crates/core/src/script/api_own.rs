//! Owners, copies and errors of API values.
pub mod lua_call;

use super::api_build::{Slots, alloc_nul_bytes, array, copy_string_in};
use super::api_object::{
    ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString, boolean, dictionary,
    integer, string,
};
use super::api_value::{ApiValue, array_items, dict_pairs, string_bytes, text_bytes};
use crate::{
    allocation::{self, Arena},
    value::Value,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{heap_text::SizedText, options_consts::HeldValue};

/// Something an API value owns besides its plain data.
enum Owned {
    /// A block of the editor heap: the bytes of a string or key, or the items of a container.
    Heap(*mut c_void),
    LuaRef(i32),
    ScriptRef(crate::script::ScriptEngine, i32),
}
/// Shows `visit` everything `o` owns; the children of a container come before its own items.
fn each_owned(o: &ApiObject, visit: &mut impl FnMut(Owned)) {
    match ApiValue::decode(o) {
        Some(ApiValue::String(s)) => visit(Owned::Heap(s.data.cast())),
        Some(ApiValue::Array(a)) => {
            for item in array_items(a) {
                each_owned(item, visit);
            }
            visit(Owned::Heap(a.items.cast()));
        }
        Some(ApiValue::Dict(d)) => {
            for pair in dict_pairs(d) {
                visit(Owned::Heap(pair.key.data.cast()));
                each_owned(&pair.value, visit);
            }
            visit(Owned::Heap(d.items.cast()));
        }
        Some(ApiValue::LuaRef(r)) => visit(Owned::LuaRef(r)),
        Some(ApiValue::ScriptRef(Some((engine, id)))) => visit(Owned::ScriptRef(engine, id)),
        Some(
            ApiValue::Nil
            | ApiValue::Boolean(_)
            | ApiValue::Integer(_)
            | ApiValue::Float(_)
            | ApiValue::Buffer(_)
            | ApiValue::Window(_)
            | ApiValue::Tabpage(_)
            | ApiValue::ScriptRef(None),
        ) => {}
        None => std::process::abort(),
    }
}
/// An API string, array, dict or object on the editor heap with one owner: its memory and
/// references go when it drops.
#[repr(transparent)]
pub struct ApiOwned<T: Copy + Into<ApiObject>>(T);
pub type OwnedObject = ApiOwned<ApiObject>;
impl<T: Copy + Into<ApiObject>> ApiOwned<T> {
    /// # Safety
    /// `value` and everything in it is on the editor heap, and nobody else frees it.
    pub unsafe fn from_raw(value: T) -> Self {
        Self(value)
    }
    pub fn get(&self) -> &T {
        &self.0
    }
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.0
    }
    /// The value without its owner: who gets it frees it.
    pub fn into_raw(self) -> T {
        core::mem::ManuallyDrop::new(self).0
    }
}
impl OwnedObject {
    /// A copy of `value` with its own references.
    pub fn copy_of(value: &ApiObject) -> Self {
        Self(copy_value(value, None))
    }
    /// The API form of `value`, copied to the editor heap.
    pub fn of(value: &mut Value) -> Self {
        Self(
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_vim_to_object_native(
                value, None, false,
            ),
        )
    }
    /// Whether this is the Boolean true.
    pub fn is_true(&self) -> bool {
        matches!(ApiValue::decode(&self.0), Some(ApiValue::Boolean(true)))
    }
}
impl Default for OwnedObject {
    fn default() -> Self {
        Self(ApiObject::default())
    }
}
impl ApiOwned<ApiString> {
    pub fn copy_of(text: &[u8]) -> Self {
        Self(super::api_build::arena_bytes(None, text))
    }
}
impl Default for ApiOwned<ApiString> {
    fn default() -> Self {
        Self(super::api_object::empty_string())
    }
}
impl Default for ApiOwned<ApiArray> {
    fn default() -> Self {
        Self(super::api_build::empty_array())
    }
}
impl ApiOwned<ApiArray> {
    /// A copy of `items` with their own references.
    pub fn copy_of(items: &ApiArray) -> Self {
        Self(copy_items(items, None))
    }
}
impl Default for ApiOwned<ApiDict> {
    fn default() -> Self {
        Self(super::api_object::empty_dict())
    }
}
impl ApiOwned<ApiDict> {
    /// A copy of `pairs` with their own references.
    pub fn copy_of(pairs: &ApiDict) -> Self {
        Self(copy_pairs(pairs, None))
    }
    /// A dict with the one pair `key`: `value`.
    pub fn pair(key: &[u8], value: impl Into<OwnedObject>) -> Self {
        let pair = ApiPair {
            key: super::api_build::arena_bytes(None, key),
            value: value.into().into_raw(),
        };
        Self(super::api_build::arena_dict_of(None, 1, &[pair]))
    }
}
impl From<ApiOwned<ApiString>> for OwnedObject {
    fn from(text: ApiOwned<ApiString>) -> Self {
        Self(text.into_raw().into())
    }
}
impl From<SizedText> for ApiOwned<ApiString> {
    fn from(text: SizedText) -> Self {
        let (text, size) = text.into_parts();
        Self(ApiString {
            data: text.into_raw(),
            size,
        })
    }
}
/// C `optval_as_object()`.
impl From<HeldValue> for OwnedObject {
    fn from(value: HeldValue) -> Self {
        match value {
            HeldValue::Unset | HeldValue::Boolean(-1) => Self::default(),
            HeldValue::Boolean(on) => Self(boolean(on != 0)),
            HeldValue::Number(number) => Self(integer(number)),
            HeldValue::Text(text) => ApiOwned::<ApiString>::from(text).into(),
        }
    }
}
/// `value` for an option to take over, C `object_as_optval()`; `None` for a type that no option has.
pub fn option_value_of(value: &ApiObject) -> Option<HeldValue> {
    match ApiValue::decode(value)? {
        ApiValue::Nil => Some(HeldValue::Unset),
        ApiValue::Boolean(on) => Some(HeldValue::Boolean(i32::from(on))),
        ApiValue::Integer(number) => Some(HeldValue::Number(number)),
        ApiValue::String(text) => Some(HeldValue::Text(SizedText::copy_of(string_bytes(text)))),
        _ => None,
    }
}
impl<T: Copy + Into<ApiObject>> Drop for ApiOwned<T> {
    fn drop(&mut self) {
        each_owned(&self.0.into(), &mut |owned| match owned {
            // SAFETY: `from_raw` was given the only owner of these heap blocks.
            Owned::Heap(block) => unsafe { allocation::reovim_xfree(block) },
            reference => release_reference(&reference),
        });
    }
}

/// Gives back the Lua and script references in `o` and nothing else.
pub fn release_references(o: &ApiObject) {
    each_owned(o, &mut |owned| release_reference(&owned));
}
/// Gives back a Lua or script reference; heap blocks stay.
fn release_reference(owned: &Owned) {
    match *owned {
        Owned::Heap(_) => {}
        Owned::LuaRef(r) => crate::upcalls::reovim_lua_free_ref(r),
        Owned::ScriptRef(engine, id) => crate::script::free_ref(engine, id),
    }
}
pub fn clear_error(e: &mut ApiError) {
    if !e.message.is_null() {
        // SAFETY: `e.message` is heap-allocated (`xstrdup`/`alloc_nul_bytes`) when non-null.
        unsafe { allocation::reovim_xfree(e.message.cast()) };
        e.message = ptr::null_mut();
    }
    e.kind = -1;
}
/// A copy of `o` in `arena` (the editor heap when `None`), with its own Lua and script references.
pub fn copy_value(o: &ApiObject, arena: Option<&mut Arena>) -> ApiObject {
    match ApiValue::decode(o) {
        Some(ApiValue::String(s)) => string(copy_string_in(s, arena)),
        Some(ApiValue::Array(a)) => array(copy_items(a, arena)),
        Some(ApiValue::Dict(d)) => dictionary(copy_pairs(d, arena)),
        Some(ApiValue::LuaRef(r)) => ApiObject {
            kind: 7,
            data: ApiData {
                lua_ref: crate::upcalls::reovim_lua_copy_ref(r),
            },
        },
        Some(ApiValue::ScriptRef(Some((engine, id)))) => {
            crate::script::api_object::script_ref_object(
                engine,
                crate::script::copy_ref(engine, id),
            )
        }
        Some(
            ApiValue::Nil
            | ApiValue::Boolean(_)
            | ApiValue::Integer(_)
            | ApiValue::Float(_)
            | ApiValue::Buffer(_)
            | ApiValue::Window(_)
            | ApiValue::Tabpage(_)
            | ApiValue::ScriptRef(None),
        ) => *o,
        None => std::process::abort(),
    }
}
pub fn copy_items(a: &ApiArray, mut arena: Option<&mut Arena>) -> ApiArray {
    let mut copies = Slots::objects(arena.as_deref_mut(), a.size);
    for item in array_items(a) {
        copies.push(copy_value(item, arena.as_deref_mut()));
    }
    copies.into_array()
}
pub fn copy_pairs(d: &ApiDict, mut arena: Option<&mut Arena>) -> ApiDict {
    let mut copies = Slots::pairs(arena.as_deref_mut(), d.size);
    for pair in dict_pairs(d) {
        // nvim cuts the key of a copied pair at its first NUL (`cstr_as_string`).
        let mut key = copy_string_in(&pair.key, arena.as_deref_mut());
        key.size = text_bytes(&key).len();
        copies.push(ApiPair {
            key,
            value: copy_value(&pair.value, arena.as_deref_mut()),
        });
    }
    copies.into_dict()
}
/// Takes the raw C error message out of `err` (preserving arbitrary non-UTF8 bytes) and clears `err`.
pub fn take_error_cstr(err: &mut ApiError) -> Option<std::ffi::CString> {
    let msg = (!err.message.is_null()).then(|| {
        // SAFETY: `err.message` is NUL-terminated when non-null per Neovim `Error` contract.
        unsafe { CStr::from_ptr(err.message.cast()) }.to_owned()
    });
    clear_error(err);
    msg
}
pub fn take_error_message(err: &mut ApiError, fallback: &str) -> std::string::String {
    take_error_cstr(err).map_or_else(
        || fallback.to_owned(),
        |msg| msg.to_string_lossy().into_owned(),
    )
}
pub fn set_error(err: &mut ApiError, kind: i32, message: &[u8]) {
    assert_ne!(kind, -1);
    let n = message.len().min(1024 * 1024 - 1);
    err.message = alloc_nul_bytes(&message[..n]);
    err.kind = kind;
}
/// An API error that is released with its owner, for calls whose error is not reported.
pub struct OwnedError(ApiError);
impl Default for OwnedError {
    fn default() -> Self {
        Self(ApiError {
            kind: -1,
            message: ptr::null_mut(),
        })
    }
}

impl OwnedError {
    pub fn slot(&mut self) -> &mut ApiError {
        &mut self.0
    }

    pub fn has_error(&self) -> bool {
        self.0.kind != -1
    }

    pub fn kind(&self) -> i32 {
        self.0.kind
    }

    /// The text of the error, if there is one.
    pub fn message(&self) -> Option<&CStr> {
        // SAFETY: an error has no message or one that ends with a NUL, which goes with `self`.
        self.has_error().then(|| match self.0.message.is_null() {
            true => c"",
            false => unsafe { CStr::from_ptr(self.0.message.cast()) },
        })
    }

    pub fn take_message(&mut self, fallback: &str) -> std::string::String {
        take_error_message(&mut self.0, fallback)
    }
}
impl Drop for OwnedError {
    fn drop(&mut self) {
        clear_error(&mut self.0);
    }
}
