//! Owner B (f4): zero-arena specialized Steel hot-path bindings (`rvim/fast` and
//! direct `nvim_buf_get_lines`).
//!
//! Eliminates intermediate `Arena` / `ApiArray` / `ApiDict` allocations, Scheme
//! persistent-hash churn (`keymap.scm`, `opt.scm`), and `(apply vector args)`
//! `MutableVector` boxing (`fn.scm`).

#![allow(dead_code)]

use core::cell::{Cell, RefCell};
use core::mem::MaybeUninit;
use core::ptr;

use steel::rerrs::ErrorKind;
use steel::rvals::SteelString;
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::api::helpers::{self as api_helpers, api_free_object};
use crate::api::options::Options as OptionOpts;
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use crate::input::mapping::KeymapOptions;
use crate::options::{self, OptionData, OptionString, OptionValue};

use crate::steel::convert::{
    ArenaGuard, api_error_to_steel, bytes_to_steel_string, object_to_steel, steel_str_to_bytes,
    steel_to_keymap_ref, steel_to_object,
};

const LUA_INTERNAL_CALL: u64 = u64::MAX - 1;

use crate::api::keydict_masks::keymap::{
    BIT_CALLBACK as KM_BIT_CALLBACK, BIT_DESC as KM_BIT_DESC, BIT_EXPR as KM_BIT_EXPR,
    BIT_NOREMAP as KM_BIT_NOREMAP, BIT_NOWAIT as KM_BIT_NOWAIT,
    BIT_REPLACE_KEYCODES as KM_BIT_REPLACE_KEYCODES, BIT_SCRIPT as KM_BIT_SCRIPT,
    BIT_SILENT as KM_BIT_SILENT, BIT_UNIQUE as KM_BIT_UNIQUE,
};
use crate::api::keydict_masks::option::{
    BIT_BUF as OPT_BIT_BUF, BIT_FILETYPE as OPT_BIT_FILETYPE, BIT_SCOPE as OPT_BIT_SCOPE,
    BIT_WIN as OPT_BIT_WIN,
};

/// Stack-backed NUL-terminated string for short (`<= 127` bytes) API arguments,
/// avoiding both `Arena` heap allocation and full-buffer zeroing on hot paths.
struct StackCString {
    inline: MaybeUninit<[u8; 128]>,
    len: usize,
    heap: Vec<u8>,
}

impl StackCString {
    #[inline]
    fn from_bytes(bytes: &[u8]) -> Self {
        let len = bytes.len();
        if len < 128 {
            let mut inline = MaybeUninit::<[u8; 128]>::uninit();
            let dst = inline.as_mut_ptr().cast::<u8>();
            // SAFETY: `len < 128`, so `dst[..len]` and `dst[len]` are in bounds.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), dst, len);
                *dst.add(len) = 0;
            }
            Self {
                inline,
                len,
                heap: Vec::new(),
            }
        } else {
            let mut heap = Vec::with_capacity(len + 1);
            heap.extend_from_slice(bytes);
            heap.push(0);
            Self {
                inline: MaybeUninit::uninit(),
                len,
                heap,
            }
        }
    }

    #[inline]
    fn as_api_string(&mut self) -> ApiString {
        if self.heap.is_empty() {
            ApiString {
                data: self.inline.as_mut_ptr().cast::<u8>(),
                size: self.len,
            }
        } else {
            ApiString {
                data: self.heap.as_mut_ptr(),
                size: self.len,
            }
        }
    }
}

#[inline]
fn extract_str_bytes<'a>(v: &'a SteelVal, err_msg: &str) -> Result<&'a [u8], SteelErr> {
    match v {
        SteelVal::StringV(s) => Ok(s.as_bytes()),
        SteelVal::SymbolV(s) => Ok(s.as_bytes()),
        _ => Err(SteelErr::new(ErrorKind::TypeMismatch, err_msg.into())),
    }
}

// ---------------------------------------------------------------------------
// 1. Direct Rust-native `opt` / `o` / `bo` / `wo` get/set
// ---------------------------------------------------------------------------

#[inline]
fn empty_option_dict() -> OptionOpts {
    OptionOpts {
        present: 0,
        scope: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        win: 0,
        buf: 0,
        filetype: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
    }
}

fn fill_option_dict(
    v: &SteelVal,
    dict: &mut OptionOpts,
    scope_buf: &mut Option<StackCString>,
    ft_buf: &mut Option<StackCString>,
) -> Result<(), SteelErr> {
    let SteelVal::HashMapV(map) = v else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "opt: opts must be a hash".into(),
        ));
    };
    for (k, val) in map.iter() {
        let key = extract_str_bytes(k, "opt: option dict keys must be strings or symbols")?;
        match key {
            b"buf" => {
                let SteelVal::IntV(n) = val else {
                    return Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "opt: 'buf' must be an integer".into(),
                    ));
                };
                dict.buf = *n as i32;
                dict.present |= OPT_BIT_BUF;
            }
            b"win" => {
                let SteelVal::IntV(n) = val else {
                    return Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "opt: 'win' must be an integer".into(),
                    ));
                };
                dict.win = *n as i32;
                dict.present |= OPT_BIT_WIN;
            }
            b"scope" => {
                let bytes = extract_str_bytes(val, "opt: 'scope' must be a string")?;
                let slot = scope_buf.insert(StackCString::from_bytes(bytes));
                dict.scope = slot.as_api_string();
                dict.present |= OPT_BIT_SCOPE;
            }
            b"filetype" => {
                let bytes = extract_str_bytes(val, "opt: 'filetype' must be a string")?;
                let slot = ft_buf.insert(StackCString::from_bytes(bytes));
                dict.filetype = slot.as_api_string();
                dict.present |= OPT_BIT_FILETYPE;
            }
            _ => {
                let name = String::from_utf8_lossy(key);
                return Err(SteelErr::new(
                    ErrorKind::Generic,
                    format!("Invalid key: '{name}'"),
                ));
            }
        }
    }
    Ok(())
}

fn call_get_option_value(name: &SteelVal, opts: OptionOpts) -> Result<SteelVal, SteelErr> {
    if !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: nvim_get_option_value must not be called in a fast event context".into(),
        ));
    }
    let name_bytes = extract_str_bytes(name, "opt/get: name must be a string")?;
    let mut name_c = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `name_c`, `opts`, and `err` have the exact ABI types of
    // `entry_nvim_get_option_value` and remain live for the call duration.
    let ret = unsafe {
        crate::api::options::entry_nvim_get_option_value(name_c.as_api_string(), &opts, &mut err)
    };
    if err.kind != -1 {
        // SAFETY: `ret` and `err` are owned by this frame.
        unsafe {
            api_free_object(ret);
            return Err(api_error_to_steel(&mut err, ptr::null()));
        }
    }
    // SAFETY: `ret` is a well-formed `ApiObject` returned by `nvim_get_option_value`.
    let out = unsafe { object_to_steel(&ret) };
    // Scalar kinds (0..=3, 8..=10) own no heap memory; skip `api_free_object` FFI call.
    if matches!(ret.kind, 4..=7 | 11) {
        // SAFETY: Caller owns `ret`.
        unsafe { api_free_object(ret) };
    }
    Ok(out)
}

fn call_set_option_value(
    name: &SteelVal,
    val: &SteelVal,
    opts: OptionOpts,
) -> Result<SteelVal, SteelErr> {
    if !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: nvim_set_option_value must not be called in a fast event context".into(),
        ));
    }
    let name_bytes = extract_str_bytes(name, "opt/set: name must be a string")?;
    let mut name_c = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // Fast-path scalar values without touching `Arena`.
    let mut val_str_buf: Option<StackCString> = None;
    let mut arena = ArenaGuard::new();
    let api_val = match val {
        SteelVal::BoolV(b) => ApiObject {
            kind: 1,
            data: ApiData { boolean: *b },
        },
        SteelVal::IntV(n) => ApiObject {
            kind: 2,
            data: ApiData { integer: *n as i64 },
        },
        SteelVal::NumV(f) => ApiObject {
            kind: 3,
            data: ApiData { floating: *f },
        },
        SteelVal::StringV(s) => {
            let bytes = steel_str_to_bytes(s.as_str());
            let slot = val_str_buf.insert(StackCString::from_bytes(&bytes));
            ApiObject {
                kind: 4,
                data: ApiData {
                    string: slot.as_api_string(),
                },
            }
        }
        SteelVal::Void => ApiObject {
            kind: 0,
            data: ApiData { integer: 0 },
        },
        _ => {
            // SAFETY: `arena` and `err` are stack-owned.
            let obj = unsafe { steel_to_object(val, arena.as_mut_ptr(), &mut err) };
            if err.kind != -1 {
                // SAFETY: `err` is stack-owned.
                return Err(unsafe { api_error_to_steel(&mut err, c"value".as_ptr().cast()) });
            }
            obj
        }
    };

    // SAFETY: `name_c`, `api_val`, `opts`, and `err` match `entry_nvim_set_option_value`'s
    // exact ABI types and remain live for the call duration.
    unsafe {
        crate::api::options::entry_nvim_set_option_value(
            LUA_INTERNAL_CALL,
            name_c.as_api_string(),
            api_val,
            &opts,
            &mut err,
        );
    }
    if err.kind != -1 {
        // SAFETY: `err` is stack-owned.
        return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
    }
    Ok(SteelVal::Void)
}

// 1-slot `Cell` MRU cache for <= 8-byte option names (zero `RefCell` borrow)
// backed by a 32-slot direct-mapped cache for longer names. Option indices are
// compile-time constants, so cached entries never go stale.
#[derive(Clone, Copy)]
struct OptIdxSlot {
    bytes: [u8; 32],
    len: u8,
    idx: i32,
}

impl OptIdxSlot {
    const EMPTY: Self = Self {
        bytes: [0; 32],
        len: 0,
        idx: -1,
    };
}

thread_local! {
    static OPT_MRU_SHORT: Cell<(u64, u8, i32)> = const { Cell::new((0, 0, -1)) };
    static OPT_IDX_CACHE: RefCell<[OptIdxSlot; 32]> = const { RefCell::new([OptIdxSlot::EMPTY; 32]) };
}

#[inline]
fn pack_short_key(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    buf[..bytes.len()].copy_from_slice(bytes);
    u64::from_ne_bytes(buf)
}

#[inline]
fn lookup_option_index_cached(name_bytes: &[u8]) -> i32 {
    let len = name_bytes.len();
    if len == 0 || len > 32 {
        return options::lookup::find(name_bytes);
    }
    if len <= 8 {
        let key = pack_short_key(name_bytes);
        let (cached_key, cached_len, cached_idx) = OPT_MRU_SHORT.with(Cell::get);
        if cached_idx >= 0 && cached_len as usize == len && cached_key == key {
            return cached_idx;
        }
        let found = lookup_option_index_table(name_bytes);
        if found >= 0 {
            OPT_MRU_SHORT.with(|c| c.set((key, len as u8, found)));
        }
        return found;
    }
    lookup_option_index_table(name_bytes)
}

#[inline]
fn lookup_option_index_table(name_bytes: &[u8]) -> i32 {
    let len = name_bytes.len();
    let slot_idx = (len ^ (name_bytes[0] as usize) ^ (name_bytes[len - 1] as usize)) & 31;
    OPT_IDX_CACHE.with(|cell| {
        {
            let cache = cell.borrow();
            let slot = &cache[slot_idx];
            if slot.idx >= 0 && slot.len as usize == len && &slot.bytes[..len] == name_bytes {
                return slot.idx;
            }
        }
        let found = options::lookup::find(name_bytes);
        if found >= 0 {
            let mut cache = cell.borrow_mut();
            let slot = &mut cache[slot_idx];
            slot.bytes[..len].copy_from_slice(name_bytes);
            slot.len = len as u8;
            slot.idx = found;
        }
        found
    })
}

fn fast_o_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "o/get: expected 1 argument (name)".into(),
        ));
    }
    if !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: nvim_get_option_value must not be called in a fast event context".into(),
        ));
    }
    let name_bytes = extract_str_bytes(&args[0], "opt/get: name must be a string")?;
    let idx = lookup_option_index_cached(name_bytes);
    if idx < 0 {
        return call_get_option_value(&args[0], empty_option_dict());
    }
    // SAFETY: Runs on the editor main thread; `idx` is a valid option index and
    // `flags=0` directly reads the current option value without duplicating strings.
    let value = unsafe {
        let host = (*crate::api::vim::vim_hf::grids()).options();
        options::get_option_value_borrowed(idx, 0, host)
    };
    if value.kind == -1 {
        return call_get_option_value(&args[0], empty_option_dict());
    }
    match value.kind {
        // SAFETY: `value.kind == 0` is a boolean option.
        0 => Ok(SteelVal::BoolV(unsafe { value.data.boolean } != 0)),
        // SAFETY: `value.kind == 1` is an integer option.
        1 => Ok(SteelVal::IntV(unsafe { value.data.number } as isize)),
        2 => {
            // SAFETY: `value.kind == 2` borrows the live option string; copy immediately
            // into a `SteelString` without heap-allocating an intermediate copy.
            let s = unsafe {
                let raw = value.data.string;
                if raw.data.is_null() || raw.size == 0 {
                    SteelString::from("")
                } else {
                    let bytes = core::slice::from_raw_parts(raw.data, raw.size);
                    bytes_to_steel_string(bytes)
                }
            };
            Ok(SteelVal::StringV(s))
        }
        _ => call_get_option_value(&args[0], empty_option_dict()),
    }
}

#[inline(never)]
fn fast_o_set_string(idx: i32, s: &[u8]) -> Result<SteelVal, SteelErr> {
    let mut val_c = StackCString::from_bytes(s);
    let api_s = val_c.as_api_string();
    let optval = OptionValue {
        kind: 2,
        data: OptionData {
            string: OptionString {
                data: api_s.data,
                size: api_s.size,
            },
        },
    };
    // SAFETY: Main thread; `idx >= 0` and `optval` stays live across the call.
    let msg = unsafe {
        let host = (*crate::api::vim::vim_hf::grids()).options();
        let saved = api_helpers::reovim_api_api_set_sctx(
            crate::api::vim::vim_hf::helpers(),
            LUA_INTERNAL_CALL,
        );
        let m = options::reovim_set_option_value(idx, optval, 0, host);
        *api_helpers::helpers_hf::script() = saved;
        m
    };
    if !msg.is_null() {
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: `msg` is a NUL-terminated option error string; `err` is stack-owned.
        unsafe {
            let host = (*crate::api::vim::vim_hf::grids()).options();
            (*host).option_api_error(&mut err, msg);
            return Err(api_error_to_steel(&mut err, ptr::null()));
        }
    }
    Ok(SteelVal::Void)
}

fn fast_o_set(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    // Only push `VmCore` when `OptionSet` autocommands exist and could re-enter Steel.
    // SAFETY: Main-thread read of the editor event bitmask.
    let has_optionset = unsafe {
        crate::value::window::eval_retired::reovim_window_has_event(crate::options::OPTIONSET_EVENT)
    };
    let _vm_guard = if has_optionset {
        Some(crate::steel::push_vm_core(ctx))
    } else {
        None
    };
    Some((|| {
        if args.len() != 2 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "o/set: expected 2 arguments (name, val)".into(),
            ));
        }
        if !crate::steel::is_deferred_safe() {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "E5560: nvim_set_option_value must not be called in a fast event context".into(),
            ));
        }
        let name_bytes = extract_str_bytes(&args[0], "opt/set: name must be a string")?;
        let idx = lookup_option_index_cached(name_bytes);
        if idx < 0 {
            return call_set_option_value(&args[0], &args[1], empty_option_dict());
        }
        let optval = match &args[1] {
            SteelVal::BoolV(b) => OptionValue {
                kind: 0,
                data: OptionData {
                    boolean: i32::from(*b),
                },
            },
            SteelVal::IntV(n) => OptionValue {
                kind: 1,
                data: OptionData { number: *n as i64 },
            },
            SteelVal::StringV(s) => {
                let bytes = steel_str_to_bytes(s.as_str());
                return fast_o_set_string(idx, &bytes);
            }
            _ => return call_set_option_value(&args[0], &args[1], empty_option_dict()),
        };
        // SAFETY: Runs on the editor main thread; `idx >= 0` and scalar `optval` remain
        // live across `reovim_set_option_value` (`flags=0` on current context) and `sctx`
        // is restored immediately.
        let msg = unsafe {
            let host = (*crate::api::vim::vim_hf::grids()).options();
            let saved = api_helpers::reovim_api_api_set_sctx(
                crate::api::vim::vim_hf::helpers(),
                LUA_INTERNAL_CALL,
            );
            let m = options::reovim_set_option_value(idx, optval, 0, host);
            *api_helpers::helpers_hf::script() = saved;
            m
        };
        if !msg.is_null() {
            let mut err = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            // SAFETY: `msg` is a NUL-terminated option error string; `err` is stack-owned.
            unsafe {
                let host = (*crate::api::vim::vim_hf::grids()).options();
                (*host).option_api_error(&mut err, msg);
                return Err(api_error_to_steel(&mut err, ptr::null()));
            }
        }
        Ok(SteelVal::Void)
    })())
}

fn fast_bo_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "bo/get: expected 1 or 2 arguments (name [buf])".into(),
        ));
    }
    let mut opts = empty_option_dict();
    opts.buf = match args.get(1) {
        None | Some(SteelVal::Void) => 0,
        Some(SteelVal::IntV(n)) => *n as i32,
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "bo/get: buf must be an integer".into(),
            ));
        }
    };
    opts.present = OPT_BIT_BUF;
    call_get_option_value(&args[0], opts)
}

fn fast_bo_set(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some((|| {
        if args.len() < 2 || args.len() > 3 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "bo/set: expected 2 or 3 arguments (name, val [buf])".into(),
            ));
        }
        let mut opts = empty_option_dict();
        opts.buf = match args.get(2) {
            None | Some(SteelVal::Void) => 0,
            Some(SteelVal::IntV(n)) => *n as i32,
            Some(_) => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "bo/set: buf must be an integer".into(),
                ));
            }
        };
        opts.present = OPT_BIT_BUF;
        call_set_option_value(&args[0], &args[1], opts)
    })())
}

fn fast_wo_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "wo/get: expected 1 or 2 arguments (name [win])".into(),
        ));
    }
    let mut opts = empty_option_dict();
    opts.win = match args.get(1) {
        None | Some(SteelVal::Void) => 0,
        Some(SteelVal::IntV(n)) => *n as i32,
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "wo/get: win must be an integer".into(),
            ));
        }
    };
    opts.present = OPT_BIT_WIN;
    call_get_option_value(&args[0], opts)
}

fn fast_wo_set(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some((|| {
        if args.len() < 2 || args.len() > 3 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "wo/set: expected 2 or 3 arguments (name, val [win])".into(),
            ));
        }
        let mut opts = empty_option_dict();
        opts.win = match args.get(2) {
            None | Some(SteelVal::Void) => 0,
            Some(SteelVal::IntV(n)) => *n as i32,
            Some(_) => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "wo/set: win must be an integer".into(),
                ));
            }
        };
        opts.present = OPT_BIT_WIN;
        call_set_option_value(&args[0], &args[1], opts)
    })())
}

fn fast_opt_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "opt/get: expected 1 or 2 arguments (name [opts])".into(),
        ));
    }
    let mut opts = empty_option_dict();
    let mut scope_buf = None;
    let mut ft_buf = None;
    if let Some(opt_val) = args.get(1)
        && !matches!(opt_val, SteelVal::Void)
    {
        fill_option_dict(opt_val, &mut opts, &mut scope_buf, &mut ft_buf)?;
    }
    call_get_option_value(&args[0], opts)
}

fn coerce_opt_set_value(val: &SteelVal) -> Option<SteelVal> {
    match val {
        SteelVal::ListV(list) => {
            let mut parts = Vec::with_capacity(list.len());
            for item in list.iter() {
                match item {
                    SteelVal::StringV(s) => parts.push(s.as_str()),
                    SteelVal::SymbolV(s) => parts.push(s.as_str()),
                    _ => return None,
                }
            }
            Some(SteelVal::StringV(parts.join(",").into()))
        }
        SteelVal::VectorV(vec) => {
            let mut parts = Vec::with_capacity(vec.len());
            for item in vec.iter() {
                match item {
                    SteelVal::StringV(s) => parts.push(s.as_str()),
                    SteelVal::SymbolV(s) => parts.push(s.as_str()),
                    _ => return None,
                }
            }
            Some(SteelVal::StringV(parts.join(",").into()))
        }
        SteelVal::HashMapV(map) => {
            let mut entries: Vec<(&str, String)> = Vec::with_capacity(map.len());
            for (k, v) in map.iter() {
                let key = match k {
                    SteelVal::StringV(s) => s.as_str(),
                    SteelVal::SymbolV(s) => s.as_str(),
                    _ => return None,
                };
                match v {
                    SteelVal::BoolV(false) | SteelVal::Void => {}
                    SteelVal::BoolV(true) => entries.push((key, key.to_owned())),
                    SteelVal::StringV(s) => entries.push((key, format!("{key}:{}", s.as_str()))),
                    SteelVal::IntV(n) => entries.push((key, format!("{key}:{n}"))),
                    _ => return None,
                }
            }
            entries.sort_unstable_by_key(|(k, _)| *k);
            let joined = entries
                .into_iter()
                .map(|(_, entry)| entry)
                .collect::<Vec<_>>()
                .join(",");
            Some(SteelVal::StringV(joined.into()))
        }
        _ => None,
    }
}

fn fast_opt_set(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some((|| {
        if args.len() < 2 || args.len() > 3 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "opt/set: expected 2 or 3 arguments (name, val [opts])".into(),
            ));
        }
        let mut opts = empty_option_dict();
        let mut scope_buf = None;
        let mut ft_buf = None;
        if let Some(opt_val) = args.get(2)
            && !matches!(opt_val, SteelVal::Void)
        {
            fill_option_dict(opt_val, &mut opts, &mut scope_buf, &mut ft_buf)?;
        }
        let coerced = coerce_opt_set_value(&args[1]);
        call_set_option_value(&args[0], coerced.as_ref().unwrap_or(&args[1]), opts)
    })())
}

// ---------------------------------------------------------------------------
// 3. Direct Rust-native `keymap/set` & `keymap/del`
// ---------------------------------------------------------------------------

#[inline]
fn is_callable(v: &SteelVal) -> bool {
    matches!(
        v,
        SteelVal::Closure(_)
            | SteelVal::FuncV(_)
            | SteelVal::MutFunc(_)
            | SteelVal::BuiltIn(_)
            | SteelVal::BoxedFunction(_)
    )
}

fn collect_modes(v: &SteelVal, out: &mut Vec<StackCString>) -> Result<(), SteelErr> {
    match v {
        SteelVal::StringV(s) => {
            out.push(StackCString::from_bytes(s.as_bytes()));
            Ok(())
        }
        SteelVal::SymbolV(s) => {
            out.push(StackCString::from_bytes(s.as_bytes()));
            Ok(())
        }
        SteelVal::ListV(list) => {
            for item in list.iter() {
                let b = extract_str_bytes(item, "keymap: mode must be a string")?;
                out.push(StackCString::from_bytes(b));
            }
            Ok(())
        }
        SteelVal::VectorV(vec) => {
            for item in vec.iter() {
                let b = extract_str_bytes(item, "keymap: mode must be a string")?;
                out.push(StackCString::from_bytes(b));
            }
            Ok(())
        }
        SteelVal::MutableVector(vec) => vec.borrow(|items| {
            for item in items {
                let b = extract_str_bytes(item, "keymap: mode must be a string")?;
                out.push(StackCString::from_bytes(b));
            }
            Ok(())
        }),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "keymap: mode must be a string, list, or vector of strings".into(),
        )),
    }
}

fn fast_keymap_set(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(fast_keymap_set_inner(args))
}

fn fast_keymap_set_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 3 || args.len() > 4 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "keymap/set: expected 3 or 4 arguments (mode, lhs, rhs [opts])".into(),
        ));
    }
    if !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: nvim_set_keymap must not be called in a fast event context".into(),
        ));
    }

    let mut modes = Vec::with_capacity(1);
    collect_modes(&args[0], &mut modes)?;
    let lhs_bytes = extract_str_bytes(&args[1], "keymap/set: lhs must be a string")?;
    let mut lhs_c = StackCString::from_bytes(lhs_bytes);

    let rhs_is_proc = is_callable(&args[2]);
    let mut rhs_c = if rhs_is_proc {
        StackCString::from_bytes(b"")
    } else {
        StackCString::from_bytes(extract_str_bytes(
            &args[2],
            "keymap/set: rhs must be a string or procedure",
        )?)
    };

    let mut explicit_callback = None;
    let mut dict = KeymapOptions {
        present: KM_BIT_NOREMAP,
        noremap: true,
        nowait: false,
        silent: false,
        script: false,
        expression: false,
        unique: false,
        callback: 0,
        description: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        replace_keycodes: false,
    };
    let mut desc_buf: Option<StackCString> = None;
    let mut buf_handle: Option<i32> = None;
    let mut has_buf = false;
    let mut has_buffer = false;
    let mut has_remap = false;
    let mut has_noremap = false;
    let mut has_replace_keycodes = false;

    if let Some(opt_val) = args.get(3)
        && !matches!(opt_val, SteelVal::Void | SteelVal::BoolV(false))
    {
        let SteelVal::HashMapV(map) = opt_val else {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "keymap/set: opts must be a hash".into(),
            ));
        };
        for (k, v) in map.iter() {
            let key = extract_str_bytes(k, "keymap/set: opts keys must be strings or symbols")?;
            match key {
                b"buf" => match v {
                    SteelVal::Void => {}
                    SteelVal::BoolV(false) => {
                        has_buf = true;
                        buf_handle = None;
                    }
                    SteelVal::IntV(n) => {
                        has_buf = true;
                        buf_handle = Some(*n as i32);
                    }
                    _ => {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: buf option must be integer or false".into(),
                        ));
                    }
                },
                b"buffer" => match v {
                    SteelVal::Void => {}
                    SteelVal::BoolV(true) => {
                        has_buffer = true;
                        buf_handle = Some(0);
                    }
                    SteelVal::BoolV(false) => {
                        has_buffer = true;
                        buf_handle = None;
                    }
                    SteelVal::IntV(n) => {
                        has_buffer = true;
                        buf_handle = Some(*n as i32);
                    }
                    _ => {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: buffer option must be boolean or integer".into(),
                        ));
                    }
                },
                b"remap" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'remap' must be boolean".into(),
                        ));
                    };
                    has_remap = true;
                    dict.noremap = !*b;
                    dict.present |= KM_BIT_NOREMAP;
                }
                b"noremap" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'noremap' must be boolean".into(),
                        ));
                    };
                    has_noremap = true;
                    if !has_remap {
                        dict.noremap = *b;
                        dict.present |= KM_BIT_NOREMAP;
                    }
                }
                b"silent" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'silent' must be boolean".into(),
                        ));
                    };
                    dict.silent = *b;
                    dict.present |= KM_BIT_SILENT;
                }
                b"nowait" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'nowait' must be boolean".into(),
                        ));
                    };
                    dict.nowait = *b;
                    dict.present |= KM_BIT_NOWAIT;
                }
                b"script" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'script' must be boolean".into(),
                        ));
                    };
                    dict.script = *b;
                    dict.present |= KM_BIT_SCRIPT;
                }
                b"expr" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'expr' must be boolean".into(),
                        ));
                    };
                    dict.expression = *b;
                    dict.present |= KM_BIT_EXPR;
                }
                b"unique" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'unique' must be boolean".into(),
                        ));
                    };
                    dict.unique = *b;
                    dict.present |= KM_BIT_UNIQUE;
                }
                b"replace_keycodes" => {
                    let SteelVal::BoolV(b) = v else {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'replace_keycodes' must be boolean".into(),
                        ));
                    };
                    has_replace_keycodes = true;
                    dict.replace_keycodes = *b;
                    dict.present |= KM_BIT_REPLACE_KEYCODES;
                }
                b"desc" => {
                    let b = extract_str_bytes(v, "keymap: 'desc' must be a string")?;
                    let slot = desc_buf.insert(StackCString::from_bytes(b));
                    dict.description = slot.as_api_string();
                    dict.present |= KM_BIT_DESC;
                }
                b"callback" => {
                    if !v.is_function() {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "keymap: 'callback' must be a procedure".into(),
                        ));
                    }
                    explicit_callback = Some(v);
                }
                _ => {}
            }
        }
    }
    if has_buf && has_buffer {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "Conflict: 'buf' not allowed with 'buffer'".into(),
        ));
    }
    let _ = has_noremap;
    if dict.expression && !has_replace_keycodes {
        dict.replace_keycodes = true;
        dict.present |= KM_BIT_REPLACE_KEYCODES;
    }

    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    let callback = if rhs_is_proc {
        Some(&args[2])
    } else {
        explicit_callback
    };
    for mode_c in &mut modes {
        if let Some(callback) = callback {
            // SAFETY: `err` is stack-owned; each mode registration gets its own callback ref.
            let id = unsafe { steel_to_keymap_ref(callback, &mut err) };
            if err.kind != -1 {
                // SAFETY: `err` is stack-owned.
                return Err(unsafe { api_error_to_steel(&mut err, c"callback".as_ptr().cast()) });
            }
            dict.callback = id;
            dict.present |= KM_BIT_CALLBACK;
        }
        // SAFETY: Stack strings, `KeymapOptions`, and `err` match the exact ABI types
        // of `entry_nvim_buf_set_keymap` / `nvim_set_keymap` and stay live for the call.
        unsafe {
            if let Some(buf) = buf_handle {
                crate::api::buffer::entry_nvim_buf_set_keymap(
                    LUA_INTERNAL_CALL,
                    buf,
                    mode_c.as_api_string(),
                    lhs_c.as_api_string(),
                    rhs_c.as_api_string(),
                    &mut dict,
                    &mut err,
                );
            } else {
                crate::api::vim::nvim_set_keymap(
                    LUA_INTERNAL_CALL,
                    mode_c.as_api_string(),
                    lhs_c.as_api_string(),
                    rhs_c.as_api_string(),
                    &mut dict,
                    &mut err,
                );
            }
        }
        if err.kind != -1 {
            // SAFETY: `err` is stack-owned.
            return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
        }
    }
    Ok(SteelVal::Void)
}

fn fast_keymap_del(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some((|| {
        if args.len() < 2 || args.len() > 3 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "keymap/del: expected 2 or 3 arguments (mode, lhs [opts])".into(),
            ));
        }
        if !crate::steel::is_deferred_safe() {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "E5560: nvim_del_keymap must not be called in a fast event context".into(),
            ));
        }
        let mut modes = Vec::with_capacity(1);
        collect_modes(&args[0], &mut modes)?;
        let lhs_bytes = extract_str_bytes(&args[1], "keymap/del: lhs must be a string")?;
        let mut lhs_c = StackCString::from_bytes(lhs_bytes);
        let mut buf_handle: Option<i32> = None;
        let mut has_buf = false;
        let mut has_buffer = false;
        if let Some(SteelVal::HashMapV(map)) = args.get(2) {
            for (k, v) in map.iter() {
                match extract_str_bytes(k, "") {
                    Ok(b"buf") => match v {
                        SteelVal::Void => {}
                        SteelVal::BoolV(false) => {
                            has_buf = true;
                            buf_handle = None;
                        }
                        SteelVal::IntV(n) => {
                            has_buf = true;
                            buf_handle = Some(*n as i32);
                        }
                        _ => {
                            return Err(SteelErr::new(
                                ErrorKind::TypeMismatch,
                                "keymap: buf option must be integer or false".into(),
                            ));
                        }
                    },
                    Ok(b"buffer") => match v {
                        SteelVal::Void => {}
                        SteelVal::BoolV(true) => {
                            has_buffer = true;
                            buf_handle = Some(0);
                        }
                        SteelVal::BoolV(false) => {
                            has_buffer = true;
                            buf_handle = None;
                        }
                        SteelVal::IntV(n) => {
                            has_buffer = true;
                            buf_handle = Some(*n as i32);
                        }
                        _ => {
                            return Err(SteelErr::new(
                                ErrorKind::TypeMismatch,
                                "keymap: buffer option must be boolean or integer".into(),
                            ));
                        }
                    },
                    _ => {}
                }
            }
        }
        if has_buf && has_buffer {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "Conflict: 'buf' not allowed with 'buffer'".into(),
            ));
        }
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        for mode_c in &mut modes {
            // SAFETY: Stack strings and `err` match the exact ABI types of
            // `entry_nvim_buf_del_keymap` / `nvim_del_keymap` and stay live for the call.
            unsafe {
                if let Some(buf) = buf_handle {
                    crate::api::buffer::entry_nvim_buf_del_keymap(
                        LUA_INTERNAL_CALL,
                        buf,
                        mode_c.as_api_string(),
                        lhs_c.as_api_string(),
                        &mut err,
                    );
                } else {
                    crate::api::vim::nvim_del_keymap(
                        LUA_INTERNAL_CALL,
                        mode_c.as_api_string(),
                        lhs_c.as_api_string(),
                        &mut err,
                    );
                }
            }
            if err.kind != -1 {
                // SAFETY: `err` is stack-owned.
                return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
            }
        }
        Ok(SteelVal::Void)
    })())
}

// ---------------------------------------------------------------------------
// 4. Direct variadic `fn/call` (zero `(apply vector args)` MutableVector!)
// ---------------------------------------------------------------------------

fn fast_fn_call(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    Some(fast_fn_call_inner(ctx, args))
}

fn fast_fn_call_inner(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "fn/call: expected at least 1 argument (name ...)".into(),
        ));
    }
    if !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: nvim_call_function must not be called in a fast event context".into(),
        ));
    }
    let name_bytes = extract_str_bytes(&args[0], "fn/call: function name must be a string")?;
    let call_args = &args[1..];
    if let (b"strlen", [SteelVal::StringV(text)]) = (name_bytes, call_args) {
        let bytes = steel_str_to_bytes(text.as_str());
        // Vimscript strlen counts bytes. Strings with NULs become blobs at the API boundary.
        if !bytes.contains(&0) {
            return Ok(SteelVal::IntV(bytes.len() as isize));
        }
    }

    let _vm_guard = crate::steel::push_vm_core(ctx);
    let mut name_c = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    if call_args.len() > 20 {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "Function called with too many arguments".to_string(),
        ));
    }

    // RAII guard for initialized Vimscript `Value` slots so early error returns never leak.
    struct TypvalSlots {
        slots: [MaybeUninit<crate::value::Value>; 21],
        len: usize,
    }
    impl Drop for TypvalSlots {
        fn drop(&mut self) {
            for i in (0..self.len).rev() {
                // SAFETY: Slots `0..self.len` were initialized with valid `Value`s.
                unsafe {
                    crate::value::typval_retired::entry_tv_clear(self.slots[i].as_mut_ptr());
                }
            }
        }
    }

    struct TypvalReturn(crate::value::Value);
    impl Drop for TypvalReturn {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an initialized `Value` returned by `call_function_typvals`.
            unsafe {
                crate::value::typval_retired::entry_tv_clear(&mut self.0);
            }
        }
    }

    let mut values = TypvalSlots {
        slots: [const { MaybeUninit::uninit() }; 21],
        len: 0,
    };
    let mut arena: Option<ArenaGuard> = None;

    for v in call_args {
        let tv = match v {
            SteelVal::Void => crate::value::Value {
                kind: 8,
                lock: 0,
                data: crate::value::Payload { small: 0 },
            },
            SteelVal::BoolV(b) => crate::value::Value {
                kind: 7,
                lock: 0,
                data: crate::value::Payload {
                    small: i32::from(*b),
                },
            },
            SteelVal::IntV(n) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload { number: *n as i64 },
            },
            SteelVal::NumV(f) => crate::value::Value {
                kind: 6,
                lock: 0,
                data: crate::value::Payload { float: *f },
            },
            SteelVal::StringV(s) => {
                let bytes = steel_str_to_bytes(s.as_str());
                // SAFETY: `bytes` is valid for `bytes.len()` bytes; `reovim_decode_string`
                // copies into an owned `VAR_STRING` (or `VAR_BLOB` if embedded NUL).
                unsafe {
                    crate::value::decode::reovim_decode_string(
                        crate::api::helpers::helpers_hf::decode(),
                        bytes.as_ptr().cast_mut(),
                        bytes.len(),
                        false,
                        false,
                    )
                }
            }
            _ => {
                let arena_guard = arena.get_or_insert_with(ArenaGuard::new);
                // SAFETY: `arena_guard` and `err` are stack-owned.
                let obj = unsafe { steel_to_object(v, arena_guard.as_mut_ptr(), &mut err) };
                if err.kind != -1 {
                    // SAFETY: `err` is stack-owned.
                    return Err(unsafe { api_error_to_steel(&mut err, c"args".as_ptr().cast()) });
                }
                let mut tv = MaybeUninit::<crate::value::Value>::uninit();
                // SAFETY: `obj` is arena-backed and live; `tv` is writable uninitialized memory.
                unsafe {
                    crate::api::converter::reovim_api_object_to_vim(
                        &raw const crate::api::helpers::reovim_api_helpers_host,
                        obj,
                        tv.as_mut_ptr(),
                        &mut err,
                    );
                }
                if err.kind != -1 {
                    // SAFETY: `err` is stack-owned.
                    return Err(unsafe { api_error_to_steel(&mut err, c"args".as_ptr().cast()) });
                }
                // SAFETY: `reovim_api_object_to_vim` initialized `tv`.
                unsafe { tv.assume_init() }
            }
        };
        values.slots[values.len].write(tv);
        values.len += 1;
    }
    // Vimscript builtins detect omitted optional arguments by checking
    // `argvars[i].v_type == VAR_UNKNOWN` (`kind == 0`) at `values[values.len]`.
    values.slots[values.len].write(crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    });

    let mut ret_tv = TypvalReturn(crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    });

    // SAFETY: `name_c` is NUL-terminated, `values.slots[..values.len]` are initialized `Value`s,
    // `ret_tv.0` is writable, and `err` is stack-owned with `kind == -1`.
    unsafe {
        crate::api::vimscript::call_function_typvals(
            name_c.as_api_string(),
            values.slots.as_mut_ptr().cast::<crate::value::Value>(),
            values.len,
            ptr::null_mut(),
            &mut ret_tv.0,
            &mut err,
        );
    }
    if err.kind != -1 {
        // SAFETY: `err` is stack-owned.
        return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
    }

    // Fast scalar return conversion directly from `Value`, avoiding `Arena` + `ApiObject`.
    // SAFETY: `ret_tv.0` is a live `Value` returned by `call_function_typvals` on the main thread.
    let val = unsafe {
        match ret_tv.0.kind {
            1 => SteelVal::IntV(ret_tv.0.data.number as isize),
            6 => SteelVal::NumV(ret_tv.0.data.float),
            7 if matches!(ret_tv.0.data.small, 0 | 1) => SteelVal::BoolV(ret_tv.0.data.small != 0),
            8 if ret_tv.0.data.small == 0 => SteelVal::Void,
            2 => {
                let p = ret_tv.0.data.string.cast_const();
                if p.is_null() {
                    SteelVal::StringV("".into())
                } else {
                    let len = crate::garray::string_len(p);
                    let bytes = core::slice::from_raw_parts(p, len);
                    SteelVal::StringV(bytes_to_steel_string(bytes))
                }
            }
            _ => {
                let arena_guard = arena.get_or_insert_with(ArenaGuard::new);
                let obj = crate::api::converter::vim_to_object(
                    &crate::api::helpers::reovim_api_helpers_host,
                    &mut ret_tv.0,
                    arena_guard.as_mut_ptr(),
                    false,
                );
                object_to_steel(&obj)
            }
        }
    };
    Ok(val)
}

// ---------------------------------------------------------------------------
// 4. Non-throwing scoped variable try-get / try-del + overlong-line scanner
// ---------------------------------------------------------------------------

#[inline]
fn clear_and_false(err: &mut ApiError) -> SteelVal {
    // SAFETY: `err` is caller-owned and initialized.
    unsafe { api_helpers::api_clear_error(err) };
    SteelVal::BoolV(false)
}

#[inline]
fn extract_handle_arg(args: &[SteelVal], idx: usize, fn_name: &str) -> Result<i32, SteelErr> {
    match args.get(idx) {
        None | Some(SteelVal::BoolV(false)) => Ok(0),
        Some(SteelVal::IntV(n)) => Ok(*n as i32),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{fn_name}: expected integer handle"),
        )),
    }
}

fn fast_g_try_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-g-try-get: name must be a string")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut arena = ArenaGuard::new();
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error and arena.
    let obj = unsafe {
        crate::api::vim::nvim_get_var(name.as_api_string(), arena.as_mut_ptr(), &mut err)
    };
    if err.kind != -1 {
        return Ok(clear_and_false(&mut err));
    }
    // SAFETY: `obj` is valid until `arena` drops.
    Ok(unsafe { object_to_steel(&obj) })
}

fn fast_g_try_del(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-g-try-del: name must be a string")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error.
    unsafe {
        crate::api::vim::nvim_del_var(name.as_api_string(), &mut err);
        if err.kind != -1 {
            api_helpers::api_clear_error(&mut err);
        }
    }
    Ok(SteelVal::Void)
}

fn fast_b_try_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-b-try-get: name must be a string")?;
    let buf = extract_handle_arg(args, 1, "fast-b-try-get")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut arena = ArenaGuard::new();
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error and arena.
    let obj = unsafe {
        crate::api::buffer::entry_nvim_buf_get_var(
            buf,
            name.as_api_string(),
            arena.as_mut_ptr(),
            &mut err,
        )
    };
    if err.kind != -1 {
        return Ok(clear_and_false(&mut err));
    }
    // SAFETY: `obj` is valid until `arena` drops.
    Ok(unsafe { object_to_steel(&obj) })
}

fn fast_b_try_del(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-b-try-del: name must be a string")?;
    let buf = extract_handle_arg(args, 1, "fast-b-try-del")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error.
    unsafe {
        crate::api::buffer::entry_nvim_buf_del_var(buf, name.as_api_string(), &mut err);
        if err.kind != -1 {
            api_helpers::api_clear_error(&mut err);
        }
    }
    Ok(SteelVal::Void)
}

fn fast_w_try_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-w-try-get: name must be a string")?;
    let win = extract_handle_arg(args, 1, "fast-w-try-get")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut arena = ArenaGuard::new();
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error and arena.
    let obj = unsafe {
        crate::api::window::entry_nvim_win_get_var(
            win,
            name.as_api_string(),
            arena.as_mut_ptr(),
            &mut err,
        )
    };
    if err.kind != -1 {
        return Ok(clear_and_false(&mut err));
    }
    // SAFETY: `obj` is valid until `arena` drops.
    Ok(unsafe { object_to_steel(&obj) })
}

fn fast_w_try_del(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name_bytes = extract_str_bytes(&args[0], "fast-w-try-del: name must be a string")?;
    let win = extract_handle_arg(args, 1, "fast-w-try-del")?;
    let mut name = StackCString::from_bytes(name_bytes);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: runs on the main editor thread with stack-owned error.
    unsafe {
        crate::api::window::entry_nvim_win_del_var(win, name.as_api_string(), &mut err);
        if err.kind != -1 {
            api_helpers::api_clear_error(&mut err);
        }
    }
    Ok(SteelVal::Void)
}

fn fast_buf_has_overlong_line(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::IntV(buf) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fast-buf-has-overlong-line?: buf must be an integer".into(),
        ));
    };
    let SteelVal::IntV(start) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fast-buf-has-overlong-line?: start must be an integer".into(),
        ));
    };
    let SteelVal::IntV(end) = &args[2] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fast-buf-has-overlong-line?: end must be an integer".into(),
        ));
    };
    let SteelVal::IntV(max_bytes) = &args[3] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fast-buf-has-overlong-line?: max_bytes must be an integer".into(),
        ));
    };
    if *max_bytes < 0 {
        return Ok(SteelVal::BoolV(true));
    }
    // SAFETY: runs on the main editor thread.
    let found = unsafe {
        crate::api::buffer::has_overlong_line_steel(
            *buf as i32,
            *start as i64,
            *end as i64,
            *max_bytes as usize,
        )
    };
    Ok(SteelVal::BoolV(found))
}

// ---------------------------------------------------------------------------
// BuiltInModule `"rvim/fast"`
// ---------------------------------------------------------------------------

pub(crate) fn build_fast_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/fast");
    crate::steel::api::register_native_rows(
        &mut module,
        &[
            (
                "fast-o-get",
                &[],
                BuiltInFunctionType::Reference(fast_o_get),
                Arity::Exact(1),
            ),
            (
                "fast-o-set",
                &[],
                BuiltInFunctionType::Context(fast_o_set),
                Arity::Exact(2),
            ),
            (
                "fast-bo-get",
                &[],
                BuiltInFunctionType::Reference(fast_bo_get),
                Arity::Range(1, 2),
            ),
            (
                "fast-bo-set",
                &[],
                BuiltInFunctionType::Context(fast_bo_set),
                Arity::Range(2, 3),
            ),
            (
                "fast-wo-get",
                &[],
                BuiltInFunctionType::Reference(fast_wo_get),
                Arity::Range(1, 2),
            ),
            (
                "fast-wo-set",
                &[],
                BuiltInFunctionType::Context(fast_wo_set),
                Arity::Range(2, 3),
            ),
            (
                "fast-opt-get",
                &[],
                BuiltInFunctionType::Reference(fast_opt_get),
                Arity::Range(1, 2),
            ),
            (
                "fast-opt-set",
                &[],
                BuiltInFunctionType::Context(fast_opt_set),
                Arity::Range(2, 3),
            ),
            (
                "fast-keymap-set",
                &[],
                BuiltInFunctionType::Context(fast_keymap_set),
                Arity::Range(3, 4),
            ),
            (
                "fast-keymap-del",
                &[],
                BuiltInFunctionType::Context(fast_keymap_del),
                Arity::Range(2, 3),
            ),
            (
                "fast-fn-call",
                &[],
                BuiltInFunctionType::Context(fast_fn_call),
                Arity::AtLeast(1),
            ),
        ],
    );
    crate::steel::api::register_reference_fns(
        &mut module,
        &[
            (
                "fast-g-try-get",
                fast_g_try_get as fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
                Arity::Exact(1),
            ),
            ("fast-g-try-del", fast_g_try_del, Arity::Exact(1)),
            ("fast-b-try-get", fast_b_try_get, Arity::Range(1, 2)),
            ("fast-b-try-del", fast_b_try_del, Arity::Range(1, 2)),
            ("fast-w-try-get", fast_w_try_get, Arity::Range(1, 2)),
            ("fast-w-try-del", fast_w_try_del, Arity::Range(1, 2)),
            (
                "fast-buf-has-overlong-line?",
                fast_buf_has_overlong_line,
                Arity::Exact(4),
            ),
        ],
    );
    module
}
