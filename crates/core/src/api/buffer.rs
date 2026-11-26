//! Buffer APIs compose storage, undo, marks and notifications in Native order.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::autocmd::retired::{aucmd_prepbuf, aucmd_restbuf};
use crate::command::ex_cmds_retired::reovim_write_host;
use crate::ffi::libc_ext::strchr;
use crate::input::mapping::retired::reovim_mapping_host;
use crate::storage::change::retired::reovim_storage_view_host;
use crate::storage::memline::native::REOVIM_MEMLINE_HOST as reovim_memline_host;
use crate::storage::undo::retired::reovim_storage_undo_host;
use crate::value::marks::retired::reovim_mark_host;
use crate::value::operators::retired::get_region_bytecount;
use crate::value::window::eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;
use crate::{
    allocation::{self, Arena},
    command::write_commands,
    cursor,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    extmark,
    input::mapping,
    lua::converter::executor,
    storage::{change, memline, undo, updates},
    value::{
        self,
        mbyte::Position,
        window::{self, WindowHost},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
const LUA_BUF_ATTACH_CHANNEL: u64 = (1 << 63) + 1;
pub(crate) const STEEL_BUF_ATTACH_CHANNEL: u64 = (1 << 63) + 2;

#[repr(C)]
pub struct AttachOptions {
    pub present: u64,
    pub on_lines: i32,
    pub on_bytes: i32,
    pub on_changedtick: i32,
    pub on_detach: i32,
    pub on_reload: i32,
    pub utf_sizes: bool,
    pub preview: bool,
}
#[repr(C)]
pub struct DeleteOptions {
    pub present: u64,
    pub force: bool,
    pub unload: bool,
}
unsafe fn lua_createtable(state: *mut c_void, array: i32, record: i32) {
    unsafe { crate::ffi::luajit::lua_createtable(state.cast(), array, record) }
}
unsafe fn lua_pushlstring(state: *mut c_void, text: *const u8, len: usize) {
    unsafe { crate::ffi::luajit::lua_pushlstring(state.cast(), text, len) }
}
unsafe fn lua_rawseti(state: *mut c_void, index: i32, key: i32) {
    unsafe { crate::ffi::luajit::lua_rawseti(state.cast(), index, key) }
}
unsafe fn read<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { p.byte_add(o).cast::<T>().read() }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn find(id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            id,
            e,
        )
    }
}
unsafe fn error(e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&crate::api::helpers::reovim_api_helpers_host, e, 0, text) }
}
unsafe fn invalid(e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&crate::api::helpers::reovim_api_helpers_host, e, 1, text) }
}
unsafe fn range(e: *mut Error, name: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            e,
            name.as_ptr().cast(),
            c"out of range".as_ptr().cast(),
            0,
            false,
        )
    }
}
unsafe fn loaded(b: *mut c_void) -> bool {
    unsafe { !read::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE).is_null() }
}
unsafe fn ensure_loaded(id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return b;
        }
        if !loaded(b)
            && !window::reovim_buf_ensure_loaded(
                b,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        {
            error(e, b"Failed to load buffer");
            return ptr::null_mut();
        }
        b
    }
}
unsafe fn count(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            0
        } else {
            read::<i32>(b, crate::value::window::BUF_LINES) as i64
        }
    }
}
unsafe fn attach(c: u64, id: i32, send: bool, opts: *mut AttachOptions, e: *mut Error) -> bool {
    unsafe {
        let engine = if c == STEEL_BUF_ATTACH_CHANNEL {
            crate::script::ScriptEngine::Steel
        } else {
            crate::script::ScriptEngine::Lua
        };
        let local = matches!(c, LUA_BUF_ATTACH_CHANNEL | STEEL_BUF_ATTACH_CHANNEL);
        let mut cb = updates::Callbacks {
            lines: -2i32,
            bytes: -2i32,
            tick: -2i32,
            detach: -2i32,
            reload: -2i32,
            utf_sizes: false,
            preview: false,
            engine,
        };
        if local {
            let refs = [
                ptr::addr_of_mut!((*opts).on_lines),
                ptr::addr_of_mut!((*opts).on_bytes),
                ptr::addr_of_mut!((*opts).on_changedtick),
                ptr::addr_of_mut!((*opts).on_detach),
                ptr::addr_of_mut!((*opts).on_reload),
            ];
            let dest = [
                &mut cb.lines,
                &mut cb.bytes,
                &mut cb.tick,
                &mut cb.detach,
                &mut cb.reload,
            ];
            for i in 0..5 {
                if (*opts).present & [1u64 << 3, 1 << 2, 1 << 7, 1 << 5, 1 << 6][i] != 0 {
                    *dest[i] = *refs[i];
                    *refs[i] = -2i32;
                }
            }
            cb.utf_sizes = (*opts).utf_sizes;
            cb.preview = (*opts).preview;
        }
        let b = find(id, e);
        let host = &raw const updates::reovim_storage_update_host;
        let attached = !b.is_null()
            && updates::reovim_update_register(
                b,
                if local { LUA_BUF_ATTACH_CHANNEL } else { c },
                cb,
                send,
                host,
            );
        if !attached && local {
            updates::reovim_update_free_callback(cb, host);
        }
        attached
    }
}
unsafe fn detach(c: u64, id: i32, e: *mut Error) -> bool {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return false;
        }
        updates::reovim_update_unregister(b, c, &raw const updates::reovim_storage_update_host);
        true
    }
}
unsafe fn init_lines(state: *mut c_void, a: *mut Array, size: usize, arena: *mut Arena) {
    unsafe {
        if !state.is_null() {
            lua_createtable(state, size as i32, 0);
        } else {
            *a = helpers::reovim_api_arena_array(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                arena,
                size,
            );
        }
    }
}
// Keep the replacement-only stack frame out of ordinary line reads.
#[inline(never)]
unsafe fn push_replaced_line(state: *mut c_void, s: *const u8, len: usize, first: usize) {
    unsafe {
        let mut inline = mem::MaybeUninit::<[u8; 4097]>::uninit();
        let tmp = if len <= 4096 {
            let p = inline.as_mut_ptr().cast::<u8>();
            if first == len - 1 {
                // strchr already proves every preceding byte is non-NUL.
                ptr::copy_nonoverlapping(s, p, len);
                *p.add(first) = 0;
            } else {
                let prefix = helpers::bytes(s).len().min(len);
                ptr::copy_nonoverlapping(s, p, first);
                // Copy and translate together; preserve bytes after the original first NUL.
                let input = core::slice::from_raw_parts(s.add(first), prefix - first);
                let output = core::slice::from_raw_parts_mut(p.add(first), prefix - first);
                for (dst, &src) in output.iter_mut().zip(input) {
                    *dst = if src == b'\n' { 0 } else { src };
                }
                ptr::copy_nonoverlapping(s.add(prefix), p.add(prefix), len - prefix);
            }
            *p.add(len) = 0;
            p
        } else {
            let p = allocation::reovim_xmemdupz(
                s.cast(),
                len,
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast::<u8>();
            let prefix = helpers::bytes(p).len();
            *p.add(first) = 0;
            crate::text::reovim_text_memsub(p.add(first + 1), b'\n' as _, 0, prefix - first - 1);
            p
        };
        lua_pushlstring(state, tmp, len);
        if len > 4096 {
            allocation::reovim_xfree(tmp.cast(), crate::api::helpers::helpers_hf::allocation());
        }
    }
}
unsafe fn push_line(
    state: *mut c_void,
    a: *mut Array,
    s: *const u8,
    len: usize,
    idx: i32,
    replace: bool,
    arena: *mut Arena,
) {
    unsafe {
        if !state.is_null() {
            let first = if s.is_null() || !replace || len == 0 {
                len
            } else if len <= 32 {
                core::slice::from_raw_parts(s, len)
                    .iter()
                    .position(|&byte| matches!(byte, 0 | b'\n'))
                    .filter(|&i| *s.add(i) == b'\n')
                    .unwrap_or(len)
            } else {
                let newline = strchr(s, i32::from(b'\n'));
                if newline.is_null() {
                    len
                } else {
                    newline.offset_from(s) as usize
                }
            };
            if first < len {
                push_replaced_line(state, s, len, first);
            } else {
                lua_pushlstring(state, s, len);
            }
            lua_rawseti(state, -2, idx + 1);
        } else {
            let mut text = helpers::empty_string();
            if len > 0 {
                text = helpers::reovim_api_arena_string(
                    &raw const crate::api::helpers::reovim_api_helpers_host,
                    arena,
                    String {
                        data: s.cast_mut(),
                        size: len,
                    },
                );
                if replace {
                    if len < 16 {
                        // Preserve the original first-NUL boundary while translating
                        // short lines in one pass instead of scanning and calling out.
                        for byte in core::slice::from_raw_parts_mut(text.data, len) {
                            if *byte == 0 {
                                break;
                            }
                            if *byte == b'\n' {
                                *byte = 0;
                            }
                        }
                    } else {
                        let first = strchr(text.data, i32::from(b'\n'));
                        if !first.is_null() {
                            // Both searches stop at the original first NUL.
                            if strchr(first.add(1), i32::from(b'\n')).is_null() {
                                *first = 0;
                            } else {
                                let prefix = helpers::bytes(text.data).len();
                                for byte in core::slice::from_raw_parts_mut(text.data, prefix) {
                                    *byte = if *byte == b'\n' { 0 } else { *byte };
                                }
                            }
                        }
                    }
                }
            }
            (*a).items.add((*a).size).write(Object {
                kind: 4,
                data: ApiData { string: text },
            });
            (*a).size += 1;
        }
    }
}
unsafe fn collect(
    b: *mut c_void,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    a: *mut Array,
    state: *mut c_void,
    arena: *mut Arena,
) {
    unsafe {
        for i in 0..n {
            let line = start + i as i32;
            let s = memline::reovim_ml_get_buf(
                b,
                line,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            );
            let len = memline::reovim_ml_get_length(
                b,
                line,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            ) as usize;
            push_line(state, a, s, len, idx + i as i32, replace, arena);
        }
    }
}
#[inline]
unsafe fn lines_range(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    e: *mut Error,
) -> Option<(*mut c_void, i32, usize)> {
    // SAFETY: the caller owns the API error slot and runs on the editor thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            return None;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            start,
            true,
            &mut oob,
        );
        let end = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            end,
            true,
            &mut oob,
        );
        if strict && oob {
            invalid(e, b"Index out of bounds");
            return None;
        }
        if start >= end {
            return None;
        }
        Some((b, start as i32, (end - start) as usize))
    }
}
unsafe fn get_lines(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    arena: *mut Arena,
    state: *mut c_void,
    e: *mut Error,
) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let Some((b, start, size)) = lines_range(id, start, end, strict, e) else {
            return out;
        };
        init_lines(state, &mut out, size, arena);
        collect(b, size, start, 0, c != (1u64 << 63), &mut out, state, arena);
        out
    }
}

#[cfg(feature = "steel")]
/// Checks whether any line in `[start, end)` of buffer `id` exceeds `max_bytes`
/// without allocating intermediate `SteelString` or `SteelVector` objects.
pub(crate) unsafe fn has_overlong_line_steel(
    id: i32,
    start: i64,
    end: i64,
    max_bytes: usize,
) -> bool {
    let mut error = Error {
        kind: -1,
        message: core::ptr::null_mut(),
    };
    // SAFETY: runs on the editor main thread with a stack-local error slot.
    let Some((buffer, first, size)) = (unsafe { lines_range(id, start, end, false, &mut error) })
    else {
        unsafe { crate::api::helpers::api_clear_error(&mut error) };
        return false;
    };
    let host = (&raw const reovim_memline_host).cast::<memline::Host>();
    for offset in 0..size {
        // SAFETY: `first + offset` is in the normalized loaded buffer range.
        let (_data, len) =
            unsafe { memline::ml_get_with_length(buffer, first + offset as i32, host) };
        if (len as usize) > max_bytes {
            return true;
        }
    }
    false
}

#[cfg(feature = "steel")]
pub(crate) unsafe fn get_lines_steel(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    error: *mut Error,
) -> crate::steel::SteelVal {
    use ::steel::{
        SteelVal,
        rvals::{SteelString, SteelVector},
    };

    // SAFETY: this runs inside the generated main-thread API wrapper and uses its error slot.
    let Some((buffer, first, size)) = (unsafe { lines_range(id, start, end, strict, error) })
    else {
        return SteelVal::VectorV(SteelVector::from_iter(core::iter::empty()));
    };
    let host = (&raw const reovim_memline_host).cast::<memline::Host>();
    let build_line = |offset: usize, pool: Option<&mut ::steel::rvals::string_pool::StringPool>| {
        // SAFETY: the line is in the normalized range. Its bytes are copied before the next read.
        let (data, len) =
            unsafe { memline::ml_get_with_length(buffer, first + offset as i32, host) };
        if data.is_null() || len == 0 {
            return SteelVal::StringV(match pool {
                Some(p) => p.from_str(""),
                None => SteelString::from(""),
            });
        }
        // SAFETY: The memline lookup supplies an initialized slice of this length,
        // and `memchr` scans at most `len` bytes using platform SIMD.
        let bytes = unsafe { core::slice::from_raw_parts(data, len as usize) };
        let has_newline = unsafe {
            !crate::ffi::libc_ext::memchr(data.cast(), i32::from(b'\n'), len as usize).is_null()
        };
        if !has_newline && let Ok(valid) = core::str::from_utf8(bytes) {
            return SteelVal::StringV(match pool {
                Some(p) => p.from_str(valid),
                None => SteelString::from(valid),
            });
        }
        let mut text = match core::str::from_utf8(bytes) {
            Ok(valid) => valid.to_owned(),
            Err(_) => std::string::String::from_utf8_lossy(bytes).into_owned(),
        };
        if let Some(first_newline) = text.as_bytes().iter().position(|&b| b == b'\n')
            && !text.as_bytes()[..first_newline].contains(&0)
        {
            // SAFETY: replacing ASCII LF with ASCII NUL preserves UTF-8.
            for byte in &mut unsafe { text.as_bytes_mut() }[first_newline..] {
                if *byte == 0 {
                    break;
                }
                if *byte == b'\n' {
                    *byte = 0;
                }
            }
        }
        SteelVal::StringV(SteelString::from(text))
    };

    if let Some(vec) = ::steel::rvals::string_pool::with_pool(|pool| {
        SteelVector::from_iter((0..size).map(|offset| build_line(offset, Some(pool))))
    }) {
        return SteelVal::VectorV(vec);
    }
    SteelVal::VectorV(SteelVector::from_iter(
        (0..size).map(|offset| build_line(offset, None)),
    ))
}

unsafe fn get_text(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    _opts: *const u8,
    arena: *mut Arena,
    state: *mut c_void,
    e: *mut Error,
) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            return out;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            sr,
            false,
            &mut oob,
        );
        let er = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            er,
            false,
            &mut oob,
        );
        if oob {
            invalid(e, b"Index out of bounds");
            return out;
        }
        if sr > er {
            invalid(e, b"'start' is higher than 'end'");
            return out;
        }
        let size = (er - sr + 1) as usize;
        let replace = c != (1u64 << 63);
        init_lines(state, &mut out, size, arena);
        if sr == er {
            let line = helpers::reovim_api_buf_get_text(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                b,
                sr,
                sc,
                ec,
                e,
            );
            if (*e).kind != -1 {
                return helpers::empty_array();
            }
            push_line(state, &mut out, line.data, line.size, 0, replace, arena);
            return out;
        }
        let first = helpers::reovim_api_buf_get_text(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            sr,
            sc,
            crate::api::helpers::helpers_hf::max_column() - 1,
            e,
        );
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(state, &mut out, first.data, first.size, 0, replace, arena);
        if size > 2 {
            collect(
                b,
                size - 2,
                sr as i32 + 1,
                1,
                replace,
                &mut out,
                state,
                arena,
            );
        }
        let last = helpers::reovim_api_buf_get_text(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            er,
            0,
            ec,
            e,
        );
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(
            state,
            &mut out,
            last.data,
            last.size,
            size as i32 - 1,
            replace,
            arena,
        );
        out
    }
}
unsafe fn fix_cursor(win: *mut c_void, lo: i32, hi: i32, extra: i32) {
    unsafe {
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let viewport = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        let cur = crate::host_tables::cursor();
        let p = field::<Position>(win, w.win_cursor());
        if (*p).line >= lo {
            if (*p).line >= hi {
                (*p).line += extra;
            } else if extra < 0 {
                cursor::reovim_check_cursor_lnum(win, cur);
            }
            cursor::reovim_check_cursor_col(win, cur);
            cursor::viewport::reovim_changed_cline_bef_curs(win, viewport);
            *field::<i32>(win, crate::value::window::WIN_VALID) &= !64i32;
            cursor::viewport::scroll::reovim_update_topline(win, crate::host_tables::scroll());
        } else {
            cursor::viewport::reovim_invalidate_botline_win(win, viewport);
        }
    }
}
unsafe fn fix_position(
    b: *mut c_void,
    p: *mut Position,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
    mode: i32,
) {
    unsafe {
        if (*p).line < sr {
            return;
        }
        let old_rows = er - sr + 1;
        let shift = new_rows - old_rows;
        if (*p).line > er {
            (*p).line += shift;
            return;
        }
        let change_start = if new_rows == 1 { sc } else { 0 };
        let change_end = change_start + new_cols;
        if (*p).line == er && (*p).col + mode > ec {
            (*p).line += shift;
            (*p).col += change_end - ec;
            return;
        }
        let old = (*p).extra;
        (*p).col += (*p).extra;
        (*p).extra = 0;
        let end = sr + new_rows - 1;
        if (*p).line > end {
            (*p).line = end;
            let len = memline::reovim_ml_get_length(
                b,
                end,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            );
            if (*p).col < len {
                (*p).col = len;
            }
        }
        if (*p).line == end && (*p).col > change_end && old == 0 {
            (*p).col = change_end;
            if (*p).col - mode >= change_start {
                (*p).col -= mode;
            }
        }
    }
}
unsafe fn fix_columns(
    win: *mut c_void,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
) {
    unsafe {
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let viewport = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        let cur = crate::host_tables::cursor();
        let mode = if win == *w.current_win()
            && *(&raw const crate::startup::globals_retired::State).cast::<i32>() & 16i32 != 0
        {
            0
        } else {
            1
        };
        fix_position(
            read(win, crate::value::window::WIN_BUFFER),
            field(win, w.win_cursor()),
            sr,
            sc,
            er,
            ec,
            new_rows,
            new_cols,
            mode,
        );
        cursor::reovim_check_cursor_col(win, cur);
        cursor::viewport::reovim_changed_cline_bef_curs(win, viewport);
        cursor::viewport::reovim_invalidate_botline_win(win, viewport);
    }
}
unsafe fn copy_line(arena: *mut Arena, text: String) -> *mut u8 {
    unsafe {
        let p = allocation::reovim_arena_memdupz(
            arena,
            text.data.cast(),
            text.size,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
        crate::text::reovim_text_memsub(p, 0, b'\n' as _, text.size);
        p
    }
}
unsafe fn mutate_after_undo<const COUNT_BYTES: bool>(
    b: *mut c_void,
    start: i64,
    end: i64,
    lines: *mut *mut u8,
    new_len: usize,
    e: *mut Error,
) -> Option<(i32, isize)> {
    unsafe {
        let old_len = (end - start) as usize;
        let to_delete = old_len.saturating_sub(new_len);
        let mut extra = 0i32;
        for _ in 0..to_delete {
            if memline::reovim_ml_delete_buffer(
                b,
                start as i32,
                false,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            ) == 0
            {
                error(e, b"Failed to delete line");
                return None;
            }
        }
        extra -= to_delete as i32;
        let replace = old_len.min(new_len);
        let mut bytes = 0isize;
        for i in 0..replace {
            let n = start + i as i64;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            let line = *lines.add(i);
            if memline::reovim_ml_replace_buf(
                b,
                n as i32,
                line,
                false,
                true,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            ) == 0
            {
                error(e, b"Failed to replace line");
                return None;
            }
            if COUNT_BYTES {
                bytes += helpers::bytes(line).len() as isize + 1;
            }
        }
        for i in replace..new_len {
            let n = start + i as i64 - 1;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            let line = *lines.add(i);
            if memline::reovim_ml_append_buffer(
                b,
                n as i32,
                line,
                0,
                false,
                (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
            ) == 0
            {
                error(e, b"Failed to insert line");
                return None;
            }
            if COUNT_BYTES {
                bytes += helpers::bytes(line).len() as isize + 1;
            }
            extra += 1;
        }
        Some((extra, bytes))
    }
}
unsafe fn set_lines(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: Array,
    arena: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        let b = ensure_loaded(id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            start,
            true,
            &mut oob,
        );
        let end = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            end,
            true,
            &mut oob,
        );
        if strict && oob {
            invalid(e, b"Index out of bounds");
            return;
        }
        if start > end {
            invalid(e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            replacement,
            c"replacement string".as_ptr().cast(),
            c != (1u64 << 63),
            e,
        ) {
            return;
        }
        let n = replacement.size;
        let lines = if n == 0 {
            ptr::null_mut()
        } else {
            allocation::reovim_arena_alloc(
                arena,
                n * mem::size_of::<*mut u8>(),
                true,
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast::<*mut u8>()
        };
        for i in 0..n {
            *lines.add(i) = copy_line(arena, (*replacement.items.add(i)).data.string);
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut saved,
        );
        // get_region_bytecount follows modifiable and undo checks in the Native flow.
        if read::<i32>(b, crate::value::window::BUFFER_MODIFIABLE) == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(
            b,
            start as i32 - 1,
            end as i32,
            (&raw const reovim_storage_undo_host).cast::<crate::storage::undo::UndoHost>(),
        ) == 0
        {
            error(e, b"Failed to save undo information");
        } else {
            let deleted = get_region_bytecount(b, start as i32, end as i32, 0, 0);
            if let Some((extra, inserted)) = mutate_after_undo::<true>(b, start, end, lines, n, e) {
                value::marks::reovim_mark_adjust_buf(
                    b,
                    start as i32,
                    end as i32 - 1,
                    if end > start {
                        crate::api::helpers::helpers_hf::max_line() as i32
                    } else {
                        0
                    },
                    extra,
                    true,
                    1i32,
                    0i32,
                    (&raw const reovim_mark_host).cast::<crate::value::marks::MarkHost>(),
                );
                let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
                let visual = (&raw mut crate::startup::globals_retired::VIsual)
                    .cast::<crate::value::mbyte::Position>();
                if *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>()
                    && b == *w.current_buf()
                    && (*visual).line >= start as i32
                {
                    if (*visual).line >= end as i32 {
                        (*visual).line += extra;
                    }
                    cursor::reovim_check_visual_pos(crate::host_tables::cursor());
                }
                extmark::extmark_splice(
                    b,
                    start as i32 - 1,
                    0,
                    (end - start) as i32,
                    0,
                    deleted as isize,
                    n as i32,
                    0,
                    inserted,
                    1i32,
                );
                change::views::reovim_change_lines(
                    b,
                    start as i32,
                    0,
                    end as i32,
                    extra,
                    true,
                    (&raw const reovim_storage_view_host)
                        .cast::<crate::storage::change::views::ViewHost>(),
                );
                let mut tab = *w.first_tab();
                while !tab.is_null() {
                    // The active tab's window list lives in firstwin, not tp_firstwin.
                    let mut win = if tab == *w.current_tab() {
                        *w.first_win()
                    } else {
                        read::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                    };
                    while !win.is_null() {
                        if read::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == b {
                            fix_cursor(win, start as i32, end as i32, extra);
                        }
                        win = read(win, crate::value::window::WIN_NEXT);
                    }
                    tab = read(tab, crate::value::window::TAB_NEXT);
                }
            }
        }
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &saved,
            e,
        );
    }
}
unsafe fn set_text(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    mut replacement: Array,
    arena: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        let mut scratch = Object {
            kind: 4,
            data: ApiData {
                string: String {
                    data: c"".as_ptr().cast_mut().cast(),
                    size: 0,
                },
            },
        };
        if replacement.size == 0 {
            replacement = Array {
                size: 1,
                capacity: 1,
                items: &mut scratch,
            };
        }
        let b = ensure_loaded(id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            sr,
            false,
            &mut oob,
        );
        if oob {
            range(e, c"start_row");
            return;
        }
        let er = helpers::reovim_api_normalize_index(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            er,
            false,
            &mut oob,
        );
        if oob {
            range(e, c"end_row");
            return;
        }
        // Another line lookup can release its cache: copy before the next lookup.
        let text = memline::reovim_ml_get_buf(
            b,
            sr as i32,
            (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
        );
        let slen = memline::reovim_ml_get_length(
            b,
            sr as i32,
            (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
        );
        let sc = if sc < 0 { slen as i64 + sc + 1 } else { sc };
        if sc < 0 || sc > slen as i64 {
            range(e, c"start_col");
            return;
        }
        let start = allocation::reovim_arena_memdupz(
            arena,
            text.cast(),
            sc as usize,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
        let text = memline::reovim_ml_get_buf(
            b,
            er as i32,
            (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
        );
        let elen = memline::reovim_ml_get_length(
            b,
            er as i32,
            (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
        );
        let ec = if ec < 0 { elen as i64 + ec + 1 } else { ec };
        if ec < 0 || ec > elen as i64 {
            range(e, c"end_col");
            return;
        }
        let end = allocation::reovim_arena_memdupz(
            arena,
            text.add(ec as usize).cast(),
            (elen as i64 - ec) as usize,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
        if sr > er || (sr == er && sc > ec) {
            invalid(e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            replacement,
            c"replacement string".as_ptr().cast(),
            c != (1u64 << 63),
            e,
        ) {
            return;
        }
        let n = replacement.size;
        let mut old_byte = 0isize;
        if sr == er {
            old_byte = (ec - sc) as isize;
        } else {
            old_byte += (slen as i64 - sc) as isize;
            for i in 1..er - sr {
                old_byte += memline::reovim_ml_get_length(
                    b,
                    (sr + i) as i32,
                    (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
                ) as isize
                    + 1;
            }
            old_byte += ec as isize + 1;
        }
        let first_item = (*replacement.items).data.string;
        let last_item = (*replacement.items.add(n - 1)).data.string;
        let tail = (elen as i64 - ec) as usize;
        let firstlen = sc as usize + first_item.size + if n == 1 { tail } else { 0 };
        let first = allocation::reovim_arena_allocz(
            arena,
            firstlen,
            crate::api::helpers::helpers_hf::allocation(),
        );
        if sc > 0 {
            ptr::copy_nonoverlapping(start, first, sc as usize);
        }
        if first_item.size > 0 {
            ptr::copy_nonoverlapping(first_item.data, first.add(sc as usize), first_item.size);
        }
        for i in 0..first_item.size {
            if *first.add(sc as usize + i) == 0 {
                *first.add(sc as usize + i) = b'\n';
            }
        }
        let mut last = ptr::null_mut();
        if n == 1 {
            if tail > 0 {
                ptr::copy_nonoverlapping(end, first.add(sc as usize + first_item.size), tail);
            }
        } else {
            last = allocation::reovim_arena_allocz(
                arena,
                last_item.size + tail,
                crate::api::helpers::helpers_hf::allocation(),
            );
            if last_item.size > 0 {
                ptr::copy_nonoverlapping(last_item.data, last, last_item.size);
            }
            for i in 0..last_item.size {
                if *last.add(i) == 0 {
                    *last.add(i) = b'\n';
                }
            }
            if tail > 0 {
                ptr::copy_nonoverlapping(end, last.add(last_item.size), tail);
            }
        }
        let lines = allocation::reovim_arena_alloc(
            arena,
            n * mem::size_of::<*mut u8>(),
            true,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<*mut u8>();
        *lines = first;
        let mut new_byte = first_item.size as isize;
        for i in 1..n - 1 {
            let item = (*replacement.items.add(i)).data.string;
            *lines.add(i) = copy_line(arena, item);
            new_byte += item.size as isize + 1;
        }
        if n > 1 {
            *lines.add(n - 1) = last;
            new_byte += last_item.size as isize + 1;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut saved,
        );
        if read::<i32>(b, crate::value::window::BUFFER_MODIFIABLE) == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(
            b,
            sr as i32 - 1,
            er as i32 + 1,
            (&raw const reovim_storage_undo_host).cast::<crate::storage::undo::UndoHost>(),
        ) == 0
        {
            error(e, b"Failed to save undo information");
        } else if let Some((extra, _)) = mutate_after_undo::<false>(b, sr, er + 1, lines, n, e) {
            let extent = (ec - if er == sr { sc } else { 0 }) as i32;
            let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
            value::marks::reovim_mark_adjust_buf(
                b,
                sr as i32,
                er as i32 - 1,
                crate::api::helpers::helpers_hf::max_line() as i32,
                extra,
                true,
                1i32,
                0i32,
                (&raw const reovim_mark_host).cast::<crate::value::marks::MarkHost>(),
            );
            if *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>()
                && b == *w.current_buf()
                && *(&raw const crate::startup::globals_retired::VIsual_mode).cast::<i32>() != 22
            {
                fix_position(
                    b,
                    (&raw mut crate::startup::globals_retired::VIsual)
                        .cast::<crate::value::mbyte::Position>(),
                    sr as i32,
                    sc as i32,
                    er as i32,
                    ec as i32,
                    n as i32,
                    last_item.size as i32,
                    1,
                );
                cursor::reovim_check_visual_pos(crate::host_tables::cursor());
            }
            extmark::extmark_splice(
                b,
                sr as i32 - 1,
                sc as i32,
                (er - sr) as i32,
                extent,
                old_byte,
                n as i32 - 1,
                last_item.size as i32,
                new_byte,
                1i32,
            );
            change::views::reovim_change_lines(
                b,
                sr as i32,
                sc as i32,
                er as i32 + 1,
                extra,
                true,
                (&raw const reovim_storage_view_host)
                    .cast::<crate::storage::change::views::ViewHost>(),
            );
            let mut tab = *w.first_tab();
            while !tab.is_null() {
                // The active tab's window list lives in firstwin, not tp_firstwin.
                let mut win = if tab == *w.current_tab() {
                    *w.first_win()
                } else {
                    read::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                };
                while !win.is_null() {
                    if read::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == b {
                        let pos = read::<Position>(win, w.win_cursor());
                        if pos.line >= sr as i32 && pos.line <= er as i32 {
                            fix_columns(
                                win,
                                sr as i32,
                                sc as i32,
                                er as i32,
                                ec as i32,
                                n as i32,
                                last_item.size as i32,
                            );
                        } else {
                            fix_cursor(win, sr as i32, er as i32, extra);
                        }
                    }
                    win = read(win, crate::value::window::WIN_NEXT);
                }
                tab = read(tab, crate::value::window::TAB_NEXT);
            }
        }
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &saved,
            e,
        );
    }
}
unsafe fn offset(id: i32, index: i64, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return 0;
        }
        if !loaded(b) {
            return -1;
        }
        if index < 0 || index > read::<i32>(b, crate::value::window::BUF_LINES) as i64 {
            invalid(e, b"Index out of bounds");
            return 0;
        }
        memline::reovim_ml_find_offset(
            b,
            index as i32 + 1,
            ptr::null_mut(),
            true,
            (&raw const reovim_memline_host).cast::<crate::storage::memline::Host>(),
        ) as i64
    }
}
unsafe fn get_var(id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Object {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::nil();
        }
        helpers::reovim_api_dict_get_value(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            read(b, crate::value::window::BUFFER_VARS),
            name,
            arena,
            e,
        )
    }
}
unsafe fn set_var(id: i32, name: String, value: Object, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                read(b, crate::value::window::BUFFER_VARS),
                name,
                value,
                false,
                false,
                ptr::null_mut(),
                e,
            );
        }
    }
}
unsafe fn del_var(id: i32, name: String, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                read(b, crate::value::window::BUFFER_VARS),
                name,
                helpers::nil(),
                true,
                false,
                ptr::null_mut(),
                e,
            );
        }
    }
}
unsafe fn tick(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() { -1 } else { read(b, 224usize) }
    }
}
unsafe fn get_keymap(id: i32, mode: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_array();
        }
        mapping::reovim_keymap_array(
            mode,
            b,
            arena.cast(),
            (&raw const reovim_mapping_host).cast::<mapping::MappingHost>(),
        )
    }
}
unsafe fn set_keymap(
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    e: *mut Error,
) {
    unsafe {
        mapping::reovim_modify_keymap(
            c,
            id,
            false,
            mode,
            lhs,
            rhs,
            opts,
            e,
            (&raw const reovim_mapping_host).cast::<mapping::MappingHost>(),
        )
    }
}
unsafe fn del_keymap(c: u64, id: i32, mode: String, lhs: String, e: *mut Error) {
    unsafe {
        mapping::reovim_modify_keymap(
            c,
            id,
            true,
            mode,
            lhs,
            String {
                data: c"".as_ptr().cast_mut().cast(),
                size: 0,
            },
            ptr::null_mut(),
            e,
            (&raw const reovim_mapping_host).cast::<mapping::MappingHost>(),
        )
    }
}
unsafe fn name(id: i32, e: *mut Error) -> String {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_string();
        }
        let name = read::<*mut u8>(b, 160usize);
        helpers::reovim_api_cstr_as_string(name)
    }
}
unsafe fn set_name(id: i32, name: String, e: *mut Error, scratch: *mut c_void) {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut saved,
        );
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let is_current = b == *w.current_buf();
        let acd = *w.acd();
        if !is_current {
            *w.redrawing_disabled() += 1;
            *w.acd().cast_mut() = 0;
        }
        aucmd_prepbuf(scratch.cast(), b);
        let ret =
            write_commands::reovim_write_rename(name.data, (&raw const reovim_write_host).cast());
        aucmd_restbuf(scratch.cast());
        if !is_current {
            *w.redrawing_disabled() -= 1;
            *w.acd().cast_mut() = acd;
        }
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &saved,
            e,
        );
        if (*e).kind != -1 {
            return;
        }
        if ret == 0 {
            error(e, b"Failed to rename buffer");
        }
    }
}
unsafe fn is_loaded(id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(id, &mut stub);
        helpers::reovim_api_api_clear_error(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut stub,
        );
        !b.is_null() && loaded(b)
    }
}
unsafe fn is_valid(id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(id, &mut stub);
        helpers::reovim_api_api_clear_error(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut stub,
        );
        !b.is_null()
    }
}
unsafe fn delete(id: i32, opts: *const DeleteOptions, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if (*e).kind != -1 {
            return;
        }
        let result = window::reovim_do_buffer_ext(
            [4i32, 2][usize::from((*opts).unload)],
            1i32,
            1,
            read(b, crate::value::window::BUF_NUMBER),
            if (*opts).force {
                crate::value::window::FORCE_BUFFER_FLAG
            } else {
                0
            },
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        if result == 0 {
            error(e, b"Failed to unload buffer.");
        }
    }
}
unsafe fn mark_name(name: String, e: *mut Error) -> bool {
    unsafe {
        if name.size != 1 {
            helpers::reovim_api_api_err_invalid(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                e,
                c"mark name (must be a single char)".as_ptr().cast(),
                name.data,
                0,
                true,
            );
            return false;
        }
        true
    }
}
unsafe fn find_mark(b: *mut c_void, name: String, e: *mut Error) -> *mut value::marks::Mark {
    unsafe {
        let mark = value::marks::reovim_mark_get(
            b,
            *(*(&raw const reovim_window_host).cast::<WindowHost>()).current_win(),
            ptr::null_mut(),
            2i32,
            *name.data as i32,
            (&raw const reovim_mark_host).cast::<crate::value::marks::MarkHost>(),
        );
        if mark.is_null() {
            helpers::reovim_api_api_err_invalid(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                e,
                c"mark name".as_ptr().cast(),
                name.data,
                0,
                true,
            );
        }
        mark
    }
}
unsafe fn del_mark(id: i32, name: String, e: *mut Error) -> bool {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !mark_name(name, e) {
            return false;
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return false;
        }
        if (*m).position.line != 0
            && (*m).number == read::<i32>(b, crate::value::window::BUF_NUMBER)
        {
            helpers::reovim_api_set_mark(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                b,
                name,
                0,
                0,
                e,
            )
        } else {
            false
        }
    }
}
unsafe fn set_mark(
    id: i32,
    name: String,
    line: i64,
    col: i64,
    _opts: *const u8,
    e: *mut Error,
) -> bool {
    unsafe {
        let b = ensure_loaded(id, e);
        if b.is_null() || !mark_name(name, e) {
            return false;
        }
        helpers::reovim_api_set_mark(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            b,
            name,
            line,
            col,
            e,
        )
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn get_mark(id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !mark_name(name, e) {
            return helpers::empty_array();
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return helpers::empty_array();
        }
        let (line, col) = if (*m).number == read::<i32>(b, crate::value::window::BUF_NUMBER) {
            ((*m).position.line, (*m).position.col)
        } else {
            (0, 0)
        };
        let mut out = helpers::reovim_api_arena_array(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            arena,
            2,
        );
        out.items.write(integer(line as i64));
        out.items.add(1).write(integer(col as i64));
        out.size = 2;
        out
    }
}
unsafe fn call(id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::nil();
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut saved,
        );
        aucmd_prepbuf(scratch.cast(), b);
        let out = executor::reovim_lua_call_ref(
            fun,
            ptr::null(),
            helpers::empty_array(),
            2,
            ptr::null_mut(),
            e,
            crate::host_tables::lua_runtime().cast(),
        );
        aucmd_restbuf(scratch.cast());
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &saved,
            e,
        );
        out
    }
}
unsafe fn put(d: *mut Dict, key: &CStr, value: Object) {
    unsafe {
        (*d).items.add((*d).size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        (*d).size += 1;
    }
}
unsafe fn stats(id: i32, arena: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_dict();
        }
        let mut out = helpers::reovim_api_arena_dict(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            arena,
            7,
        );
        put(
            &mut out,
            c"flush_count",
            integer(read::<i32>(b, 12744usize) as i64),
        );
        let l = field::<memline::Lines>(b, crate::storage::memline::LINES_OFFSET);
        put(&mut out, c"current_lnum", integer((*l).number as i64));
        put(
            &mut out,
            c"line_dirty",
            Object {
                kind: 1,
                data: ApiData {
                    boolean: (*l).flags & 2i32 != 0,
                },
            },
        );
        put(
            &mut out,
            c"dirty_bytes",
            integer(read::<isize>(b, 12712usize) as i64),
        );
        put(
            &mut out,
            c"dirty_bytes2",
            integer(read::<isize>(b, 12720usize) as i64),
        );
        put(
            &mut out,
            c"virt_blocks",
            integer(crate::storage::change::retired::metadata(b, 1i32) as i64),
        );
        let old = read::<*mut c_void>(b, 7768usize);
        let u = if old.is_null() {
            read::<*mut c_void>(b, 7760usize)
        } else {
            old
        };
        if !u.is_null() {
            put(
                &mut out,
                c"uhp_extmark_size",
                integer(read::<usize>(u, 1120usize) as i64),
            );
        }
        out
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host/arguments retain the original Native API ABI and buffer ownership contract.
 pub(crate) unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
export!(reovim_api_buffer_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
export!(reovim_api_buffer_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
export!(reovim_api_buffer_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
unsafe fn legacy_index(i: i64) -> i64 {
    if i < 0 { i.wrapping_sub(1) } else { i }
}
unsafe fn legacy_get(id: i32, index: i64, arena: *mut Arena, e: *mut Error) -> String {
    unsafe {
        let index = legacy_index(index);
        let out = get_lines(
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            arena,
            ptr::null_mut(),
            e,
        );
        if (*e).kind == -1 && out.size > 0 {
            (*out.items).data.string
        } else {
            helpers::empty_string()
        }
    }
}
unsafe fn legacy_set(id: i32, index: i64, line: String, arena: *mut Arena, e: *mut Error) {
    unsafe {
        let mut object = Object {
            kind: 4,
            data: ApiData { string: line },
        };
        let index = legacy_index(index);
        set_lines(
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            Array {
                items: &mut object,
                size: 1,
                capacity: 0,
            },
            arena,
            e,
        )
    }
}
unsafe fn legacy_del(id: i32, index: i64, arena: *mut Arena, e: *mut Error) {
    unsafe {
        let index = legacy_index(index);
        set_lines(
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            helpers::empty_array(),
            arena,
            e,
        )
    }
}
export!(reovim_api_buffer_legacy_get_line,legacy_get,(id:i32,index:i64,arena:*mut Arena,e:*mut Error)->String);
export!(reovim_api_buffer_legacy_set_line,legacy_set,(id:i32,index:i64,line:String,arena:*mut Arena,e:*mut Error)->());
export!(reovim_api_buffer_legacy_del_line,legacy_del,(id:i32,index:i64,arena:*mut Arena,e:*mut Error)->());
/// # Safety
/// Actual Native update service buffers, arrays, Lua state and arena must be live.
pub unsafe extern "C-unwind" fn reovim_api_buffer_collect_native(
    b: *mut c_void,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    a: *mut Array,
    state: *mut c_void,
    arena: *mut Arena,
) {
    unsafe { collect(b, n, start, idx, replace, a, state, arena) }
}

// Retired `api/buffer.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_buffer_host` from the retired `api/buffer.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
/// `sizeof`/`_Alignof` of `aco_save_T` (56/8) rounded to the scratch below.
#[repr(C, align(8))]
pub(crate) struct AcoSave(mem::MaybeUninit<[u8; 56]>);
/// Scratch layout exported for `tests/api_retired_buffer_verify.py`:
/// `aco_save_T` size/align and `win_execute_T` size/align.
pub static RETIRED_SCRATCH_LAYOUT: [usize; 4] = [
    mem::size_of::<AcoSave>(),
    mem::align_of::<AcoSave>(),
    mem::size_of::<super::window::WinExecute>(),
    mem::align_of::<super::window::WinExecute>(),
];
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/buffer.c`.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
macro_rules! entry_export {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/buffer.c`.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("api_buf_ensure_loaded",entry_api_buf_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
entry!("nvim_buf_line_count",entry_nvim_buf_line_count,count,(id:i32,e:*mut Error)->i64);
entry_export!("nvim_buf_attach",entry_nvim_buf_attach,attach,(c:u64,id:i32,send:bool,opts:*mut AttachOptions,e:*mut Error)->bool);
entry_export!("nvim_buf_detach",entry_nvim_buf_detach,detach,(c:u64,id:i32,e:*mut Error)->bool);
entry_export!("nvim_buf_get_lines",entry_nvim_buf_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
entry_export!("nvim_buf_set_lines",entry_nvim_buf_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
entry!("nvim_buf_set_text",entry_nvim_buf_set_text,set_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,replacement:Array,arena:*mut Arena,e:*mut Error)->());
entry!("nvim_buf_get_text",entry_nvim_buf_get_text,get_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,opts:*const u8,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
entry!("nvim_buf_get_offset",entry_nvim_buf_get_offset,offset,(id:i32,index:i64,e:*mut Error)->i64);
entry!("nvim_buf_get_var",entry_nvim_buf_get_var,get_var,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Object);
entry!("nvim_buf_get_changedtick",entry_nvim_buf_get_changedtick,tick,(id:i32,e:*mut Error)->i64);
entry!("nvim_buf_get_keymap",entry_nvim_buf_get_keymap,get_keymap,(id:i32,mode:String,arena:*mut Arena,e:*mut Error)->Array);
entry!("nvim_buf_set_keymap",entry_nvim_buf_set_keymap,set_keymap,(c:u64,id:i32,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,e:*mut Error)->());
entry!("nvim_buf_del_keymap",entry_nvim_buf_del_keymap,del_keymap,(c:u64,id:i32,mode:String,lhs:String,e:*mut Error)->());
entry!("nvim_buf_set_var",entry_nvim_buf_set_var,set_var,(id:i32,name:String,value:Object,e:*mut Error)->());
entry!("nvim_buf_del_var",entry_nvim_buf_del_var,del_var,(id:i32,name:String,e:*mut Error)->());
entry!("nvim_buf_get_name",entry_nvim_buf_get_name,name,(id:i32,e:*mut Error)->String);
entry!("nvim_buf_is_loaded",entry_nvim_buf_is_loaded,is_loaded,(id:i32)->bool);
entry!("nvim_buf_delete",entry_nvim_buf_delete,delete,(id:i32,opts:*const DeleteOptions,e:*mut Error)->());
entry!("nvim_buf_is_valid",entry_nvim_buf_is_valid,is_valid,(id:i32)->bool);
entry!("nvim_buf_del_mark",entry_nvim_buf_del_mark,del_mark,(id:i32,name:String,e:*mut Error)->bool);
entry!("nvim_buf_set_mark",entry_nvim_buf_set_mark,set_mark,(id:i32,name:String,line:i64,col:i64,opts:*const u8,e:*mut Error)->bool);
entry_export!("nvim_buf_get_mark",entry_nvim_buf_get_mark,get_mark,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Array);
entry!("nvim__buf_stats",entry_nvim_buf_stats,stats,(id:i32,arena:*mut Arena,e:*mut Error)->Dict);
entry!("buf_collect_lines",entry_buf_collect_lines,collect,(b:*mut c_void,n:usize,start:i32,idx:i32,replace:bool,a:*mut Array,state:*mut c_void,arena:*mut Arena)->());
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_set_name(id: i32, name: String, e: *mut Error) {
    let mut scratch = AcoSave(mem::MaybeUninit::uninit());
    unsafe { set_name(id, name, e, (&raw mut scratch).cast()) }
}
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = AcoSave(mem::MaybeUninit::uninit());
    unsafe { call(id, fun, e, (&raw mut scratch).cast()) }
}

#[allow(dead_code)]
fn api_error_message(err: &mut Error) -> std::string::String {
    let msg = if !err.message.is_null() {
        // SAFETY: `err.message` is NUL-terminated when non-null per Neovim `Error` contract.
        unsafe { CStr::from_ptr(err.message.cast()) }
            .to_string_lossy()
            .into_owned()
    } else {
        "nvim_buf_call failed".to_owned()
    };
    // SAFETY: `err` is caller-owned.
    unsafe { helpers::api_clear_error(err) };
    msg
}

/// Native Rust closure form of `nvim_buf_call(buf, f)` (E-11).
///
/// Switches the current buffer context to `buf`, executes `f`, and restores the
/// previous buffer context on success, error, or panic.
#[allow(dead_code)]
pub(crate) fn buf_call<T>(
    buf: i32,
    f: impl FnOnce() -> Result<T, std::string::String>,
) -> Result<T, std::string::String> {
    struct BufCallGuard {
        scratch: AcoSave,
        saved: helpers::TryState,
        restored: bool,
    }
    impl Drop for BufCallGuard {
        fn drop(&mut self) {
            if !self.restored {
                let mut ignore_err = Error {
                    kind: -1,
                    message: ptr::null_mut(),
                };
                // SAFETY: `scratch` and `saved` were initialized before constructing this guard.
                unsafe {
                    aucmd_restbuf((&raw mut self.scratch).cast());
                    helpers::reovim_api_try_leave(
                        &raw const crate::api::helpers::reovim_api_helpers_host,
                        &self.saved,
                        &mut ignore_err,
                    );
                    if ignore_err.kind != -1 {
                        helpers::api_clear_error(&mut ignore_err);
                    }
                }
            }
        }
    }

    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `find` validates the buffer handle and sets `err` on failure.
    let b = unsafe { find(buf, &mut err) };
    if b.is_null() {
        return Err(api_error_message(&mut err));
    }

    let mut guard = BufCallGuard {
        scratch: AcoSave(mem::MaybeUninit::uninit()),
        // SAFETY: `TryState` is a plain C struct initialized by `reovim_api_try_enter`.
        saved: unsafe { mem::zeroed() },
        restored: false,
    };
    // SAFETY: `saved` and `scratch` are exclusively owned on stack; `b` is a live buffer.
    unsafe {
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut guard.saved,
        );
        aucmd_prepbuf((&raw mut guard.scratch).cast(), b);
    }

    let result = f();

    guard.restored = true;
    // SAFETY: Mirrors `call()` restoration order (`aucmd_restbuf` then `reovim_api_try_leave`).
    unsafe {
        aucmd_restbuf((&raw mut guard.scratch).cast());
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &guard.saved,
            &mut err,
        );
    }

    match result {
        Ok(val) => {
            if err.kind != -1 {
                Err(api_error_message(&mut err))
            } else {
                Ok(val)
            }
        }
        Err(e) => {
            if err.kind != -1 {
                // SAFETY: `err` is caller-owned.
                unsafe { helpers::api_clear_error(&mut err) };
            }
            Err(e)
        }
    }
}

/// Engine-neutral `ScriptFn` form of `nvim_buf_call(buf, fn)` (E-11).
#[allow(dead_code)]
pub(crate) fn buf_call_fn(
    buf: i32,
    fun: &crate::script::ScriptFn,
) -> Result<crate::script::Object, std::string::String> {
    buf_call(buf, || fun.call(&[]).map_err(|e| e.message))
}
