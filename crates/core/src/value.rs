//! Vimscript values and containers borrow the host's layouts and allocation services.
use self::list_items::ListItems;
use crate::garray::{self, GArray};
use crate::hashtab::{HashItem, HashTable};
use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};
use reovim_base::arena::TabpageId;

pub const UNKNOWN: i32 = 0;
pub const NUMBER: i32 = 1;
pub const STRING: i32 = 2;
pub const FUNC: i32 = 3;
pub const LIST: i32 = 4;
pub const DICT: i32 = 5;
pub const FLOAT: i32 = 6;
pub const BOOL: i32 = 7;
pub const SPECIAL: i32 = 8;
pub const PARTIAL: i32 = 9;
pub const BLOB: i32 = 10;

/// The pointer to a list that a [`Value`] holds. A `Value` goes through functions with a C calling
/// convention, but a `List` is a Rust type without a fixed layout, so such a function gets an opaque
/// pointer.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ListHandle(*mut c_void);

impl ListHandle {
    #[inline]
    pub const fn new(list: *mut List) -> Self {
        Self(list.cast())
    }

    #[inline]
    pub const fn ptr(self) -> *mut List {
        self.0.cast()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union Payload {
    pub number: i64,
    pub float: f64,
    pub small: i32,
    pub string: *mut u8,
    pub list: ListHandle,
    pub dict: *mut Dict,
    pub blob: *mut Blob,
    pub pointer: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    pub kind: i32,
    pub lock: i32,
    pub data: Payload,
}

/// Safe tagged snapshot of scalar and null-container `Value` payloads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScalarSnapshot {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    NullContainer(i32),
}

/// The payload of a [`Value`] by its kind. A null pointer is an empty text or container.
#[derive(Debug, Clone, Copy)]
pub enum TypedPayload {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    Text(*mut u8),
    Func(*mut u8),
    List(*mut List),
    Dict(*mut Dict),
    Blob(*mut Blob),
    Partial(*mut expr_types::Partial),
}

impl TypedPayload {
    /// What a value of this kind holds before it is given something: zero, or no text or container.
    #[inline]
    pub const fn empty(kind: i32) -> Self {
        match kind {
            NUMBER => Self::Number(0),
            FLOAT => Self::Float(0.0),
            BOOL => Self::Bool(0),
            SPECIAL => Self::Special(0),
            STRING => Self::Text(ptr::null_mut()),
            FUNC => Self::Func(ptr::null_mut()),
            LIST => Self::List(ptr::null_mut()),
            DICT => Self::Dict(ptr::null_mut()),
            BLOB => Self::Blob(ptr::null_mut()),
            PARTIAL => Self::Partial(ptr::null_mut()),
            _ => Self::Unknown,
        }
    }

    /// The kind and the member of the union that belong together: the mirror of [`Value::payload`].
    #[inline]
    const fn sealed(self) -> (i32, Payload) {
        match self {
            Self::Unknown => (UNKNOWN, Payload { number: 0 }),
            Self::Number(number) => (NUMBER, Payload { number }),
            Self::Float(float) => (FLOAT, Payload { float }),
            Self::Bool(small) => (BOOL, Payload { small }),
            Self::Special(small) => (SPECIAL, Payload { small }),
            Self::Text(string) => (STRING, Payload { string }),
            Self::Func(string) => (FUNC, Payload { string }),
            Self::List(list) => (
                LIST,
                Payload {
                    list: ListHandle::new(list),
                },
            ),
            Self::Dict(dict) => (DICT, Payload { dict }),
            Self::Blob(blob) => (BLOB, Payload { blob }),
            Self::Partial(partial) => {
                let pointer = partial.cast();
                (PARTIAL, Payload { pointer })
            }
        }
    }
}

const fn null_container(null: bool, kind: i32) -> Option<ScalarSnapshot> {
    if null {
        Some(ScalarSnapshot::NullContainer(kind))
    } else {
        None
    }
}

impl Value {
    /// Returns an initialized `VAR_UNKNOWN` value with zero lock and zero payload.
    #[inline]
    pub const fn unknown() -> Self {
        Self::from_scalar(ScalarSnapshot::Unknown, 0)
    }

    /// Constructs a `Value` from a safe `ScalarSnapshot` and lock level.
    pub const fn from_scalar(snapshot: ScalarSnapshot, lock: i32) -> Self {
        match snapshot {
            ScalarSnapshot::Unknown => Self {
                kind: UNKNOWN,
                lock,
                data: Payload { number: 0 },
            },
            ScalarSnapshot::Number(number) => Self {
                kind: NUMBER,
                lock,
                data: Payload { number },
            },
            ScalarSnapshot::Float(float) => Self {
                kind: FLOAT,
                lock,
                data: Payload { float },
            },
            ScalarSnapshot::Bool(small) => Self {
                kind: BOOL,
                lock,
                data: Payload { small },
            },
            ScalarSnapshot::Special(small) => Self {
                kind: SPECIAL,
                lock,
                data: Payload { small },
            },
            ScalarSnapshot::NullContainer(kind) => Self {
                kind,
                lock,
                data: Payload {
                    pointer: ptr::null_mut(),
                },
            },
        }
    }

    /// An unlocked value that owns this payload.
    #[inline]
    pub const fn new(payload: TypedPayload) -> Self {
        Self::with_lock(payload, 0)
    }

    /// A value that owns this payload, with a lock level.
    #[inline]
    pub const fn with_lock(payload: TypedPayload, lock: i32) -> Self {
        let (kind, data) = payload.sealed();
        Self { kind, lock, data }
    }

    /// Stores a payload together with its kind and leaves `lock` as it is.
    ///
    /// The value owns the payload from here on. What it held before is not released: clear it first.
    #[inline]
    pub const fn set_payload(&mut self, payload: TypedPayload) {
        (self.kind, self.data) = payload.sealed();
    }

    /// Leaves an empty value of the same kind behind, for a payload that has a new owner or is gone.
    #[inline]
    pub const fn forget_payload(&mut self) {
        self.data = Payload { number: 0 };
    }

    /// The payload that the kind of this value selects.
    #[inline]
    pub const fn payload(&self) -> TypedPayload {
        // SAFETY: the kind tells which member of the union is set.
        unsafe {
            match self.kind {
                NUMBER => TypedPayload::Number(self.data.number),
                FLOAT => TypedPayload::Float(self.data.float),
                BOOL => TypedPayload::Bool(self.data.small),
                SPECIAL => TypedPayload::Special(self.data.small),
                STRING => TypedPayload::Text(self.data.string),
                FUNC => TypedPayload::Func(self.data.string),
                LIST => TypedPayload::List(self.data.list.ptr()),
                DICT => TypedPayload::Dict(self.data.dict),
                BLOB => TypedPayload::Blob(self.data.blob),
                PARTIAL => TypedPayload::Partial(self.data.pointer.cast()),
                _ => TypedPayload::Unknown,
            }
        }
    }

    /// Reads a scalar or null-container payload safely according to `self.kind`.
    #[inline]
    pub fn scalar_snapshot(&self) -> Option<ScalarSnapshot> {
        match self.payload() {
            TypedPayload::Number(number) => Some(ScalarSnapshot::Number(number)),
            TypedPayload::Float(float) => Some(ScalarSnapshot::Float(float)),
            TypedPayload::Bool(small) => Some(ScalarSnapshot::Bool(small)),
            TypedPayload::Special(small) => Some(ScalarSnapshot::Special(small)),
            TypedPayload::Text(text) => null_container(text.is_null(), STRING),
            TypedPayload::List(list) => null_container(list.is_null(), LIST),
            TypedPayload::Dict(dict) => null_container(dict.is_null(), DICT),
            TypedPayload::Blob(blob) => null_container(blob.is_null(), BLOB),
            TypedPayload::Unknown => Some(ScalarSnapshot::Unknown),
            TypedPayload::Func(_) | TypedPayload::Partial(_) => None,
        }
    }

    /// What `%p` and `id()` show: the address of the text or container, or a scalar as a word.
    #[inline]
    pub fn identity(&self) -> usize {
        match self.payload() {
            TypedPayload::Unknown => 0,
            TypedPayload::Number(number) => number as usize,
            TypedPayload::Float(float) => float.to_bits() as usize,
            TypedPayload::Bool(small) | TypedPayload::Special(small) => small as usize,
            TypedPayload::Text(text) | TypedPayload::Func(text) => text.addr(),
            TypedPayload::List(list) => list.addr(),
            TypedPayload::Dict(dict) => dict.addr(),
            TypedPayload::Blob(blob) => blob.addr(),
            TypedPayload::Partial(partial) => partial.addr(),
        }
    }

    /// The text of a String or the name of a Funcref; `None` for a null one and for other kinds.
    #[inline]
    pub fn as_text(&self) -> Option<&core::ffi::CStr> {
        let (TypedPayload::Text(text) | TypedPayload::Func(text)) = self.payload() else {
            return None;
        };
        // SAFETY: a String or Funcref holds null or a NUL-terminated text it owns.
        (!text.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(text.cast()) })
    }

    /// The address of the text of a String or Funcref; null for other kinds.
    #[inline]
    pub const fn text_ptr(&self) -> *mut u8 {
        match self.payload() {
            TypedPayload::Text(text) | TypedPayload::Func(text) => text,
            _ => ptr::null_mut(),
        }
    }

    /// The address of the List; null for other kinds.
    #[inline]
    pub const fn list_ptr(&self) -> *mut List {
        match self.payload() {
            TypedPayload::List(list) => list,
            _ => ptr::null_mut(),
        }
    }

    /// The address of the Dictionary; null for other kinds.
    #[inline]
    pub const fn dict_ptr(&self) -> *mut Dict {
        match self.payload() {
            TypedPayload::Dict(dict) => dict,
            _ => ptr::null_mut(),
        }
    }

    /// The address of the Blob; null for other kinds.
    #[inline]
    pub const fn blob_ptr(&self) -> *mut Blob {
        match self.payload() {
            TypedPayload::Blob(blob) => blob,
            _ => ptr::null_mut(),
        }
    }

    /// The address of the Partial; null for other kinds.
    #[inline]
    pub const fn partial_ptr(&self) -> *mut expr_types::Partial {
        match self.payload() {
            TypedPayload::Partial(partial) => partial,
            _ => ptr::null_mut(),
        }
    }

    /// The number of a Number.
    #[inline]
    pub const fn as_number(&self) -> Option<i64> {
        match self.payload() {
            TypedPayload::Number(number) => Some(number),
            _ => None,
        }
    }

    /// Clears any owned payload (string/list/dict/blob/partial) in this `Value` and resets it.
    #[inline]
    pub fn clear(&mut self) {
        if !clear_scalar_ref(self) {
            // SAFETY: `self` is a live, exclusively accessible `Value` on the editor main thread.
            unsafe { crate::value::typval_retired::entry_tv_clear(self) };
        }
    }

    /// Returns a borrowed [`List`] if this value is a non-null Vimscript `List`
    /// (`None` for other kinds and for a NULL list such as `v:_null_list`).
    #[inline]
    pub fn as_list(&self) -> Option<&List> {
        // SAFETY: a List that is not null lives as long as the value that refers to it.
        unsafe { self.list_ptr().as_ref() }
    }

    /// Returns a borrowed [`Dict`] if this value is a non-null Vimscript `Dict`.
    #[inline]
    pub fn as_dict(&self) -> Option<&Dict> {
        // SAFETY: a Dict that is not null lives as long as the value that refers to it.
        unsafe { self.dict_ptr().as_ref() }
    }

    /// Sets this `Value` to a Vimscript `Number` (leaving `lock` unchanged).
    #[inline]
    pub fn set_number(&mut self, n: i64) {
        self.set_payload(TypedPayload::Number(n));
    }

    /// Sets this `Value` to an empty (null-pointer) Vimscript `String` (leaving `lock` unchanged).
    #[inline]
    pub fn set_empty_string(&mut self) {
        self.set_payload(TypedPayload::Text(ptr::null_mut()));
    }

    /// Sets this `Value` to a Vimscript `String` taking ownership of a C-allocated buffer (or null).
    #[inline]
    pub fn set_owned_string(&mut self, owned: *mut u8) {
        self.set_payload(TypedPayload::Text(owned));
    }

    /// Sets this `Value` to a freshly allocated Vimscript `String` copied from `bytes`.
    #[inline]
    pub fn set_bytes(&mut self, bytes: &[u8]) {
        self.set_payload(TypedPayload::Text(duplicate_bytes(bytes)));
    }

    /// Sets this `Value` to a Vimscript `Blob`, incrementing its refcount when `Some` (leaving `lock` unchanged).
    #[inline]
    pub fn set_blob(&mut self, blob: Option<&mut Blob>) {
        self.set_payload(TypedPayload::Blob(match blob {
            Some(b) => {
                b.refs += 1;
                b
            }
            None => ptr::null_mut(),
        }));
    }

    /// Allocates a Vimscript `Blob` into this `Value` slot (preserving `lock`) and returns a mutable reference.
    #[inline]
    pub fn alloc_blob(&mut self) -> &'static mut Blob {
        let b = Blob::alloc_new();
        b.refs += 1;
        self.set_payload(TypedPayload::Blob(b));
        b
    }

    /// Allocates a Vimscript `List` into this `Value` slot and returns a mutable handle.
    #[inline]
    pub fn alloc_list(&mut self, len: isize) -> Option<ListMut<'_>> {
        let l = List::alloc_new(len)?;
        l.refs += 1;
        *self = Self::new(TypedPayload::List(l));
        Some(ListMut(l))
    }

    /// Allocates a Vimscript `Dict` into this `Value` slot and returns a mutable handle.
    #[inline]
    pub fn alloc_dict(&mut self) -> Option<DictMut<'_>> {
        let d = Dict::alloc_new(1)?;
        self.set_payload(TypedPayload::Dict(d));
        Some(DictMut(d))
    }

    /// Converts this value to `i64` using Neovim's `tv_get_number_chk` semantics.
    pub fn get_number(&self, error: Option<&mut bool>) -> i64 {
        match self.payload() {
            TypedPayload::Number(number) => return number,
            TypedPayload::Text(_) => {
                let Some(text) = self.as_text() else {
                    return 0;
                };
                let Some((_, _, value, negative, _)) =
                    reovim_base::text::str2nr_bytes(text.to_bytes(), 15, false)
                else {
                    return 0;
                };
                return if value > i64::MAX as u64 {
                    if negative { i64::MIN } else { i64::MAX }
                } else if negative {
                    -(value as i64)
                } else {
                    value as i64
                };
            }
            TypedPayload::Bool(small) => return i64::from(small == 1),
            TypedPayload::Special(_) => return 0,
            TypedPayload::Unknown => {
                crate::message::semsg_fmt(
                    c"E685: Internal error: %s",
                    &[crate::message::FormatArg::Str(c"tv_get_number(UNKNOWN)")],
                );
            }
            _ => {
                if let Some(msg) = number_conversion_error(self.kind) {
                    crate::message::emsg_cstr(msg);
                }
            }
        }
        match error {
            None => -1,
            Some(err) => {
                *err = true;
                0
            }
        }
    }

    /// Duplicates strings/functions or increments container refcounts after copying non-scalar payload bits.
    fn dup_non_scalar_payload(&mut self) {
        // SAFETY: the payload is a copy of one that another value owns: the text is terminated and
        // a container that is not null is live.
        unsafe {
            match self.payload() {
                TypedPayload::Text(s) if !s.is_null() => {
                    let copy = duplicate(s, garray::string_len(s));
                    self.set_payload(TypedPayload::Text(copy));
                }
                TypedPayload::Func(s) if !s.is_null() => {
                    let copy = duplicate(s, garray::string_len(s));
                    self.set_payload(TypedPayload::Func(copy));
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(
                        core::ffi::CStr::from_ptr(copy.cast()),
                    );
                }
                TypedPayload::Partial(p) if !p.is_null() => (*p).refs.update(|refs| refs + 1),
                TypedPayload::Blob(b) if !b.is_null() => (*b).refs += 1,
                TypedPayload::List(l) if !l.is_null() => (*l).refs += 1,
                TypedPayload::Dict(d) if !d.is_null() => (*d).refs += 1,
                TypedPayload::Unknown => {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        host::intern_error(),
                        c"tv_copy(UNKNOWN)".as_ptr().cast(),
                    );
                }
                _ => {}
            }
        }
    }

    /// Clones `self` into a disjoint `to` slot (clearing `lock` and retaining/copying owned payloads).
    #[inline]
    pub fn clone_into(&self, to: &mut Value) {
        to.kind = self.kind;
        to.lock = 0;
        to.data = self.data;
        if !matches!(self.kind, NUMBER | FLOAT | BOOL | SPECIAL) {
            to.dup_non_scalar_payload();
        }
    }

    /// A copy that owns its content and is not locked.
    #[inline]
    pub fn duplicate(&self) -> Self {
        let mut copy = Self::unknown();
        self.clone_into(&mut copy);
        copy
    }

    /// Slices the blob stored in `self` over normalized `[n1_arg..=n2_arg]` (or exclusive) and replaces `self`.
    fn slice_blob(&mut self, len: i32, n1_arg: i64, n2_arg: i64, exclusive: bool) -> i32 {
        if let Some((start, count)) = resolve_blob_slice_range(len, n1_arg, n2_arg, exclusive) {
            let new_blob = Blob::alloc_new();
            // SAFETY: the source is read from the blob of `self`, which is not null for this range; copy completes before `self.clear()`.
            unsafe {
                garray::grow(ptr::addr_of_mut!(new_blob.array), count as i32);
                new_blob.array.len = count as i32;
                let src = core::slice::from_raw_parts((*self.blob_ptr()).array.data, len as usize);
                let dst = core::slice::from_raw_parts_mut(new_blob.array.data, count);
                dst.copy_from_slice(&src[start..start + count]);
            }
            self.clear();
            self.set_blob(Some(new_blob));
        } else {
            self.clear();
            self.set_blob(None);
        }
        1
    }
}

impl Default for Value {
    #[inline]
    fn default() -> Self {
        Self::unknown()
    }
}

/// RAII owner for a stack-allocated `Value` that clears any owned payload on drop.
struct OwnedValue(Value);

impl Default for OwnedValue {
    #[inline]
    fn default() -> Self {
        Self(Value::unknown())
    }
}

impl OwnedValue {
    #[inline]
    fn as_mut_ptr(&mut self) -> *mut Value {
        &mut self.0
    }
}

impl Drop for OwnedValue {
    #[inline]
    fn drop(&mut self) {
        self.0.clear();
    }
}

/// Borrowed read-only view of a live Vimscript `Value`.
#[derive(Clone, Copy)]
pub struct ValueRef<'a>(&'a Value);

impl<'a> ValueRef<'a> {
    /// Wraps a borrowed `Value` without `unsafe`.
    #[inline]
    pub const fn from_value(value: &'a Value) -> Self {
        Self(value)
    }

    /// Wraps a non-null raw `*const Value` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a valid, initialized `Value` for lifetime `'a`.
    #[inline]
    pub unsafe fn from_raw(ptr: *const Value) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr` is valid for `'a` when non-null.
        unsafe { ptr.as_ref().map(Self) }
    }

    /// Returns the raw pointer for legacy interop.
    #[inline]
    pub const fn as_ptr(self) -> *mut Value {
        (self.0 as *const Value).cast_mut()
    }

    /// Returns the raw Vimscript type tag (`UNKNOWN`, `NUMBER`, `STRING`, ...).
    #[inline]
    pub const fn kind(self) -> i32 {
        self.0.kind
    }

    /// Returns `true` when this argument slot is the `VAR_UNKNOWN` sentinel.
    #[inline]
    pub const fn is_unknown(self) -> bool {
        self.0.kind == UNKNOWN
    }

    /// Reads a scalar or null-container snapshot safely.
    #[inline]
    pub fn scalar_snapshot(self) -> Option<ScalarSnapshot> {
        self.0.scalar_snapshot()
    }

    /// Returns a borrowed [`DictRef`] if this value is a non-null Vimscript `Dict`.
    #[inline]
    pub fn as_dict(self) -> Option<DictRef<'a>> {
        self.0.as_dict().map(DictRef)
    }

    /// Borrowed list for a non-null `List` value (`None` for other kinds and a NULL list).
    #[inline]
    pub fn as_list(self) -> Option<&'a List> {
        self.0.as_list()
    }

    #[inline]
    fn number_with_error(self, error: Option<&mut bool>) -> i64 {
        self.0.get_number(error)
    }

    /// Converts this value to `i64` using Neovim's `tv_get_number_chk` with an error sink
    /// (returns `0` on conversion failure without aborting).
    #[inline]
    pub fn number_or_zero(self) -> i64 {
        let mut error = false;
        self.number_with_error(Some(&mut error))
    }

    /// Converts this value to `i64`, returning `None` if conversion failed.
    #[inline]
    pub fn number_checked(self) -> Option<i64> {
        let mut error = false;
        let n = self.number_with_error(Some(&mut error));
        (!error).then_some(n)
    }

    /// Converts this value to `i64` using Neovim's `tv_get_number_chk(tv, NULL)` semantics.
    #[inline]
    pub fn number_or_minus_one(self) -> i64 {
        self.number_with_error(None)
    }

    /// Converts this value to a borrowed byte slice using `numbuf` for numeric formatting.
    #[inline]
    pub fn str_bytes<'b>(self, numbuf: &'b mut [u8; 65]) -> Option<&'b [u8]>
    where
        'a: 'b,
    {
        match self.0.payload() {
            TypedPayload::Number(number) => {
                let len = format_i64_into(numbuf, number);
                Some(&numbuf[..len])
            }
            TypedPayload::Float(float) => {
                let len = crate::message::format_to_buf(
                    numbuf,
                    c"%g",
                    &[crate::message::FormatArg::Float(float)],
                );
                Some(&numbuf[..len])
            }
            TypedPayload::Text(_) => Some(
                self.0
                    .as_text()
                    .map_or(b"" as &[u8], core::ffi::CStr::to_bytes),
            ),
            TypedPayload::Bool(small) | TypedPayload::Special(small) => {
                if let Some(name) = bool_or_special_name(self.0.kind, small) {
                    Some(&name[..name.len() - 1])
                } else {
                    let end = numbuf.iter().position(|&b| b == 0).unwrap_or(numbuf.len());
                    Some(&numbuf[..end])
                }
            }
            _ => {
                if let Some(msg) = string_conversion_error(self.0.kind) {
                    crate::message::emsg_cstr(msg);
                }
                None
            }
        }
    }
}

/// Borrowed slice of Vimscript builtin arguments (`argvars`), stopped at the first `UNKNOWN` sentinel.
#[derive(Clone, Copy)]
pub struct EvalArgs<'a> {
    args: &'a [Value],
}

impl<'a> EvalArgs<'a> {
    /// The arguments of a call: all of `args`.
    #[inline]
    pub const fn new(args: &'a [Value]) -> Self {
        Self { args }
    }

    /// Creates `EvalArgs` from a safe Rust slice of `Value`s, truncating at the first `UNKNOWN`.
    #[inline]
    pub fn from_slice(values: &'a [Value]) -> Self {
        let len = values
            .iter()
            .position(|v| v.kind == UNKNOWN)
            .unwrap_or(values.len());
        Self {
            args: &values[..len],
        }
    }

    /// Creates `EvalArgs` from a C `argvars` pointer terminated by a `VAR_UNKNOWN` entry.
    ///
    /// # Safety
    /// If non-null, `argvars` must point to a contiguous array of initialized `Value`s
    /// terminated by an entry with `kind == UNKNOWN` (within 64 elements).
    #[inline]
    pub unsafe fn from_raw(argvars: *mut Value) -> Self {
        if argvars.is_null() {
            return Self { args: &[] };
        }
        // SAFETY: Caller guarantees `argvars` is `UNKNOWN`-terminated within valid readable memory.
        unsafe {
            let mut len = 0usize;
            while len < 64 && (*argvars.add(len)).kind != UNKNOWN {
                len += 1;
            }
            Self {
                args: core::slice::from_raw_parts(argvars, len),
            }
        }
    }

    /// Number of present arguments before the `UNKNOWN` sentinel.
    #[inline]
    pub const fn len(self) -> usize {
        self.args.len()
    }

    /// Returns `true` when no arguments were passed.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.args.is_empty()
    }

    /// Returns the `idx`-th argument if present.
    #[inline]
    pub fn get(self, idx: usize) -> Option<ValueRef<'a>> {
        self.args.get(idx).map(ValueRef)
    }

    /// Returns the `idx`-th argument converted via [`ValueRef::number_or_zero`], or `0` if absent.
    #[inline]
    pub fn number_or_zero(self, idx: usize) -> i64 {
        self.get(idx).map_or(0, ValueRef::number_or_zero)
    }

    /// Returns the raw `argvars` pointer for legacy interop when non-empty.
    #[inline]
    pub fn as_ptr(self) -> *mut Value {
        self.args.as_ptr().cast_mut()
    }

    /// The Vimscript `Dict` in argument `idx`, or `None`: with the type error of
    /// `tv_check_for_dict_arg()` for another type, silently for a null `Dict`.
    #[inline]
    pub fn dict(self, idx: usize) -> Option<DictRef<'a>> {
        let slot = self.args.get(idx)?;
        if slot.kind == DICT {
            return slot.as_dict().map(DictRef);
        }
        self.check_dict(idx)
    }

    /// Validates that argument `idx` is a non-null Vimscript `Dict` (emitting the standard
    /// Neovim type error if not) and returns a borrowed [`DictRef`] when valid.
    #[inline]
    pub fn check_dict(self, idx: usize) -> Option<DictRef<'a>> {
        let slot = self.args.get(idx)?;
        if !arg_check::ArgType::NonNullDict.check(slot, idx) {
            return None;
        }
        slot.as_dict().map(DictRef)
    }

    /// Returns the `idx`-th argument converted via [`ValueRef::number_or_minus_one`], or `0` if absent.
    #[inline]
    pub fn number_or_minus_one(self, idx: usize) -> i64 {
        self.get(idx).map_or(0, ValueRef::number_or_minus_one)
    }
}

/// Borrowed mutable view of a live Vimscript `List`.
pub struct ListMut<'a>(&'a mut List);

impl<'a> ListMut<'a> {
    /// Wraps a non-null raw `*mut List` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `List` valid for `'a` on the editor main thread.
    #[inline]
    pub unsafe fn from_raw(ptr: *mut List) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr` is valid for `'a` when non-null.
        unsafe { ptr.as_mut().map(Self) }
    }

    /// Allocates a new empty list with capacity hint `len` (`tv_list_alloc`).
    #[inline]
    pub fn alloc(len: isize) -> Option<ListMut<'static>> {
        List::alloc_new(len).map(ListMut)
    }

    /// Returns the raw `*mut List` pointer for interop.
    #[inline]
    pub fn as_ptr(&mut self) -> *mut List {
        self.0 as *mut List
    }

    /// Appends an `i64` number to the list.
    #[inline]
    pub fn append_number(&mut self, n: i64) {
        self.0.append_number(n);
    }

    /// Moves `value` to the end of the list.
    #[inline]
    pub fn append_value(&mut self, value: Value) {
        self.0.append_owned(value);
    }

    /// Appends a byte string to the list.
    #[inline]
    pub fn append_bytes(&mut self, bytes: &[u8]) {
        self.0.append_bytes(bytes);
    }

    /// Allocates a child list with capacity hint `len`, appends it to `self`, and returns a mutable handle.
    #[inline]
    pub fn append_new_list(&mut self, len: isize) -> Option<ListMut<'_>> {
        self.0.append_new_list(len).map(ListMut)
    }

    /// Appends an existing dictionary to the list (incrementing its refcount).
    #[inline]
    pub fn append_dict(&mut self, dict: DictMut<'_>) {
        self.0.append_dict(dict.0);
    }
}

/// Live editor object owning a Vimscript `vars` dictionary (`b_vars`, `w_vars`, `tp_vars`).
pub trait LiveVarsOwner {
    /// Returns the live `dict_T*` owned by this editor object.
    fn vars_dict_ptr(self) -> *mut Dict;
}

impl LiveVarsOwner for reovim_base::typed_refs::LiveBuffer<'_> {
    #[inline]
    fn vars_dict_ptr(self) -> *mut Dict {
        self.read(reovim_base::typed_refs::buf::VARS).cast()
    }
}

impl LiveVarsOwner for reovim_base::typed_refs::LiveWindow<'_> {
    #[inline]
    fn vars_dict_ptr(self) -> *mut Dict {
        self.read(reovim_base::typed_refs::win::VARS).cast()
    }
}

impl LiveVarsOwner for TabpageId {
    #[inline]
    fn vars_dict_ptr(self) -> *mut Dict {
        crate::value::window::tab_scope::dict(self)
    }
}

/// Borrowed read-only view of a live Vimscript `Dict`.
#[derive(Clone, Copy)]
pub struct DictRef<'a>(&'a Dict);

impl<'a> DictRef<'a> {
    /// Wraps a non-null raw `*const Dict` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `Dict` valid for `'a` on the editor main thread.
    #[inline]
    pub unsafe fn from_raw(ptr: *const Dict) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr` is valid for `'a` when non-null.
        unsafe { ptr.as_ref().map(Self) }
    }

    /// Looks up `key` in the dictionary and returns a borrowed [`ValueRef`] if present.
    #[inline]
    pub fn find_value(self, key: &[u8]) -> Option<ValueRef<'a>> {
        self.0.find_value(key).map(ValueRef::from_value)
    }

    /// Looks up `key` and converts its value to `i64` via [`ValueRef::number_or_zero`].
    #[inline]
    pub fn get_number(self, key: &[u8]) -> Option<i64> {
        self.find_value(key).map(ValueRef::number_or_zero)
    }

    /// Looks up `key` and returns its numeric value, or `default` if absent.
    #[inline]
    pub fn get_number_or(self, key: &[u8], default: i64) -> i64 {
        self.get_number(key).unwrap_or(default)
    }
}

/// Borrowed mutable view of a live Vimscript `Dict`.
pub struct DictMut<'a>(&'a mut Dict);

impl<'a> DictMut<'a> {
    /// Allocates a new empty Vimscript dictionary (`refs == 0`) on the editor main thread.
    /// Intended for dicts immediately attached to a parent list/dict (which increments `refs`).
    #[inline]
    pub fn alloc() -> Option<DictMut<'static>> {
        Dict::alloc_new(0).map(DictMut)
    }

    /// Allocates a new owned Vimscript dictionary (`refs == 1`) on the editor main thread.
    /// Intended for callers returning a standalone `*mut Dict` that will later be `dict_unref`'d.
    #[inline]
    pub fn alloc_owned() -> Option<DictMut<'static>> {
        Dict::alloc_new(1).map(DictMut)
    }

    /// Wraps a non-null raw `*mut Dict` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `Dict` valid for `'a` on the editor main thread.
    #[inline]
    pub unsafe fn from_raw(ptr: *mut Dict) -> Option<Self> {
        // SAFETY: Caller guarantees `ptr` is valid for `'a` when non-null.
        unsafe { ptr.as_mut().map(Self) }
    }

    /// Returns the raw `*mut Dict` pointer for interop.
    #[inline]
    pub fn as_ptr(&mut self) -> *mut Dict {
        self.0 as *mut Dict
    }

    /// Consumes this handle and returns the underlying raw `*mut Dict` pointer.
    #[inline]
    pub fn into_raw(self) -> *mut Dict {
        self.0 as *mut Dict
    }

    /// Adds a numeric entry (`key -> n`) to the dictionary.
    #[inline]
    pub fn add_number(&mut self, key: &[u8], n: i64) -> i32 {
        self.0.add_number(key, n)
    }

    /// Adds a string entry (`key -> value`) to the dictionary, copying `value` into an owned buffer.
    #[inline]
    pub fn add_string(&mut self, key: &[u8], value: &[u8]) -> i32 {
        self.0.add_allocated_string(key, duplicate_bytes(value))
    }

    /// Adds a list entry (`key -> list`) to the dictionary.
    #[inline]
    pub fn add_list(&mut self, key: &[u8], list: ListMut<'_>) -> i32 {
        self.0.add_list(key, list.0)
    }

    /// Whether the dictionary has an item under `key`.
    #[inline]
    pub fn contains_key(&self, key: &[u8]) -> bool {
        self.0.find_item(key).is_some()
    }

    /// Moves `value` into the dictionary under `key`. A list or dictionary gains a reference.
    #[inline]
    pub fn add_value(&mut self, key: &[u8], value: Value) -> i32 {
        self.0.add_owned(key, value)
    }

    /// Moves `value` into the dictionary under `key`, together with the reference that a list or
    /// dictionary value holds. Returns whether `key` was free; if not, `value` is released.
    #[inline]
    pub fn insert_value(&mut self, key: &[u8], value: Value) -> bool {
        self.0.insert(key, value, false)
    }

    /// Transfers an owned dictionary (`refs >= 1`) into `self` under `key`.
    /// Releases the caller's reference on both success and failure.
    #[inline]
    pub fn add_owned_dict(&mut self, key: &[u8], dict: DictMut<'_>) -> bool {
        let added = self.0.add_dict_ptr(key, dict.0) != 0;
        let mut owned = Value::new(TypedPayload::Dict(dict.0));
        owned.clear();
        added
    }

    /// Adds the Vimscript `vars` dictionary owned by a live buffer, window, or tabpage.
    #[inline]
    pub fn add_vars(&mut self, key: &[u8], owner: impl LiveVarsOwner) -> i32 {
        self.0.add_dict_ptr(key, owner.vars_dict_ptr())
    }

    /// Allocates a new list with capacity hint `len`, populates it with `fill`, and attaches it under `key`.
    #[inline]
    pub fn add_new_list(
        &mut self,
        key: &[u8],
        len: isize,
        fill: impl FnOnce(&mut ListMut<'_>),
    ) -> i32 {
        let Some(mut list) = List::alloc_new(len).map(ListMut) else {
            return -1;
        };
        fill(&mut list);
        self.add_list(key, list)
    }
}

/// Borrowed mutable view of a Vimscript builtin return slot (`rettv`).
pub struct ValueMut<'a>(&'a mut Value);

impl<'a> ValueMut<'a> {
    /// Wraps a borrowed mutable `Value` without `unsafe`.
    #[inline]
    pub fn from_value(value: &'a mut Value) -> Self {
        Self(value)
    }

    /// Wraps a non-null raw `*mut Value` at an FFI boundary.
    ///
    /// # Safety
    /// `ptr` must be non-null and point to an exclusively accessible, initialized `Value` for `'a`.
    #[inline]
    pub unsafe fn from_raw(ptr: *mut Value) -> Self {
        // SAFETY: Caller guarantees `ptr` is non-null and exclusively writable for `'a`.
        Self(unsafe { &mut *ptr })
    }

    /// Returns the raw `*mut Value` pointer for legacy interop.
    #[inline]
    pub fn as_ptr(&mut self) -> *mut Value {
        self.0 as *mut Value
    }

    /// Sets the return value to a Vimscript `Number`.
    #[inline]
    pub fn set_number(&mut self, n: i64) {
        self.0.set_number(n);
    }

    /// Sets the return value to an empty (null-pointer) Vimscript `String`.
    #[inline]
    pub fn set_empty_string(&mut self) {
        self.0.set_empty_string();
    }

    /// Sets the return value to a Vimscript `String` taking ownership of a C-allocated buffer (or null).
    #[inline]
    pub fn set_owned_string(&mut self, owned: *mut u8) {
        self.0.set_owned_string(owned);
    }

    /// Sets the return value to a freshly allocated Vimscript `String` copied from `bytes`.
    #[inline]
    pub fn set_bytes(&mut self, bytes: &[u8]) {
        self.0.set_bytes(bytes);
    }

    /// Allocates a Vimscript `List` into this return slot and returns a mutable handle.
    #[inline]
    pub fn alloc_list(&mut self, len: isize) -> Option<ListMut<'_>> {
        self.0.alloc_list(len)
    }

    /// Allocates a Vimscript `Dict` into this return slot and returns a mutable handle.
    #[inline]
    pub fn alloc_dict(&mut self) -> Option<DictMut<'_>> {
        self.0.alloc_dict()
    }
}
pub struct List {
    pub items: ListItems,
    pub copy_list: *mut List,
    pub used_next: *mut List,
    pub used_prev: *mut List,
    pub refs: i32,
    pub copy_id: i32,
    pub lock: i32,
    pub lua_ref: i32,
}
impl Default for List {
    fn default() -> Self {
        Self {
            items: ListItems::default(),
            copy_list: ptr::null_mut(),
            used_next: ptr::null_mut(),
            used_prev: ptr::null_mut(),
            refs: 0,
            copy_id: 0,
            lock: 0,
            lua_ref: 0,
        }
    }
}
#[repr(C)]
pub struct Queue {
    pub next: *mut Queue,
    pub prev: *mut Queue,
}
#[repr(C)]
pub struct Dict {
    pub lock: i32,
    pub scope: i32,
    pub refs: i32,
    pub copy_id: i32,
    pub table: HashTable,
    pub copy_dict: *mut Dict,
    pub used_next: *mut Dict,
    pub used_prev: *mut Dict,
    pub watchers: Queue,
    pub lua_ref: i32,
}
#[repr(C)]
pub struct DictItem {
    pub value: Value,
    pub flags: u8,
    pub key: [u8; 0],
}
/// The item that stands for a whole scope like `t:`: a `DictItem` without a name.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScopeItem {
    pub value: Value,
    pub flags: u8,
    pub key: u8,
}

impl ScopeItem {
    pub const EMPTY: Self = Self {
        value: Value::new(TypedPayload::Unknown),
        flags: 0,
        key: 0,
    };
}
#[repr(C)]
pub struct Blob {
    pub array: GArray,
    pub refs: i32,
    pub lock: i32,
}

impl List {
    /// Allocates a new live Vimscript `List` on the editor main thread.
    #[inline]
    pub fn alloc_new(len: isize) -> Option<&'static mut Self> {
        let head = GC_FIRST_LIST.load(Ordering::Relaxed);
        let l = Box::into_raw(Box::new(Self {
            items: ListItems::with_capacity(len),
            used_next: head,
            lua_ref: crate::value::typval_retired::LUA_NOREF,
            ..Self::default()
        }));
        GC_FIRST_LIST.store(l, Ordering::Relaxed);
        // SAFETY: the chain of all lists has null or a live list at its head, and `l` is new.
        unsafe {
            if let Some(head) = head.as_mut() {
                head.used_prev = l;
            }
            l.as_mut()
        }
    }

    /// Initializes static list storage without registering it for GC freeing.
    #[inline]
    pub fn init_static(&mut self) {
        *self = Self {
            refs: host::no_free_count(),
            ..Self::default()
        };
    }

    /// The number of values.
    #[inline]
    pub fn len(&self) -> i32 {
        self.items.len() as i32
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The value at `index`, where a negative index counts from the end.
    #[inline]
    pub fn find(&self, index: i32) -> Option<&Value> {
        self.items.get(self.items.position(index.into())?)
    }

    /// Where a range of values starts. A start before the first value means the first one. The
    /// error is the index to name in E684.
    pub fn range_start(&self, index: i32) -> Result<usize, i32> {
        match self.items.position(index.into()) {
            Some(at) => Ok(at),
            None if index < 0 => self.items.position(0).ok_or(0),
            None => Err(index),
        }
    }

    /// The last index of a range that starts at `start`. It may lie behind the end of the list.
    /// The error is the index to name in E684.
    pub fn range_end(&self, start: usize, index: i32) -> Result<usize, i32> {
        let end = if index < 0 {
            self.items.position(index.into()).ok_or(index)?
        } else {
            index as usize
        };
        if end < start {
            return Err(end as i32);
        }
        Ok(end)
    }

    /// Appends an owned `Value` to this list and returns a mutable reference to the stored slot.
    #[inline]
    pub fn append_owned(&mut self, value: Value) -> &mut Value {
        self.items.push(value)
    }

    /// Clones `value` and appends it to this list.
    #[inline]
    pub fn append_clone(&mut self, value: &Value) {
        let mut copied = Value::unknown();
        value.clone_into(&mut copied);
        self.append_owned(copied);
    }

    /// Appends an already-allocated NUL-terminated string pointer (or null) to this list.
    #[inline]
    pub fn append_allocated_string(&mut self, string: *mut u8) {
        self.append_owned(Value::new(TypedPayload::Text(string)));
    }

    /// Appends an `i64` number to this list.
    #[inline]
    pub fn append_number(&mut self, number: i64) {
        self.append_owned(Value::new(TypedPayload::Number(number)));
    }

    /// Appends a copied byte string to this list.
    #[inline]
    pub fn append_bytes(&mut self, bytes: &[u8]) {
        let string = duplicate_bytes(bytes);
        self.append_owned(Value::new(TypedPayload::Text(string)));
    }

    /// Appends a child list to this list, incrementing its reference count.
    #[inline]
    pub fn append_list(&mut self, inner: &mut List) {
        self.append_owned(Value::new(TypedPayload::List(inner)));
        inner.refs += 1;
    }

    /// Allocates a child list with capacity hint `len`, appends it to `self`, and returns it.
    #[inline]
    pub fn append_new_list(&mut self, len: isize) -> Option<&mut List> {
        let inner = List::alloc_new(len)?;
        self.append_list(inner);
        Some(inner)
    }

    /// Appends a dictionary to this list, incrementing its reference count.
    #[inline]
    pub fn append_dict(&mut self, dict: &mut Dict) {
        self.append_owned(Value::new(TypedPayload::Dict(dict)));
        dict.refs += 1;
    }

    #[inline]
    fn copy_mode<const DEEP: bool>(&mut self, conv: *const c_void, copy_id: i32) -> *mut Self {
        let Some(copy) = Self::alloc_new(self.items.len() as isize) else {
            return ptr::null_mut();
        };
        copy.refs += 1;
        if copy_id != 0 {
            self.copy_id = copy_id;
            self.copy_list = copy;
        }
        // SAFETY: GC/copy identity is published before recursive callbacks; failed node ownership is cleaned up.
        unsafe {
            for at in 0..self.items.len() {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                let Some(value) = self.items.get_mut(at) else {
                    break;
                };
                let mut copied = Value::unknown();
                if DEEP {
                    if host::deep_copy(conv, value, &raw mut copied, DEEP, copy_id) == 0 {
                        list_unref(copy);
                        return ptr::null_mut();
                    }
                } else {
                    value.clone_into(&mut copied);
                }
                copy.append_owned(copied);
            }
        }
        copy
    }

    /// Returns a newly allocated shallow slice of `src` covering normalized inclusive bounds
    /// `[n1..=n2]`. A NULL list (`None`, e.g. `v:_null_list`) is empty: every normalized range
    /// over it is empty and the result is a new empty list, as in nvim.
    fn slice(src: Option<&Self>, n1: i64, n2: i64) -> Option<&'static mut Self> {
        let l = Self::alloc_new((n2 - n1 + 1) as isize)?;
        let Some(src) = src else {
            debug_assert!(n2 < n1, "non-empty slice of a NULL list");
            return Some(l);
        };
        let mut values = src.items.iter_from(n1 as usize);
        while l.items.len() as i64 <= n2 - n1
            && let Some(value) = values.next()
        {
            l.append_clone(value);
        }
        Some(l)
    }
}

impl Blob {
    /// Returns the byte length of this blob.
    #[inline]
    pub const fn len(&self) -> i32 {
        self.array.len
    }

    /// Returns `true` if this blob contains zero bytes.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.array.len == 0
    }

    /// Allocates a new empty Vimscript `Blob` on the editor main thread.
    #[inline]
    pub fn alloc_new() -> &'static mut Self {
        // SAFETY: zeroed host allocation, byte-sized growarray initialized before return.
        unsafe {
            let b = crate::allocation::xcalloc(1, size_of::<Self>()).cast::<Self>();
            garray::reovim_ga_init(ptr::addr_of_mut!((*b).array), 1, 100);
            &mut *b
        }
    }
}

impl Dict {
    /// Returns the number of entries in this dictionary.
    #[inline]
    pub const fn len(&self) -> usize {
        self.table.used
    }

    /// Returns `true` if this dictionary contains zero entries.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.table.used == 0
    }

    /// Gives back the references that keep the dictionary of a scope alive, all but one, which the
    /// caller releases with `tv_dict_unref()`.
    pub(crate) fn leave_scope(&mut self) {
        self.refs = self.refs.wrapping_sub(i32::MAX / 2 - 1);
    }
    /// Allocates a new live Vimscript `Dict` with initial `refs` on the editor main thread.
    #[inline]
    pub fn alloc_new(refs: i32) -> Option<&'static mut Self> {
        // SAFETY: zeroed C-owned allocation, published to GC before caller can create cycles.
        let dict = unsafe {
            let d = crate::allocation::xcalloc(1, size_of::<Self>()).cast::<Self>();
            let head = GC_FIRST_DICT.load(Ordering::Relaxed);
            if !head.is_null() {
                (*head).used_prev = d;
            }
            (*d).used_next = head;
            (*d).used_prev = ptr::null_mut();
            GC_FIRST_DICT.store(d, Ordering::Relaxed);
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*d).table));
            let q = ptr::addr_of_mut!((*d).watchers);
            (*q).next = q;
            (*q).prev = q;
            (*d).lua_ref = crate::value::typval_retired::LUA_NOREF;
            d.as_mut()
        }?;
        if refs != 0 {
            dict.refs = refs;
        }
        Some(dict)
    }

    /// Allocates a new `Dict` with `lock` set before it escapes.
    #[inline]
    pub fn alloc_with_lock(lock: i32) -> Option<&'static mut Self> {
        let dict = Self::alloc_new(0)?;
        dict.lock = lock;
        Some(dict)
    }

    /// Looks up `key` in this dictionary and returns a borrowed `&DictItem` if present.
    #[inline]
    pub fn find_item(&self, key: &[u8]) -> Option<&DictItem> {
        // SAFETY: `self` is a live `Dict` and `key` is a valid byte slice of `key.len()` bytes.
        unsafe {
            let slot = crate::hashtab::reovim_hash_find_len(
                self.table.array,
                self.table.mask,
                key.as_ptr(),
                key.len(),
                host::removed(),
            );
            if (*slot).key.is_null() || (*slot).key == host::removed() {
                None
            } else {
                dict_slot_item(slot).as_ref()
            }
        }
    }

    /// Looks up `key` in this dictionary and returns a borrowed `&Value` if present.
    #[inline]
    pub fn find_value(&self, key: &[u8]) -> Option<&Value> {
        self.find_item(key).map(|item| &item.value)
    }

    /// Inserts an owned `Value` under `key` into this dictionary.
    #[inline]
    pub fn add_owned(&mut self, key: &[u8], value: Value) -> i32 {
        i32::from(self.insert(key, value, true))
    }

    /// Moves `value` under `key`, or releases it when the key is taken. With `share`, the caller
    /// keeps its reference to a list or dictionary and the dictionary takes one of its own.
    #[inline]
    fn insert(&mut self, key: &[u8], value: Value, share: bool) -> bool {
        // SAFETY: ownership of `value` transfers even when duplicate insertion fails.
        unsafe {
            let item = dict_item_alloc(key.as_ptr(), key.len());
            let payload = value.payload();
            (*item).value.set_payload(payload);
            match payload {
                TypedPayload::List(l) if share => {
                    if !l.is_null() {
                        (*l).refs += 1;
                    }
                }
                TypedPayload::Dict(d) if share => {
                    if ptr::eq(d, self) {
                        self.refs += 1;
                    } else if !d.is_null() {
                        (*d).refs += 1;
                    }
                }
                _ => {}
            }
            if dict_add(self, item) == 0 {
                dict_item_free(item);
                return false;
            }
            true
        }
    }

    /// Adds a numeric entry (`key -> n`) to this dictionary.
    #[inline]
    pub fn add_number(&mut self, key: &[u8], number: i64) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::Number(number)))
    }

    /// Adds a float entry (`key -> float`) to this dictionary.
    #[inline]
    pub fn add_float(&mut self, key: &[u8], float: f64) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::Float(float)))
    }

    /// Adds a boolean entry (`key -> small`) to this dictionary.
    #[inline]
    pub fn add_bool(&mut self, key: &[u8], small: i32) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::Bool(small)))
    }

    /// Adds an already-allocated NUL-terminated string pointer (or null) under `key`.
    #[inline]
    pub fn add_allocated_string(&mut self, key: &[u8], string: *mut u8) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::Text(string)))
    }

    /// Adds a list entry (`key -> list`) to this dictionary.
    #[inline]
    pub fn add_list(&mut self, key: &[u8], list: &mut List) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::List(list)))
    }

    /// Adds a dictionary pointer entry (`key -> dict`) to this dictionary.
    #[inline]
    pub fn add_dict_ptr(&mut self, key: &[u8], dict: *mut Dict) -> i32 {
        self.add_owned(key, Value::new(TypedPayload::Dict(dict)))
    }

    #[inline]
    fn copy_mode<const DEEP: bool>(&mut self, conv: *const c_void, copy_id: i32) -> *mut Self {
        let Some(copy) = Self::alloc_new(0) else {
            return ptr::null_mut();
        };
        if copy_id != 0 {
            self.copy_id = copy_id;
            self.copy_dict = copy;
        }
        // SAFETY: copy identity is published before deep recursion; partial-copy and interrupt semantics match C.
        unsafe {
            each_dict(self, |_, di| {
                if reovim_base::editor_globals::got_int() {
                    return false;
                }
                let key = dict_key(di);
                let mut len = garray::string_len(key);
                let new_di = if conv.is_null() || *conv.cast::<i32>() == 0 {
                    dict_item_alloc(key, len)
                } else {
                    let converted = (host::convert())(conv, key, &mut len);
                    if converted.is_null() {
                        dict_item_alloc(key, len)
                    } else {
                        let item = dict_item_alloc(converted, len);
                        crate::allocation::xfree(converted.cast());
                        item
                    }
                };
                if DEEP {
                    if host::deep_copy(
                        conv,
                        ptr::addr_of_mut!((*di).value),
                        ptr::addr_of_mut!((*new_di).value),
                        DEEP,
                        copy_id,
                    ) == 0
                    {
                        crate::allocation::xfree(new_di.cast());
                        return false;
                    }
                } else {
                    (*di).value.clone_into(&mut (*new_di).value);
                }
                if dict_add(copy, new_di) == 0 {
                    dict_item_free(new_di);
                    return false;
                }
                true
            });
            copy.refs += 1;
            if reovim_base::editor_globals::got_int() {
                dict_unref(copy);
                ptr::null_mut()
            } else {
                copy
            }
        }
    }
}

/// Head of list of all dictionaries (retires `eval/gc.c`).
pub static GC_FIRST_DICT: AtomicPtr<Dict> = AtomicPtr::new(ptr::null_mut());

/// Head of list of all lists (retires `eval/gc.c`).
pub static GC_FIRST_LIST: AtomicPtr<List> = AtomicPtr::new(ptr::null_mut());
/// `TV_CSTRING` / `TV_TRANSLATE` name-length sentinels (formerly `ValueHost` fields).
pub const TV_CSTRING: usize = (-2isize) as usize;
pub const TV_TRANSLATE: usize = (-1isize) as usize;
/// Host services operate on C allocations; kernels retain no Rust references across callbacks.
pub mod host {
    pub use super::typval_retired::host_fns::*;
    use super::*;
    #[inline]
    pub unsafe fn deep_copy(
        conv: *const c_void,
        from: *mut Value,
        to: *mut Value,
        deep: bool,
        copy_id: i32,
    ) -> i32 {
        // SAFETY: Caller passes valid conversion/source/dest pointers for `var_item_copy`.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_var_item_copy(
                conv,
                from.cast_const(),
                to,
                deep,
                copy_id,
            )
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_equal as func_equal;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_valid_varname as valid_name;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_set_selfdict as set_selfdict;
    pub(crate) use crate::value::control::reovim_value_dict_wrong_name as wrong_func;
}

// Separate Rust kernels let adjacent operations inline without crossing an ABI boundary.
macro_rules! kernel {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        // Preserve the existing C operation's argument contract.
        #[allow(clippy::too_many_arguments, unused_variables)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret $body
        pub use $name as $export;
    };
}
macro_rules! kernel_abi {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        // Preserve the existing C operation's argument contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Arguments follow the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this exported value kernel.
            unsafe { $name($($arg),*) }
        }
    };
}

#[inline(always)]
pub unsafe fn list_len(l: *const List) -> i32 {
    // SAFETY: nullable live host list.
    unsafe { l.as_ref().map_or(0, List::len) }
}
#[inline]
pub fn duplicate_bytes(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `bytes` is a valid readable byte slice; `reovim_xmemdupz` allocates a NUL-terminated copy.
    unsafe { crate::allocation::reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}
#[inline]
pub unsafe fn duplicate(s: *const u8, n: usize) -> *mut u8 {
    // SAFETY: readable source of n bytes, disjoint new allocation with a terminator.
    unsafe { crate::allocation::reovim_xmemdupz(s.cast(), n).cast() }
}

fn clear_scalar_ref(tv: &mut Value) -> bool {
    match tv.scalar_snapshot() {
        Some(ScalarSnapshot::Unknown) => return true,
        Some(_) => tv.forget_payload(),
        None => return false,
    }
    tv.lock = 0;
    true
}

#[inline(always)]
pub unsafe extern "C" fn clear_scalar(tv: *mut Value) -> bool {
    // SAFETY: Caller passes null or a live exclusively accessible `Value`.
    match unsafe { tv.as_mut() } {
        Some(value) => clear_scalar_ref(value),
        None => true,
    }
}
/// # Safety
/// tv is NULL or a live exclusively accessible C typval_T.
pub use self::clear_scalar as reovim_value_clear_scalar;
#[inline(always)]
pub unsafe fn clear_value(tv: *mut Value) {
    // SAFETY: Caller passes null or a live exclusively accessible `Value`.
    if let Some(value) = unsafe { tv.as_mut() } {
        value.clear();
    }
}
kernel!(list_alloc, reovim_tv_list_alloc, (len: isize) -> *mut List, {
    List::alloc_new(len).map_or(ptr::null_mut(), ptr::from_mut)
});
kernel!(list_static, reovim_tv_list_init_static, (l: *mut List) -> (), {
    // SAFETY: static list storage is exclusively initialized without freeing it.
    if let Some(list) = unsafe { l.as_mut() } {
        list.init_static();
    }
});
kernel!(list_free_contents, reovim_tv_list_free_contents, (l: *mut List) -> (), {
    // SAFETY: `l` is a live list that is given up. Each value leaves it before the value is
    // released, so a release that looks at the list finds only live values.
    unsafe {
        while let Some(mut value) = (*l).items.pop_front() { value.clear(); }
        assert!(!(*l).items.is_watched());
    }
});
kernel!(list_free_list, reovim_tv_list_free_list, (l: *mut List) -> (), {
    // SAFETY: unlink the list before releasing its Lua reference and allocation.
    unsafe {
        if (*l).used_prev.is_null() { GC_FIRST_LIST.store((*l).used_next, Ordering::Relaxed); }
        else { (*(*l).used_prev).used_next = (*l).used_next; }
        if !(*l).used_next.is_null() { (*(*l).used_next).used_prev = (*l).used_prev; }
        (crate::value::typval_retired::reovim_value_clear_lua)(ptr::addr_of_mut!((*l).lua_ref));
        drop(Box::from_raw(l));
    }
});
kernel!(list_free, reovim_tv_list_free, (l: *mut List) -> (), {
    // SAFETY: GC's free-unreferenced-items guard prevents premature recursive freeing.
    unsafe {
        if *host::in_free() { return; }
        list_free_contents(l); list_free_list(l);
    }
});
kernel_abi!(list_unref, reovim_tv_list_unref, (l: *mut List) -> (), {
    // SAFETY: nullable list, C-equivalent refcount transition before freeing.
    unsafe {
        if !l.is_null() {
            (*l).refs -= 1;
            if (*l).refs <= 0 { list_free(l); }
        }
    }
});
kernel_abi!(list_reverse, reovim_tv_list_reverse, (l: *mut List) -> (), {
    // SAFETY: `l` is null or a live list.
    if let Some(list) = unsafe { l.as_mut() } {
        list.items.reverse();
    }
});

kernel!(value_copy, reovim_tv_copy, (from: *const Value, to: *mut Value) -> (), {
    // SAFETY: raw union copying preserves padding/uninitialized inactive bytes and permits self-copy.
    unsafe {
        if ptr::eq(from, to) {
            (*to).lock = 0;
            if !matches!((*to).kind, NUMBER | FLOAT | BOOL | SPECIAL) {
                (*to).dup_non_scalar_payload();
            }
        } else {
            (*from).clone_into(&mut *to);
        }
    }
});
kernel!(list_append_tv, reovim_tv_list_append_tv, (l: *mut List, value: *const Value) -> (), {
    // SAFETY: the copy owns its value before the list gets it.
    unsafe {
        if let (Some(list), Some(val)) = (l.as_mut(), value.as_ref()) {
            list.append_clone(val);
        }
    }
});
kernel!(list_append_owned, reovim_tv_list_append_owned_tv, (l: *mut List, value: Value) -> *mut Value, {
    // SAFETY: ownership moves into `l`, a live `List`.
    unsafe { (*l).append_owned(value) }
});
kernel!(list_append_list, reovim_tv_list_append_list, (l: *mut List, inner: *mut List) -> (), {
    // SAFETY: nullable nested list (possibly aliasing `l`), reference increment follows insertion as in C.
    unsafe {
        if let Some(list) = l.as_mut() {
            list.append_owned(Value::new(TypedPayload::List(inner)));
            if ptr::eq(l, inner) {
                list.refs += 1;
            } else if !inner.is_null() {
                (*inner).refs += 1;
            }
        }
    }
});
kernel!(list_append_dict, reovim_tv_list_append_dict, (l: *mut List, dict: *mut Dict) -> (), {
    // SAFETY: nullable nested dictionary, exactly one additional reference.
    unsafe {
        if let Some(list) = l.as_mut() {
            list.append_owned(Value::new(TypedPayload::Dict(dict)));
        }
        if !dict.is_null() { (*dict).refs += 1; }
    }
});
kernel!(list_append_string, reovim_tv_list_append_string, (l: *mut List, s: *const u8, len: isize) -> (), {
    // SAFETY: explicit lengths may include NUL; -1 uses terminated length; NULL remains NULL.
    unsafe {
        if let Some(list) = l.as_mut() {
            if s.is_null() {
                list.append_allocated_string(ptr::null_mut());
            } else {
                let bytes = if len >= 0 {
                    if len == 0 { &[] } else { core::slice::from_raw_parts(s, len as usize) }
                } else {
                    core::ffi::CStr::from_ptr(s.cast()).to_bytes()
                };
                list.append_bytes(bytes);
            }
        }
    }
});
kernel!(list_append_allocated, reovim_tv_list_append_allocated_string, (l: *mut List, string: *mut u8) -> (), {
    // SAFETY: nullable string ownership transfers without allocation/copying.
    if let Some(list) = unsafe { l.as_mut() } {
        list.append_allocated_string(string);
    }
});
kernel!(list_append_number, reovim_tv_list_append_number, (l: *mut List, number: i64) -> (), {
    // SAFETY: `l` is null or a live `List`.
    if let Some(list) = unsafe { l.as_mut() } {
        list.append_number(number);
    }
});
kernel!(list_alloc_ret, reovim_tv_list_alloc_ret, (tv: *mut Value, len: isize) -> *mut List, {
    // SAFETY: newly allocated list acquires its return-value reference.
    unsafe { (*tv).alloc_list(len).map_or(ptr::null_mut(), |mut h| h.as_ptr()) }
});
kernel!(value_number, reovim_tv_get_number_chk, (tv: *const Value, error: *mut bool) -> i64, {
    // SAFETY: caller passes a valid `Value` and null or writable `error` flag.
    unsafe { (*tv).get_number(error.as_mut()) }
});
/// Pure Safe Rust diagnostic message for converting a non-numeric `Value` kind to Number.
#[inline]
fn number_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        UNKNOWN => Some(c"E685: using an invalid value as a Number"),
        FUNC | PARTIAL => Some(c"E703: Using a Funcref as a Number"),
        LIST => Some(c"E745: Using a List as a Number"),
        DICT => Some(c"E728: Using a Dictionary as a Number"),
        FLOAT => Some(c"E805: Using a Float as a Number"),
        BLOB => Some(c"E974: Using a Blob as a Number"),
        _ => None,
    }
}

/// Pure Safe Rust diagnostic message for converting a non-string `Value` kind to String.
#[inline]
fn string_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        UNKNOWN => Some(c"E908: Using an invalid value as a String"),
        FUNC | PARTIAL => Some(c"E729: Using a Funcref as a String"),
        LIST => Some(c"E730: Using a List as a String"),
        DICT => Some(c"E731: Using a Dictionary as a String"),
        BLOB => Some(c"E976: Using a Blob as a String"),
        _ => None,
    }
}

/// Pure Safe Rust diagnostic message for converting a non-numeric `Value` kind to Float.
#[inline]
pub fn float_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        PARTIAL | FUNC => Some(c"E891: Using a Funcref as a Float"),
        STRING => Some(c"E892: Using a String as a Float"),
        LIST => Some(c"E893: Using a List as a Float"),
        DICT => Some(c"E894: Using a Dictionary as a Float"),
        BOOL => Some(c"E362: Using a boolean value as a Float"),
        SPECIAL => Some(c"E907: Using a special value as a Float"),
        BLOB => Some(c"E975: Using a Blob as a Float"),
        _ => None,
    }
}

kernel!(value_float, reovim_tv_get_float, (tv: *const Value) -> f64, {
    // SAFETY: tag selects one initialized union member; diagnostic strings follow pinned C.
    unsafe {
        match (*tv).payload() {
            TypedPayload::Number(number) => number as f64,
            TypedPayload::Float(float) => float,
            TypedPayload::Unknown => {
                (crate::value::typval_retired::reovim_value_string_error)(host::intern_error(), c"tv_get_float(UNKNOWN)".as_ptr().cast());
                0.0
            }
            _ => {
                if let Some(error) = float_conversion_error((*tv).kind) {
                    (crate::value::typval_retired::reovim_value_message)(error.as_ptr().cast());
                }
                0.0
            }
        }
    }
});
/// Pure Safe Rust decimal `i64` formatter into a NUL-terminated byte slice.
/// Returns the number of non-NUL bytes written (0 if `dst` is empty).
#[inline]
pub fn format_i64_into(dst: &mut [u8], number: i64) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let mut digits = [0u8; 21];
    let mut n = number.unsigned_abs();
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if number < 0 {
        i -= 1;
        digits[i] = b'-';
    }
    let text = &digits[i..];
    let len = text.len().min(dst.len() - 1);
    dst[..len].copy_from_slice(&text[..len]);
    dst[len] = 0;
    len
}

/// Pure Safe Rust name lookup for Vimscript `BOOL` (`v:false`/`v:true`) and `SPECIAL` (`v:null`),
/// returning the NUL-terminated static byte slice.
#[inline]
pub fn bool_or_special_name(kind: i32, val: i32) -> Option<&'static [u8]> {
    match (kind, val) {
        (BOOL, 0) => Some(b"v:false\0"),
        (BOOL, 1) => Some(b"v:true\0"),
        (SPECIAL, 0) => Some(b"v:null\0"),
        _ => None,
    }
}

kernel!(value_string, reovim_tv_get_string_buf_chk, (tv: *const Value, buf: *mut u8) -> *const u8, {
    // SAFETY: output has NUMBUFLEN bytes; tables and tagged values are borrowed from C.
    unsafe {
        match (*tv).payload() {
            TypedPayload::Number(number) => {
                let _ = format_i64_into(core::slice::from_raw_parts_mut(buf, 22), number);
                buf
            }
            TypedPayload::Float(float) => { (crate::value::typval_retired::reovim_value_format_float)(buf, float); buf }
            TypedPayload::Text(text) => { if text.is_null() { host::empty() } else { text } }
            TypedPayload::Bool(small) | TypedPayload::Special(small) => {
                if let Some(name) = bool_or_special_name((*tv).kind, small) {
                    core::slice::from_raw_parts_mut(buf, name.len()).copy_from_slice(name);
                }
                buf
            }
            _ => {
                (crate::value::typval_retired::reovim_value_message)(host::str_error_for((*tv).kind)); ptr::null()
            }
        }
    }
});
kernel!(list_find_nr, reovim_tv_list_find_nr, (l: *mut List, n: i32, error: *mut bool) -> i64, {
    // SAFETY: `l` is null or a live list, and `error` is null or writable.
    let (list, error) = unsafe { (l.as_ref(), error.as_mut()) };
    let Some(value) = list.and_then(|list| list.find(n)) else {
        if let Some(error) = error { *error = true; }
        return -1;
    };
    value.get_number(error)
});
kernel!(list_find_str, reovim_tv_list_find_str, (l: *mut List, n: i32) -> *const u8, {
    // SAFETY: static host string buffer semantics are retained for non-string values.
    unsafe {
        let Some(value) = l.as_ref().and_then(|list| list.find(n)) else {
            (crate::value::typval_retired::reovim_value_number_error)(host::list_index_error(), i64::from(n));
            return ptr::null();
        };
        crate::value::typval_retired::reovim_value_string(value, ptr::null_mut(), false)
    }
});

kernel!(list_copy, reovim_tv_list_copy, (conv: *const c_void, orig: *mut List, deep: bool, copy_id: i32) -> *mut List, {
    // SAFETY: caller supplies null or a live `List`; copy mode is selected once.
    let Some(orig) = (unsafe { orig.as_mut() }) else {
        return ptr::null_mut();
    };
    if deep {
        orig.copy_mode::<true>(conv, copy_id)
    } else {
        orig.copy_mode::<false>(conv, copy_id)
    }
});
/// Puts copies of the values of `source` before the value at `at` of `dest`, or behind the last one.
///
/// # Safety
/// `dest` is a live list; `source` is null or a live list, and may be `dest`.
pub unsafe fn list_extend(dest: *mut List, source: *const List, at: Option<usize>) {
    // SAFETY: the caller gives live lists. All copies are made before `dest` changes, because
    // `source` may be the same list and its values may refer to `dest`.
    unsafe {
        let Some(source) = source.as_ref() else {
            return;
        };
        let copies: Vec<Value> = source.iter().map(Value::duplicate).collect();
        let dest = &mut (*dest).items;
        dest.insert_all(at.unwrap_or(dest.len()), copies);
    }
}
kernel!(list_concat, reovim_tv_list_concat, (l1: *mut List, l2: *mut List, tv: *mut Value) -> i32, {
    // SAFETY: copies acquire references; destination payload is not overwritten on non-empty-copy failure.
    unsafe {
        *tv = Value::new(TypedPayload::List(ptr::null_mut()));
        let l = if l1.is_null() && l2.is_null() { ptr::null_mut() }
        else if l1.is_null() { list_copy(ptr::null(), l2, false, 0) }
        else {
            let l = list_copy(ptr::null(), l1, false, 0);
            if !l.is_null() && !l2.is_null() { list_extend(l, l2, None); }
            l
        };
        if l.is_null() && !(l1.is_null() && l2.is_null()) { return 0; }
        (*tv).set_payload(TypedPayload::List(l)); 1
    }
});
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListSliceOp {
    Index(i64),
    Range(i64, i64),
}

fn normalize_list_slice_bounds(
    len: i64,
    range: bool,
    n1_arg: i64,
    n2_arg: i64,
    exclusive: bool,
) -> Option<ListSliceOp> {
    let mut n1 = if n1_arg < 0 {
        len.wrapping_add(n1_arg)
    } else {
        n1_arg
    };
    if n1 < 0 || n1 >= len {
        if !range {
            return None;
        }
        n1 = len;
    }
    if !range {
        return Some(ListSliceOp::Index(n1));
    }
    let mut n2 = if n2_arg < 0 {
        len.wrapping_add(n2_arg)
    } else if n2_arg >= len {
        len - i64::from(!exclusive)
    } else {
        n2_arg
    };
    if exclusive {
        n2 = n2.wrapping_sub(1);
    }
    if n2 < 0 || n2.wrapping_add(1) < n1 {
        n2 = -1;
    }
    Some(ListSliceOp::Range(n1, n2))
}

kernel!(list_slice_index, reovim_tv_list_slice_or_index, (list: *mut List, range: bool, n1_arg: i64, n2_arg: i64, exclusive: bool, tv: *mut Value, verbose: bool) -> i32, {
    let _ = list;
    // SAFETY: copy or slice before clearing the old container, allowing its final reference to disappear.
    unsafe {
        let len = i64::from(list_len((*tv).list_ptr()));
        match normalize_list_slice_bounds(len, range, n1_arg, n2_arg, exclusive) {
            None => {
                if verbose {
                    (crate::value::typval_retired::reovim_value_number_error)(
                        host::list_index_error(),
                        n1_arg,
                    );
                }
                return 0;
            }
            Some(ListSliceOp::Range(n1, n2)) => {
                let Some(l) = List::slice((*tv).as_list(), n1, n2) else {
                    return 0;
                };
                (*tv).clear();
                l.refs += 1;
                (*tv).set_payload(TypedPayload::List(l));
            }
            Some(ListSliceOp::Index(n1)) => {
                let found = (*tv).as_list().and_then(|l| l.items.get(n1 as usize));
                let value = found.map_or_else(Value::default, Value::duplicate);
                (*tv).clear();
                *tv = value;
            }
        }
        1
    }
});
kernel!(list_assign, reovim_tv_list_assign_range, (dest: *mut List, src: *mut List, idx1: i32, idx2: i32, empty_idx2: bool, op: *const u8, varname: *const u8) -> i32, {
    // SAFETY: both lists are live, and may be one. No reference to a value lives over a step that
    // changes a list: a value is taken out by index, changed on its own and put back by index.
    unsafe {
        let last = if empty_idx2 { None } else { Some(i64::from(idx2)) };
        let Ok(start) = (*dest).range_start(idx1) else { return 0; };
        let (mut at, mut from) = (start, 0);
        while from < list_len(src) as usize && let Some(value) = (*dest).items.get(at) {
            if (crate::value::typval_retired::reovim_value_lock)(value.lock, varname, TV_CSTRING) { return 0; }
            from += 1;
            if last == Some(at as i64) { break; }
            at += 1;
        }
        // A list that is put behind its own start grows with each value; only its old values count.
        let old_len = list_len(src) as usize;
        let src_len = || if last.is_none() { old_len } else { list_len(src) as usize };
        (at, from) = (start, 0);
        while from < src_len() {
            if at == (*dest).items.len() { (*dest).append_number(0); }
            let mut value;
            if !op.is_null() && *op != b'=' {
                // The value stays in its place too: the list that `+=` copies may be `dest`.
                let (Some(&old), Some(&new)) = ((*dest).items.get(at), (*src).items.get(from)) else { return 0; };
                value = old;
                let mut new = new;
                (crate::upcalls_l4_eval::reovim_upcall_l4e_e_eexe_mod_op)(&raw mut value, &raw mut new, op);
            } else {
                value = (*dest).items.get_mut(at).map_or_else(Value::default, std::mem::take);
                value.clear();
                // The value to copy may be the one that was just cleared.
                if let Some(slot) = (*dest).items.get_mut(at) { *slot = value; }
                if let Some(new) = (*src).items.get(from) { new.clone_into(&mut value); }
            }
            if let Some(slot) = (*dest).items.get_mut(at) { *slot = value; }
            from += 1;
            if from == src_len() || last == Some(at as i64) { break; }
            at += 1;
        }
        if from < src_len() {
            (crate::value::typval_retired::reovim_value_message)(c"E710: List value has more items than target".as_ptr().cast()); return 0;
        }
        if match last { None => at + 1 < (*dest).items.len(), Some(last) => at as i64 != last } {
            (crate::value::typval_retired::reovim_value_message)(c"E711: List value has not enough items".as_ptr().cast()); return 0;
        }
        1
    }
});

/// How often one `flatten()` puts a list into itself before it gives up: a list that holds itself
/// twice would grow without an end.
const FLATTEN_SELF_LIMIT: usize = 1000;

/// Puts the values of each list inside `l` in the place of that list, `maxdepth` levels deep.
/// After CTRL-C the rest stays as it is.
///
/// # Safety
/// `l` is a live list that is not locked.
pub unsafe fn list_flatten(l: *mut List, maxdepth: i64) {
    if maxdepth == 0 {
        return;
    }
    let mut stopped = false;
    let mut own_copies = 0;
    // The lists that gave their values. They are released when `l` has its values back.
    let mut spent = Vec::new();
    // The values still to look at inside the value under way, the innermost list last.
    let mut levels: Vec<(std::collections::VecDeque<Value>, i64)> = Vec::new();
    // SAFETY: `l` is live, and a list found inside it is null or live: the value that refers to it
    // is released after the walk. The values of `l` itself are read through `new` and `rest`.
    unsafe {
        (*l).items.replace_each(|value, new, rest| {
            let mut kept = true;
            let mut current = Some((value, maxdepth));
            while let Some((value, depth)) = current {
                if depth != 0 && !stopped {
                    (crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck)();
                    stopped = reovim_base::editor_globals::got_int();
                }
                if let TypedPayload::List(inner) = value.payload()
                    && depth != 0
                    && !stopped
                {
                    let copies = if ptr::eq(inner, l) {
                        own_copies += 1;
                        stopped = own_copies == FLATTEN_SELF_LIMIT;
                        let inside = levels.iter().rev().flat_map(|(values, _)| values);
                        new.iter()
                            .chain(inside)
                            .chain(rest)
                            .map(Value::duplicate)
                            .collect()
                    } else {
                        let inner = inner.as_ref().map(List::iter).unwrap_or_default();
                        inner.map(Value::duplicate).collect()
                    };
                    kept = false;
                    spent.push(value);
                    levels.push((copies, (depth - 1).max(0)));
                } else {
                    new.push_back(value);
                }
                current = loop {
                    let Some((values, depth)) = levels.last_mut() else {
                        break None;
                    };
                    if let Some(value) = values.pop_front() {
                        break Some((value, *depth));
                    }
                    levels.pop();
                };
            }
            kept
        });
    }
    for mut value in spent {
        value.clear();
    }
    if own_copies == FLATTEN_SELF_LIMIT {
        crate::message::emsg_cstr(c"E698: Variable nested too deep for making a copy");
    }
}

#[inline]
pub fn dict_key(di: *const DictItem) -> *const u8 {
    di.cast::<u8>().wrapping_add(offset_of!(DictItem, key))
}
#[inline]
pub unsafe fn dict_slot_item(slot: *const HashItem) -> *mut DictItem {
    // SAFETY: live slot keys are embedded in separately allocated dictionary items.
    unsafe { (*slot).key.sub(offset_of!(DictItem, key)).cast_mut().cast() }
}
#[inline]
pub unsafe fn each_dict(d: *const Dict, mut f: impl FnMut(*mut HashItem, *mut DictItem) -> bool) {
    // SAFETY: mirrors HASHTAB_ITER's initial live count and raw slot progression.
    unsafe {
        if d.is_null() {
            return;
        }
        let mut todo = (*d).table.used;
        let array = (*d).table.array;
        let cap = (*d).table.mask + 1;
        let mut idx = 0usize;
        while todo > 0 && idx < cap {
            let slot = ptr::from_mut(&mut core::slice::from_raw_parts_mut(array, cap)[idx]);
            if !(*slot).key.is_null() && (*slot).key != host::removed() {
                todo -= 1;
                if !f(slot, dict_slot_item(slot)) {
                    break;
                }
            }
            idx += 1;
        }
    }
}
kernel!(dict_item_alloc, reovim_tv_dict_item_alloc_len, (key: *const u8, len: usize) -> *mut DictItem, {
    // SAFETY: allocate at least sizeof(C dictitem_T), including short flexible-array keys.
    unsafe {
        let size = size_of::<DictItem>().max(offset_of!(DictItem, key) + len + 1);
        let di = crate::allocation::xmalloc(size).cast::<DictItem>();
        let dst = ptr::addr_of_mut!((*di).key).cast::<u8>();
        let key_buf = core::slice::from_raw_parts_mut(dst, len + 1);
        if len > 0 {
            key_buf[..len].copy_from_slice(core::slice::from_raw_parts(key, len));
        }
        key_buf[len] = 0;
        (*di).flags = 16; (*di).value = Value::unknown();
        di
    }
});
kernel!(dict_item_free, reovim_tv_dict_item_free, (di: *mut DictItem) -> (), {
    // SAFETY: value always clears; only DI_FLAGS_ALLOC storage is released.
    unsafe { (*di).value.clear(); if (*di).flags & 16 != 0 { crate::allocation::xfree(di.cast()); } }
});
kernel!(dict_item_copy, reovim_tv_dict_item_copy, (di: *const DictItem) -> *mut DictItem, {
    // SAFETY: original key is terminated; copied value acquires references independently.
    unsafe {
        let key = dict_key(di); let copy = dict_item_alloc(key, garray::string_len(key));
        (*di).value.clone_into(&mut (*copy).value); copy
    }
});
kernel!(dict_alloc, reovim_tv_dict_alloc, () -> *mut Dict, {
    Dict::alloc_new(0).map_or(ptr::null_mut(), ptr::from_mut)
});
kernel!(dict_free_dict, reovim_tv_dict_free_dict, (d: *mut Dict) -> (), {
    // SAFETY: unlink GC links before invoking Lua cleanup and releasing allocation.
    unsafe {
        if (*d).used_prev.is_null() { GC_FIRST_DICT.store((*d).used_next, Ordering::Relaxed); }
        else { (*(*d).used_prev).used_next = (*d).used_next; }
        if !(*d).used_next.is_null() { (*(*d).used_next).used_prev = (*d).used_prev; }
        (crate::value::typval_retired::reovim_value_clear_lua)(ptr::addr_of_mut!((*d).lua_ref)); crate::allocation::xfree(d.cast());
    }
});
kernel!(dict_free_contents, reovim_tv_dict_free_contents, (d: *mut Dict) -> (), {
    // SAFETY: hash lock prevents resizing; unlink items/watchers before recursive cleanup.
    unsafe {
        let table = ptr::addr_of_mut!((*d).table);
        crate::hashtab::reovim_hash_lock(table); assert!((*table).locked > 0);
        each_dict(d, |slot, di| {
            crate::foundations::hashtab_retired::entry_hash_remove(table, slot); dict_item_free(di); true
        });
        let q = ptr::addr_of_mut!((*d).watchers);
        loop {
            let w = (*q).next; if w == q { break; }
            let next = (*w).next; let prev = (*w).prev;
            (*next).prev = prev; (*prev).next = next;
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_free(w.cast::<u8>().sub(host::watcher_offset()).cast());
        }
        (crate::foundations::hashtab_retired::entry_hash_clear)(table); (*table).locked -= 1;
        crate::hashtab::reovim_hash_init(table);
    }
});
kernel!(dict_free, reovim_tv_dict_free, (d: *mut Dict) -> (), {
    // SAFETY: preserves GC's free-unreferenced-items guard.
    unsafe { if *host::in_free() { return; } dict_free_contents(d); dict_free_dict(d); }
});
kernel_abi!(dict_unref, reovim_tv_dict_unref, (d: *mut Dict) -> (), {
    // SAFETY: nullable dictionary; decrement occurs before the free guard is evaluated.
    unsafe { if !d.is_null() { (*d).refs -= 1; if (*d).refs <= 0 { dict_free(d); } } }
});
kernel!(dict_find, reovim_tv_dict_find, (d: *const Dict, key: *const u8, len: isize) -> *mut DictItem, {
    // SAFETY: hash lookup shares the existing Rust kernel; no C bridge per nested lookup.
    unsafe {
        let Some(dict) = d.as_ref() else {
            return ptr::null_mut();
        };
        if len >= 0 {
            let key_bytes = if len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(key, len as usize)
            };
            return dict
                .find_item(key_bytes)
                .map_or(ptr::null_mut(), |di| ptr::from_ref(di).cast_mut());
        }
        let slot = crate::hashtab::reovim_hash_find(dict.table.array, dict.table.mask, key, host::removed());
        if (*slot).key.is_null() || (*slot).key == host::removed() { ptr::null_mut() }
        else { dict_slot_item(slot) }
    }
});
kernel!(dict_item_remove, reovim_tv_dict_item_remove, (d: *mut Dict, item: *mut DictItem) -> (), {
    // SAFETY: slot removal does not free item; value/storage cleanup occurs exactly once afterward.
    unsafe {
        let key = dict_key(item); let table = ptr::addr_of_mut!((*d).table);
        let hi = crate::hashtab::reovim_hash_find((*table).array, (*table).mask, key, host::removed());
        if (*hi).key.is_null() || (*hi).key == host::removed() {
            (crate::value::typval_retired::reovim_value_string_error)(host::intern_error(), c"tv_dict_item_remove()".as_ptr().cast());
        } else { crate::foundations::hashtab_retired::entry_hash_remove(table, hi); }
        dict_item_free(item);
    }
});
kernel!(dict_get_tv, reovim_tv_dict_get_tv, (d: *mut Dict, key: *const u8, tv: *mut Value) -> i32, {
    // SAFETY: no destination writes on a missing key; found value gains copied ownership.
    unsafe {
        let di = dict_find(d, key, -1); if di.is_null() { return 0; }
        (*di).value.clone_into(&mut *tv); 1
    }
});
pub unsafe fn dict_find_known(
    d: *const Dict,
    key: *const u8,
    len: usize,
    hash: usize,
) -> *mut DictItem {
    // SAFETY: Caller passes null or a valid `Dict` and `key` readable for `len` bytes.
    unsafe {
        if d.is_null() {
            return ptr::null_mut();
        }
        let slot = crate::hashtab::reovim_hash_lookup(
            (*d).table.array,
            (*d).table.mask,
            key,
            len,
            hash,
            host::removed(),
        );
        if (*slot).key.is_null() || (*slot).key == host::removed() {
            ptr::null_mut()
        } else {
            dict_slot_item(slot)
        }
    }
}
// Fixed tag-stack keys reuse canonical conversion and ownership services.
pub unsafe fn dict_number_known(d: *const Dict, key: *const u8, len: usize, hash: usize) -> i64 {
    // SAFETY: Caller passes null or a valid `Dict` and `key` readable for `len` bytes.
    unsafe {
        let di = dict_find_known(d, key, len, hash);
        if di.is_null() {
            return 0;
        }
        let mut error = false;
        (*di).value.get_number(Some(&mut error))
    }
}
pub unsafe fn dict_owned_string_known(
    d: *const Dict,
    key: *const u8,
    len: usize,
    hash: usize,
    buf: *mut u8,
) -> *mut u8 {
    // SAFETY: Caller passes null or a valid `Dict`, readable `key`, and scratch `buf`.
    unsafe {
        let di = dict_find_known(d, key, len, hash);
        if di.is_null() {
            return ptr::null_mut();
        }
        let s = value_string(ptr::addr_of!((*di).value), buf);
        let s = if s.is_null() { host::empty() } else { s };
        duplicate(s, garray::string_len(s))
    }
}
kernel!(dict_get_number, reovim_tv_dict_get_number_def, (d: *const Dict, key: *const u8, default: i32) -> i64, {
    // SAFETY: tv_get_number uses an initialized error output, affecting type-error return value.
    unsafe {
        let di = dict_find(d, key, -1); if di.is_null() { return i64::from(default); }
        let mut error = false; (*di).value.get_number(Some(&mut error))
    }
});
kernel!(dict_get_bool, reovim_tv_dict_get_bool, (d: *const Dict, key: *const u8, default: i32) -> i64, {
    // SAFETY: tv_get_bool differs from tv_get_number on invalid types (NULL error output).
    unsafe {
        let di = dict_find(d, key, -1); if di.is_null() { return i64::from(default); }
        (*di).value.get_number(None)
    }
});
kernel!(dict_get_string_buf, reovim_tv_dict_get_string_buf, (d: *const Dict, key: *const u8, buf: *mut u8) -> *const u8, {
    // SAFETY: typed conversion runs in Rust; uncheckable types become borrowed empty strings.
    unsafe {
        let di = dict_find(d, key, -1); if di.is_null() { return ptr::null(); }
        let s = value_string(ptr::addr_of!((*di).value), buf);
        if s.is_null() { host::empty() } else { s }
    }
});
kernel!(dict_get_string_checked, reovim_tv_dict_get_string_buf_chk, (d: *const Dict, key: *const u8, len: isize, buf: *mut u8, default: *const u8) -> *const u8, {
    // SAFETY: checked conversion preserves NULL on type error and supplied default on missing key.
    unsafe {
        let di = dict_find(d, key, len); if di.is_null() { return default; }
        value_string(ptr::addr_of!((*di).value), buf)
    }
});
kernel!(dict_get_string, reovim_tv_dict_get_string, (d: *const Dict, key: *const u8, save: bool, buf: *mut u8) -> *mut u8, {
    // SAFETY: wrapper supplies C's persistent number buffer; optional duplication is C-owned.
    unsafe {
        let s = dict_get_string_buf(d, key, buf);
        if save && !s.is_null() { duplicate(s, garray::string_len(s)) } else { s.cast_mut() }
    }
});
kernel!(dict_add, reovim_tv_dict_add, (d: *mut Dict, item: *mut DictItem) -> i32, {
    // SAFETY: scope/function-name validation remains a host service before hash mutation.
    unsafe {
        if host::wrong_func(d, ptr::addr_of_mut!((*item).value), dict_key(item)) != 0 { return 0; }
        (crate::value::typval_retired::reovim_value_hash_add)(ptr::addr_of_mut!((*d).table), dict_key(item))
    }
});
kernel!(dict_add_list, reovim_tv_dict_add_list, (d: *mut Dict, key: *const u8, len: usize, list: *mut List) -> i32, {
    // SAFETY: nullable list gains one reference after allocation, balanced on failed insertion.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dict.add_owned(key_bytes, Value::new(TypedPayload::List(list)))
    }
});
kernel!(dict_add_dict, reovim_tv_dict_add_dict, (d: *mut Dict, key: *const u8, len: usize, dict: *mut Dict) -> i32, {
    // SAFETY: dictionary argument is non-NULL; failure cleanup balances the added reference.
    unsafe {
        let Some(dst) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dst.add_dict_ptr(key_bytes, dict)
    }
});
kernel!(dict_add_tv, reovim_tv_dict_add_tv, (d: *mut Dict, key: *const u8, len: usize, tv: *const Value) -> i32, {
    // SAFETY: copied value ownership belongs to item, including on duplicate-key failure.
    unsafe {
        let item = dict_item_alloc(key, len); (*tv).clone_into(&mut (*item).value);
        if dict_add(d, item) == 0 { dict_item_free(item); return 0; } 1
    }
});
kernel!(dict_add_nr, reovim_tv_dict_add_nr, (d: *mut Dict, key: *const u8, len: usize, number: i64) -> i32, {
    // SAFETY: tagged numeric value has no additional allocation/refcount.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dict.add_number(key_bytes, number)
    }
});
kernel!(dict_add_float, reovim_tv_dict_add_float, (d: *mut Dict, key: *const u8, len: usize, float: f64) -> i32, {
    // SAFETY: tagged float value has no additional allocation/refcount.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dict.add_float(key_bytes, float)
    }
});
kernel!(dict_add_bool, reovim_tv_dict_add_bool, (d: *mut Dict, key: *const u8, len: usize, small: i32) -> i32, {
    // SAFETY: bool enum initializes only its active four-byte payload, as C does.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dict.add_bool(key_bytes, small)
    }
});
kernel!(dict_add_string, reovim_tv_dict_add_allocated_str, (d: *mut Dict, key: *const u8, len: usize, string: *mut u8) -> i32, {
    // SAFETY: string ownership always transfers, including when duplicate insertion fails.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(key, len) };
        dict.add_allocated_string(key_bytes, string)
    }
});
kernel!(dict_add_str_len, reovim_tv_dict_add_str_len, (d: *mut Dict, key: *const u8, key_len: usize, s: *const u8, len: i32) -> i32, {
    // SAFETY: xstrndup clamps to the first NUL; NULL value remains NULL.
    unsafe {
        let Some(dict) = d.as_mut() else { return 0; };
        let key_bytes = if key_len == 0 { &[] } else { core::slice::from_raw_parts(key, key_len) };
        let string = if s.is_null() { ptr::null_mut() } else {
            let n = if len < 0 {
                garray::string_len(s)
            } else {
                let bytes = if len == 0 { &[] } else { core::slice::from_raw_parts(s, len as usize) };
                bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
            };
            duplicate(s, n)
        };
        dict.add_allocated_string(key_bytes, string)
    }
});
kernel!(dict_add_func, reovim_tv_dict_add_func, (d: *mut Dict, key: *const u8, key_len: usize, name: *const u8, name_len: usize) -> i32, {
    // SAFETY: host marshals ufunc's name span; function reference is added only after successful insertion.
    unsafe {
        let string = duplicate(name, name_len);
        let item = dict_item_alloc(key, key_len); (*item).value.set_payload(TypedPayload::Func(string));
        if dict_add(d, item) == 0 { dict_item_free(item); return 0; }
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(core::ffi::CStr::from_ptr(string.cast())); 1
    }
});
kernel!(dict_clear, reovim_tv_dict_clear, (d: *mut Dict) -> (), {
    // SAFETY: lock blocks rehash; preserve C's clear-before-hash-remove ordering.
    unsafe {
        let table = ptr::addr_of_mut!((*d).table); crate::hashtab::reovim_hash_lock(table); assert!((*table).locked > 0);
        each_dict(d, |slot, di| { dict_item_free(di); crate::foundations::hashtab_retired::entry_hash_remove(table, slot); true });
        (crate::foundations::hashtab_retired::entry_hash_unlock)(table);
    }
});
kernel!(dict_readonly, reovim_tv_dict_set_keys_readonly, (d: *mut Dict) -> (), {
    // SAFETY: changing item flags cannot resize the table.
    unsafe { each_dict(d, |_, di| { (*di).flags |= 5; true }); }
});
kernel!(dict_alloc_lock, reovim_tv_dict_alloc_lock, (lock: i32) -> *mut Dict, {
    Dict::alloc_with_lock(lock).map_or(ptr::null_mut(), ptr::from_mut)
});
kernel!(dict_alloc_ret, reovim_tv_dict_alloc_ret, (tv: *mut Value) -> (), {
    // SAFETY: preserve existing tv lock; caller supplies a live writable `Value`.
    if let Some(value) = unsafe { tv.as_mut() } {
        let _ = value.alloc_dict();
    }
});

#[inline(always)]
pub unsafe fn blob_len(b: *const Blob) -> i32 {
    // SAFETY: nullable live blob, matching the host accessor.
    unsafe { b.as_ref().map_or(0, Blob::len) }
}
kernel!(blob_alloc, reovim_tv_blob_alloc, () -> *mut Blob, {
    Blob::alloc_new()
});
kernel!(blob_free, reovim_tv_blob_free, (b: *mut Blob) -> (), {
    // SAFETY: owned byte buffer is released before the blob object.
    unsafe { garray::clear(ptr::addr_of_mut!((*b).array)); crate::allocation::xfree(b.cast()); }
});
kernel_abi!(blob_unref, reovim_tv_blob_unref, (b: *mut Blob) -> (), {
    // SAFETY: nullable blob; unlike list/dict this does not use the GC free guard.
    unsafe { if !b.is_null() { (*b).refs -= 1; if (*b).refs <= 0 { blob_free(b); } } }
});
kernel_abi!(blob_equal, reovim_tv_blob_equal, (b1: *const Blob, b2: *const Blob) -> bool, {// SAFETY: empty/null equality is checked before either data pointer is dereferenced.
    unsafe {
        let len1 = blob_len(b1); let len2 = blob_len(b2);
        if (len1 == 0 && len2 == 0) || b1 == b2 { return true; }
        if len1 != len2 { return false; }
        let a = core::slice::from_raw_parts((*b1).array.data, len1 as usize);
        let b = core::slice::from_raw_parts((*b2).array.data, len2 as usize);
        a == b
    }
});
kernel!(blob_alloc_ret, reovim_tv_blob_alloc_ret, (tv: *mut Value) -> *mut Blob, {
    // SAFETY: fresh allocation acquires its return-value reference.
    unsafe { (*tv).alloc_blob() }
});
kernel!(blob_copy, reovim_tv_blob_copy, (from: *const Blob, tv: *mut Value) -> (), {
    // SAFETY: destination is a fresh return value, with exact C buffer capacity metadata.
    unsafe {
        (*tv).lock = 0;
        if from.is_null() { (*tv).set_blob(None); }
        else {
            let b = (*tv).alloc_blob(); let len = (*from).array.len;
            if len > 0 {
                let count = len as usize;
                let dst = crate::allocation::xmalloc(count).cast::<u8>();
                b.array.data = dst;
                let src = core::slice::from_raw_parts((*from).array.data, count);
                core::slice::from_raw_parts_mut(dst, count).copy_from_slice(src);
            }
            b.array.len = len; b.array.maxlen = len;
        }
    }
});
/// Pure Safe Rust normalization of a Vimscript blob slice `[n1..=n2]` (or `[n1..n2)` when
/// `exclusive` is true). Returns `Some((start, count))` for non-empty slices, or `None` when empty.
#[inline]
pub fn resolve_blob_slice_range(
    len: i32,
    n1_arg: i64,
    n2_arg: i64,
    exclusive: bool,
) -> Option<(usize, usize)> {
    let len = i64::from(len);
    let mut n1 = n1_arg;
    let mut n2 = n2_arg;
    if n1 < 0 {
        n1 = len.wrapping_add(n1);
        if n1 < 0 {
            n1 = 0;
        }
    }
    if n2 < 0 {
        n2 = len.wrapping_add(n2);
    } else if n2 >= len {
        n2 = len - i64::from(!exclusive);
    }
    if exclusive {
        n2 = n2.wrapping_sub(1);
    }
    if n1 >= len || n2 < 0 || n1 > n2 {
        None
    } else {
        Some((n1 as usize, (n2 - n1 + 1) as usize))
    }
}

/// Pure Safe Rust normalization of a Vimscript blob index.
/// Returns `Ok(index)` when in bounds, or `Err(normalized_index)` for error reporting.
#[inline]
pub fn resolve_blob_index(len: i32, idx_arg: i64) -> Result<usize, i64> {
    let mut idx = idx_arg;
    if idx < 0 {
        idx = i64::from(len).wrapping_add(idx);
    }
    if idx >= 0 && idx < i64::from(len) {
        Ok(idx as usize)
    } else {
        Err(idx)
    }
}

/// Pure Safe Rust bounds check for `tv_blob_check_index` (`0 <= idx <= len`).
#[inline]
pub fn validate_blob_index(len: i32, idx: i64) -> bool {
    idx >= 0 && idx <= i64::from(len)
}

/// Pure Safe Rust upper-range check for `tv_blob_check_range` (`0 <= n2 < len && n2 >= n1`).
#[inline]
pub fn validate_blob_range(len: i32, n1: i64, n2: i64) -> bool {
    n2 >= 0 && n2 < i64::from(len) && n2 >= n1
}

/// Normalizes the inclusive end of `remove(blob, idx, end)` once `idx` (already
/// resolved) is in range: `Err(bad_end)` when it is out of range or before `idx`.
#[inline]
pub fn resolve_blob_remove_end(len: i32, idx: usize, end_arg: i64) -> Result<usize, i64> {
    let end = if end_arg < 0 {
        i64::from(len).wrapping_add(end_arg)
    } else {
        end_arg
    };
    if end >= i64::from(len) || (idx as i64) > end {
        Err(end)
    } else {
        Ok(end as usize)
    }
}

#[inline]
fn report_blob_index_error(idx: i64) {
    // SAFETY: diagnostics borrow the original translated host error string.
    unsafe {
        (crate::value::typval_retired::reovim_value_number_error)(host::blob_index_error(), idx);
    }
}

kernel!(blob_index, reovim_tv_blob_index, (blob: *const Blob, len: i32, idx_arg: i64, tv: *mut Value) -> i32, {
    let _ = blob;
    // SAFETY: normalized index is checked before reading the old blob and clearing its reference.
    unsafe {
        match resolve_blob_index(len, idx_arg) {
            Ok(idx) => {
                let src = core::slice::from_raw_parts((*(*tv).blob_ptr()).array.data, len as usize);
                let value = src[idx];
                (*tv).clear();
                (*tv).set_number(i64::from(value));
                1
            }
            Err(idx) => {
                report_blob_index_error(idx);
                0
            }
        }
    }
});
kernel!(blob_slice_index, reovim_tv_blob_slice_or_index, (blob: *const Blob, range: bool, n1: i64, n2: i64, exclusive: bool, tv: *mut Value) -> i32, {
    // SAFETY: length comes from rettv as in C; the explicit blob argument is passed through unchanged.
    unsafe {
        let len = blob_len((*tv).blob_ptr());
        if range {
            (*tv).slice_blob(len, n1, n2, exclusive)
        } else {
            blob_index(blob, len, n1, tv)
        }
    }
});
kernel!(blob_check_index, reovim_tv_blob_check_index, (len: i32, n1: i64, quiet: bool) -> i32, {
    if !validate_blob_index(len, n1) {
        if !quiet {
            report_blob_index_error(n1);
        }
        0
    } else {
        1
    }
});
kernel!(blob_check_range, reovim_tv_blob_check_range, (len: i32, n1: i64, n2: i64, quiet: bool) -> i32, {
    if !validate_blob_range(len, n1, n2) {
        if !quiet {
            report_blob_index_error(n2);
        }
        0
    } else {
        1
    }
});
kernel!(blob_set_range, reovim_tv_blob_set_range, (dest: *mut Blob, n1: i64, n2: i64, src: *const Value) -> i32, {
    // SAFETY: valid destination range; self-assignment covers the entire Blob and leaves every byte unchanged.
    unsafe {
        let source = (*src).blob_ptr();
        if n2.wrapping_sub(n1).wrapping_add(1) != i64::from(blob_len(source)) {
            (crate::value::typval_retired::reovim_value_message)(c"E972: Blob value does not have the right number of bytes".as_ptr().cast()); return 0;
        }
        let count = blob_len(source) as usize;
        if count != 0 && !ptr::eq(dest, source) {
            let start = n1 as usize;
            let dest_len = blob_len(dest) as usize;
            let dst = core::slice::from_raw_parts_mut((*dest).array.data, dest_len);
            let src_bytes = core::slice::from_raw_parts((*source).array.data, count);
            dst[start..start + count].copy_from_slice(src_bytes);
        }
        1
    }
});
kernel!(blob_set_append, reovim_tv_blob_set_append, (b: *mut Blob, idx: i32, byte: u8) -> (), {
    // SAFETY: caller supplies nonnegative index; exactly-at-end reserves one new byte.
    unsafe {
        let gap = ptr::addr_of_mut!((*b).array);
        if idx >= 0 && idx <= (*gap).len {
            if idx == (*gap).len { garray::grow(gap, 1); (*gap).len += 1; }
            let bytes = core::slice::from_raw_parts_mut((*gap).data, (*gap).len as usize);
            bytes[idx as usize] = byte;
        }
    }
});
kernel!(blob_remove, reovim_tv_blob_remove, (args: *mut Value, tv: *mut Value, arg_error: *const u8) -> (), {
    // SAFETY: argument validation precedes byte access; copied removed range owns an independent buffer.
    unsafe {
        let eval_args = EvalArgs::from_raw(args);
        let Some(first) = eval_args.get(0) else { return; };
        let b = first.0.blob_ptr();
        if !b.is_null() && (crate::value::typval_retired::reovim_value_lock)((*b).lock, arg_error, TV_TRANSLATE) { return; }
        let Some(idx_arg) = eval_args.get(1).and_then(ValueRef::number_checked) else { return; };
        let len = blob_len(b);
        let idx = match resolve_blob_index(len, idx_arg) {
            Ok(idx) => idx,
            Err(bad) => {
                report_blob_index_error(bad);
                return;
            }
        };
        // Like C, the end index is evaluated only once the start index is in range.
        let end_opt = match eval_args.get(2) {
            None => None,
            Some(end_val) => {
                let Some(end_arg) = end_val.number_checked() else { return; };
                match resolve_blob_remove_end(len, idx, end_arg) {
                    Ok(end) => Some(end),
                    Err(bad) => {
                        report_blob_index_error(bad);
                        return;
                    }
                }
            }
        };
        let bytes = core::slice::from_raw_parts_mut((*b).array.data, len as usize);
        match end_opt {
            None => {
                (*tv).set_number(i64::from(bytes[idx]));
                bytes.copy_within((idx + 1).., idx);
                (*b).array.len -= 1;
            }
            Some(end) => {
                let count = (end - idx + 1) as i32;
                let copy = Blob::alloc_new();
                garray::grow(ptr::addr_of_mut!(copy.array), count);
                copy.array.len = count;
                core::slice::from_raw_parts_mut(copy.array.data, count as usize)
                    .copy_from_slice(&bytes[idx..=end]);
                (*tv).set_blob(Some(copy));
                if end + 1 < bytes.len() {
                    bytes.copy_within((end + 1).., idx);
                }
                (*b).array.len -= count;
            }
        }
    }
});
kernel!(blob_to_list, reovim_f_blob2list, (args: *mut Value, tv: *mut Value) -> (), {
    // SAFETY: allocates the return list before validation, matching C's error-result behavior.
    unsafe {
        let Some(mut list) = (*tv).alloc_list(-3) else { return; };
        if !arg_check::ArgType::Blob.check(&*args, 0) { return; }
        let b = (*args).blob_ptr();
        let len = blob_len(b) as usize;
        if len > 0 {
            let bytes = core::slice::from_raw_parts((*b).array.data, len);
            for &byte in bytes {
                list.append_number(i64::from(byte));
            }
        }
    }
});
kernel!(list_to_blob, reovim_f_list2blob, (args: *mut Value, tv: *mut Value) -> (), {
    // SAFETY: each input value is checked before appending; failures clear the allocated byte buffer.
    unsafe {
        let b = (*tv).alloc_blob();
        if !arg_check::ArgType::List.check(&*args, 0) { return; }
        let Some(l) = (*args).as_list() else { return; };
        for value in l.iter() {
            let mut error = false; let n = value.get_number(Some(&mut error));
            if error || !(0..=255).contains(&n) {
                if !error { (host::invalid_blob())(n as i32); }
                garray::clear(ptr::addr_of_mut!(b.array)); return;
            }
            garray::reovim_ga_append(ptr::addr_of_mut!(b.array), n as u8);
        }
    }
});

/// A function name held by a [`Callback`]. Copies share the name and its one reference on a numbered
/// function; `release` of the last copy gives both back. Dropping a copy releases nothing.
/// The pointer is one count of an `Rc<CString>`, kept raw because a callback is a field of structs
/// that the `extern "C-unwind"` upcalls name.
#[repr(transparent)]
#[derive(Debug)]
pub struct FuncName(*const c_void);

impl FuncName {
    /// Holds `name` without taking a reference on the function.
    pub fn new(name: &core::ffi::CStr) -> Self {
        Self(std::rc::Rc::into_raw(std::rc::Rc::new(name.to_owned())).cast())
    }

    pub fn as_cstr(&self) -> &core::ffi::CStr {
        // SAFETY: `self` holds one count of the `Rc<CString>`, so the name is live.
        unsafe { &*self.0.cast::<std::ffi::CString>() }
    }

    /// Takes the reference on the function that `release` gives back.
    pub fn referenced(self) -> Self {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(self.as_cstr());
        self
    }

    /// The `Rc` whose count `self` holds; giving that count back is up to `release`.
    fn shared(&self) -> core::mem::ManuallyDrop<std::rc::Rc<std::ffi::CString>> {
        // SAFETY: the pointer is from `Rc::into_raw` and `self` holds one count.
        core::mem::ManuallyDrop::new(unsafe { std::rc::Rc::from_raw(self.0.cast()) })
    }

    pub fn retained(&self) -> Self {
        Self(std::rc::Rc::into_raw(std::rc::Rc::clone(&self.shared())).cast())
    }

    pub fn release(self) {
        let name = core::mem::ManuallyDrop::into_inner(self.shared());
        if let Some(name) = std::rc::Rc::into_inner(name) {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(&name);
        }
    }
}

/// One counted reference to a live partial.
#[repr(transparent)]
#[derive(Debug)]
pub struct PartialRef(ptr::NonNull<expr_types::Partial>);

impl PartialRef {
    /// Takes a new reference to `partial`; `None` for a null pointer.
    ///
    /// # Safety
    /// A non-null `partial` is live.
    pub unsafe fn retain(partial: *mut expr_types::Partial) -> Option<Self> {
        // The count this borrowed handle does not hold is taken by `retained`.
        ptr::NonNull::new(partial).map(|partial| Self(partial).retained())
    }

    fn partial(&self) -> &expr_types::Partial {
        // SAFETY: the partial is live while `self` is (`retain`).
        unsafe { self.0.as_ref() }
    }

    pub fn retained(&self) -> Self {
        let refs = &self.partial().refs;
        refs.update(|refs| refs + 1);
        Self(self.0)
    }

    pub fn as_ptr(&self) -> *mut expr_types::Partial {
        self.0.as_ptr()
    }

    /// The name of the function, when the partial is not a lambda.
    pub fn function_name(&self) -> Option<&core::ffi::CStr> {
        let name = self.partial().name;
        // SAFETY: a partial's name is null or NUL-terminated and lives as long as the partial.
        (!name.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(name.cast()) })
    }
}

/// What an option, timer, autocommand, channel or watcher calls, with the reference it holds.
/// The numbers are Neovim's `CallbackType`: zeroed memory is `None`. Dropping one does not give
/// the reference back; the owner releases it (`callback_release`).
#[repr(C, i32)]
#[derive(Debug, Default)]
pub enum Callback {
    #[default]
    None = 0,
    Func(FuncName) = 1,
    Partial(PartialRef) = 2,
    Lua(i32) = crate::script::CALLBACK_LUA,
    Native(i32) = crate::script::CALLBACK_NATIVE,
}

// Buffers keep callbacks at fixed offsets.
const _: () = assert!(size_of::<Callback>() == 16 && align_of::<Callback>() == 8);

impl Callback {
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn from_script(engine: crate::script::ScriptEngine, id: i32) -> Self {
        match engine {
            crate::script::ScriptEngine::Lua => Self::Lua(id),
            crate::script::ScriptEngine::Native => Self::Native(id),
        }
    }

    /// The engine and the reference of a script callback.
    pub const fn script(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        match self {
            Self::Lua(id) => Some((crate::script::ScriptEngine::Lua, *id)),
            Self::Native(id) => Some((crate::script::ScriptEngine::Native, *id)),
            Self::None | Self::Func(_) | Self::Partial(_) => None,
        }
    }
}
kernel!(dict_get_callback, reovim_tv_dict_get_callback, (d: *mut Dict, key: *const u8, len: isize, result: *mut Callback) -> bool, {
    // SAFETY: temporary copied value is cleared after callback conversion, including failure.
    unsafe {
        result.write(Callback::None);
        let di = dict_find(d, key, len); if di.is_null() { return true; }
        if !matches!((*di).value.kind, FUNC | PARTIAL | STRING) {
            (crate::value::typval_retired::reovim_value_message)(c"E6000: Argument is not a function or function name".as_ptr().cast()); return false;
        }
        let mut value = OwnedValue::default();
        (*di).value.clone_into(&mut value.0);
        host::set_selfdict(value.as_mut_ptr(), d);
        match crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(&value.0) {
            Some(callback) => { result.write(callback); true }
            None => false,
        }
    }
});
/// Formats a `KEY=VALUE` environment entry (without trailing NUL) in Safe Rust.
fn format_env_entry(key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut entry = Vec::with_capacity(key.len() + 1 + value.len());
    entry.extend_from_slice(key);
    entry.push(b'=');
    entry.extend_from_slice(value);
    entry
}

kernel!(dict_to_env, reovim_tv_dict_to_env, (d: *mut Dict) -> *mut *mut u8, {
    // SAFETY: each key=value gets an independent terminated C allocation; final slot is NULL.
    unsafe {
        let count = d.as_ref().map_or(0, Dict::len);
        let env = crate::allocation::xmalloc((count + 1) * size_of::<*mut u8>()).cast::<*mut u8>();
        let slots = core::slice::from_raw_parts_mut(env, count + 1);
        let mut i = 0;
        each_dict(d, |_, di| {
            let s = crate::value::typval_retired::reovim_value_string(ptr::addr_of!((*di).value), ptr::null_mut(), false);
            assert!(!s.is_null());
            let key = core::ffi::CStr::from_ptr(dict_key(di).cast()).to_bytes();
            let val = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
            let entry = format_env_entry(key, val);
            slots[i] = duplicate_bytes(&entry);
            i += 1;
            true
        });
        slots[count] = ptr::null_mut();
        env
    }
});
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtendAction {
    Move,
    Error,
    Force,
    Keep,
}

impl ExtendAction {
    #[inline]
    fn from_byte(action: u8) -> Self {
        match action {
            b'm' => Self::Move,
            b'e' => Self::Error,
            b'f' => Self::Force,
            _ => Self::Keep,
        }
    }
}

kernel!(dict_extend, reovim_tv_dict_extend, (d1: *mut Dict, d2: *mut Dict, action: *const u8) -> (), {
    // SAFETY: move locks source resizing; watcher callbacks receive owned old-value snapshots.
    unsafe {
        let mode = ExtendAction::from_byte(*action);
        let watched = (*d1).watchers.next != ptr::addr_of_mut!((*d1).watchers);
        let errmsg = crate::value::typval_retired::reovim_value_translate(c"extend() argument".as_ptr().cast());
        let errmsg_len = garray::string_len(errmsg);
        if mode == ExtendAction::Move { crate::hashtab::reovim_hash_lock(ptr::addr_of_mut!((*d2).table)); }
        each_dict(d2, |slot, di2| {
            let key = dict_key(di2); let di1 = dict_find(d1, key, -1);
            if (*d1).scope != 0 && !host::valid_name(key) { return false; }
            if di1.is_null() {
                if mode == ExtendAction::Move {
                    if dict_add(d1, di2) == 1 {
                        crate::foundations::hashtab_retired::entry_hash_remove(ptr::addr_of_mut!((*d2).table), slot);
                        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(d1, key, ptr::addr_of_mut!((*di2).value), ptr::null_mut());
                    }
                } else {
                    let new_di = dict_item_copy(di2);
                    if dict_add(d1, new_di) == 0 { dict_item_free(new_di); }
                    else if watched { crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(d1, dict_key(new_di), ptr::addr_of_mut!((*new_di).value), ptr::null_mut()); }
                }
            } else if mode == ExtendAction::Error {
                (crate::value::typval_retired::reovim_value_string_error)(c"E737: Key already exists: %s".as_ptr().cast(), key); return false;
            } else if mode == ExtendAction::Force && di2 != di1 {
                if (crate::value::typval_retired::reovim_value_lock)((*di1).value.lock, errmsg, errmsg_len)
                    || (crate::value::typval_retired::reovim_value_readonly)((*di1).flags, errmsg, errmsg_len) { return false; }
                if host::wrong_func(d1, ptr::addr_of_mut!((*di2).value), key) != 0 { return false; }
                let mut old = OwnedValue::default();
                if watched { (*di1).value.clone_into(&mut old.0); }
                (*di1).value.clear();
                (*di2).value.clone_into(&mut (*di1).value);
                if watched {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(d1, dict_key(di1), ptr::addr_of_mut!((*di1).value), old.as_mut_ptr());
                }
            }
            true
        });
        if mode == ExtendAction::Move { (crate::foundations::hashtab_retired::entry_hash_unlock)(ptr::addr_of_mut!((*d2).table)); }
    }
});
kernel!(dict_copy, reovim_tv_dict_copy, (conv: *const c_void, orig: *mut Dict, deep: bool, copy_id: i32) -> *mut Dict, {
    // SAFETY: caller supplies null or a live `Dict`; copy mode is selected once.
    let Some(orig) = (unsafe { orig.as_mut() }) else {
        return ptr::null_mut();
    };
    if deep {
        orig.copy_mode::<true>(conv, copy_id)
    } else {
        orig.copy_mode::<false>(conv, copy_id)
    }
});
kernel!(list_equal, reovim_tv_list_equal, (l1: *mut List, l2: *mut List, ic: bool) -> bool, {
    // SAFETY: equal lengths and non-empty checks precede node traversal; recursive values use the shared limit.
    unsafe {
        if l1 == l2 { return true; }
        if list_len(l1) != list_len(l2) { return false; }
        if list_len(l1) == 0 { return true; }
        if l1.is_null() || l2.is_null() { return false; }
        (*l1).iter().zip(&*l2).all(|(a, b)| value_equal(ptr::from_ref(a).cast_mut(), ptr::from_ref(b).cast_mut(), ic))
    }
});
kernel!(dict_equal, reovim_tv_dict_equal, (d1: *mut Dict, d2: *mut Dict, ic: bool) -> bool, {
    // SAFETY: empty/null equivalence is decided before iteration; comparisons do not resize dictionaries.
    unsafe {
        if d1 == d2 { return true; }
        let len1 = d1.as_ref().map_or(0, Dict::len);
        let len2 = d2.as_ref().map_or(0, Dict::len);
        if len1 != len2 { return false; }
        if len1 == 0 { return true; }
        if d1.is_null() || d2.is_null() { return false; }
        let mut equal = true;
        each_dict(d1, |_, di1| {
            let di2 = dict_find(d2, dict_key(di1), -1);
            if di2.is_null() || !value_equal(ptr::addr_of_mut!((*di1).value), ptr::addr_of_mut!((*di2).value), ic) {
                equal = false; return false;
            }
            true
        }); equal
    }
});
/// RAII guard for the recursive `value_equal` depth counter (`host::equal_count()`).
struct EqualDepthGuard;

impl EqualDepthGuard {
    #[inline]
    fn enter() -> Self {
        if host::equal_count().load(Ordering::Relaxed) == 0 {
            host::equal_limit().store(1000, Ordering::Relaxed);
        }
        host::equal_count().fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for EqualDepthGuard {
    #[inline]
    fn drop(&mut self) {
        host::equal_count().fetch_sub(1, Ordering::Relaxed);
    }
}

kernel!(value_equal, reovim_tv_equal, (tv1: *mut Value, tv2: *mut Value, ic: bool) -> bool, {
    // SAFETY: host-owned recursion counters retain the original limit across C/R reentry and cyclic values.
    unsafe {
        let kind1 = (*tv1).kind; let kind2 = (*tv2).kind;
        if !(matches!(kind1, FUNC | PARTIAL) && matches!(kind2, FUNC | PARTIAL)) && kind1 != kind2 { return false; }
        let payloads = ((*tv1).payload(), (*tv2).payload());
        let depth = host::equal_count().load(Ordering::Relaxed);
        if depth == 0 {
            // The limit is for what lies inside a container; a search of a list compares these most.
            if let (TypedPayload::Number(n1), TypedPayload::Number(n2)) = payloads { return n1 == n2; }
        } else if depth >= host::equal_limit().load(Ordering::Relaxed) {
            host::equal_limit().fetch_sub(1, Ordering::Relaxed);
            return true;
        }
        match payloads {
            (TypedPayload::List(l1), TypedPayload::List(l2)) => {
                let _guard = EqualDepthGuard::enter();
                list_equal(l1, l2, ic)
            }
            (TypedPayload::Dict(d1), TypedPayload::Dict(d2)) => {
                let _guard = EqualDepthGuard::enter();
                dict_equal(d1, d2, ic)
            }
            (TypedPayload::Partial(p), _) | (_, TypedPayload::Partial(p)) if p.is_null() => false,
            (TypedPayload::Partial(_) | TypedPayload::Func(_), _) => {
                let _guard = EqualDepthGuard::enter();
                host::func_equal(tv1, tv2, ic)
            }
            (TypedPayload::Blob(b1), TypedPayload::Blob(b2)) => blob_equal(b1, b2),
            (TypedPayload::Number(n1), TypedPayload::Number(n2)) => n1 == n2,
            (TypedPayload::Float(f1), TypedPayload::Float(f2)) => f1 == f2,
            (TypedPayload::Text(s1), TypedPayload::Text(s2)) => {
                let s1 = if s1.is_null() { host::empty() } else { s1 };
                let s2 = if s2.is_null() { host::empty() } else { s2 };
                (host::compare_string())(ic, s1, s2) == 0
            }
            (TypedPayload::Bool(b1), TypedPayload::Bool(b2))
            | (TypedPayload::Special(b1), TypedPayload::Special(b2)) => b1 == b2,
            _ => false,
        }
    }
});
kernel!(value_free, reovim_tv_free, (tv: *mut Value) -> (), {
    // SAFETY: container references are released before the separately allocated value itself.
    unsafe {
        if tv.is_null() { return; }
        match (*tv).payload() {
            TypedPayload::Partial(partial) => { crate::upcalls_l4_eval::reovim_upcall_l4e_e_partial_unref(partial.cast()); }
            TypedPayload::Func(name) => {
                if !name.is_null() { crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(core::ffi::CStr::from_ptr(name.cast())); }
                crate::allocation::xfree(name.cast());
            }
            TypedPayload::Text(text) => { crate::allocation::xfree(text.cast()); }
            TypedPayload::Blob(blob) => blob_unref(blob),
            TypedPayload::List(list) => list_unref(list),
            TypedPayload::Dict(dict) => dict_unref(dict),
            _ => {}
        }
        crate::allocation::xfree(tv.cast());
    }
});
kernel!(value_locked, reovim_tv_islocked, (tv: *const Value) -> bool, {// SAFETY: only list/dict containers participate in this predicate, preserving C's blob exception.
    unsafe {
        (*tv).lock == 1 || match (*tv).payload() {
            TypedPayload::List(l) => !l.is_null() && (*l).lock == 1,
            TypedPayload::Dict(d) => !d.is_null() && (*d).lock == 1,
            _ => false,
        }
    }
});
kernel!(value_bool, reovim_tv2bool, (tv: *const Value) -> bool, {// SAFETY: active union member follows the tag; NULL and empty containers remain false.
    unsafe {
        match (*tv).payload() {
            TypedPayload::Number(number) => number != 0,
            TypedPayload::Float(float) => float != 0.0,
            TypedPayload::Partial(partial) => !partial.is_null(),
            TypedPayload::Func(text) | TypedPayload::Text(text) => !text.is_null() && *text != 0,
            TypedPayload::List(list) => list_len(list) > 0,
            TypedPayload::Dict(dict) => !dict.is_null() && (*dict).table.used > 0,
            TypedPayload::Bool(small) => small == 1,
            TypedPayload::Special(small) => small != 0,
            TypedPayload::Blob(blob) => !blob.is_null() && (*blob).array.len > 0,
            TypedPayload::Unknown => false,
        }
    }
});

pub mod abi_types;

pub mod arg_check;

pub mod expr_types;

pub mod mbyte;

pub mod window;

pub mod control;

pub mod headers;

pub mod list;

pub mod list_items;
pub mod list_walk;

pub mod typval_retired;

pub use reovim_tv_copy as tv_copy;
pub use reovim_tv_dict_add_nr as tv_dict_add_nr;
pub use reovim_tv_dict_find as tv_dict_find;
pub use reovim_tv_dict_set_keys_readonly as tv_dict_set_keys_readonly;
pub use reovim_tv_list_alloc as tv_list_alloc;
pub use reovim_tv_list_append_allocated_string as tv_list_append_allocated_string;
pub use reovim_tv_list_append_list as tv_list_append_list;
pub use reovim_tv_list_append_string as tv_list_append_string;

#[cfg(test)]
mod layout_tests {
    use super::*;
    use core::mem::{offset_of, size_of};

    #[test]
    fn value_struct_invariants() {
        assert_eq!(offset_of!(Value, kind), 0);
        assert!(offset_of!(Value, data) >= size_of::<i32>());
        assert!(size_of::<Value>() >= size_of::<Payload>());
        assert_eq!(offset_of!(DictItem, value), 0);
        assert_eq!(offset_of!(Blob, array), 0);
    }

    #[test]
    fn scalar_clearing_preserves_locks_and_fallback_values() {
        for lock in 0i32..3i32 {
            let mut unknown = Value::from_scalar(ScalarSnapshot::Unknown, lock);
            assert!(clear_scalar_ref(&mut unknown));
            assert_eq!(unknown.kind, UNKNOWN);
            assert_eq!(unknown.lock, lock);

            let mut num = Value::from_scalar(ScalarSnapshot::Number(42), lock);
            assert!(clear_scalar_ref(&mut num));
            assert_eq!(num.lock, 0);
            assert_eq!(num.scalar_snapshot(), Some(ScalarSnapshot::Number(0)));

            let mut flt = Value::from_scalar(ScalarSnapshot::Float(3.5), lock);
            assert!(clear_scalar_ref(&mut flt));
            assert_eq!(flt.lock, 0);
            assert_eq!(flt.scalar_snapshot(), Some(ScalarSnapshot::Float(0.0)));

            let mut bval = Value::from_scalar(ScalarSnapshot::Bool(1), lock);
            assert!(clear_scalar_ref(&mut bval));
            assert_eq!(bval.lock, 0);
            assert_eq!(bval.scalar_snapshot(), Some(ScalarSnapshot::Bool(0)));

            let mut spec = Value::from_scalar(ScalarSnapshot::Special(2), lock);
            assert!(clear_scalar_ref(&mut spec));
            assert_eq!(spec.lock, 0);
            assert_eq!(spec.scalar_snapshot(), Some(ScalarSnapshot::Special(0)));

            for kind in [STRING, LIST, DICT, BLOB] {
                let mut null_c = Value::from_scalar(ScalarSnapshot::NullContainer(kind), lock);
                assert!(clear_scalar_ref(&mut null_c));
                assert_eq!(null_c.lock, 0);
                assert_eq!(
                    null_c.scalar_snapshot(),
                    Some(ScalarSnapshot::NullContainer(kind))
                );
            }

            for kind in [FUNC, PARTIAL] {
                let mut unsupported = Value::from_scalar(ScalarSnapshot::NullContainer(kind), lock);
                assert!(!clear_scalar_ref(&mut unsupported));
                assert_eq!(unsupported.lock, lock);
            }
        }
    }

    #[test]
    fn a_range_of_a_list_names_the_index_that_is_out_of_range() {
        let mut list = List::default();
        assert_eq!(list.range_start(0), Err(0));
        assert_eq!(list.range_start(-1), Err(0));
        for n in 0..4 {
            list.append_number(n);
        }
        let starts = [-9, -4, -1, 0, 3, 4].map(|n| list.range_start(n));
        assert_eq!(starts, [Ok(0), Ok(0), Ok(3), Ok(0), Ok(3), Err(4)]);
        let ends = [-9, -4, -1, 0, 2, 9].map(|n| list.range_end(2, n));
        assert_eq!(ends, [Err(-9), Err(0), Ok(3), Err(0), Ok(2), Ok(9)]);
        let found = [-5, -4, 3, 4].map(|n| list.find(n).map(|value| value.get_number(None)));
        assert_eq!(found, [None, Some(0), Some(3), None]);
    }

    #[test]
    fn format_i64_into_covers_extremes_and_truncation() {
        let mut buf = [0u8; 32];
        for (val, expected) in [
            (0i64, &b"0"[..]),
            (42, b"42"),
            (-1, b"-1"),
            (i64::MAX, b"9223372036854775807"),
            (i64::MIN, b"-9223372036854775808"),
        ] {
            let n = format_i64_into(&mut buf, val);
            assert_eq!(n, expected.len());
            assert_eq!(&buf[..n], expected);
            assert_eq!(buf[n], 0);
        }
        let mut tiny = [0xAAu8; 4];
        assert_eq!(format_i64_into(&mut tiny, -12345), 3);
        assert_eq!(&tiny, b"-12\0");
        assert_eq!(format_i64_into(&mut [], 7), 0);
    }

    #[test]
    fn blob_index_and_slice_range_helpers_match_vim_semantics() {
        assert_eq!(resolve_blob_slice_range(5, 1, 3, false), Some((1, 3)));
        assert_eq!(resolve_blob_slice_range(5, 1, 3, true), Some((1, 2)));
        assert_eq!(resolve_blob_slice_range(5, -2, -1, false), Some((3, 2)));
        assert_eq!(resolve_blob_slice_range(5, -10, 10, false), Some((0, 5)));
        assert_eq!(resolve_blob_slice_range(5, 4, 2, false), None);
        assert_eq!(resolve_blob_slice_range(0, 0, 0, false), None);

        assert_eq!(resolve_blob_index(5, 0), Ok(0));
        assert_eq!(resolve_blob_index(5, -1), Ok(4));
        assert_eq!(resolve_blob_index(5, 5), Err(5));
        assert_eq!(resolve_blob_index(5, -6), Err(-1));

        assert!(validate_blob_index(5, 0));
        assert!(validate_blob_index(5, 5));
        assert!(!validate_blob_index(5, -1));
        assert!(!validate_blob_index(5, 6));

        assert!(validate_blob_range(5, 1, 4));
        assert!(!validate_blob_range(5, 3, 2));
        assert!(!validate_blob_range(5, 0, 5));
    }

    #[test]
    fn float_conversion_error_covers_all_non_numeric_kinds() {
        assert_eq!(float_conversion_error(NUMBER), None);
        assert_eq!(float_conversion_error(FLOAT), None);
        assert_eq!(float_conversion_error(UNKNOWN), None);
        assert_eq!(
            float_conversion_error(FUNC),
            Some(c"E891: Using a Funcref as a Float")
        );
        assert_eq!(
            float_conversion_error(PARTIAL),
            Some(c"E891: Using a Funcref as a Float")
        );
        assert_eq!(
            float_conversion_error(STRING),
            Some(c"E892: Using a String as a Float")
        );
        assert_eq!(
            float_conversion_error(LIST),
            Some(c"E893: Using a List as a Float")
        );
        assert_eq!(
            float_conversion_error(DICT),
            Some(c"E894: Using a Dictionary as a Float")
        );
        assert_eq!(
            float_conversion_error(BOOL),
            Some(c"E362: Using a boolean value as a Float")
        );
        assert_eq!(
            float_conversion_error(SPECIAL),
            Some(c"E907: Using a special value as a Float")
        );
        assert_eq!(
            float_conversion_error(BLOB),
            Some(c"E975: Using a Blob as a Float")
        );
    }

    #[test]
    fn eval_args_and_value_mut_safe_roundtrip() {
        let storage = [
            Value::from_scalar(ScalarSnapshot::Number(17), 0),
            Value::from_scalar(ScalarSnapshot::Bool(1), 0),
            Value::from_scalar(ScalarSnapshot::Unknown, 0),
            Value::from_scalar(ScalarSnapshot::Number(99), 0),
        ];
        let args = EvalArgs::from_slice(&storage);
        assert_eq!(args.len(), 2);
        assert!(!args.is_empty());
        assert_eq!(
            args.get(0).and_then(ValueRef::scalar_snapshot),
            Some(ScalarSnapshot::Number(17))
        );
        assert_eq!(
            args.get(1).and_then(ValueRef::scalar_snapshot),
            Some(ScalarSnapshot::Bool(1))
        );
        assert!(args.get(2).is_none());

        let empty_raw = [Value::from_scalar(ScalarSnapshot::Unknown, 0)];
        let empty = EvalArgs::from_slice(&empty_raw);
        assert!(empty.is_empty());
        assert!(empty.get(0).is_none());

        let mut ret_val = Value::from_scalar(ScalarSnapshot::Unknown, 0);
        let mut ret = ValueMut::from_value(&mut ret_val);
        ret.set_number(-42);
        assert_eq!(
            ValueRef::from_value(&ret_val).scalar_snapshot(),
            Some(ScalarSnapshot::Number(-42))
        );

        let mut ret = ValueMut::from_value(&mut ret_val);
        ret.set_empty_string();
        assert_eq!(
            ValueRef::from_value(&ret_val).scalar_snapshot(),
            Some(ScalarSnapshot::NullContainer(STRING))
        );
    }

    #[test]
    fn format_env_entry_joins_key_and_value() {
        assert_eq!(format_env_entry(b"PATH", b"/usr/bin"), b"PATH=/usr/bin");
        assert_eq!(format_env_entry(b"EMPTY", b""), b"EMPTY=");
        assert_eq!(format_env_entry(b"", b"v=1"), b"=v=1");
    }

    #[test]
    fn value_default_and_unknown_match() {
        let d = Value::default();
        let u = Value::unknown();
        assert_eq!(d.kind, UNKNOWN);
        assert_eq!(d.lock, 0);
        assert_eq!(d.scalar_snapshot(), Some(ScalarSnapshot::Unknown));
        assert_eq!(u.scalar_snapshot(), Some(ScalarSnapshot::Unknown));
    }

    #[test]
    fn normalize_list_slice_bounds_handles_indexing_and_ranges() {
        assert_eq!(
            normalize_list_slice_bounds(5, false, 0, 0, false),
            Some(ListSliceOp::Index(0))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, false, -1, 0, false),
            Some(ListSliceOp::Index(4))
        );
        assert_eq!(normalize_list_slice_bounds(5, false, 5, 0, false), None);
        assert_eq!(normalize_list_slice_bounds(5, false, -6, 0, false), None);

        assert_eq!(
            normalize_list_slice_bounds(5, true, 1, 3, false),
            Some(ListSliceOp::Range(1, 3))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 1, 3, true),
            Some(ListSliceOp::Range(1, 2))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, -2, -1, false),
            Some(ListSliceOp::Range(3, 4))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 4, 1, false),
            Some(ListSliceOp::Range(4, -1))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 99, 99, false),
            Some(ListSliceOp::Range(5, 4))
        );
    }

    #[test]
    fn extend_action_parses_all_modes() {
        assert_eq!(ExtendAction::from_byte(b'm'), ExtendAction::Move);
        assert_eq!(ExtendAction::from_byte(b'e'), ExtendAction::Error);
        assert_eq!(ExtendAction::from_byte(b'f'), ExtendAction::Force);
        assert_eq!(ExtendAction::from_byte(b'k'), ExtendAction::Keep);
        assert_eq!(ExtendAction::from_byte(0), ExtendAction::Keep);
    }

    #[test]
    fn resolve_blob_remove_bounds() {
        assert_eq!(resolve_blob_index(5, 0), Ok(0));
        assert_eq!(resolve_blob_index(5, -1), Ok(4));
        assert_eq!(resolve_blob_index(5, 5), Err(5));
        assert_eq!(resolve_blob_index(5, -6), Err(-1));
        assert_eq!(resolve_blob_index(0, 0), Err(0));

        assert_eq!(resolve_blob_remove_end(5, 1, 3), Ok(3));
        assert_eq!(resolve_blob_remove_end(5, 2, -1), Ok(4));
        assert_eq!(resolve_blob_remove_end(5, 3, 1), Err(1));
        assert_eq!(resolve_blob_remove_end(5, 1, 5), Err(5));
        assert_eq!(resolve_blob_remove_end(5, 1, -6), Err(-1));
    }

    #[test]
    fn bool_or_special_name_and_list_defaults_match_abi() {
        assert_eq!(bool_or_special_name(BOOL, 0), Some(&b"v:false\0"[..]));
        assert_eq!(bool_or_special_name(BOOL, 1), Some(&b"v:true\0"[..]));
        assert_eq!(bool_or_special_name(SPECIAL, 0), Some(&b"v:null\0"[..]));
        assert_eq!(bool_or_special_name(BOOL, 2), None);
        assert_eq!(bool_or_special_name(NUMBER, 0), None);

        assert!(!host::num_error_for(LIST).is_null());
        assert!(!host::num_error_for(BLOB).is_null());
        assert!(host::num_error_for(NUMBER).is_null());
        assert!(host::num_error_for(99).is_null());
        assert!(!host::str_error_for(DICT).is_null());
        assert!(host::str_error_for(STRING).is_null());
        assert!(host::str_error_for(-1).is_null());
    }

    #[test]
    fn static_list_and_value_scalar_methods_preserve_invariants() {
        let mut list = List::default();
        list.init_static();
        assert_eq!(list.refs, host::no_free_count());
        assert_eq!(list.len(), 0);

        let mut src = Value::from_scalar(ScalarSnapshot::Number(77), 1);
        let mut dst = Value::unknown();
        src.clone_into(&mut dst);
        assert_eq!(dst.lock, 0);
        assert_eq!(dst.scalar_snapshot(), Some(ScalarSnapshot::Number(77)));

        src.set_empty_string();
        assert_eq!(
            src.scalar_snapshot(),
            Some(ScalarSnapshot::NullContainer(STRING))
        );
        src.set_number(-9);
        assert_eq!(src.scalar_snapshot(), Some(ScalarSnapshot::Number(-9)));
    }

    #[test]
    fn number_conversion_error_and_scalar_get_number() {
        assert_eq!(
            number_conversion_error(LIST),
            Some(c"E745: Using a List as a Number")
        );
        assert_eq!(
            number_conversion_error(DICT),
            Some(c"E728: Using a Dictionary as a Number")
        );
        assert_eq!(
            number_conversion_error(FLOAT),
            Some(c"E805: Using a Float as a Number")
        );
        assert_eq!(
            number_conversion_error(BLOB),
            Some(c"E974: Using a Blob as a Number")
        );
        assert_eq!(
            number_conversion_error(FUNC),
            Some(c"E703: Using a Funcref as a Number")
        );
        assert_eq!(
            number_conversion_error(PARTIAL),
            Some(c"E703: Using a Funcref as a Number")
        );
        assert_eq!(number_conversion_error(NUMBER), None);
        assert_eq!(number_conversion_error(STRING), None);
        assert_eq!(number_conversion_error(99), None);

        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Number(-42), 0).get_number(None),
            -42
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Bool(1), 0).get_number(None),
            1
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Bool(0), 0).get_number(None),
            0
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Special(0), 0).get_number(None),
            0
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::NullContainer(STRING), 0).get_number(None),
            0
        );
    }

    #[test]
    fn string_conversion_error_and_safe_str_bytes() {
        assert_eq!(
            string_conversion_error(UNKNOWN),
            Some(c"E908: Using an invalid value as a String")
        );
        assert_eq!(
            string_conversion_error(LIST),
            Some(c"E730: Using a List as a String")
        );
        assert_eq!(
            string_conversion_error(DICT),
            Some(c"E731: Using a Dictionary as a String")
        );
        assert_eq!(
            string_conversion_error(BLOB),
            Some(c"E976: Using a Blob as a String")
        );
        assert_eq!(string_conversion_error(STRING), None);
        assert_eq!(string_conversion_error(NUMBER), None);

        let mut buf = [0u8; 65];
        let num = Value::from_scalar(ScalarSnapshot::Number(-12345), 0);
        assert_eq!(
            ValueRef::from_value(&num).str_bytes(&mut buf),
            Some(&b"-12345"[..])
        );
        let b_true = Value::from_scalar(ScalarSnapshot::Bool(1), 0);
        assert_eq!(
            ValueRef::from_value(&b_true).str_bytes(&mut buf),
            Some(&b"v:true"[..])
        );
        let b_false = Value::from_scalar(ScalarSnapshot::Bool(0), 0);
        assert_eq!(
            ValueRef::from_value(&b_false).str_bytes(&mut buf),
            Some(&b"v:false"[..])
        );
        let null_val = Value::from_scalar(ScalarSnapshot::Special(0), 0);
        assert_eq!(
            ValueRef::from_value(&null_val).str_bytes(&mut buf),
            Some(&b"v:null"[..])
        );
        let empty_str = Value::from_scalar(ScalarSnapshot::NullContainer(STRING), 0);
        assert_eq!(
            ValueRef::from_value(&empty_str).str_bytes(&mut buf),
            Some(&b""[..])
        );
    }
}
