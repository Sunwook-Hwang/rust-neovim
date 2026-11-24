//! Rust home of `map.c`, which is no longer compiled under `REOVIM_RUST_CORE`.
//!
//! `map.c` instantiated `map_key_impl.c.h`/`map_value_impl.c.h` once per key and
//! key/value type; under the Rust core every instance was a typed wrapper that passed
//! the key size, the `REOVIM_KEY_KIND` hashing class, the value size and the value
//! initializer to the byte-generic `crate::maps` implementation. The same typed C
//! entry points are generated here with the exact symbol names and by-value ABI.
use crate::{
    decoration::ApiString,
    garray::array_host,
    highlight::core::{ColorItem, ColorKey, Entry as HlEntry},
    maps::{self, Map, MapHash, Set},
};
use core::{
    ffi::{c_char, c_void},
    mem::size_of,
};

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

/// `REOVIM_KEY_KIND` of `ptr_t` keys: `sizeof(void *) == 8 ? 1 : 0`.
const PTR_KIND: u32 = if size_of::<*mut c_void>() == 8 { 1 } else { 0 };

// `value_init_*` of map_defs.h.
const INIT_INT: i32 = 0;
const INIT_PTR: *mut c_void = core::ptr::null_mut();
const INIT_SSIZE: isize = -1;
const INIT_U32: u32 = 0;
const INIT_U64: u64 = 0;
const INIT_I64: i64 = 0;
const INIT_STRING: ApiString = ApiString {
    data: core::ptr::null_mut(),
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
    old: core::ptr::null_mut(),
    new: core::ptr::null_mut(),
    old_i: 0,
    new_i: 0,
};
const INIT_MTDAMAGE_PAIR: MtDamagePair = MtDamagePair {
    start: MTDAMAGE_INIT,
    end: MTDAMAGE_INIT,
};

/// `map_value_impl.c.h` for one value type of the enclosing key module.
macro_rules! values {
    ($key_name:literal, $K:ty, $kind:expr; $($module:ident $name:literal $V:ty = $init:expr;)*) => {$(
        pub(crate) mod $module {
            use super::*;
            type V = $V;
            const INIT: V = $init;

            /// # Safety
            /// Retains Neovim's typed `map_ref_*` C entry point contract.
            #[unsafe(export_name = concat!("map_ref_", $key_name, "_", $name))]
            pub unsafe extern "C" fn map_ref(map: *mut Map, key: $K, key_alloc: *mut *mut $K) -> *mut V {
                unsafe {
                    maps::reovim_map_ref(map, (&raw const key).cast(), size_of::<$K>(), $kind,
                                         size_of::<V>(), key_alloc.cast(), array_host()).cast()
                }
            }

            /// # Safety
            /// Retains Neovim's typed `map_put_ref_*` C entry point contract.
            #[unsafe(export_name = concat!("map_put_ref_", $key_name, "_", $name))]
            pub unsafe extern "C" fn map_put_ref(map: *mut Map, key: $K, key_alloc: *mut *mut $K,
                                                 new_item: *mut bool) -> *mut V {
                unsafe {
                    maps::reovim_map_put_ref(map, (&raw const key).cast(), size_of::<$K>(), $kind,
                                             size_of::<V>(), (&INIT as *const V).cast(),
                                             key_alloc.cast(), new_item, array_host()).cast()
                }
            }

            /// # Safety
            /// Retains Neovim's typed `map_del_*` C entry point contract.
            #[unsafe(export_name = concat!("map_del_", $key_name, "_", $name))]
            pub unsafe extern "C" fn map_del(map: *mut Map, mut key: $K, key_alloc: *mut $K) -> V {
                let mut value = INIT;
                unsafe {
                    maps::reovim_map_del(map, (&raw mut key).cast(), size_of::<$K>(), $kind,
                                         size_of::<V>(), (&raw mut value).cast(), key_alloc.cast(),
                                         array_host());
                }
                value
            }
        }
    )*};
}

/// `map_key_impl.c.h` for one key type, plus its value instances.
macro_rules! keys {
    ($module:ident $name:literal $K:ty, $kind:expr, u32_get = $u32_get:literal;
     $($values:tt)*) => {
        pub(crate) mod $module {
            use super::*;

            /// # Safety
            /// Retains Neovim's typed `mh_find_bucket_*` C entry point contract.
            #[unsafe(export_name = concat!("mh_find_bucket_", $name))]
            pub unsafe extern "C" fn find_bucket(set: *mut Set, key: $K, put: bool) -> u32 {
                unsafe {
                    maps::reovim_mh_find_bucket(set, (&raw const key).cast(), size_of::<$K>(),
                                                $kind, put, array_host())
                }
            }

            /// # Safety
            /// Retains Neovim's typed `mh_get_*` C entry point contract.
            #[unsafe(export_name = concat!("mh_get_", $name))]
            pub unsafe extern "C" fn get(set: *mut Set, key: $K) -> u32 {
                unsafe {
                    if $u32_get {
                        // `REOVIM_KEY_KIND == 0 && sizeof(key) == sizeof(uint32_t)`.
                        let mut bits = 0u32;
                        core::ptr::copy_nonoverlapping((&raw const key).cast::<u8>(),
                                                       (&raw mut bits).cast::<u8>(), 4);
                        return maps::reovim_mh_get_u32(set, bits);
                    }
                    maps::reovim_mh_get(set, (&raw const key).cast(), size_of::<$K>(), $kind,
                                        array_host())
                }
            }

            /// # Safety
            /// Retains Neovim's typed `mh_rehash_*` C entry point contract.
            #[unsafe(export_name = concat!("mh_rehash_", $name))]
            pub unsafe extern "C" fn rehash(set: *mut Set) {
                unsafe { maps::reovim_mh_rehash(set, size_of::<$K>(), $kind, array_host()) }
            }

            /// # Safety
            /// Retains Neovim's typed `mh_put_*` C entry point contract.
            #[unsafe(export_name = concat!("mh_put_", $name))]
            pub unsafe extern "C" fn put(set: *mut Set, key: $K, status: *mut i32) -> u32 {
                unsafe {
                    maps::reovim_mh_put(set, (&raw const key).cast(), size_of::<$K>(), $kind,
                                        status, array_host())
                }
            }

            /// # Safety
            /// Retains Neovim's typed `mh_delete_*` C entry point contract.
            #[unsafe(export_name = concat!("mh_delete_", $name))]
            pub unsafe extern "C" fn delete(set: *mut Set, key: *mut $K) -> u32 {
                unsafe {
                    maps::reovim_mh_delete(set, key.cast(), size_of::<$K>(), $kind, array_host())
                }
            }

            values!($name, $K, $kind; $($values)*);
        }
    };
}

keys!(int_key "int" i32, 0, u32_get = true;
    v_int "int" i32 = INIT_INT;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_string "String" ApiString = INIT_STRING;
);
keys!(ptr_key "ptr_t" *mut c_void, PTR_KIND, u32_get = false;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
);
keys!(cstr_key "cstr_t" *const c_char, 2, u32_get = false;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_int "int" i32 = INIT_INT;
);
keys!(string_key "String" ApiString, 3, u32_get = false;
    v_int "int" i32 = INIT_INT;
);
keys!(u32_key "uint32_t" u32, 0, u32_get = true;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_u32 "uint32_t" u32 = INIT_U32;
);
keys!(u64_key "uint64_t" u64, 1, u32_get = false;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_ssize "ssize_t" isize = INIT_SSIZE;
    v_u64 "uint64_t" u64 = INIT_U64;
    v_int "int" i32 = INIT_INT;
    v_damage "MTDamagePair" MtDamagePair = INIT_MTDAMAGE_PAIR;
);
keys!(i64_key "int64_t" i64, 1, u32_get = false;
    v_ptr "ptr_t" *mut c_void = INIT_PTR;
    v_i64 "int64_t" i64 = INIT_I64;
);
keys!(hl_entry_key "HlEntry" HlEntry, 4, u32_get = false;);
keys!(color_key "ColorKey" ColorKey, 4, u32_get = false;
    v_color_item "ColorItem" ColorItem = INIT_COLOR_ITEM;
);

/// # Safety
/// Retains Neovim's `mh_realloc` C entry point contract.
#[unsafe(export_name = "mh_realloc")]
pub unsafe extern "C" fn entry_mh_realloc(hash: *mut MapHash, minimum: u32) {
    unsafe { maps::reovim_mh_realloc(hash, minimum, array_host()) }
}

/// # Safety
/// Retains Neovim's `mh_clear` C entry point contract.
#[unsafe(export_name = "mh_clear")]
pub unsafe extern "C" fn entry_mh_clear(hash: *mut MapHash) {
    unsafe { maps::reovim_mh_clear(hash, array_host()) }
}

/// # Safety
/// Retains Neovim's `pmap_del2` C entry point contract.
#[unsafe(export_name = "pmap_del2")]
pub unsafe extern "C" fn entry_pmap_del2(map: *mut Map, key: *const c_char) {
    unsafe { maps::reovim_pmap_del2(map, key.cast(), array_host()) }
}
