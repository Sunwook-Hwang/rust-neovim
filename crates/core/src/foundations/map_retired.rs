//! Rust home of `map.c`, which is no longer compiled under `REOVIM_RUST_CORE`.
//!
//! `map.c` instantiated `map_key_impl.c.h`/`map_value_impl.c.h` once per key and
//! key/value type; under the Rust core every instance is a typed wrapper over
//! `crate::maps::{Set, Map}` with the exact Neovim symbol names and by-value ABI.
use crate::{
    decoration::ApiString,
    highlight::core::{ColorItem, ColorKey, Entry as HlEntry},
    maps::{CStrKey, Map, MapKey, Set, ValidApiString, hash_bytes_slice},
};
use core::{
    ffi::{c_char, c_void},
    mem::{MaybeUninit, offset_of, size_of},
    ptr,
};
use reovim_base::cstr_arg::CStrArg;

/// `MTDamage` of types_defs.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MtDamage {
    pub old: *mut c_void,
    pub new: *mut c_void,
    pub old_i: i32,
    pub new_i: i32,
}

/// `MTDamagePair` of types_defs.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MtDamagePair {
    pub start: MtDamage,
    pub end: MtDamage,
}

const _: () = {
    assert!(size_of::<ColorKey>() == 8);
    assert!(offset_of!(ColorKey, namespace) == 0);
    assert!(offset_of!(ColorKey, group) == 4);

    assert!(size_of::<HlEntry>() == 48);
    assert!(offset_of!(HlEntry, attr) == 0);
    assert!(offset_of!(HlEntry, kind) == 32);
    assert!(offset_of!(HlEntry, id1) == 36);
    assert!(offset_of!(HlEntry, id2) == 40);
    assert!(offset_of!(HlEntry, window) == 44);
};

#[inline]
fn color_key_bytes(key: &ColorKey) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[0..4].copy_from_slice(&key.namespace.to_ne_bytes());
    out[4..8].copy_from_slice(&key.group.to_ne_bytes());
    out
}

#[inline]
fn hl_entry_bytes(entry: &HlEntry) -> [u8; 48] {
    let mut out = [0u8; 48];
    let a = &entry.attr;
    out[0..4].copy_from_slice(&a.rgb_ae_attr.to_ne_bytes());
    out[4..8].copy_from_slice(&a.cterm_ae_attr.to_ne_bytes());
    out[8..12].copy_from_slice(&a.rgb_fg_color.to_ne_bytes());
    out[12..16].copy_from_slice(&a.rgb_bg_color.to_ne_bytes());
    out[16..20].copy_from_slice(&a.rgb_sp_color.to_ne_bytes());
    out[20..22].copy_from_slice(&a.cterm_fg_color.to_ne_bytes());
    out[22..24].copy_from_slice(&a.cterm_bg_color.to_ne_bytes());
    out[24..28].copy_from_slice(&a.hl_blend.to_ne_bytes());
    out[28..32].copy_from_slice(&a.url.to_ne_bytes());
    out[32..36].copy_from_slice(&entry.kind.to_ne_bytes());
    out[36..40].copy_from_slice(&entry.id1.to_ne_bytes());
    out[40..44].copy_from_slice(&entry.id2.to_ne_bytes());
    out[44..48].copy_from_slice(&entry.window.to_ne_bytes());
    out
}

impl MapKey for ColorKey {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_bytes_slice(&color_key_bytes(self))
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        self.namespace == other.namespace && self.group == other.group
    }
}

impl MapKey for HlEntry {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_bytes_slice(&hl_entry_bytes(self))
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        self.attr == other.attr
            && self.kind == other.kind
            && self.id1 == other.id1
            && self.id2 == other.id2
            && self.window == other.window
    }
}

/// Converts a stored key type back to its public C key type for `map_del_*` `key_alloc`.
pub trait RawKeyOutput: MapKey {
    type Raw: Copy;
    fn into_raw_key(self) -> Self::Raw;
}

impl RawKeyOutput for i32 {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for u32 {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for u64 {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for i64 {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for *mut c_void {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for HlEntry {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for ColorKey {
    type Raw = Self;
    #[inline]
    fn into_raw_key(self) -> Self {
        self
    }
}
impl RawKeyOutput for CStrKey {
    type Raw = *const c_char;
    #[inline]
    fn into_raw_key(self) -> *const c_char {
        self.as_ptr()
    }
}
impl RawKeyOutput for ValidApiString {
    type Raw = ApiString;
    #[inline]
    fn into_raw_key(self) -> ApiString {
        self.into_raw()
    }
}

// `value_init_*` of map_defs.h.
const INIT_INT: i32 = 0;
const INIT_PTR: *mut c_void = ptr::null_mut();
const INIT_SSIZE: isize = -1;
const INIT_U32: u32 = 0;
const INIT_U64: u64 = 0;
const INIT_I64: i64 = 0;
const INIT_STRING: ApiString = ApiString {
    data: ptr::null_mut(),
    size: 0,
};
const INIT_COLOR_ITEM: ColorItem = ColorItem {
    attr: -1,
    link: -1,
    version: -1,
    default: false,
    global: false,
};
const MTDAMAGE_INIT: MtDamage = MtDamage {
    old: ptr::null_mut(),
    new: ptr::null_mut(),
    old_i: 0,
    new_i: 0,
};
const INIT_MTDAMAGE_PAIR: MtDamagePair = MtDamagePair {
    start: MTDAMAGE_INIT,
    end: MTDAMAGE_INIT,
};

/// Shared `mh_delete_*` C entry point (`key: *mut RawK` may alias `set.keys`).
macro_rules! mh_delete_export {
    ($name:literal, $StoredK:ty) => {
        /// # Safety
        /// Retains Neovim's typed `mh_delete_*` C entry point contract (`key` may alias `set.keys`).
        #[unsafe(export_name = concat!("mh_delete_", $name))]
        pub unsafe extern "C" fn delete(
            set: &mut Set<$StoredK>,
            key: *mut <$StoredK as RawKeyOutput>::Raw,
        ) -> u32 {
            // SAFETY: Caller guarantees `key` is readable/writable for the key layout when `set`
            // is non-empty, and for pointer/slice keys that the referenced text is valid.
            unsafe { set.delete_raw(key.cast()) }
        }
    };
}

/// `map_value_impl.c.h` for safe key types.
macro_rules! values {
    ($key_name:literal, $StoredK:ty, $QueryK:ty;
     $($module:ident $name:literal $V:ty = $init:expr;)*) => {$(
        pub mod $module {
            use super::*;
            type V = $V;
            type RawK = <$StoredK as RawKeyOutput>::Raw;
            const INIT: V = $init;

            #[unsafe(export_name = concat!("map_ref_", $key_name, "_", $name))]
            pub extern "C" fn map_ref(
                map: &mut Map<$StoredK, V>,
                key: $QueryK,
                key_alloc: Option<&mut MaybeUninit<*mut RawK>>,
            ) -> *mut V {
                let Some((key_ptr, val_ptr)) = map.get_ref(key) else {
                    return ptr::null_mut();
                };
                if let Some(dest) = key_alloc {
                    dest.write(key_ptr.cast());
                }
                val_ptr
            }

            #[unsafe(export_name = concat!("map_put_ref_", $key_name, "_", $name))]
            pub extern "C" fn map_put_ref(
                map: &mut Map<$StoredK, V>,
                key: $StoredK,
                key_alloc: Option<&mut MaybeUninit<*mut RawK>>,
                new_item: Option<&mut MaybeUninit<bool>>,
            ) -> *mut V {
                let (key_ptr, val_ptr, is_new) = map.put_ref(key, INIT);
                if let Some(dest) = new_item {
                    dest.write(is_new);
                }
                if let Some(dest) = key_alloc {
                    dest.write(key_ptr.cast());
                }
                val_ptr
            }

            #[unsafe(export_name = concat!("map_del_", $key_name, "_", $name))]
            pub extern "C" fn map_del(
                map: &mut Map<$StoredK, V>,
                key: $QueryK,
                key_alloc: Option<&mut MaybeUninit<RawK>>,
            ) -> V {
                let (value, deleted) = map.delete(key, INIT);
                if let (Some(dest), Some(deleted_key)) = (key_alloc, deleted) {
                    dest.write(deleted_key.into_raw_key());
                }
                value
            }
        }
    )*};
}

/// `map_key_impl.c.h` for safe key types, plus their value instances.
macro_rules! keys {
    ($module:ident $name:literal $StoredK:ty $(, query = $QueryK:ty)?; $($values:tt)*) => {
        pub mod $module {
            use super::*;
            type QueryK<'a> = keys!(@query $StoredK $(, $QueryK)?);

            #[unsafe(export_name = concat!("mh_find_bucket_", $name))]
            pub extern "C" fn find_bucket(set: &Set<$StoredK>, key: QueryK<'_>, put: bool) -> u32 {
                set.find_bucket(key, put)
            }

            #[unsafe(export_name = concat!("mh_get_", $name))]
            pub extern "C" fn get(set: &Set<$StoredK>, key: QueryK<'_>) -> u32 {
                set.get(key)
            }

            #[unsafe(export_name = concat!("mh_rehash_", $name))]
            pub extern "C" fn rehash(set: &mut Set<$StoredK>) {
                set.rehash();
            }

            #[unsafe(export_name = concat!("mh_put_", $name))]
            pub extern "C" fn put(
                set: &mut Set<$StoredK>,
                key: $StoredK,
                status: Option<&mut MaybeUninit<i32>>,
            ) -> u32 {
                set.put(key, status)
            }

            mh_delete_export!($name, $StoredK);
            values!($name, $StoredK, QueryK<'_>; $($values)*);
        }
    };
    (@query $StoredK:ty) => { $StoredK };
    (@query $StoredK:ty, $QueryK:ty) => { $QueryK };
}

keys!(int_key "int" i32;
    v_int "int" i32 = INIT_INT;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_string "String" ApiString = INIT_STRING;
);
keys!(ptr_key "ptr_t" *mut c_void;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
);
keys!(cstr_key "cstr_t" CStrKey, query = CStrArg<'a>;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_int "int" i32 = INIT_INT;
);

/// `String` (`ApiString`) key exports retain `unsafe extern "C"` because `ApiString` carries a
/// raw pointer and length (`{ *mut u8, usize }`).
pub mod string_key {
    use super::*;

    /// # Safety
    /// `key` must satisfy `ValidApiString::from_raw`.
    #[unsafe(export_name = "mh_find_bucket_String")]
    pub unsafe extern "C" fn find_bucket(
        set: &Set<ValidApiString>,
        key: ApiString,
        put: bool,
    ) -> u32 {
        // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes.
        let key = unsafe { ValidApiString::from_raw(key) };
        set.find_bucket(key, put)
    }

    /// # Safety
    /// `key` must satisfy `ValidApiString::from_raw`.
    #[unsafe(export_name = "mh_get_String")]
    pub unsafe extern "C" fn get(set: &Set<ValidApiString>, key: ApiString) -> u32 {
        // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes.
        let key = unsafe { ValidApiString::from_raw(key) };
        set.get(key)
    }

    #[unsafe(export_name = "mh_rehash_String")]
    pub extern "C" fn rehash(set: &mut Set<ValidApiString>) {
        set.rehash();
    }

    /// # Safety
    /// `key` must satisfy `ValidApiString::from_raw` and stay valid while stored in `set`.
    #[unsafe(export_name = "mh_put_String")]
    pub unsafe extern "C" fn put(
        set: &mut Set<ValidApiString>,
        key: ApiString,
        status: Option<&mut MaybeUninit<i32>>,
    ) -> u32 {
        // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes while stored.
        let key = unsafe { ValidApiString::from_raw(key) };
        set.put(key, status)
    }

    mh_delete_export!("String", ValidApiString);

    pub mod v_int {
        use super::*;
        type V = i32;
        const INIT: V = INIT_INT;

        /// # Safety
        /// `key` must satisfy `ValidApiString::from_raw`.
        #[unsafe(export_name = "map_ref_String_int")]
        pub unsafe extern "C" fn map_ref(
            map: &mut Map<ValidApiString, V>,
            key: ApiString,
            key_alloc: Option<&mut MaybeUninit<*mut ApiString>>,
        ) -> *mut V {
            // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes.
            let key = unsafe { ValidApiString::from_raw(key) };
            let Some((key_ptr, val_ptr)) = map.get_ref(key) else {
                return ptr::null_mut();
            };
            if let Some(dest) = key_alloc {
                dest.write(key_ptr.cast());
            }
            val_ptr
        }

        /// # Safety
        /// `key` must satisfy `ValidApiString::from_raw` and stay valid while stored in `map`.
        #[unsafe(export_name = "map_put_ref_String_int")]
        pub unsafe extern "C" fn map_put_ref(
            map: &mut Map<ValidApiString, V>,
            key: ApiString,
            key_alloc: Option<&mut MaybeUninit<*mut ApiString>>,
            new_item: Option<&mut MaybeUninit<bool>>,
        ) -> *mut V {
            // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes while stored.
            let key = unsafe { ValidApiString::from_raw(key) };
            let (key_ptr, val_ptr, is_new) = map.put_ref(key, INIT);
            if let Some(dest) = new_item {
                dest.write(is_new);
            }
            if let Some(dest) = key_alloc {
                dest.write(key_ptr.cast());
            }
            val_ptr
        }

        /// # Safety
        /// `key` must satisfy `ValidApiString::from_raw`.
        #[unsafe(export_name = "map_del_String_int")]
        pub unsafe extern "C" fn map_del(
            map: &mut Map<ValidApiString, V>,
            key: ApiString,
            key_alloc: Option<&mut MaybeUninit<ApiString>>,
        ) -> V {
            // SAFETY: Caller guarantees `key.data` is valid for `key.size` bytes.
            let key = unsafe { ValidApiString::from_raw(key) };
            let (value, deleted) = map.delete(key, INIT);
            if let (Some(dest), Some(deleted_key)) = (key_alloc, deleted) {
                dest.write(deleted_key.into_raw());
            }
            value
        }
    }
}

keys!(u32_key "uint32_t" u32;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_u32 "uint32_t" u32 = INIT_U32;
);
keys!(u64_key "uint64_t" u64;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_ssize "ssize_t" isize = INIT_SSIZE;
    v_u64 "uint64_t" u64 = INIT_U64;
    v_int "int" i32 = INIT_INT;
    v_damage "MTDamagePair" MtDamagePair = INIT_MTDAMAGE_PAIR;
);
keys!(i64_key "int64_t" i64;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_i64 "int64_t" i64 = INIT_I64;
);
keys!(hl_entry_key "HlEntry" HlEntry;);
keys!(color_key "ColorKey" ColorKey;
    v_color_item "ColorItem" ColorItem = INIT_COLOR_ITEM;
);
