//! Safe Steel equivalents for the 20 LuaJIT `ffi.C` plugin symbols (`rvim/ffi`).
//!
//! Gives Steel plugins direct, memory-safe access to every internal editor state and
//! helper that Lua plugins historically reached via `ffi.cdef` / `ffi.C.*`.

#![allow(dead_code)]

use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr;
use std::collections::HashMap;

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::SteelHashMap;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::decoration::ApiError;
use crate::steel::convert::api_error_to_steel;

const ERROR_NONE: i32 = -1;

// Managed byte-buffer table backing `ffi/xmalloc` and `ffi/xfree` safely without raw pointers.
thread_local! {
    static MANAGED_BUFFERS: RefCell<(i64, HashMap<i64, Vec<u8>>)> =
        RefCell::new((1, HashMap::new()));
}

fn ffi_cancel_redo(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `CancelRedo` resets redo state safely.
    unsafe { crate::input::buffer::retired::CancelRedo() };
    Ok(SteelVal::Void)
}

fn ffi_columns(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `Columns` is an aligned `i32` global.
    let v = unsafe { *(&raw const crate::startup::globals_retired::Columns).cast::<i32>() };
    Ok(SteelVal::IntV(v as isize))
}

fn ffi_rows(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `Rows` is an aligned `i32` global.
    let v = unsafe { *(&raw const crate::startup::globals_retired::Rows).cast::<i32>() };
    Ok(SteelVal::IntV(v as isize))
}

fn ffi_state(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `State` is an aligned `i32` global.
    let v = unsafe { *(&raw const crate::startup::globals_retired::State).cast::<i32>() };
    Ok(SteelVal::IntV(v as isize))
}

fn ffi_block_autocmds(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; increments the autocmd block depth counter.
    unsafe { crate::autocmd::block_autocmds() };
    Ok(SteelVal::Void)
}

fn ffi_unblock_autocmds(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; decrements the autocmd block depth counter.
    unsafe { crate::autocmd::unblock_autocmds() };
    Ok(SteelVal::Void)
}

fn ffi_display_tick(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `display_tick` is an aligned `u64` global.
    let v = unsafe { *(&raw const crate::startup::globals_retired::display_tick).cast::<u64>() };
    Ok(SteelVal::IntV(v as isize))
}

fn ffi_next_namespace_id(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; `next_namespace_id` is an aligned `i32` global.
    let v =
        unsafe { *(&raw const crate::startup::globals_retired::next_namespace_id).cast::<i32>() };
    Ok(SteelVal::IntV(v as isize))
}

fn ffi_curbuf(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; returns the current buffer handle (`nvim_get_current_buf`).
    let h = unsafe { crate::api::vim::nvim_get_current_buf() };
    Ok(SteelVal::IntV(h as isize))
}

fn ffi_curwin(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    // SAFETY: Main editor thread; returns the current window handle (`nvim_get_current_win`).
    let h = unsafe { crate::api::vim::nvim_get_current_win() };
    Ok(SteelVal::IntV(h as isize))
}

fn resolve_buffer_ptr(handle: i32) -> Result<*mut c_void, SteelErr> {
    let mut err = ApiError {
        kind: ERROR_NONE,
        message: ptr::null_mut(),
    };
    // SAFETY: Main editor thread; `err` is stack-owned and matches `entry_find_buffer_by_handle`.
    let buf =
        unsafe { crate::api::helpers::entry_find_buffer_by_handle(handle, (&raw mut err).cast()) };
    if err.kind != ERROR_NONE || buf.is_null() {
        // SAFETY: `err` is stack-owned.
        return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
    }
    Ok(buf)
}

fn resolve_window_ptr(handle: i32) -> Result<*mut c_void, SteelErr> {
    let mut err = ApiError {
        kind: ERROR_NONE,
        message: ptr::null_mut(),
    };
    // SAFETY: Main editor thread; `err` is stack-owned and matches `entry_find_window_by_handle`.
    let win =
        unsafe { crate::api::helpers::entry_find_window_by_handle(handle, (&raw mut err).cast()) };
    if err.kind != ERROR_NONE || win.is_null() {
        // SAFETY: `err` is stack-owned.
        return Err(unsafe { api_error_to_steel(&mut err, ptr::null()) });
    }
    Ok(win)
}

fn ffi_find_buffer_by_handle(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [handle_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/find-buffer-by-handle: expected 1 argument (handle)".into(),
        ));
    };
    let SteelVal::IntV(h) = handle_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/find-buffer-by-handle: handle must be an integer".into(),
        ));
    };
    let _buf = resolve_buffer_ptr(*h as i32)?;
    let resolved = if *h == 0 {
        // SAFETY: Main editor thread.
        unsafe { crate::api::vim::nvim_get_current_buf() as isize }
    } else {
        *h
    };
    Ok(SteelVal::IntV(resolved))
}

fn ffi_find_window_by_handle(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [handle_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/find-window-by-handle: expected 1 argument (handle)".into(),
        ));
    };
    let SteelVal::IntV(h) = handle_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/find-window-by-handle: handle must be an integer".into(),
        ));
    };
    let _win = resolve_window_ptr(*h as i32)?;
    let resolved = if *h == 0 {
        // SAFETY: Main editor thread.
        unsafe { crate::api::vim::nvim_get_current_win() as isize }
    } else {
        *h
    };
    Ok(SteelVal::IntV(resolved))
}

fn ffi_fold_info(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [win_val, lnum_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/fold-info: expected 2 arguments (win lnum)".into(),
        ));
    };
    let (SteelVal::IntV(win_h), SteelVal::IntV(lnum)) = (win_val, lnum_val) else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/fold-info: win and lnum must be integers".into(),
        ));
    };
    let wp = resolve_window_ptr(*win_h as i32)?;
    // SAFETY: `wp` is a validated `win_T *` from `resolve_window_ptr`.
    let info = unsafe { crate::fold::retired::entry_fold_info(wp, *lnum as i32) };
    let mut map = SteelMap::new();
    map.insert(
        SteelVal::StringV("start".into()),
        SteelVal::IntV(info.line as isize),
    );
    map.insert(
        SteelVal::StringV("level".into()),
        SteelVal::IntV(info.level as isize),
    );
    map.insert(
        SteelVal::StringV("llevel".into()),
        SteelVal::IntV(info.low_level as isize),
    );
    map.insert(
        SteelVal::StringV("lines".into()),
        SteelVal::IntV(info.lines as isize),
    );
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
}

fn ffi_ml_get_buf(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [buf_val, lnum_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/ml-get-buf: expected 2 arguments (buf lnum)".into(),
        ));
    };
    let (SteelVal::IntV(buf_h), SteelVal::IntV(lnum)) = (buf_val, lnum_val) else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/ml-get-buf: buf and lnum must be integers".into(),
        ));
    };
    let bp = resolve_buffer_ptr(*buf_h as i32)?;
    // SAFETY: `bp` is a validated `buf_T *`; `ml_get_buf` returns a NUL-terminated line pointer.
    let line = unsafe {
        let p = crate::storage::memline::native::ml_get_buf(bp, *lnum as i32);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p.cast()).to_string_lossy().into_owned()
        }
    };
    Ok(SteelVal::StringV(line.into()))
}

fn ffi_utf_ptr2len(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [s_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/utf-ptr2len: expected 1 argument (str)".into(),
        ));
    };
    let SteelVal::StringV(s) = s_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/utf-ptr2len: argument must be a string".into(),
        ));
    };
    let mut buf = Vec::with_capacity(s.len() + 1);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    // SAFETY: `buf` is NUL-terminated.
    let n = unsafe { crate::value::mbyte::retired::utf_ptr2len(buf.as_ptr()) };
    Ok(SteelVal::IntV(n as isize))
}

fn ffi_win_col_off(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [win_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/win-col-off: expected 1 argument (win)".into(),
        ));
    };
    let SteelVal::IntV(win_h) = win_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/win-col-off: win must be an integer".into(),
        ));
    };
    let wp = resolve_window_ptr(*win_h as i32)?;
    // SAFETY: `wp` is a validated `win_T *` from `resolve_window_ptr`.
    let off = unsafe { crate::cursor::viewport::win_col_off(wp) };
    Ok(SteelVal::IntV(off as isize))
}

fn ffi_channel_close(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/channel-close: expected 1 or 2 arguments (id [part])".into(),
        ));
    }
    let SteelVal::IntV(id) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/channel-close: id must be an integer".into(),
        ));
    };
    let part = match args.get(1) {
        None | Some(SteelVal::Void) => 0i32,
        Some(SteelVal::IntV(p)) => *p as i32,
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "ffi/channel-close: part must be an integer".into(),
            ));
        }
    };
    let mut err_ptr: *const u8 = ptr::null();
    // SAFETY: Main editor thread; `err_ptr` receives a static/NUL-terminated error message on failure.
    let ok =
        unsafe { crate::event::channel::retired::channel_close(id as u64, part, &mut err_ptr) };
    let err_val = if !ok && !err_ptr.is_null() {
        // SAFETY: `err_ptr` is a valid NUL-terminated error string from `channel_close`.
        let msg = unsafe { CStr::from_ptr(err_ptr.cast()) }
            .to_string_lossy()
            .into_owned();
        SteelVal::StringV(msg.into())
    } else {
        SteelVal::BoolV(false)
    };
    Ok(SteelVal::ListV(vec![SteelVal::BoolV(ok), err_val].into()))
}

fn ffi_build_stl_str_hl(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 || args.len() > 4 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/build-stl-str-hl: expected 2 to 4 arguments (win fmt [fillchar [maxwidth]])"
                .into(),
        ));
    }
    let SteelVal::IntV(win_h) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/build-stl-str-hl: win must be an integer".into(),
        ));
    };
    let SteelVal::StringV(fmt) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/build-stl-str-hl: fmt must be a string".into(),
        ));
    };
    let fillchar = match args.get(2) {
        None | Some(SteelVal::Void) => b' ' as i32,
        Some(SteelVal::IntV(c)) => *c as i32,
        Some(SteelVal::StringV(s)) => s.chars().next().map(|c| c as i32).unwrap_or(b' ' as i32),
        Some(_) => b' ' as i32,
    };
    let maxwidth = match args.get(3) {
        None | Some(SteelVal::Void) => 0i32,
        Some(SteelVal::IntV(w)) => *w as i32,
        Some(_) => 0i32,
    };

    let wp = resolve_window_ptr(win_h as i32)?;
    let mut fmt_buf = Vec::with_capacity(fmt.len() + 1);
    fmt_buf.extend_from_slice(fmt.as_bytes());
    fmt_buf.push(0);
    let mut out_buf = vec![0u8; 4096];

    // SAFETY: `wp` is a validated `win_T *`, `out_buf` has 4096 bytes, `fmt_buf` is NUL-terminated.
    let width = unsafe {
        crate::statusline::retired::build_stl_str_hl(
            wp,
            out_buf.as_mut_ptr(),
            out_buf.len(),
            fmt_buf.as_mut_ptr(),
            -1,
            0,
            fillchar as u32,
            maxwidth,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    let nul_pos = out_buf
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(out_buf.len());
    let rendered = String::from_utf8_lossy(&out_buf[..nul_pos]).into_owned();

    let mut map = SteelMap::new();
    map.insert(
        SteelVal::StringV("str".into()),
        SteelVal::StringV(rendered.into()),
    );
    map.insert(
        SteelVal::StringV("width".into()),
        SteelVal::IntV(width as isize),
    );
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
}

fn ffi_xmalloc(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [size_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/xmalloc: expected 1 argument (size)".into(),
        ));
    };
    let SteelVal::IntV(size) = size_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/xmalloc: size must be an integer".into(),
        ));
    };
    if *size < 0 {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "ffi/xmalloc: size must be non-negative".into(),
        ));
    }
    let handle = MANAGED_BUFFERS.with_borrow_mut(|(next_id, map)| {
        let id = *next_id;
        *next_id += 1;
        map.insert(id, vec![0u8; *size as usize]);
        id
    });
    Ok(SteelVal::IntV(handle as isize))
}

fn ffi_xfree(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [handle_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ffi/xfree: expected 1 argument (handle)".into(),
        ));
    };
    let SteelVal::IntV(handle) = handle_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ffi/xfree: handle must be an integer".into(),
        ));
    };
    MANAGED_BUFFERS.with_borrow_mut(|(_, map)| {
        map.remove(&(*handle as i64));
    });
    Ok(SteelVal::Void)
}

pub(crate) fn build_ffi_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/ffi");
    for &(name, func, arity) in &[
        (
            "ffi/cancel-redo",
            ffi_cancel_redo as fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
            Arity::Exact(0),
        ),
        ("ffi/columns", ffi_columns, Arity::Exact(0)),
        ("ffi/rows", ffi_rows, Arity::Exact(0)),
        ("ffi/state", ffi_state, Arity::Exact(0)),
        ("ffi/block-autocmds", ffi_block_autocmds, Arity::Exact(0)),
        (
            "ffi/unblock-autocmds",
            ffi_unblock_autocmds,
            Arity::Exact(0),
        ),
        (
            "ffi/build-stl-str-hl",
            ffi_build_stl_str_hl,
            Arity::Range(2, 4),
        ),
        ("ffi/channel-close", ffi_channel_close, Arity::Range(1, 2)),
        ("ffi/curbuf", ffi_curbuf, Arity::Exact(0)),
        ("ffi/curwin", ffi_curwin, Arity::Exact(0)),
        ("ffi/display-tick", ffi_display_tick, Arity::Exact(0)),
        (
            "ffi/find-buffer-by-handle",
            ffi_find_buffer_by_handle,
            Arity::Exact(1),
        ),
        (
            "ffi/find-window-by-handle",
            ffi_find_window_by_handle,
            Arity::Exact(1),
        ),
        ("ffi/fold-info", ffi_fold_info, Arity::Exact(2)),
        ("ffi/ml-get-buf", ffi_ml_get_buf, Arity::Exact(2)),
        (
            "ffi/next-namespace-id",
            ffi_next_namespace_id,
            Arity::Exact(0),
        ),
        ("ffi/utf-ptr2len", ffi_utf_ptr2len, Arity::Exact(1)),
        ("ffi/win-col-off", ffi_win_col_off, Arity::Exact(1)),
        ("ffi/xmalloc", ffi_xmalloc, Arity::Exact(1)),
        ("ffi/xfree", ffi_xfree, Arity::Exact(1)),
    ] {
        module.register_native_fn_definition(NativeFunctionDefinition {
            name,
            aliases: &[],
            func: BuiltInFunctionType::Reference(func),
            arity,
            doc: None,
            is_const: false,
            signature: None,
        });
    }
    module
}
