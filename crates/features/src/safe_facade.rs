//! Shared Safe Rust facades over borrowed Neovim `Value` (`typval_T`), `Dict` (`dict_T`),
//! and `List` (`list_T`) structures.
//!
//! These facades isolate raw-pointer / union-tag checks to a single well-audited boundary so
//! callers across `reovim-features`, `reovim-expr`, and `reovim-command` can write 100% Safe Rust
//! logic with 0-unsafe unit tests.

use crate::value::{
    self, BLOB, BOOL, DICT, Dict, DictItem, FLOAT, FUNC, LIST, List, ListItem, NUMBER, PARTIAL,
    SPECIAL, STRING, UNKNOWN, Value,
};
use core::ffi::CStr;

/// Typed discriminant for `Value::kind` (`VarType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TypvalKind {
    Unknown = UNKNOWN,
    Number = NUMBER,
    String = STRING,
    Func = FUNC,
    List = LIST,
    Dict = DICT,
    Float = FLOAT,
    Bool = BOOL,
    Special = SPECIAL,
    Partial = PARTIAL,
    Blob = BLOB,
}

impl TypvalKind {
    /// Converts a raw `Value::kind` tag into `TypvalKind`.
    #[inline]
    pub const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            UNKNOWN => Some(Self::Unknown),
            NUMBER => Some(Self::Number),
            STRING => Some(Self::String),
            FUNC => Some(Self::Func),
            LIST => Some(Self::List),
            DICT => Some(Self::Dict),
            FLOAT => Some(Self::Float),
            BOOL => Some(Self::Bool),
            SPECIAL => Some(Self::Special),
            PARTIAL => Some(Self::Partial),
            BLOB => Some(Self::Blob),
            _ => None,
        }
    }

    /// Returns the raw C enum integer tag.
    #[inline]
    pub const fn as_raw(self) -> i32 {
        self as i32
    }
}

/// Safe read-only view over a borrowed Vimscript `Value` (`typval_T`).
#[derive(Clone, Copy)]
pub struct TypvalRef<'a>(&'a Value);

impl<'a> TypvalRef<'a> {
    /// Wraps a safe Rust reference to a `Value`.
    #[inline]
    pub const fn from_ref(value: &'a Value) -> Self {
        Self(value)
    }

    /// Returns the underlying `&Value` reference.
    #[inline]
    pub const fn as_raw(&self) -> &'a Value {
        self.0
    }

    /// Returns the typed discriminant (`TypvalKind::Unknown` for unrecognized tags).
    #[inline]
    pub const fn kind(&self) -> TypvalKind {
        match TypvalKind::from_raw(self.0.kind) {
            Some(k) => k,
            None => TypvalKind::Unknown,
        }
    }

    /// Returns the lock level (`VAR_LOCKED` / `VAR_FIXED`).
    #[inline]
    pub const fn lock(&self) -> i32 {
        self.0.lock
    }

    /// Returns `true` when the value is `VAR_UNKNOWN`.
    #[inline]
    pub const fn is_unknown(&self) -> bool {
        self.0.kind == UNKNOWN
    }

    /// Returns `true` for container/callable/special values that may hold GC references
    /// (everything other than `NUMBER`, `STRING`, and `FLOAT`).
    #[inline]
    pub const fn is_complex(&self) -> bool {
        !matches!(self.0.kind, NUMBER | STRING | FLOAT)
    }

    /// Extracts the `i64` payload when `kind == NUMBER`.
    #[inline]
    pub const fn as_number(&self) -> Option<i64> {
        if self.0.kind == NUMBER {
            // SAFETY: `kind == NUMBER` guarantees the `number` union field is active.
            Some(unsafe { self.0.data.number })
        } else {
            None
        }
    }

    /// Returns the non-null string pointer when `kind == STRING` and `data.string` is non-null.
    #[inline]
    pub fn as_str_ptr(&self) -> Option<*const u8> {
        if self.0.kind == STRING {
            // SAFETY: `kind == STRING` guarantees the `string` union field is active.
            let p = unsafe { self.0.data.string };
            if !p.is_null() {
                return Some(p.cast_const());
            }
        }
        None
    }

    /// Returns the function name of a `FUNC` value (`None` if not `FUNC` or its name is NULL).
    /// `STRING` and `FUNC` share the `string` union member; `as_str_ptr` is `STRING`-only.
    #[inline]
    pub fn as_func_name(&self) -> Option<&'a CStr> {
        self.string_member(FUNC)
    }

    /// The `string` union member of a `STRING` or `FUNC` value of tag `kind` (`None` for
    /// another tag or a NULL pointer).
    #[inline]
    fn string_member(&self, kind: i32) -> Option<&'a CStr> {
        if self.0.kind != kind {
            return None;
        }
        // SAFETY: `STRING` and `FUNC` keep `string` as the active union member: NULL or a
        // NUL-terminated string owned by the value, which outlives `'a`.
        unsafe {
            let p = self.0.data.string;
            (!p.is_null()).then(|| CStr::from_ptr(p.cast()))
        }
    }

    /// Returns the byte slice of a non-null `STRING` value (`None` if not `STRING` or NULL).
    #[inline]
    pub fn as_nonnull_str_bytes(&self) -> Option<&'a [u8]> {
        self.string_member(STRING).map(CStr::to_bytes)
    }

    /// Returns the byte slice of a `STRING` value, treating Vim's NULL empty string as `b""`.
    #[inline]
    pub fn as_str_bytes(&self) -> Option<&'a [u8]> {
        if self.0.kind != STRING {
            return None;
        }
        Some(self.as_nonnull_str_bytes().unwrap_or(b""))
    }

    /// Returns `true` when this value is the exact string `"$"`.
    #[inline]
    pub fn is_dollar_string(&self) -> bool {
        self.as_nonnull_str_bytes() == Some(b"$")
    }

    /// Returns the non-null `*mut List` when `kind == LIST`.
    #[inline]
    pub fn as_list_ptr(&self) -> Option<*mut List> {
        if self.0.kind == LIST {
            // SAFETY: `kind == LIST` guarantees the `list` union field is active.
            let l = unsafe { self.0.data.list };
            if !l.is_null() {
                return Some(l);
            }
        }
        None
    }

    /// Returns the non-null `*mut Dict` when `kind == DICT`.
    #[inline]
    pub fn as_dict_ptr(&self) -> Option<*mut Dict> {
        if self.0.kind == DICT {
            // SAFETY: `kind == DICT` guarantees the `dict` union field is active.
            let d = unsafe { self.0.data.dict };
            if !d.is_null() {
                return Some(d);
            }
        }
        None
    }

    /// Returns the non-null `*mut c_void` (`partial_T*`) when `kind == PARTIAL`.
    #[inline]
    pub fn as_partial_ptr(&self) -> Option<*mut core::ffi::c_void> {
        if self.0.kind == PARTIAL {
            // SAFETY: `kind == PARTIAL` guarantees the `pointer` union field is active.
            let p = unsafe { self.0.data.pointer };
            if !p.is_null() {
                return Some(p);
            }
        }
        None
    }

    /// Coerces the value to a number using `tv_get_number_chk(tv, &error)`, returning `None` on error.
    ///
    /// Note: C `tv_get_number_chk(tv, NULL)` returns `-1` (NOT `0`) on conversion error.
    /// Callers replacing `tv_get_number_chk(tv, NULL)` should use [`Self::get_number_or_minus_one`]
    /// rather than `.unwrap_or(0)`.
    #[inline]
    pub fn get_number_checked(&self) -> Option<i64> {
        let mut error = false;
        // SAFETY: `self.0` is a valid `Value` reference and `error` is a valid stack bool.
        let n = unsafe { value::reovim_tv_get_number_chk(self.0, &mut error) };
        if error { None } else { Some(n) }
    }

    /// Coerces the value to a number like `tv_get_number(tv)`: a value of the wrong type reports
    /// its error and counts as `0`.
    #[inline]
    pub fn get_number_or_zero(&self) -> i64 {
        self.get_number_checked().unwrap_or(0)
    }

    /// Coerces the value to a number using `tv_get_number_chk(tv, NULL)` semantics:
    /// emits any type conversion error and returns `-1` on failure.
    #[inline]
    pub fn get_number_or_minus_one(&self) -> i64 {
        self.get_number_checked().unwrap_or(-1)
    }

    /// Coerces the value to a NUL-terminated C string pointer using `buf` as scratch space,
    /// returning `None` on type error (`tv_get_string_buf_chk` returned NULL).
    #[inline]
    pub fn to_cstr_ptr(&self, buf: &mut [u8; 65]) -> Option<*const u8> {
        // SAFETY: `self.0` is a valid `Value` reference and `buf` is a 65-byte writable scratch buffer.
        let p = unsafe { value::reovim_tv_get_string_buf_chk(self.0, buf.as_mut_ptr()) };
        if p.is_null() { None } else { Some(p) }
    }

    /// Coerces the value to a NUL-terminated C string pointer, falling back to `""` on error.
    #[inline]
    pub fn to_cstr_or_empty(&self, buf: &mut [u8; 65]) -> *const u8 {
        self.to_cstr_ptr(buf)
            .unwrap_or_else(crate::value::host::empty)
    }
}

/// Safe mutable view over a borrowed Vimscript `Value` (`typval_T`).
pub struct TypvalMut<'a>(&'a mut Value);

impl<'a> TypvalMut<'a> {
    /// Wraps a safe mutable Rust reference to a `Value`.
    #[inline]
    pub fn from_mut(value: &'a mut Value) -> Self {
        Self(value)
    }

    /// Reborrows as a read-only `TypvalRef`.
    #[inline]
    pub fn as_ref(&self) -> TypvalRef<'_> {
        TypvalRef(self.0)
    }

    /// Overwrites the slot with an unlocked `NUMBER` value (caller must clear any prior owned payload).
    #[inline]
    pub fn set_number(&mut self, n: i64) {
        self.0.kind = NUMBER;
        self.0.lock = 0;
        self.0.data.number = n;
    }

    /// Releases any heap payload owned by this `Value` and resets it to `UNKNOWN`.
    #[inline]
    pub fn clear(&mut self) {
        // SAFETY: `self.0` is an exclusively borrowed initialized `Value`.
        unsafe { value::typval_retired::entry_tv_clear(self.0) };
    }

    /// Coerces the value to a number via `tv_get_number_chk`, then clears it.
    #[inline]
    pub fn take_number(&mut self) -> Option<i64> {
        let n = self.as_ref().get_number_checked();
        self.clear();
        n
    }
}

/// Coerces a borrowed `*const Value` to a NUL-terminated C string pointer (or `""` on error),
/// using `buf` (`>= 65` bytes) as scratch space.
///
/// # Safety
/// `tv` must point to a valid initialized `Value` and `buf` must point to at least 65 writable bytes.
#[inline]
pub unsafe fn tv_string_or_empty(tv: *const Value, buf: *mut u8) -> *const u8 {
    // SAFETY: Caller guarantees `tv` is a valid `Value` and `buf` is a 65-byte writable buffer.
    unsafe { TypvalRef::from_ref(&*tv).to_cstr_or_empty(&mut *buf.cast::<[u8; 65]>()) }
}

/// Safe read-only view over a borrowed Vimscript `Dict` (`dict_T`).
#[derive(Clone, Copy)]
pub struct DictRef<'a>(&'a Dict);

impl<'a> DictRef<'a> {
    /// Wraps a safe Rust reference to a `Dict`.
    #[inline]
    pub const fn from_ref(dict: &'a Dict) -> Self {
        Self(dict)
    }

    /// Borrows a raw `*const Dict` if non-null.
    ///
    /// # Safety
    /// If `ptr` is non-null, it must point to a valid `Dict` that outlives `'a`.
    #[inline]
    pub unsafe fn from_ptr(ptr: *const Dict) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr`, when non-null, is valid for `'a`.
        unsafe { ptr.as_ref() }.map(Self)
    }

    /// Returns the lock level of the dictionary.
    #[inline]
    pub const fn lock(&self) -> i32 {
        self.0.lock
    }

    /// Looks up `key` and returns the raw `*mut DictItem` if present.
    #[inline]
    pub fn find_item_ptr(&self, key: &str) -> Option<*mut DictItem> {
        // SAFETY: `self.0` is a valid `Dict` and `key` has valid length `key.len()`.
        let item = unsafe { value::reovim_tv_dict_find(self.0, key.as_ptr(), key.len() as isize) };
        if item.is_null() { None } else { Some(item) }
    }

    /// Looks up `key` and returns a safe `TypvalRef` to its value if present.
    #[inline]
    pub fn find(&self, key: &str) -> Option<TypvalRef<'a>> {
        let item = self.find_item_ptr(key)?;
        // SAFETY: Non-null `DictItem` owned by `self.0` has an initialized `value` outliving `'a`.
        Some(TypvalRef::from_ref(unsafe { &(*item).value }))
    }

    /// Returns `true` if `key` is present in the dictionary.
    #[inline]
    pub fn contains(&self, key: &str) -> bool {
        self.find_item_ptr(key).is_some()
    }

    /// Reads an integer entry by NUL-terminated `CStr` key, returning `default` if absent.
    #[inline]
    pub fn get_number_def(&self, key: &CStr, default: i32) -> i64 {
        // SAFETY: `self.0` is a valid `Dict` and `key` is a valid NUL-terminated C string.
        unsafe { value::reovim_tv_dict_get_number_def(self.0, key.as_ptr().cast(), default) }
    }

    /// Reads a boolean entry by NUL-terminated `CStr` key, returning `default != 0` if absent.
    #[inline]
    pub fn get_bool(&self, key: &CStr, default: i32) -> bool {
        // SAFETY: `self.0` is a valid `Dict` and `key` is a valid NUL-terminated C string.
        unsafe { value::reovim_tv_dict_get_bool(self.0, key.as_ptr().cast(), default) != 0 }
    }

    /// Reads a string entry via `reovim_tv_dict_get_string`, using `numbuf` for number coercion.
    ///
    /// # Safety
    /// `numbuf` must point to a writable scratch buffer of at least `NUMBUFLEN` bytes.
    #[inline]
    pub unsafe fn get_string_raw(&self, key: &CStr, save: bool, numbuf: *mut u8) -> *mut u8 {
        // SAFETY: `self.0` is valid, `key` is NUL-terminated, and caller guarantees `numbuf`.
        unsafe { value::reovim_tv_dict_get_string(self.0, key.as_ptr().cast(), save, numbuf) }
    }
}

/// Safe mutable view over a borrowed Vimscript `Dict` (`dict_T`).
pub struct DictMut<'a>(&'a mut Dict);

impl<'a> DictMut<'a> {
    /// Mutably borrows a raw `*mut Dict` if non-null.
    ///
    /// # Safety
    /// If `ptr` is non-null, it must point to a valid, exclusively accessible `Dict` for `'a`.
    #[inline]
    pub unsafe fn from_mut_ptr(ptr: *mut Dict) -> Option<Self> {
        // SAFETY: Caller guarantees exclusive validity of `ptr` for `'a`.
        unsafe { ptr.as_mut() }.map(Self)
    }

    /// Reborrows as a read-only `DictRef`.
    #[inline]
    pub fn as_ref(&self) -> DictRef<'_> {
        DictRef(self.0)
    }

    /// Returns the raw `*mut Dict` pointer.
    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut Dict {
        self.0
    }

    /// Inserts an integer value under `key`, returning `true` on success (`OK == 1`).
    #[inline]
    pub fn add_number(&mut self, key: &str, n: i64) -> bool {
        // SAFETY: `self.0` is a valid mutable `Dict` and `key` has length `key.len()`.
        unsafe { value::reovim_tv_dict_add_nr(self.0, key.as_ptr(), key.len(), n) != 0 }
    }

    /// Inserts a NUL-terminated C string pointer (or NULL for empty) under `key`.
    ///
    /// # Safety
    /// If `s` is non-null, it must point to a valid NUL-terminated C string.
    #[inline]
    pub unsafe fn add_cstr_ptr(&mut self, key: &str, s: *const u8) -> bool {
        // SAFETY: `self.0` is a valid mutable `Dict` and caller guarantees `s` is NULL or NUL-terminated.
        unsafe { value::reovim_tv_dict_add_str_len(self.0, key.as_ptr(), key.len(), s, -1) != 0 }
    }

    /// Inserts an empty string (`""`) under `key`, returning `true` on success.
    #[inline]
    pub fn add_empty_str(&mut self, key: &str) -> bool {
        // SAFETY: `c""` is a static NUL-terminated string.
        unsafe { self.add_cstr_ptr(key, c"".as_ptr().cast()) }
    }

    /// Inserts a single-byte string (e.g. quickfix `type`) under `key`.
    #[inline]
    pub fn add_single_byte_str(&mut self, key: &str, byte: u8) -> bool {
        let buf = [byte, 0];
        // SAFETY: `buf` is a 2-byte NUL-terminated stack array valid for the duration of the call.
        unsafe { self.add_cstr_ptr(key, buf.as_ptr()) }
    }

    /// Inserts a copy of `tv` under `key`, returning `true` on success.
    #[inline]
    pub fn add_tv(&mut self, key: &str, tv: &Value) -> bool {
        // SAFETY: `self.0` is a valid mutable `Dict` and `tv` is a valid `Value`.
        unsafe { value::reovim_tv_dict_add_tv(self.0, key.as_ptr(), key.len(), tv) != 0 }
    }

    /// Inserts `list` under `key`, returning `true` on success.
    ///
    /// # Safety
    /// `list` must be a valid `List` pointer (or NULL) owned by the caller per `tv_dict_add_list`.
    #[inline]
    pub unsafe fn add_list_ptr(&mut self, key: &str, list: *mut List) -> bool {
        // SAFETY: `self.0` is a valid mutable `Dict` and caller guarantees `list`.
        unsafe { value::reovim_tv_dict_add_list(self.0, key.as_ptr(), key.len(), list) != 0 }
    }

    /// Allocates an empty `List` (`tv_list_alloc(-3)`) and attaches it under `key`.
    #[inline]
    pub fn add_empty_list(&mut self, key: &str) -> bool {
        // SAFETY: `reovim_tv_list_alloc(-3)` allocates a valid empty list; `reovim_tv_dict_add_list` takes ownership.
        unsafe {
            let l = value::reovim_tv_list_alloc(-3);
            value::reovim_tv_dict_add_list(self.0, key.as_ptr(), key.len(), l) != 0
        }
    }

    /// Copies the value for `key` into `out` via `reovim_tv_dict_get_tv`.
    #[inline]
    pub fn get_tv_into(&mut self, key: &CStr, out: &mut Value) -> bool {
        // SAFETY: `self.0` is valid, `key` is NUL-terminated, and `out` is a valid `Value`.
        unsafe { value::reovim_tv_dict_get_tv(self.0, key.as_ptr().cast(), out) != 0 }
    }
}

/// Safe read-only view over a borrowed Vimscript `List` (`list_T`).
#[derive(Clone, Copy)]
pub struct ListRef<'a>(&'a List);

impl<'a> ListRef<'a> {
    /// Wraps a safe Rust reference to a `List`.
    #[inline]
    pub const fn from_ref(list: &'a List) -> Self {
        Self(list)
    }

    /// Borrows a raw `*const List` if non-null.
    ///
    /// # Safety
    /// If `ptr` is non-null, it must point to a valid `List` that outlives `'a`.
    #[inline]
    pub unsafe fn from_ptr(ptr: *const List) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr`, when non-null, is valid for `'a`.
        unsafe { ptr.as_ref() }.map(Self)
    }

    /// Returns the number of items in the list.
    #[inline]
    pub const fn len(&self) -> i32 {
        self.0.len
    }

    /// Returns `true` if the list has zero items.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.0.len <= 0
    }

    /// Iterates over all items in the list as `TypvalRef<'a>`.
    #[inline]
    pub fn iter(&self) -> ListIter<'a> {
        ListIter {
            cur: self.0.first,
            _marker: core::marker::PhantomData,
        }
    }
}

/// Safe iterator over items of a `ListRef<'a>`.
pub struct ListIter<'a> {
    cur: *const ListItem,
    _marker: core::marker::PhantomData<&'a ListItem>,
}

impl<'a> Iterator for ListIter<'a> {
    type Item = TypvalRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cur.is_null() {
            return None;
        }
        // SAFETY: `self.cur` is a non-null node in a live `List` outliving `'a`.
        let node = unsafe { &*self.cur };
        self.cur = node.next;
        Some(TypvalRef::from_ref(&node.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Payload;
    use core::ptr;

    #[test]
    fn typval_kind_roundtrip_and_unknown() {
        for (raw, expected) in [
            (UNKNOWN, TypvalKind::Unknown),
            (NUMBER, TypvalKind::Number),
            (STRING, TypvalKind::String),
            (FUNC, TypvalKind::Func),
            (LIST, TypvalKind::List),
            (DICT, TypvalKind::Dict),
            (FLOAT, TypvalKind::Float),
            (BOOL, TypvalKind::Bool),
            (SPECIAL, TypvalKind::Special),
            (PARTIAL, TypvalKind::Partial),
            (BLOB, TypvalKind::Blob),
        ] {
            assert_eq!(TypvalKind::from_raw(raw), Some(expected));
            assert_eq!(expected.as_raw(), raw);
        }
        assert_eq!(TypvalKind::from_raw(99), None);
    }

    #[test]
    fn typval_ref_number_and_string() {
        let num = Value {
            kind: NUMBER,
            lock: 1,
            data: Payload { number: 42 },
        };
        let r = TypvalRef::from_ref(&num);
        assert_eq!(r.kind(), TypvalKind::Number);
        assert_eq!(r.lock(), 1);
        assert_eq!(r.as_number(), Some(42));
        assert_eq!(r.as_str_bytes(), None);
        assert!(!r.is_unknown());
        assert!(!r.is_complex());
        assert!(!r.is_dollar_string());

        let dollar = b"$\0";
        let sv = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: dollar.as_ptr().cast_mut(),
            },
        };
        let rs = TypvalRef::from_ref(&sv);
        assert_eq!(rs.as_nonnull_str_bytes(), Some(b"$".as_slice()));
        assert_eq!(rs.as_str_bytes(), Some(b"$".as_slice()));
        assert!(rs.is_dollar_string());

        let null_str = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: ptr::null_mut(),
            },
        };
        let rns = TypvalRef::from_ref(&null_str);
        assert_eq!(rns.as_nonnull_str_bytes(), None);
        assert_eq!(rns.as_str_bytes(), Some(b"".as_slice()));
        assert!(!rns.is_dollar_string());

        let mut mutable = Value {
            kind: UNKNOWN,
            lock: 2,
            data: Payload { number: 0 },
        };
        let mut tm = TypvalMut::from_mut(&mut mutable);
        tm.set_number(-7);
        assert_eq!(tm.as_ref().kind(), TypvalKind::Number);
        assert_eq!(tm.as_ref().lock(), 0);
        assert_eq!(tm.as_ref().as_number(), Some(-7));
        assert_eq!(tm.as_ref().as_partial_ptr(), None);
    }

    #[test]
    fn list_ref_iterates_linked_items() {
        let mut item2 = ListItem {
            next: ptr::null_mut(),
            prev: ptr::null_mut(),
            value: Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: 20 },
            },
        };
        let mut item1 = ListItem {
            next: &raw mut item2,
            prev: ptr::null_mut(),
            value: Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: 10 },
            },
        };
        item2.prev = &raw mut item1;
        let list = List {
            first: &raw mut item1,
            last: &raw mut item2,
            watch: ptr::null_mut(),
            idx_item: ptr::null_mut(),
            copy_list: ptr::null_mut(),
            used_next: ptr::null_mut(),
            used_prev: ptr::null_mut(),
            refs: 1,
            len: 2,
            idx: 0,
            copy_id: 0,
            lock: 0,
            lua_ref: 0,
        };
        let lref = ListRef::from_ref(&list);
        assert_eq!(lref.len(), 2);
        assert!(!lref.is_empty());
        let nums: Vec<Option<i64>> = lref.iter().map(|v| v.as_number()).collect();
        assert_eq!(nums, vec![Some(10), Some(20)]);
    }
}
