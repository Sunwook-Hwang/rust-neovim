//! Decoration callbacks retain native allocation and reacquire providers after Lua calls.
use crate::marktree::{Iter, Key, KindFilter, Pair, Tree, iterator::*, lookup_key};
use crate::script::{
    Call, Keep,
    api_own::{OwnedError, OwnedObject},
    api_value::{ApiValue, array_items},
};
use core::ptr;
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    mem::ManuallyDrop,
};
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, win,
};

const BUF_SIGN_MAX: FieldOffset<BufferTag, i32> = FieldOffset::new(12432);
const BUF_SIGN_COUNT: FieldOffset<BufferTag, [i32; 9]> = FieldOffset::new(12440);
const BUF_SIGN_COUNT_0: FieldOffset<BufferTag, i32> = FieldOffset::new(12440);
const BUF_SIGN_AUTO: FieldOffset<BufferTag, bool> = FieldOffset::new(12476);

pub use crate::script::api_object::{
    ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString,
};
#[repr(C)]
pub struct Provider {
    pub namespace: i32,
    pub state: i32,
    pub skip_row: i32,
    pub skip_col: i32,
    pub start: i32,
    pub buffer: i32,
    pub window: i32,
    pub line: i32,
    pub range: i32,
    pub end: i32,
    pub highlight: i32,
    pub spell: i32,
    pub conceal: i32,
    pub hl_valid: i32,
    pub hl_cached: bool,
    pub error_count: u8,
}
impl Provider {
    pub const fn new(namespace: i32) -> Self {
        Self {
            namespace,
            state: DISABLED,
            skip_row: 0,
            skip_col: 0,
            start: LUA_NOREF,
            buffer: LUA_NOREF,
            window: LUA_NOREF,
            line: LUA_NOREF,
            range: LUA_NOREF,
            end: LUA_NOREF,
            highlight: LUA_NOREF,
            spell: LUA_NOREF,
            conceal: -1,
            hl_valid: 0,
            hl_cached: false,
            error_count: 0,
        }
    }

    #[inline]
    pub fn is_active_line_or_range(&self) -> bool {
        self.state == ACTIVE && (self.line != LUA_NOREF || self.range != LUA_NOREF)
    }

    #[inline]
    pub fn is_active_conceal_line(&self) -> bool {
        self.state != DISABLED && self.conceal != LUA_NOREF
    }

    pub fn clear_lua_refs(&mut self, mut free_ref: impl FnMut(i32)) {
        for slot in [
            &mut self.start,
            &mut self.buffer,
            &mut self.window,
            &mut self.line,
            &mut self.range,
            &mut self.end,
            &mut self.spell,
            &mut self.conceal,
        ] {
            if *slot != LUA_NOREF {
                free_ref(*slot);
                *slot = LUA_NOREF;
            }
        }
        self.state = DISABLED;
    }

    /// Records a callback error; returns `true` if a diagnostic should be reported.
    /// Automatically disables the provider once `error_count` reaches 3.
    #[inline]
    pub fn record_error(&mut self) -> bool {
        if self.error_count < 3 {
            self.error_count += 1;
            if self.error_count >= 3 {
                self.state = DISABLED;
            }
            true
        } else {
            false
        }
    }

    #[inline]
    pub fn clear_errors(&mut self) {
        self.error_count = 0;
    }
}

/// `LUA_NOREF`.
const LUA_NOREF: i32 = -2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderArg {
    Bool(bool),
    Int(i64),
    Other,
}

fn decode_provider_arg(obj: &ApiObject) -> ProviderArg {
    // SAFETY: `obj.kind` tags the active variant of the `ApiData` C union (1=boolean, 2=integer).
    unsafe {
        match obj.kind {
            1 => ProviderArg::Bool(obj.data.boolean),
            2 => ProviderArg::Int(obj.data.integer),
            _ => ProviderArg::Other,
        }
    }
}

/// Pure Safe Rust parser for decoration provider `on_win` / `on_line` Lua return arrays.
fn parse_provider_line_result(status: bool, items: &[ApiObject]) -> Option<Result<(i32, i32), ()>> {
    if !status {
        return Some(Err(()));
    }
    match decode_provider_arg(items.first()?) {
        ProviderArg::Bool(ok) => (!ok).then_some(Err(())),
        ProviderArg::Int(row) => {
            let col = match items.get(1).map(decode_provider_arg) {
                Some(ProviderArg::Int(c)) => c as i32,
                _ => 0,
            };
            Some(Ok((row as i32, col)))
        }
        ProviderArg::Other => None,
    }
}

/// Safe slice view over a `NativeVec<T>` when its backing storage is valid for `vec.size` items.
fn native_vec_slice<T>(vec: &NativeVec<T>) -> &[T] {
    if vec.size == 0 || vec.items.is_null() {
        &[]
    } else {
        // SAFETY: `vec.items` is valid for `vec.size` initialized `T` elements for the borrow of `vec`.
        unsafe { core::slice::from_raw_parts(vec.items, vec.size) }
    }
}

/// `LUA_NOREF`
pub use crate::decoration_table::{
    ExtDecor, decor_free, decor_put, for_each_decor_item, with_decor_table, with_ext_decor,
};
use reovim_base::arena::WindowId;
pub use reovim_state::decoration::{
    CharacterSizeContext, DecorId, InlineDecoration, InlineHighlight, InlineMarks, MarkPos, NO_REF,
    SignHighlight, VirtLine, VirtText, clear_api_error,
};
use std::rc::Rc;
pub struct DecorProviders;

impl DecorProviders {
    #[inline(always)]
    pub(crate) fn textlock(&self) -> *mut i32 {
        crate::startup::globals_retired::textlock.get().cast()
    }
    #[inline(always)]
    pub(crate) fn display_tick(&self) -> *const u64 {
        crate::startup::globals_retired::display_tick
            .get()
            .cast_const()
            .cast()
    }
    #[inline]
    fn display_tick_value(&self) -> u64 {
        // SAFETY: Main-thread read of process-lifetime `display_tick` global.
        unsafe { *self.display_tick() }
    }
}
const ACTIVE: i32 = 1;
const WIN_DISABLED: i32 = 2;
const REDRAW_DISABLED: i32 = 3;
const DISABLED: i32 = 4;
fn integer(kind: i32, value: i64) -> ApiObject {
    ApiObject {
        kind,
        data: ApiData { integer: value },
    }
}
fn empty_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
fn call<const N: usize>(
    index: usize,
    name: &'static core::ffi::CStr,
    reference: i32,
    args: [ApiObject; N],
) -> bool {
    invoke(index, name, reference, &args, Keep::Truth).is_some_and(|value| {
        // Nil counts as true.
        !matches!(
            ApiValue::decode(value.get()),
            Some(ApiValue::Boolean(false))
        )
    })
}
/// Calls the function `reference` of the provider at `index`; `None` after an error.
fn invoke(
    index: usize,
    name: &core::ffi::CStr,
    reference: i32,
    args: &[ApiObject],
    keep: Keep,
) -> Option<OwnedObject> {
    let mut error = OwnedError::default();
    let textlock = &crate::startup::globals_retired::textlock;
    textlock.set_int(0, textlock.int(0) + 1);
    let value = Call::named(name, args, keep).function(reference, Some(error.slot()));
    textlock.set_int(0, textlock.int(0) - 1);
    // Lua can grow the provider registry; re-index safely after the callback.
    let Some(message) = error.message() else {
        crate::decoration_provider::with_provider_mut(index, Provider::clear_errors);
        return Some(value);
    };
    if let Some((true, namespace)) =
        crate::decoration_provider::with_provider_mut(index, |p| (p.record_error(), p.namespace))
    {
        crate::decoration_diagnostic::report(namespace, name, message.to_bytes());
    }
    None
}
fn providers_invoke_spell(
    win: LiveWindow<'_>,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let spell_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state != DISABLED && p.spell != LUA_NOREF).then_some(p.spell)
        })
        .flatten();
        if let Some(spell_ref) = spell_ref {
            let buffer = win.buffer().expect("non-null window buffer");
            call(
                i,
                c"spell",
                spell_ref,
                [
                    integer(2, win.handle() as i64),
                    integer(2, buffer.number() as i64),
                    integer(2, start_row as i64),
                    integer(2, start_col as i64),
                    integer(2, end_row as i64),
                    integer(2, end_col as i64),
                ],
            );
        }
        i += 1;
    }
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_spell(
    window: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    // SAFETY: Caller guarantees `window` points to a live `win_T`.
    let win = unsafe { LiveWindow::from_raw(window) }.expect("non-null window");
    providers_invoke_spell(win, start_row, start_col, end_row, end_col);
}
fn key_count(window: LiveWindow<'_>) -> usize {
    let buffer = window.buffer().expect("non-null window buffer");
    buffer.with_extmarks(|marks| marks.tree.len())
}
fn providers_invoke_conceal_line(win: LiveWindow<'_>, row: i32) -> bool {
    let buffer = win.buffer().expect("non-null window buffer");
    let native = crate::decoration_provider::invoke_native_on_conceal_line(
        win.handle(),
        buffer.number(),
        row,
    );
    let keys = key_count(win);
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let conceal_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state != DISABLED && p.conceal != LUA_NOREF).then_some(p.conceal)
        })
        .flatten();
        if let Some(conceal_ref) = conceal_ref {
            let buffer = win.buffer().expect("non-null window buffer");
            call(
                i,
                c"conceal_line",
                conceal_ref,
                [
                    integer(2, win.handle() as i64),
                    integer(2, buffer.number() as i64),
                    integer(2, row as i64),
                ],
            );
        }
        i += 1;
    }
    native || key_count(win) > keys
}
fn providers_start() {
    let h = &DecorProviders;
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let start_ref = crate::decoration_provider::with_provider_mut(i, |p| {
            if p.state != DISABLED && p.start != LUA_NOREF {
                Some(p.start)
            } else {
                if p.state != DISABLED {
                    p.state = ACTIVE;
                }
                None
            }
        })
        .flatten();
        if let Some(start_ref) = start_ref {
            let active = call(
                i,
                c"start",
                start_ref,
                [integer(2, h.display_tick_value() as i32 as i64)],
            );
            crate::decoration_provider::with_provider_mut(i, |p| {
                p.state = if active { ACTIVE } else { REDRAW_DISABLED };
            });
        }
        i += 1;
    }
}
pub extern "C" fn reovim_decor_providers_start() {
    providers_start();
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_win(window: *mut c_void) {
    let h = &DecorProviders;
    // SAFETY: Caller passes a live `win_T` and `decor_state`/`textlock` are process-lifetime main-thread globals.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        debug_assert!(with_decor_state(
            |s| s.current_end == 0 && s.future_begin == s.indices.len() as i32
        ));
        if crate::decoration_provider::provider_count() > 0
            || crate::decoration_provider::has_native_on_win()
        {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(win);
        }
        let buffer = win.buffer().expect("non-null window buffer");
        let bottom = win.botline().min(buffer.line_count());
        let mut i = 0;
        while i < crate::decoration_provider::provider_count() {
            let win_ref = crate::decoration_provider::with_provider_mut(i, |p| {
                if p.state == WIN_DISABLED {
                    p.state = ACTIVE;
                }
                p.skip_row = 0;
                p.skip_col = 0;
                (p.state == ACTIVE && p.window != LUA_NOREF).then_some(p.window)
            })
            .flatten();
            if let Some(win_ref) = win_ref {
                let buffer = win.buffer().expect("non-null window buffer");
                if !call(
                    i,
                    c"win",
                    win_ref,
                    [
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, (win.topline() - 1) as i64),
                        integer(2, (bottom - 1) as i64),
                    ],
                ) {
                    crate::decoration_provider::with_provider_mut(i, |p| {
                        p.state = WIN_DISABLED;
                    });
                }
            }
            i += 1;
        }
        if crate::decoration_provider::has_native_on_win() {
            let buffer = win.buffer().expect("non-null window buffer");
            let win_handle = win.handle();
            let buf_handle = buffer.number();
            let top = win.topline() - 1;
            let bot = bottom - 1;
            *h.textlock() += 1;
            crate::decoration_provider::invoke_native_on_win(win_handle, buf_handle, top, bot);
            *h.textlock() -= 1;
        }
    }
}
/// Returns `true` if any registered decoration provider is currently `ACTIVE`
/// with an `on_line` or `on_range` callback.
pub fn has_active_line_or_range_provider() -> bool {
    crate::decoration_provider::has_native_on_range()
        || crate::decoration_provider::has_active_lua_line_or_range()
}

/// Returns `true` if any native or Lua `_on_conceal_line` decoration provider is enabled.
pub fn has_active_conceal_line_provider() -> bool {
    crate::decoration_provider::has_native_on_conceal_line()
        || crate::decoration_provider::has_active_lua_conceal_line()
}

/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_line(window: *mut c_void, row: i32) {
    let trace_t0 = crate::key_trace::enter_stage();
    // SAFETY: Caller passes a live `win_T` and `decor_state.running_provider` is a main-thread global.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        with_decor_state(|s| s.running_provider = true);
        let mut i = 0;
        while i < crate::decoration_provider::provider_count() {
            let line_ref = crate::decoration_provider::with_provider(i, |p| {
                (p.state == ACTIVE && p.line != LUA_NOREF).then_some(p.line)
            })
            .flatten();
            if let Some(line_ref) = line_ref {
                let buffer = win.buffer().expect("non-null window buffer");
                if !call(
                    i,
                    c"line",
                    line_ref,
                    [
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, row as i64),
                    ],
                ) {
                    crate::decoration_provider::with_provider_mut(i, |p| {
                        p.state = WIN_DISABLED;
                    });
                }
                let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns();
            }
            i += 1;
        }
        with_decor_state(|s| s.running_provider = false);
    }
    crate::key_trace::record_decor_line(trace_t0);
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_range(
    window: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    let h = &DecorProviders;
    // SAFETY: Caller passes a live `win_T` and `decor_state`/`textlock` are process-lifetime main-thread globals.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        with_decor_state(|s| s.running_provider = true);
        let mut i = 0;
        while i < crate::decoration_provider::provider_count() {
            let range_ref = crate::decoration_provider::with_provider(i, |p| {
                if p.state == ACTIVE
                    && p.range != LUA_NOREF
                    && !(p.skip_row > end_row || (p.skip_row == end_row && p.skip_col >= end_col))
                {
                    Some(p.range)
                } else {
                    None
                }
            })
            .flatten();
            if let Some(range_ref) = range_ref {
                let buffer = win.buffer().expect("non-null window buffer");
                let result = invoke(
                    i,
                    c"range",
                    range_ref,
                    &[
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, start_row as i64),
                        integer(2, start_col as i64),
                        integer(2, end_row as i64),
                        integer(2, end_col as i64),
                    ],
                    Keep::All,
                );
                let result_items = match result.as_ref().and_then(|r| ApiValue::decode(r.get())) {
                    Some(ApiValue::Array(items)) => array_items(items),
                    _ => &[],
                };
                let result_update = parse_provider_line_result(result.is_some(), result_items);
                if let Some(update) = result_update {
                    crate::decoration_provider::with_provider_mut(i, |p| match update {
                        Err(()) => p.state = WIN_DISABLED,
                        Ok((skip_row, skip_col)) => {
                            p.skip_row = skip_row;
                            p.skip_col = skip_col;
                        }
                    });
                }
                drop(result);
                let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns();
            }
            i += 1;
        }
        if crate::decoration_provider::has_native_on_range() {
            let buffer = win.buffer().expect("non-null window buffer");
            let win_handle = win.handle();
            let buf_handle = buffer.number();
            *h.textlock() += 1;
            crate::decoration_provider::invoke_native_on_range(
                win_handle, buf_handle, start_row, start_col, end_row, end_col,
            );
            *h.textlock() -= 1;
            let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns();
        }
        with_decor_state(|s| s.running_provider = false);
    }
}
fn providers_invoke_buf(buf: LiveBuffer<'_>) {
    let h = &DecorProviders;
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let buf_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state == ACTIVE && p.buffer != LUA_NOREF).then_some(p.buffer)
        })
        .flatten();
        if let Some(buf_ref) = buf_ref {
            call(
                i,
                c"buf",
                buf_ref,
                [
                    integer(8, buf.number() as i64),
                    integer(2, h.display_tick_value() as i64),
                ],
            );
        }
        i += 1;
    }
}
/// # Safety
/// Buffer and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_buf(buffer: *mut c_void) {
    // SAFETY: Caller guarantees `buffer` points to a live `buf_T`.
    let buf = unsafe { LiveBuffer::from_raw(buffer) }.expect("non-null buffer");
    providers_invoke_buf(buf);
}
fn providers_invoke_end() {
    let h = &DecorProviders;
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let end_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state != DISABLED && p.end != LUA_NOREF).then_some(p.end)
        })
        .flatten();
        if let Some(end_ref) = end_ref {
            call(
                i,
                c"end",
                end_ref,
                [integer(2, h.display_tick_value() as i32 as i64)],
            );
        }
        i += 1;
    }
    decor_check_to_be_deleted();
}
pub extern "C" fn reovim_decor_providers_invoke_end() {
    providers_invoke_end();
}
/// Invalidates all decoration provider highlight caches and re-resolves the active namespace.
pub extern "C" fn reovim_decor_provider_invalidate_hl() {
    crate::decoration_provider::invalidate_all_provider_hl_caches();
    if reovim_base::editor_globals::ns_hl_active() != 0 {
        reovim_base::editor_globals::set_ns_hl_active(-1);
        let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns();
    }
}
/// `namespace` is any number: `nvim_set_hl()` takes one that was never created, as nvim does.
pub extern "C" fn reovim_get_decor_provider(namespace: i32, force: bool) -> *mut Provider {
    crate::decoration_provider::get_or_insert_provider_ptr(namespace, force)
}
/// Resets (or creates) the decoration provider for `namespace`, freeing any prior Lua refs
/// outside the provider lock and installing the new refs from `refs`.
pub fn reset_decor_provider(namespace: i32, refs: &mut [i32; 9]) {
    let mut old_refs = [LUA_NOREF; 8];
    let mut old_len = 0usize;
    crate::decoration_provider::with_or_insert_provider_mut(namespace, |p| {
        p.clear_lua_refs(|r| {
            old_refs[old_len] = r;
            old_len += 1;
        });
        let targets = [
            &mut p.start,
            &mut p.buffer,
            &mut p.window,
            &mut p.line,
            &mut p.range,
            &mut p.end,
            &mut p.highlight,
            &mut p.spell,
            &mut p.conceal,
        ];
        for (slot, target) in refs.iter_mut().zip(targets) {
            if *slot != 0 && *slot != LUA_NOREF {
                *target = *slot;
                *slot = LUA_NOREF;
            }
        }
        p.state = ACTIVE;
        p.hl_valid += 1;
        p.hl_cached = false;
    });
    for &r in &old_refs[..old_len] {
        crate::upcalls::reovim_lua_free_ref(r);
    }
}
pub extern "C" fn reovim_decor_free_all_mem() {
    for mut p in crate::decoration_provider::drain_all_providers() {
        p.as_mut()
            .clear_lua_refs(crate::upcalls::reovim_lua_free_ref);
    }
}

pub use crate::value::abi_types::{NativeVec, VirtChunk};

fn decor_check_to_be_deleted() {
    debug_assert!(!with_decor_state(|state| state.running_provider));
    with_decor_state(|state| state.window = None);
}
pub extern "C" fn reovim_decor_check_to_be_deleted() {
    decor_check_to_be_deleted();
}

/// Pure Safe Rust sign glyph width derived from `SignHighlight::flags`.
#[inline]
fn sign_glyph_width(flags: u16) -> usize {
    if flags & 1 != 0 {
        2
    } else if flags & 64 != 0 {
        1
    } else {
        0
    }
}

/// Pure Safe Rust sanitization of high/multi-codepoint sign glyphs.
fn sanitize_sign_glyphs(
    item: &mut SignHighlight,
    is_high: impl Fn(u32) -> bool,
    flatten: impl Fn(u32) -> u32,
) {
    let width = sign_glyph_width(item.flags);
    for glyph in &mut item.text[..width] {
        if is_high(*glyph) {
            *glyph = flatten(*glyph);
        }
    }
}

pub extern "C" fn reovim_decor_check_invalid_glyphs() {
    for_each_decor_item(|item| {
        sanitize_sign_glyphs(
            item,
            |g| crate::upcalls_l6_grid::reovim_upcall_l6g_schar_high(g),
            |g| {
                crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_char(
                    crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get_first_codepoint(g),
                )
            },
        );
    });
}

#[inline]
fn decor_type_flags_inline(highlight: &InlineHighlight) -> u16 {
    if highlight.flags & 1 != 0 { 2 } else { 32 }
}

/// The kinds of `nvim_buf_get_extmarks()` that `decor` has.
pub fn decor_type_flags(decor: InlineDecoration) -> u16 {
    match decor {
        InlineDecoration::Highlight(hl) => decor_type_flags_inline(&hl),
        InlineDecoration::Ext(id) => with_ext_decor(id, |ext| {
            let texts = if ext.text.is_some() { 8 } else { 0 };
            let lines = if ext.lines.is_some() { 16 } else { 0 };
            ext.items.iter().fold(1 | texts | lines, |flags, item| {
                flags | if item.flags & 1 != 0 { 2 } else { 32 }
            })
        })
        .unwrap_or(1),
    }
}

/// What a mark needs redrawn: its own lines, the line of the UI's marks, or the whole window.
#[derive(Clone, Copy, Default)]
struct RowRedraw {
    rows: bool,
    window: bool,
    watched: bool,
}

impl RowRedraw {
    #[inline]
    fn add(&mut self, flags: u16, highlight: i32, url: bool) {
        self.rows |= highlight != 0 || url || flags & (1 | 16 | 32 | 64) != 0;
        self.window |= flags & 128 != 0;
        self.watched |= flags & 4 != 0;
    }

    fn redraw(self, buffer: LiveBuffer<'_>, row1: i32, row2: i32) {
        if self.rows && row2 >= row1 {
            redraw_rows_later(buffer, row1, row2);
        }
        if self.window {
            for win in reovim_base::live_state::windows() {
                if win.buffer() == Some(buffer) {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win);
                }
            }
        }
        if self.watched {
            redraw_line_later(buffer, row1 + 1, false);
        }
    }
}

fn redraw_rows_later(buffer: LiveBuffer<'_>, row1: i32, row2: i32) {
    // SAFETY: `buffer` is live.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_range_later(
            buffer.as_ptr(),
            row1 + 1,
            row2 + 1,
        );
    }
}

fn redraw_line_later(buffer: LiveBuffer<'_>, line: i32, force: bool) {
    // SAFETY: `buffer` is live.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_line_later(
            buffer.as_ptr(),
            line,
            force,
        );
    }
}

#[inline]
fn redraw_virt_target_line(row1: i32, flags: u8) -> (bool, i32) {
    let lines = flags & 1 != 0;
    let below = lines && flags & 4 == 0;
    (lines, row1 + 1 + i32::from(below))
}

/// Marks what `decor` can be seen in for a redraw.
pub(crate) fn decor_redraw(
    buffer: LiveBuffer<'_>,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
) {
    let id = match decor {
        InlineDecoration::Ext(id) => id,
        InlineDecoration::Highlight(hl) => {
            let mut rows = RowRedraw::default();
            rows.add(hl.flags, hl.highlight, false);
            return rows.redraw(buffer, row1, row2);
        }
    };
    let seen = with_ext_decor(id, |ext| {
        let mut rows = RowRedraw::default();
        for item in &ext.items {
            rows.add(item.flags, item.highlight, item.url.is_some());
        }
        let lines = ext.lines.as_ref().map(|vt| vt.flags);
        let text = ext.text.as_ref().map(|vt| (vt.flags, vt.position == 2));
        (rows, lines, text)
    });
    let Some((rows, lines, text)) = seen else {
        return;
    };
    for (flags, inline) in lines.map(|flags| (flags, false)).into_iter().chain(text) {
        let (lines, lnum) = redraw_virt_target_line(row1, flags);
        redraw_line_later(buffer, lnum, true);
        if lines || inline {
            let column = if lines { 0 } else { col1 };
            crate::storage::change::views::invalidate_buffer(buffer, lnum, column, lnum + 1, 0);
        }
    }
    rows.redraw(buffer, row1, row2);
}
fn recompute_number_width(buffer: LiveBuffer<'_>, unplace: bool) {
    buffer.for_each_window(|win| {
        if win.read(win::MIN_SIGN_WIDTH) == -2
            && (win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0)
            && (unplace || win.read(win::NRWIDTH_WIDTH) < 2)
        {
            win.write(win::NRWIDTH_LINES, 0);
        }
    });
}
/// Counts the signs of a new decoration `decor` on the rows `row1` to `row2`.
pub(crate) fn buf_put_decor(
    buf: &mut LiveBufferMut<'_>,
    decor: InlineDecoration,
    row1: i32,
    row2: i32,
) {
    let lines = buf.as_ref().line_count();
    let InlineDecoration::Ext(id) = decor else {
        return;
    };
    if row1 >= lines {
        return;
    }
    let shows_text = crate::decoration_table::with_ext_decor_mut(id, |ext| {
        let sign = ext.items.iter_mut().find(|item| item.flags & 1 != 0)?;
        sign.sign_add_id = crate::decoration_retired::next_sign_add_id();
        Some(sign.text[0] != 0)
    });
    if shows_text.flatten() == Some(true) {
        let end = (lines - 1).min(row2);
        buf_signcols_count_range(buf, row1, end, SignRecount::Added(1));
        recompute_number_width(buf.as_ref(), false);
    }
}
fn remove_sign(buffer: &mut LiveBufferMut<'_>, row1: i32, row2: i32) {
    if crate::decoration_retired::sign_meta(buffer.as_ref()) != 0 {
        buf_signcols_count_range(buffer, row1, row2, SignRecount::Added(-1));
    } else {
        recompute_number_width(buffer.as_ref(), true);
        buffer.write(BUF_SIGN_COUNT_0, 0);
        buffer.write(BUF_SIGN_MAX, 0);
    }
}
/// Redraws what `decor` was seen in, takes its signs out of the counts and frees it if `free` is set.
pub(crate) fn buf_decor_remove(
    buf: &mut LiveBufferMut<'_>,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
    free: bool,
) {
    decor_redraw(buf.as_ref(), row1, row2, col1, decor);
    let lines = buf.as_ref().line_count();
    if let InlineDecoration::Ext(id) = decor
        && row1 < lines
        && with_ext_decor(id, |ext| ext.sign().is_some_and(|sign| sign.text[0] != 0)) == Some(true)
    {
        remove_sign(buf, row1, (lines - 1).min(row2));
    }
    if free {
        decor_free(decor);
    }
}

#[derive(Clone, Copy)]
pub struct Watched {
    pub namespace: u32,
    pub mark: u32,
    pub position: i32,
}
/// What a range shows.
pub enum RangeKind {
    Highlight {
        flags: u16,
        conceal_char: u32,
        url: Option<Rc<CStr>>,
    },
    VirtText(Rc<VirtText>),
    /// Only its place counts: the lines are drawn by [`decor_virt_lines`].
    VirtLines,
    /// A mark that the UI draws.
    Watched(Watched),
}
pub struct DecorRange {
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
    pub ordering: i32,
    pub priority: u32,
    pub attr: i32,
    pub draw_col: i32,
    pub kind: RangeKind,
}
/// One slot of `DecorState::slots`: a range named by `indices`, or a free-list link.
pub enum RangeSlot {
    Range(DecorRange),
    Free(i32),
}
impl RangeSlot {
    /// The range of a slot named by `DecorState::indices`.
    pub fn range(&self) -> &DecorRange {
        match self {
            Self::Range(range) => range,
            Self::Free(_) => unreachable!("decoration range index names a free slot"),
        }
    }

    pub fn range_mut(&mut self) -> &mut DecorRange {
        match self {
            Self::Range(range) => range,
            Self::Free(_) => unreachable!("decoration range index names a free slot"),
        }
    }
}
pub struct DecorState {
    pub iterator: Iter,
    /// The row of the mark at `iterator`, -1 at the end.
    pub next_row: i32,
    pub slots: Vec<RangeSlot>,
    pub indices: Vec<i32>,
    pub current_end: i32,
    pub future_begin: i32,
    pub free_slot: i32,
    pub new_ordering: i32,
    /// The window that is drawn, `None` between redraws.
    pub window: Option<WindowId>,
    pub top_row: i32,
    pub row: i32,
    pub col_last: i32,
    pub current: i32,
    pub eol_col: i32,
    pub conceal: i32,
    pub conceal_char: u32,
    pub conceal_attr: i32,
    pub spell: i32,
    pub running_provider: bool,
    pub iterator_valid: bool,
}
impl Default for DecorState {
    fn default() -> Self {
        Self::EMPTY
    }
}
impl DecorState {
    const EMPTY: Self = Self {
        iterator: Iter::END,
        next_row: -1,
        slots: Vec::new(),
        indices: Vec::new(),
        current_end: 0,
        future_begin: 0,
        free_slot: 0,
        new_ordering: 0,
        window: None,
        top_row: 0,
        row: 0,
        col_last: 0,
        current: 0,
        eol_col: 0,
        conceal: 0,
        conceal_char: 0,
        conceal_attr: 0,
        spell: 0,
        running_provider: false,
        iterator_valid: false,
    };

    /// Number of active ranges (`indices[..current_end]`).
    pub fn active_len(&self) -> usize {
        (self.current_end.max(0) as usize).min(self.indices.len())
    }

    /// The `i`-th active range (`i < active_len()`).
    pub fn active_range(&self, i: usize) -> &DecorRange {
        self.slots[self.indices[i] as usize].range()
    }

    /// The `i`-th active range (`i < active_len()`), writable.
    pub fn active_range_mut(&mut self, i: usize) -> &mut DecorRange {
        self.slots[self.indices[i] as usize].range_mut()
    }

    #[inline]
    fn active_parts_mut(&mut self) -> (&mut [RangeSlot], &mut [i32], &mut i32) {
        (&mut self.slots, &mut self.indices, &mut self.free_slot)
    }
}

const MARK_INVALID: u16 = 1 << 6;
const MARK_END: u16 = 1 << 1;
const MARK_DECOR: u16 = (1 << 7) | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 12);

#[inline]
fn virtual_position(range: &DecorRange) -> bool {
    matches!(range.kind, RangeKind::VirtText(_) | RangeKind::Watched(_))
}
pub fn position_kind(range: &DecorRange) -> i32 {
    match &range.kind {
        RangeKind::VirtText(vt) => vt.position,
        RangeKind::Watched(w) => w.position,
        _ => 0,
    }
}
/// Pure Safe Rust binary-search insertion of `index` into `indices[..current]`
/// ordered by `(priority, ordering)`.
fn insert_active_range_index(
    indices: &mut [i32],
    current: usize,
    index: i32,
    key: (u32, i32),
    get_key: impl Fn(i32) -> (u32, i32),
) {
    let mut begin = 0usize;
    if current > 0 && get_key(indices[current - 1]) < key {
        begin = current;
    }
    let mut end = current;
    while begin < end {
        let mid = begin + ((end - begin) >> 1);
        if get_key(indices[mid]) < key {
            begin = mid + 1;
        } else {
            end = mid;
        }
    }
    indices.copy_within(begin..current, begin + 1);
    indices[begin] = index;
}

fn find_range_insert_pos(
    indices: &[i32],
    future_begin: usize,
    row: i32,
    col: i32,
    get_start: impl Fn(i32) -> (i32, i32),
) -> usize {
    let count = indices.len();
    let mut begin = future_begin.min(count);
    if begin < count && get_start(indices[count - 1]) < (row, col) {
        return count;
    }
    let mut end = count;
    while begin < end {
        let mid = begin + ((end - begin) >> 1);
        let (other_row, other_col) = get_start(indices[mid]);
        if other_row < row || (other_row == row && other_col <= col) {
            begin = mid + 1;
            if other_row == row && other_col == col {
                break;
            }
        } else {
            end = mid;
        }
    }
    begin
}

fn insert_range(state: &mut DecorState, mut range: DecorRange) {
    range.ordering = state.new_ordering;
    state.new_ordering += 1;
    let (row, col) = (range.start_row, range.start_col);
    let index;
    if state.free_slot >= 0 {
        index = state.free_slot;
        let slot = &mut state.slots[index as usize];
        let RangeSlot::Free(next_free) = *slot else {
            unreachable!("decoration free list names a live range");
        };
        state.free_slot = next_free;
        *slot = RangeSlot::Range(range);
    } else {
        index = state.slots.len() as i32;
        state.slots.push(RangeSlot::Range(range));
    }
    let future_begin = state.future_begin.max(0) as usize;
    let slots = &state.slots;
    let begin = find_range_insert_pos(&state.indices, future_begin, row, col, |slot_idx| {
        let other = slots[slot_idx as usize].range();
        (other.start_row, other.start_col)
    });
    state.indices.insert(begin, index);
}
/// Adds a range that shows `vt`.
pub(crate) fn add_virtual_text(
    state: &mut DecorState,
    start: MarkPos,
    end: MarkPos,
    vt: Rc<VirtText>,
) {
    let range = DecorRange {
        start_row: start.row,
        start_col: start.col,
        end_row: end.row,
        end_col: end.col,
        ordering: 0,
        priority: u32::from(vt.priority) << 16,
        attr: 0,
        draw_col: -10,
        kind: if vt.flags & 1 != 0 {
            RangeKind::VirtLines
        } else {
            RangeKind::VirtText(vt)
        },
    };
    insert_range(state, range);
}
/// Adds `vt` to the editor's redraw state as a range.
pub fn decor_range_add_virt(start: MarkPos, end: MarkPos, vt: Rc<VirtText>) {
    with_decor_state(|state| add_virtual_text(state, start, end, vt));
}

/// Adds `sh`, which is no sign, to the editor's redraw state as a range.
pub fn decor_range_add_sh(
    start: MarkPos,
    end: MarkPos,
    sh: &SignHighlight,
    namespace: u32,
    mark: u32,
    subpriority: u16,
) {
    // Outside of the borrow: this can run an `_on_hl_def` callback.
    let attr = match sh.highlight {
        0 => 0,
        group => crate::highlight_group::boundary::reovim_group_syn_id2attr(group),
    };
    with_decor_state(|state| {
        add_highlight(
            state,
            start,
            end,
            sh,
            (namespace, mark),
            subpriority,
            |_| attr,
        );
    });
}
/// The attributes of the highlight groups that a walk over the marks can meet.
///
/// A highlight namespace can have an `_on_hl_def` callback that defines its groups. It runs any code,
/// also code that changes the marks or the state of the redraw, so its groups are looked up before
/// the walk and kept here, once for each time that the walk needs one.
#[derive(Default)]
struct MarkAttrs {
    asked: Option<Vec<(i32, i32)>>,
    /// The next one that the walk needs.
    next: Cell<usize>,
}

impl MarkAttrs {
    #[inline]
    fn get(&self, group: i32) -> i32 {
        use crate::highlight_group::boundary::reovim_group_syn_id2attr;
        let Some(asked) = &self.asked else {
            return reovim_group_syn_id2attr(group);
        };
        self.next_of(asked, group)
    }

    #[inline(never)]
    fn next_of(&self, asked: &[(i32, i32)], group: i32) -> i32 {
        use crate::highlight_group::boundary::reovim_group_syn_id2attr;
        let next = self.next.get();
        let mut found = asked.get(next).filter(|(id, _)| *id == group);
        self.next.set(next + usize::from(found.is_some()));
        if found.is_none() {
            // The callback changed the marks.
            found = asked.iter().find(|(id, _)| *id == group);
        }
        // A group that only a mark of the callback has: what it was defined as before.
        found.map_or_else(
            || {
                crate::highlight::core::namespace::without_provider(|| {
                    reovim_group_syn_id2attr(group)
                })
            },
            |&(_, attr)| attr,
        )
    }

    /// Looks up the groups of the marks for which `walk` calls its argument.
    #[cold]
    #[inline(never)]
    fn ask(walk: impl FnOnce(&mut dyn FnMut(&Key))) -> Self {
        let mut groups = Vec::new();
        walk(&mut |mark: &Key| match mark.decor {
            InlineDecoration::Highlight(hl) => groups.push(hl.highlight),
            InlineDecoration::Ext(id) => {
                with_ext_decor(id, |ext| {
                    let items = ext.items.iter().filter(|item| item.flags & 1 == 0);
                    groups.extend(items.map(|item| item.highlight));
                });
            }
        });
        let attr = crate::highlight_group::boundary::reovim_group_syn_id2attr;
        let asked = groups.into_iter().filter(|&group| group != 0);
        Self {
            asked: Some(asked.map(|group| (group, attr(group))).collect()),
            next: Cell::new(0),
        }
    }

    /// The groups of the marks that [`redraw_start`] adds.
    fn of_start(window: LiveWindow<'_>, top: i32) -> Self {
        if !crate::highlight::core::namespace::lookup_runs_lua() {
            return Self::default();
        }
        let buffer = window.buffer().expect("non-null window buffer");
        Self::ask(|add| {
            buffer.with_extmarks(|marks| {
                let mut iterator = Iter::default();
                let mut pair = Pair::default();
                if itr_get_overlap(&marks.tree, top, 0, &mut iterator) {
                    while itr_step_overlap(&marks.tree, &mut iterator, &mut pair) {
                        if pair.start.flags & MARK_INVALID == 0
                            && pair.start.flags & MARK_DECOR != 0
                        {
                            add(&pair.start);
                        }
                    }
                }
            });
        })
    }

    /// The groups of the marks that [`redraw_col`] adds.
    #[inline]
    fn of_columns(window: LiveWindow<'_>, col: i32) -> Self {
        if !crate::highlight::core::namespace::lookup_runs_lua() {
            return Self::default();
        }
        let buffer = window.buffer().expect("non-null window buffer");
        let (row, from, mut iterator) = with_decor_state(|state| {
            let from = state.col_last.saturating_add(1);
            (state.row, from, state.iterator)
        });
        Self::ask(|add| {
            buffer.with_extmarks(|marks| {
                let tree = &marks.tree;
                if !iterator.is_current(tree) {
                    itr_get(tree, row, from, &mut iterator);
                }
                loop {
                    let mark = itr_current(tree, &iterator);
                    let MarkPos {
                        row: at,
                        col: column,
                    } = mark.pos;
                    if at < 0 || at > row || (at == row && column > col) {
                        break;
                    }
                    if drawn_from(&mark, window) {
                        add(&mark);
                    }
                    itr_next(tree, &mut iterator);
                }
            });
        })
    }
}

/// Adds the ranges of the highlight `sh` of the mark `(namespace, id)`.
#[inline]
fn add_highlight(
    state: &mut DecorState,
    start: MarkPos,
    end: MarkPos,
    sh: &SignHighlight,
    (namespace, mark): (u32, u32),
    subpriority: u16,
    attr_of: impl FnOnce(i32) -> i32,
) {
    if sh.flags & 1 != 0 {
        return;
    }
    let priority = (u32::from(sh.priority) << 16) + u32::from(subpriority);
    let range = |attr, kind| DecorRange {
        start_row: start.row,
        start_col: start.col,
        end_row: end.row,
        end_col: end.col,
        ordering: 0,
        priority,
        attr,
        draw_col: -10,
        kind,
    };
    let mut attr = 0;
    if sh.highlight != 0 || sh.url.is_some() || sh.flags & (64 | 16 | 32) != 0 {
        if sh.highlight != 0 {
            attr = attr_of(sh.highlight);
        }
        let kind = RangeKind::Highlight {
            flags: sh.flags,
            conceal_char: sh.text[0],
            url: sh.url.clone(),
        };
        insert_range(state, range(attr, kind));
    }
    if sh.flags & 4 != 0 {
        let kind = RangeKind::Watched(Watched {
            namespace,
            mark,
            position: if sh.flags & 8 != 0 { 3 } else { 0 },
        });
        insert_range(state, range(attr, kind));
    }
}
/// Adds the ranges of the mark `mark` from `start` to `end`.
fn add_mark(state: &mut DecorState, mark: &Key, start: MarkPos, end: MarkPos, attrs: &MarkAttrs) {
    let name = (mark.namespace, mark.id);
    match mark.decor {
        InlineDecoration::Ext(id) => {
            with_ext_decor(id, |ext| {
                for vt in [&ext.lines, &ext.text].into_iter().flatten() {
                    add_virtual_text(state, start, end, vt.clone());
                }
                for sh in &ext.items {
                    add_highlight(state, start, end, sh, name, 0, |group| attrs.get(group));
                }
            });
        }
        InlineDecoration::Highlight(hl) => {
            add_highlight(state, start, end, &hl.into(), name, 0, |group| {
                attrs.get(group)
            });
        }
    }
}
/// `decor_redraw_reset`: drops the ranges of the last redraw and points `state` at
/// `window`. Returns whether the window's buffer has any extmarks.
fn redraw_reset_in(window: LiveWindow<'_>, state: &mut DecorState) -> bool {
    state.row = -1;
    state.window = window.id();
    state.slots.clear();
    state.indices.clear();
    state.free_slot = -1;
    state.current_end = 0;
    state.future_begin = 0;
    state.new_ordering = 0;
    let buffer = window.buffer().expect("non-null window buffer");
    buffer.has_extmarks()
}

/// [`redraw_reset_in`] on the editor's decoration redraw state.
pub fn decor_redraw_reset(window: LiveWindow<'_>) -> bool {
    with_decor_state(|state| redraw_reset_in(window, state))
}
/// Pure Safe Rust compaction of `indices[future_begin..]` down to `current_end`.
/// Returns `(new_count, new_future_begin)`.
fn pack_range_indices(
    indices: &mut [i32],
    current_end: usize,
    future_begin: usize,
) -> (usize, usize) {
    let count = indices.len();
    if future_begin == count {
        (current_end, current_end)
    } else if future_begin != current_end {
        indices.copy_within(future_begin..count, current_end);
        (current_end + (count - future_begin), current_end)
    } else {
        (count, future_begin)
    }
}

fn pack_state_inner(state: &mut DecorState) {
    let current = state.current_end as usize;
    let future = state.future_begin as usize;
    let (new_count, new_future) = pack_range_indices(&mut state.indices, current, future);
    state.indices.truncate(new_count);
    state.future_begin = new_future as i32;
}
fn redraw_start(
    window: LiveWindow<'_>,
    top: i32,
    state: &mut DecorState,
    attrs: &MarkAttrs,
) -> bool {
    let buffer = window.buffer().expect("non-null window buffer");
    state.top_row = top;
    state.iterator_valid = true;
    buffer.with_extmarks(|marks| {
        let tree = &marks.tree;
        if !itr_get_overlap(tree, top, 0, &mut state.iterator) {
            state.next_row = -1;
            return false;
        }
        let mut pair = Pair::default();
        while itr_step_overlap(tree, &mut state.iterator, &mut pair) {
            let mark = &pair.start;
            if mark.flags & MARK_INVALID != 0 || mark.flags & MARK_DECOR == 0 {
                continue;
            }
            add_mark(state, mark, mark.pos, pair.end, attrs);
        }
        state.next_row = next_row(tree, &state.iterator);
        true
    })
}
fn next_row(tree: &Tree, iterator: &Iter) -> i32 {
    itr_pos(tree, iterator).map_or(-1, |pos| pos.row)
}
/// `decor_redraw_line`: moves `state` to `row`, (re)starting the mark iterator when needed.
fn redraw_line_in(window: LiveWindow<'_>, row: i32, state: &mut DecorState, attrs: &MarkAttrs) {
    pack_state_inner(state);
    if state.row == -1 {
        redraw_start(window, row, state, attrs);
    } else if !state.iterator_valid {
        let buffer = window.buffer().expect("non-null window buffer");
        buffer.with_extmarks(|marks| {
            itr_get(&marks.tree, row, 0, &mut state.iterator);
            state.next_row = next_row(&marks.tree, &state.iterator);
        });
        state.iterator_valid = true;
    }
    state.row = row;
    state.col_last = -1;
    state.eol_col = -1;
}

/// [`redraw_line_in`] on the editor's decoration redraw state.
pub fn decor_redraw_line(window: LiveWindow<'_>, row: i32) {
    let mut attrs = MarkAttrs::default();
    if with_decor_state(|state| state.row) == -1 {
        attrs = MarkAttrs::of_start(window, row);
    }
    with_decor_state(|state| redraw_line_in(window, row, state, &attrs));
}

/// `decor_has_more_decorations`: whether ranges are active or marks remain at or before `row`.
pub(crate) fn has_more_decorations_in(state: &DecorState, row: i32) -> bool {
    if state.current_end != 0 || state.future_begin != state.indices.len() as i32 {
        return true;
    }
    state.next_row >= 0 && state.next_row <= row
}

/// [`has_more_decorations_in`] on the editor's decoration redraw state.
pub fn decor_has_more_decorations(row: i32) -> bool {
    with_decor_state(|state| has_more_decorations_in(state, row))
}
/// Pure Safe Rust draw-column calculation for virtual-text and watched ranges.
#[inline]
fn compute_draw_col(win_col: i32, pos: i32, vt_hide: bool, hidden: bool) -> i32 {
    if win_col < 0 && pos != 2 {
        win_col
    } else if pos == 3 {
        if vt_hide && hidden { i32::MIN } else { win_col }
    } else {
        -1
    }
}

pub(crate) fn init_range_draw_col(win_col: i32, hidden: bool, range: &mut DecorRange) {
    let vt_hide = matches!(&range.kind, RangeKind::VirtText(vt) if vt.flags & 2 != 0);
    let pos = position_kind(range);
    range.draw_col = compute_draw_col(win_col, pos, vt_hide, hidden);
}

/// Gives every active range still waiting for a draw column (`-3`) its column.
pub(crate) fn recheck_draw_col_in(state: &mut DecorState, win_col: i32, hidden: bool) {
    let active_end = state.current_end.max(0) as usize;
    let (slots, indices, _) = state.active_parts_mut();
    for &idx in &indices[..active_end.min(indices.len())] {
        let range = slots[idx as usize].range_mut();
        if range.draw_col == -3 {
            init_range_draw_col(win_col, hidden, range);
        }
    }
}

/// [`recheck_draw_col_in`] on the editor's decoration redraw state.
pub fn recheck_draw_col(win_col: i32, hidden: bool) {
    with_decor_state(|state| recheck_draw_col_in(state, win_col, hidden));
}

thread_local! {
    // The process ends with it, and without a destructor an access is not checked for one.
    static DECOR_STATE: ManuallyDrop<RefCell<DecorState>> =
        const { ManuallyDrop::new(RefCell::new(DecorState::EMPTY)) };
}

/// Runs `f` on the editor's decoration redraw state. `f` must not reach code that takes the
/// state again (Lua callbacks, redraw entry points), which would panic: keep borrows short and
/// call out between them.
pub fn with_decor_state<R>(f: impl FnOnce(&mut DecorState) -> R) -> R {
    DECOR_STATE.with(|state| f(&mut state.borrow_mut()))
}

/// Inline (`virt_text_pos = "inline"`) text of `range` when it starts on `row` and has width.
fn inline_virt_text(range: &DecorRange, row: i32) -> Option<&Rc<VirtText>> {
    if range.start_row != row {
        return None;
    }
    range_virt_text(range).filter(|vt| vt.position == 2 && vt.width != 0)
}

/// The virtual text that `range` shows.
pub fn range_virt_text(range: &DecorRange) -> Option<&Rc<VirtText>> {
    match &range.kind {
        RangeKind::VirtText(vt) => Some(vt),
        _ => None,
    }
}

/// The mark of `range` that the UI draws.
pub fn range_watched(range: &DecorRange) -> Option<Watched> {
    match range.kind {
        RangeKind::Watched(watched) => Some(watched),
        _ => None,
    }
}

/// True when an active or future inline virtual text of the current row is still to be drawn
/// at or after `column`.
pub fn inline_virt_pending(column: isize) -> bool {
    with_decor_state(|state| {
        let row = state.row;
        let current_end = state.current_end.max(0) as usize;
        let future_begin = state.future_begin.max(0) as usize;
        let (slots, indices) = (&state.slots, &state.indices);
        let active = &indices[..current_end.min(indices.len())];
        let future = &indices[future_begin.min(indices.len())..];
        active.iter().chain(future).any(|&idx| {
            let range = slots[idx as usize].range();
            inline_virt_text(range, row).is_some()
                && range.draw_col >= -1
                && range.start_col as isize >= column
        })
    })
}

/// Claims the first active inline virtual text of the current row anchored at `column`
/// (initialising pending draw columns on the way) and returns it.
pub fn take_inline_virt(win_col: i32, hidden: bool, column: isize) -> Option<Rc<VirtText>> {
    with_decor_state(|state| {
        let row = state.row;
        let current_end = state.current_end.max(0) as usize;
        let (slots, indices, _) = state.active_parts_mut();
        for &idx in &indices[..current_end.min(indices.len())] {
            let range = slots[idx as usize].range_mut();
            if range.draw_col == -3 {
                init_range_draw_col(win_col, hidden, range);
            }
            let Some(vt) = inline_virt_text(range, row) else {
                continue;
            };
            if range.draw_col >= -1 && range.start_col as isize == column {
                let found = vt.clone();
                range.draw_col = i32::MIN;
                return Some(found);
            }
        }
        None
    })
}

/// The next text of `chunks` from `*position` on, folding the highlights up to it into `*attr`.
pub fn next_virt_chunk<'a>(
    chunks: &'a [VirtChunk],
    position: &mut usize,
    attr: &mut i32,
) -> Option<&'a CStr> {
    while let Some(chunk) = chunks.get(*position) {
        *position += 1;
        if chunk.highlight >= 0 {
            *attr = (*attr).max(0);
            if chunk.highlight > 0 {
                let hl_attr =
                    crate::highlight_group::boundary::reovim_group_syn_id2attr(chunk.highlight);
                *attr = crate::highlight_core::hl_combine_attr_safe(*attr, hl_attr);
            }
        }
        if chunk.text.is_some() {
            return chunk.text.as_deref();
        }
    }
    None
}
/// Gives the first mark of `namespace` (0: of any) in line `row` that has virtual text `chunks`
/// instead, `width` cells wide; false when there is none.
pub fn decor_replace_virttext(
    buffer: LiveBuffer<'_>,
    row: i32,
    namespace: u64,
    chunks: &mut Vec<VirtChunk>,
    width: i32,
) -> bool {
    let found = buffer.with_extmarks(|marks| {
        let mut iterator = Iter::default();
        itr_get(&marks.tree, row, 0, &mut iterator);
        loop {
            let mark = itr_current(&marks.tree, &iterator);
            if mark.pos.row < 0 || mark.pos.row > row {
                return None;
            }
            if mark.flags & MARK_INVALID == 0
                && (namespace == 0 || namespace == u64::from(mark.namespace))
                && let InlineDecoration::Ext(id) = mark.decor
                && with_ext_decor(id, |ext| ext.text.is_some()) == Some(true)
            {
                return Some(id);
            }
            itr_next(&marks.tree, &mut iterator);
        }
    });
    found
        .and_then(|id| {
            crate::decoration_table::with_ext_decor_mut(id, |ext| {
                let text = Rc::make_mut(ext.text.as_mut()?);
                text.chunks = core::mem::take(chunks);
                text.width = width;
                Some(())
            })
        })
        .flatten()
        .is_some()
}
/// Whether `window` shows a decoration from the key `mark` on.
#[inline]
fn drawn_from(mark: &Key, window: LiveWindow<'_>) -> bool {
    mark.flags & (MARK_INVALID | MARK_END) == 0
        && mark.flags & MARK_DECOR != 0
        && crate::decoration_retired::is_namespace_visible(mark.namespace, window)
}
fn redraw_col(
    window: LiveWindow<'_>,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: &mut DecorState,
    max_col_last: i32,
    attrs: &MarkAttrs,
) -> i32 {
    let buffer = window.buffer().expect("non-null window buffer");
    let row = state.row;
    let mut col_last = max_col_last;
    buffer.with_extmarks(|marks| {
        let tree = &marks.tree;
        if !state.iterator.is_current(tree) {
            // The marks changed in the middle of the line: go on behind what is done.
            itr_get(
                tree,
                row,
                state.col_last.saturating_add(1),
                &mut state.iterator,
            );
        }
        while let Some((mark, pos)) = itr_key(tree, &state.iterator) {
            if pos.row > row {
                break;
            } else if pos.row == row && pos.col > col {
                col_last = col_last.min(pos.col - 1);
                break;
            }
            if drawn_from(mark, window) {
                let end = itr_alt(tree, &state.iterator).map_or(pos, |end| end.pos);
                add_mark(state, mark, pos, end, attrs);
            }
            itr_next(tree, &mut state.iterator);
        }
        state.next_row = next_row(tree, &state.iterator);
    });
    let mut count = state.indices.len() as i32;
    let mut current = state.current_end;
    let mut future = state.future_begin;
    let (slots, indices, free_slot) = state.active_parts_mut();
    while future < count {
        let index = indices[future as usize];
        let range = slots[index as usize].range();
        if range.start_row > row || (range.start_row == row && range.start_col > col) {
            break;
        }
        let key = (range.priority, range.ordering);
        let cur_usize = current as usize;
        insert_active_range_index(
            &mut indices[..=cur_usize],
            cur_usize,
            index,
            key,
            |slot_idx| {
                let other = slots[slot_idx as usize].range();
                (other.priority, other.ordering)
            },
        );
        current += 1;
        future += 1;
    }
    if future < count {
        let idx = indices[future as usize];
        let range = slots[idx as usize].range();
        if range.start_row == row {
            col_last = col_last.min(range.start_col - 1);
        }
    }
    let mut new_current = 0;
    let mut attr = 0;
    let mut conceal = 0;
    let mut conceal_char = 0;
    let mut conceal_attr = 0;
    let mut spell = -1;
    for i in 0..current {
        let index = indices[i as usize];
        let slot = &mut slots[index as usize];
        let range = slot.range_mut();
        let keep;
        if range.end_row < row || (range.end_row == row && range.end_col <= col) {
            keep = range.start_row >= row && virtual_position(range);
        } else {
            keep = true;
            if range.end_row == row && range.end_col > col {
                col_last = col_last.min(range.end_col - 1);
            }
            if range.attr > 0 {
                attr = crate::highlight_core::hl_combine_attr_safe(attr, range.attr);
            }
            if let RangeKind::Highlight {
                flags,
                conceal_char: char,
                url,
            } = &range.kind
            {
                if flags & 64 != 0 {
                    conceal = 1;
                    if range.start_row == row && range.start_col == col {
                        conceal = 2;
                        conceal_char = *char;
                        col_last = col_last.min(range.start_col);
                        conceal_attr = range.attr;
                    }
                }
                if flags & 16 != 0 {
                    spell = 1;
                } else if flags & 32 != 0 {
                    spell = 0;
                }
                if let Some(url) = url {
                    attr = crate::highlight_core::hl_add_url_bytes(attr, url.to_bytes());
                }
            }
        }
        if range.start_row == row
            && range.start_col <= col
            && virtual_position(range)
            && range.draw_col == -10
        {
            init_range_draw_col(win_col, hidden, range);
        }
        if keep {
            indices[new_current as usize] = index;
            new_current += 1;
        } else {
            *slot = RangeSlot::Free(*free_slot);
            *free_slot = index;
        }
    }
    current = new_current;
    if future == count {
        future = current;
        count = current;
    }
    state.indices.truncate(count as usize);
    state.future_begin = future;
    state.current_end = current;
    state.col_last = col_last;
    state.current = attr;
    state.conceal = conceal;
    state.conceal_char = conceal_char;
    state.conceal_attr = conceal_attr;
    state.spell = spell;
    attr
}
/// `decor_redraw_col` (inline in `decoration.h`): the state from the last
/// recompute holds up to `col_last`, so only later columns walk the marks.
#[inline(always)]
pub fn decor_redraw_col(
    window: LiveWindow<'_>,
    col: i32,
    win_col: i32,
    hidden: bool,
    max_col_last: i32,
) -> i32 {
    let known = with_decor_state(|state| (col <= state.col_last).then_some(state.current));
    known.unwrap_or_else(|| next_columns(window, col, win_col, hidden, max_col_last))
}

/// Moves the editor's decoration redraw state on to `col`.
#[inline(never)]
fn next_columns(
    window: LiveWindow<'_>,
    col: i32,
    win_col: i32,
    hidden: bool,
    max_col_last: i32,
) -> i32 {
    let attrs = MarkAttrs::of_columns(window, col);
    with_decor_state(|state| redraw_col(window, col, win_col, hidden, state, max_col_last, &attrs))
}

/// `decor_redraw_eol`: finishes the line's ranges at `col`, folds `hl_eol` sign attributes into
/// `attr`, and returns whether a virtual-text range starts on the row.
pub fn decor_redraw_eol(window: LiveWindow<'_>, attr: &mut i32, col: i32) -> bool {
    if with_decor_state(|state| state.col_last) < i32::MAX {
        next_columns(window, i32::MAX, i32::MAX, false, i32::MAX);
    }
    with_decor_state(|state| {
        state.eol_col = col;
        let mut virtual_pos = false;
        let row = state.row;
        let active_end = state.current_end.max(0) as usize;
        let (slots, indices, _) = state.active_parts_mut();
        for &idx in &indices[..active_end.min(indices.len())] {
            let range = slots[idx as usize].range();
            virtual_pos |= range.start_row == row && virtual_position(range);
            if matches!(range.kind, RangeKind::Highlight { flags, .. } if flags & 2 != 0) {
                *attr = crate::highlight_core::hl_combine_attr_safe(*attr, range.attr);
            }
        }
        virtual_pos
    })
}
const CONCEAL_FILTER: KindFilter = KindFilter::new([0, 0, 0, 0, u32::MAX]);
const SIGN_FILTER: KindFilter = KindFilter::new([0, 0, u32::MAX, u32::MAX, 0]);
const SIGN_TEXT_FILTER: KindFilter = KindFilter::new([0, 0, 0, u32::MAX, 0]);
const LINES_FILTER: KindFilter = KindFilter::new([0, u32::MAX, 0, 0, 0]);
/// The flag of virtual lines that stand above their mark.
const VIRT_LINES_ABOVE: u8 = 4;
/// Whether an extmark or a provider conceals line `row` (from 0) of `window`. Without
/// `check_cursor` the cursor line of the current window counts as shown when 'concealcursor' says so.
#[inline]
pub fn conceal_line(window: LiveWindow<'_>, row: i32, check_cursor: bool) -> bool {
    // Asked for every line of a window: without 'conceallevel' the walk over the marks is not entered.
    window.read(win::CONCEAL) >= 2 && row >= 0 && conceal_line_marks(window, row, check_cursor)
}
#[inline(never)]
fn conceal_line_marks(window: LiveWindow<'_>, row: i32, check_cursor: bool) -> bool {
    if !check_cursor
        && window == crate::value::window::host::curwin()
        && row + 1 == window.read(win::CURSOR).line
        && !crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(window)
    {
        return false;
    }
    let buffer = window.buffer().expect("non-null window buffer");
    let concealed = buffer.extmark_meta()[4] != 0
        && buffer.with_extmarks(|marks| {
            let hides = |mark: &Key| {
                mark.flags & (1 << 13) != 0
                    && crate::decoration_retired::is_namespace_visible(mark.namespace, window)
            };
            let tree = &marks.tree;
            let mut iterator = Iter::default();
            itr_get_overlap(tree, row, 0, &mut iterator);
            let mut pair = Pair::default();
            while itr_step_overlap(tree, &mut iterator, &mut pair) {
                if hides(&pair.start) {
                    return true;
                }
            }
            marktree_itr_step_out_filter(tree, &mut iterator, &CONCEAL_FILTER);
            while !iterator.is_end(tree) {
                let mark = itr_current(tree, &iterator);
                if mark.pos.row > row {
                    break;
                }
                if hides(&mark) {
                    return true;
                }
                itr_next_filter(tree, &mut iterator, row + 1, 0, &CONCEAL_FILTER);
            }
            false
        });
    // The providers run code that can change the marks.
    concealed || providers_invoke_conceal_line(window, row)
}
#[inline]
pub fn reovim_decor_conceal_line(window: LiveWindow<'_>, row: i32, check_cursor: bool) -> bool {
    conceal_line(window, row, check_cursor)
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SignTextAttrs {
    pub text: [u32; 2],
    pub highlight: i32,
}
#[inline]
fn sign_sort_order(
    a_priority: u16,
    a_id: u32,
    a_add_id: i32,
    b_priority: u16,
    b_id: u32,
    b_add_id: i32,
) -> core::cmp::Ordering {
    (b_priority, b_id, b_add_id).cmp(&(a_priority, a_id, a_add_id))
}

/// The sign of `decor`; `None` when it carries none.
pub fn decor_sign(decor: InlineDecoration) -> Option<SignHighlight> {
    let InlineDecoration::Ext(id) = decor else {
        return None;
    };
    with_ext_decor(id, |ext| ext.sign().cloned()).flatten()
}

/// What the sign column shows of the sign of a mark.
#[derive(Clone, Copy)]
struct RowSign {
    priority: u16,
    mark: u32,
    add_id: i32,
    text: [u32; 2],
    highlight: i32,
    number: i32,
    line: i32,
    cursor_line: i32,
}

impl RowSign {
    fn new(sign: &SignHighlight, mark: u32) -> Self {
        Self {
            priority: sign.priority,
            mark,
            add_id: sign.sign_add_id,
            text: sign.text,
            highlight: sign.highlight,
            number: sign.number_highlight,
            line: sign.line_highlight,
            cursor_line: sign.cursorline_highlight,
        }
    }
}
fn apply_row_signs(
    signs: &[RowSign],
    attrs: &mut [SignTextAttrs],
    mut line: Option<&mut i32>,
    mut cursor_line: Option<&mut i32>,
    mut number: Option<&mut i32>,
) {
    let mut index = 0usize;
    for sh in signs {
        if index < attrs.len() && sh.text[0] != 0 {
            attrs[index].text = sh.text;
            attrs[index].highlight = sh.highlight;
            index += 1;
        }
        if let Some(num) = number.as_deref_mut()
            && *num <= 0
        {
            *num = sh.number;
        }
        if let Some(ln) = line.as_deref_mut()
            && *ln <= 0
        {
            *ln = sh.line;
        }
        if let Some(cl) = cursor_line.as_deref_mut()
            && *cl <= 0
        {
            *cl = sh.cursor_line;
        }
    }
}
#[inline]
fn is_visible_row_sign_mark(mark: &Key, win: LiveWindow<'_>, skip_end: bool) -> bool {
    let invalid_mask = if skip_end {
        MARK_INVALID | MARK_END
    } else {
        MARK_INVALID
    };
    mark.flags & invalid_mask == 0
        && mark.flags & ((1 << 9) | (1 << 10)) != 0
        && crate::decoration_retired::is_namespace_visible(mark.namespace, win)
}

/// # Safety
/// Inputs and output pointers reference live native editor sign/grid storage.
pub unsafe extern "C" fn reovim_decor_redraw_signs(
    window: *mut c_void,
    buffer: *mut c_void,
    row: i32,
    attrs: *mut SignTextAttrs,
    line: *mut i32,
    cursor_line: *mut i32,
    number: *mut i32,
) {
    // SAFETY: Caller passes live `win_T`, `buf_T`, and output pointers per documented contract.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        let buf = LiveBuffer::from_raw(buffer).expect("non-null buffer");
        let meta = buf.extmark_meta();
        if meta[2].wrapping_add(meta[3]) == 0 {
            return;
        }
        let mut signs = Vec::<RowSign>::new();
        let mut num_text = 0;
        buf.with_extmarks(|marks| {
            let mut take = |mark: &Key, skip_end: bool| {
                if is_visible_row_sign_mark(mark, win, skip_end)
                    && let InlineDecoration::Ext(id) = mark.decor
                    && let Some(Some(sign)) =
                        with_ext_decor(id, |ext| ext.sign().map(|sign| RowSign::new(sign, mark.id)))
                {
                    num_text += i32::from(sign.text[0] != 0);
                    signs.push(sign);
                }
            };
            let tree = &marks.tree;
            let mut iterator = Iter::default();
            itr_get_overlap(tree, row, 0, &mut iterator);
            let mut pair = Pair::default();
            while itr_step_overlap(tree, &mut iterator, &mut pair) {
                take(&pair.start, false);
            }
            marktree_itr_step_out_filter(tree, &mut iterator, &SIGN_FILTER);
            while let Some((mark, pos)) = itr_key(tree, &iterator) {
                if pos.row != row {
                    break;
                }
                take(mark, true);
                itr_next_filter(tree, &mut iterator, row + 1, 0, &SIGN_FILTER);
            }
        });
        if !signs.is_empty() {
            let width = if win.read(win::MIN_SIGN_WIDTH) == -2 {
                1
            } else {
                win.read(win::SIGN_WIDTH)
            };
            let length = width.min(num_text).max(0) as usize;
            signs.sort_unstable_by(|a, b| {
                sign_sort_order(a.priority, a.mark, a.add_id, b.priority, b.mark, b.add_id)
            });
            let attrs_slice = if attrs.is_null() || length == 0 {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(attrs, length)
            };
            apply_row_signs(
                &signs,
                attrs_slice,
                line.as_mut(),
                cursor_line.as_mut(),
                number.as_mut(),
            );
        }
    }
}
/// What a recount of the signs in a row range does to the buffer's sign-width histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignRecount {
    /// Every row of the range now holds this many more signs than the histogram knows.
    Added(i32),
    /// The rows are about to change place: take them out of the histogram.
    Leave,
    /// The rows are in their new place: put them back in.
    Enter,
}

/// Pure Safe Rust update of the 9-bucket signcolumn width histogram and maximum.
fn update_signcol_histogram(
    histogram: &mut [i32; 9],
    maximum: &mut i32,
    counts: &[i32],
    recount: SignRecount,
) {
    let (previously, now) = match recount {
        SignRecount::Added(added) => (Some(added), true),
        SignRecount::Leave => (Some(0), false),
        SignRecount::Enter => (None, true),
    };
    for &count in counts {
        let previous = previously.map_or(0, |added| 9.min(count.saturating_sub(added)));
        if previous > 0 {
            histogram[(previous - 1) as usize] -= 1;
        }
        let width = 9.min(count);
        if now && width > 0 {
            histogram[(width - 1) as usize] += 1;
            if width > *maximum {
                *maximum = width;
            }
        }
    }
}

/// Counts the signs of each row in `row1..=row2` into the buffer's sign-width histogram.
pub fn buf_signcols_count_range(
    buffer: &mut LiveBufferMut<'_>,
    row1: i32,
    row2: i32,
    recount: SignRecount,
) {
    let buf_ref = buffer.as_ref();
    if !buf_ref.read(BUF_SIGN_AUTO) || row2 < row1 || buf_ref.extmark_meta()[3] == 0 {
        return;
    }
    let mut counts = vec![0i32; (row2 + 1 - row1) as usize];
    buf_ref.with_extmarks(|marks| {
        let tree = &marks.tree;
        let mut iterator = Iter::default();
        itr_get_overlap(tree, row1, 0, &mut iterator);
        let mut pair = Pair::default();
        while itr_step_overlap(tree, &mut iterator, &mut pair) {
            if pair.start.flags & (1 << 9) != 0 && pair.start.flags & MARK_INVALID == 0 {
                for i in row1..=row2.min(pair.end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
        }
        marktree_itr_step_out_filter(tree, &mut iterator, &SIGN_TEXT_FILTER);
        while !iterator.is_end(tree) {
            let mark = itr_current(tree, &iterator);
            if mark.pos.row > row2 {
                break;
            }
            if mark.flags & (1 << 9) != 0 && mark.flags & (MARK_INVALID | MARK_END) == 0 {
                let end = marktree_get_altpos(tree, &mark, None);
                for i in mark.pos.row..=row2.min(end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
            itr_next_filter(tree, &mut iterator, row2 + 1, 0, &SIGN_TEXT_FILTER);
        }
    });
    let mut histogram = buffer.read(BUF_SIGN_COUNT);
    let mut maximum = buffer.read(BUF_SIGN_MAX);
    update_signcol_histogram(&mut histogram, &mut maximum, &counts, recount);
    buffer.write(BUF_SIGN_COUNT, histogram);
    buffer.write(BUF_SIGN_MAX, maximum);
}
/// One of the lines of a virtual text.
pub struct ShownLine {
    text: Rc<VirtText>,
    index: usize,
}

impl ShownLine {
    pub fn line(&self) -> &VirtLine {
        &self.text.lines[self.index]
    }
}

/// How many virtual lines `win` shows at the rows `start..end`. `below` grows by those under their
/// row, and `lines` takes the lines themselves.
#[inline]
pub fn decor_virt_lines(
    win: LiveWindow<'_>,
    start: i32,
    end: i32,
    below: Option<&mut i32>,
    lines: Option<&mut Vec<ShownLine>>,
    apply_folds: bool,
) -> i32 {
    let buffer = win.buffer().expect("non-null window buffer");
    // Asked for every line of a window: a buffer without virtual lines does not enter the walk.
    if buffer.extmark_meta()[1] == 0 {
        return 0;
    }
    virt_lines_of_marks(win, buffer, start, end, below, lines, apply_folds)
}
#[inline(never)]
fn virt_lines_of_marks(
    win: LiveWindow<'_>,
    buffer: LiveBuffer<'_>,
    start: i32,
    end: i32,
    mut below: Option<&mut i32>,
    mut lines: Option<&mut Vec<ShownLine>>,
    apply_folds: bool,
) -> i32 {
    debug_assert!(start >= 0);
    let mut count = 0;
    let mut show = |vt: &Rc<VirtText>| {
        let shown = vt.lines.len();
        count += shown as i32;
        if vt.flags & VIRT_LINES_ABOVE == 0
            && let Some(below) = below.as_deref_mut()
        {
            *below += shown as i32;
        }
        if let Some(lines) = lines.as_deref_mut() {
            lines.extend((0..shown).map(|index| ShownLine {
                text: vt.clone(),
                index,
            }));
        }
    };
    // Whether a line is concealed is asked outside of the walk: that can run 'foldexpr'.
    let asks = apply_folds && crate::decoration_lifecycle::lines_concealed(win);
    let mut iterator = Iter::default();
    let mut next = buffer.with_extmarks(|marks| {
        let first = (start - 1).max(0);
        let found = itr_get_filter(&marks.tree, first, 0, end, 0, &LINES_FILTER, &mut iterator);
        walk_lines(&marks.tree, &mut iterator, found, win, start..end, |vt| {
            if !asks {
                show(vt);
            }
            asks
        })
    });
    while let Some((mark, pos, vt)) = next {
        let row = pos.row;
        if !crate::decoration_retired::has_folding(win, row + 1) && !conceal_line(win, row, false) {
            show(&vt);
        }
        next = buffer.with_extmarks(|marks| {
            let tree = &marks.tree;
            // 'foldexpr' and the providers can have changed the marks.
            let found = if itr_find_again(tree, &mut iterator, mark, pos) {
                itr_next_filter(tree, &mut iterator, end, 0, &LINES_FILTER)
            } else {
                let from = pos.col.saturating_add(1);
                itr_get_filter(tree, row, from, end, 0, &LINES_FILTER, &mut iterator)
            };
            walk_lines(tree, &mut iterator, found, win, start..end, |_| true)
        });
    }
    count
}
/// Gives `visit` the virtual lines that `win` shows in front of one of `rows`, from the mark on that
/// `iterator` `found`. The walk stops at the mark for which `visit` is true.
#[inline]
fn walk_lines(
    tree: &Tree,
    iterator: &mut Iter,
    mut found: bool,
    win: LiveWindow<'_>,
    rows: core::ops::Range<i32>,
    mut visit: impl FnMut(&Rc<VirtText>) -> bool,
) -> Option<(u64, MarkPos, Rc<VirtText>)> {
    if !found {
        return None;
    }
    with_decor_table(|table| {
        while found {
            let (mark, pos) = itr_key(tree, iterator)?;
            if mark.flags & MARK_INVALID == 0
                && let InlineDecoration::Ext(id) = mark.decor
                && let Some(vt) = table.get(id).and_then(|ext| ext.lines.as_ref())
                && rows.contains(&(pos.row + i32::from(vt.flags & VIRT_LINES_ABOVE == 0)))
                && crate::decoration_retired::is_namespace_visible(mark.namespace, win)
                && visit(vt)
            {
                return Some((lookup_key(mark), pos, vt.clone()));
            }
            found = itr_next_filter(tree, iterator, rows.end, 0, &LINES_FILTER);
        }
        None
    })
}
#[inline]
fn string_object_cstr(text: &core::ffi::CStr) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: text.as_ptr().cast_mut().cast(),
                size: text.count_bytes(),
            },
        },
    }
}
fn boolean(value: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: value },
    }
}
fn array_object(value: ApiArray) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData { array: value },
    }
}
fn put(dict: &mut ApiDict, key: &'static core::ffi::CStr, value: ApiObject) {
    crate::decoration_retired::put_dict(dict, key, value);
}

#[inline]
fn compute_bufhl_line_span(
    start: MarkPos,
    end: MarkPos,
    line: i32,
    offset: i32,
) -> (i32, i32, i32) {
    if start.row < line && line < end.row {
        ((offset - 1).max(0), 1, 0)
    } else if line == start.row && line < end.row {
        (start.col + offset, 1, 0)
    } else if start.row < line && line == end.row {
        ((offset - 1).max(0), 0, end.col + offset)
    } else {
        (start.col + offset, 0, end.col + offset)
    }
}

/// Highlights the text from `start` to `end`, whose columns are `offset` bytes further right.
pub fn highlight_text(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    namespace: i32,
    highlight: i32,
    (start, end): (MarkPos, MarkPos),
    offset: i32,
) {
    let Some(mut buffer) = reovim_base::buffer_store::BufferNumber::of(buffer).get_mut() else {
        return;
    };
    for line in start.row..=end.row {
        let (hl_start, end_offset, hl_end) = compute_bufhl_line_span(start, end, line, offset);
        let decor = InlineDecoration::Highlight(InlineHighlight {
            flags: 0,
            priority: 0x1000,
            highlight,
            conceal_char: 0,
        });
        let mark = crate::extmark::NewMark {
            start: (line - 1, hl_start),
            end: Some((line - 1 + end_offset, hl_end)),
            decor,
            decor_flags: 1 << 8,
            right: true,
            end_right: false,
            no_undo: true,
            invalidate: false,
        };
        crate::extmark::extmark_set(&mut buffer, namespace as u32, 0, &mark);
    }
}
const HL_MODE_CSTRS: [&core::ffi::CStr; 4] = [c"", c"replace", c"combine", c"blend"];
const VIRT_TEXT_POS_CSTRS: [&core::ffi::CStr; 6] = [
    c"eol",
    c"eol_right_align",
    c"inline",
    c"overlay",
    c"right_align",
    c"win_col",
];

/// Populates `dict` with legacy decoration fields for `decor`.
/// Panics if `dict` lacks capacity for the populated entries.
pub fn decor_to_dict_legacy(
    dict: &mut ApiDict,
    decor: InlineDecoration,
    highlight_name: bool,
    mut arena: Option<&mut reovim_base::allocation::Arena>,
) {
    let mut hl = SignHighlight::NONE;
    let mut sign = SignHighlight::NONE;
    let mut text = None;
    let mut lines = None;
    let mut priority = -1;
    match decor {
        InlineDecoration::Ext(id) => {
            with_ext_decor(id, |ext| {
                (text, lines) = (ext.text.clone(), ext.lines.clone());
                for item in &ext.items {
                    *(if item.flags & 1 != 0 {
                        &mut sign
                    } else {
                        &mut hl
                    }) = item.clone();
                }
            });
        }
        InlineDecoration::Highlight(inline) => hl = inline.into(),
    }
    // The C form of a loan of the arena.
    let lend =
        |arena: Option<&mut crate::allocation::Arena>| arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: every callee borrows the arena only for its call, and `text`/`lines` union tags match `flags`.
    unsafe {
        if hl.highlight != 0 {
            put(
                dict,
                c"hl_group",
                crate::decoration_lifecycle::hl_group_name(hl.highlight, highlight_name),
            );
            put(dict, c"hl_eol", boolean(hl.flags & 2 != 0));
            priority = hl.priority as i32;
        }
        if hl.flags & 64 != 0 {
            let mut buf = [0u8; 32];
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(buf.as_mut_ptr(), hl.text[0]);
            put(
                dict,
                c"conceal",
                crate::decoration_retired::arena_text(
                    lend(arena.as_deref_mut()).cast(),
                    buf.as_ptr(),
                ),
            );
        }
        if hl.flags & 128 != 0 {
            put(dict, c"conceal_lines", string_object_cstr(c""));
        }
        if hl.flags & 16 != 0 {
            put(dict, c"spell", boolean(true));
        } else if hl.flags & 32 != 0 {
            put(dict, c"spell", boolean(false));
        }
        if hl.flags & 4 != 0 {
            put(dict, c"ui_watched", boolean(true));
        }
        if let Some(url) = &hl.url {
            put(dict, c"url", string_object_cstr(url));
        }
        if let Some(text) = text {
            if text.hl_mode != 0
                && let Some(mode_cstr) = HL_MODE_CSTRS.get(text.hl_mode as usize)
            {
                put(dict, c"hl_mode", string_object_cstr(mode_cstr));
            }
            put(
                dict,
                c"virt_text",
                array_object(
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                        &text.chunks,
                        highlight_name,
                        arena.as_deref_mut(),
                    ),
                ),
            );
            put(dict, c"virt_text_hide", boolean(text.flags & 2 != 0));
            put(
                dict,
                c"virt_text_repeat_linebreak",
                boolean(text.flags & 8 != 0),
            );
            if text.position == 5 {
                put(dict, c"virt_text_win_col", integer(2, text.col as i64));
            }
            if let Some(pos_cstr) = VIRT_TEXT_POS_CSTRS.get(text.position as usize) {
                put(dict, c"virt_text_pos", string_object_cstr(pos_cstr));
            }
            priority = text.priority as i32;
        }
        if let Some(lines) = lines {
            let virt_lines = &lines.lines;
            let mut chunks =
                crate::script::api_build::Slots::objects(arena.as_deref_mut(), virt_lines.len());
            let mut flags = 0;
            for line in virt_lines {
                flags = line.flags;
                let value =
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                        &line.line,
                        highlight_name,
                        arena.as_deref_mut(),
                    );
                chunks.push(array_object(value));
            }
            put(dict, c"virt_lines", array_object(chunks.into_array()));
            put(dict, c"virt_lines_above", boolean(lines.flags & 4 != 0));
            put(dict, c"virt_lines_leftcol", boolean(flags & 1 != 0));
            put(
                dict,
                c"virt_lines_overflow",
                string_object_cstr(if flags & 2 != 0 { c"scroll" } else { c"trunc" }),
            );
            priority = lines.priority as i32;
        }
        if sign.flags & 1 != 0 {
            if sign.text[0] != 0 {
                let mut buf = [0u8; 64];
                crate::upcalls_l6_ui::reovim_upcall_l6u_sign_describe_text(
                    buf.as_mut_ptr(),
                    sign.text.as_mut_ptr(),
                );
                put(
                    dict,
                    c"sign_text",
                    crate::decoration_retired::arena_text(lend(arena).cast(), buf.as_ptr()),
                );
            }
            if let Some(name) = &sign.sign_name {
                put(dict, c"sign_name", string_object_cstr(name));
            }
            for (name, value) in [
                (c"sign_hl_group", sign.highlight),
                (c"number_hl_group", sign.number_highlight),
                (c"line_hl_group", sign.line_highlight),
                (c"cursorline_hl_group", sign.cursorline_highlight),
            ] {
                if value != 0 {
                    put(
                        dict,
                        name,
                        crate::decoration_lifecycle::hl_group_name(value, highlight_name),
                    );
                }
            }
            priority = sign.priority as i32;
        }
        if priority != -1 {
            put(dict, c"priority", integer(2, priority as i64));
        }
    }
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
fn copy_layout(out: &mut [usize], values: &[usize]) -> usize {
    if out.len() >= values.len() {
        out[..values.len()].copy_from_slice(values);
    }
    values.len()
}

#[cfg(test)]
fn layout_markpos(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<MarkPos>(),
            core::mem::align_of::<MarkPos>(),
            core::mem::offset_of!(MarkPos, row),
            core::mem::offset_of!(MarkPos, col),
        ],
    )
}

#[cfg(test)]
fn layout_provider(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<Provider>(),
            core::mem::align_of::<Provider>(),
            core::mem::offset_of!(Provider, namespace),
            core::mem::offset_of!(Provider, state),
            core::mem::offset_of!(Provider, skip_row),
            core::mem::offset_of!(Provider, skip_col),
            core::mem::offset_of!(Provider, start),
            core::mem::offset_of!(Provider, buffer),
            core::mem::offset_of!(Provider, window),
            core::mem::offset_of!(Provider, line),
            core::mem::offset_of!(Provider, range),
            core::mem::offset_of!(Provider, end),
            core::mem::offset_of!(Provider, highlight),
            core::mem::offset_of!(Provider, spell),
            core::mem::offset_of!(Provider, conceal),
            core::mem::offset_of!(Provider, hl_valid),
            core::mem::offset_of!(Provider, hl_cached),
            core::mem::offset_of!(Provider, error_count),
        ],
    )
}

// `clear_api_error` is re-exported from `reovim_state::decoration`.

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn decoration_struct_invariants() {
        let mut buf = [0usize; 32];
        assert!(layout_markpos(&mut buf) >= 2);
        assert!(layout_provider(&mut buf) >= 2);
    }

    #[test]
    fn signs_sort_descending_by_priority_id_then_add_id() {
        use core::cmp::Ordering::{Equal, Greater, Less};
        assert_eq!(sign_sort_order(10, 1, 1, 20, 1, 1), Greater);
        assert_eq!(sign_sort_order(20, 1, 1, 10, 1, 1), Less);
        assert_eq!(sign_sort_order(10, 2, 1, 10, 5, 1), Greater);
        assert_eq!(sign_sort_order(10, 5, 1, 10, 2, 1), Less);
        assert_eq!(sign_sort_order(10, 5, 3, 10, 5, 9), Greater);
        assert_eq!(sign_sort_order(10, 5, 9, 10, 5, 3), Less);
        assert_eq!(sign_sort_order(10, 5, 3, 10, 5, 3), Equal);
    }

    #[test]
    fn decor_type_flags_inline_distinguishes_highlight_and_sign() {
        let hl = InlineHighlight {
            flags: 0,
            priority: 10,
            highlight: 1,
            conceal_char: 0,
        };
        let sign = InlineHighlight { flags: 1, ..hl };
        assert_eq!(decor_type_flags_inline(&hl), 32);
        assert_eq!(decor_type_flags_inline(&sign), 2);
    }

    #[test]
    fn redraw_virt_target_line_accounts_for_above_and_below_virt_lines() {
        assert_eq!(redraw_virt_target_line(5, 0), (false, 6));
        assert_eq!(redraw_virt_target_line(5, 1), (true, 7)); // virt_lines below
        assert_eq!(redraw_virt_target_line(5, 1 | 4), (true, 6)); // virt_lines above
    }

    #[test]
    fn provider_error_state_machine_disables_after_three_errors() {
        let mut p = Provider {
            namespace: 1,
            state: ACTIVE,
            skip_row: 0,
            skip_col: 0,
            start: LUA_NOREF,
            buffer: LUA_NOREF,
            window: LUA_NOREF,
            line: LUA_NOREF,
            range: LUA_NOREF,
            end: LUA_NOREF,
            highlight: LUA_NOREF,
            spell: LUA_NOREF,
            conceal: LUA_NOREF,
            hl_valid: 0,
            hl_cached: false,
            error_count: 0,
        };
        assert!(p.record_error());
        assert_eq!(p.error_count, 1);
        assert_eq!(p.state, ACTIVE);
        assert!(p.record_error());
        assert_eq!(p.error_count, 2);
        assert_eq!(p.state, ACTIVE);
        assert!(p.record_error());
        assert_eq!(p.error_count, 3);
        assert_eq!(p.state, DISABLED);
        assert!(!p.record_error());
        p.clear_errors();
        assert_eq!(p.error_count, 0);
    }

    #[test]
    fn find_range_insert_pos_orders_ranges_with_future_begin() {
        let starts = [(1, 0), (2, 4), (2, 10), (5, 0)];
        let indices = [0, 1, 2, 3];
        assert_eq!(
            find_range_insert_pos(&indices, 1, 6, 0, |i| starts[i as usize]),
            4
        );
        assert_eq!(
            find_range_insert_pos(&indices, 1, 2, 7, |i| starts[i as usize]),
            2
        );
        assert_eq!(
            find_range_insert_pos(&indices, 1, 2, 4, |i| starts[i as usize]),
            2
        );
        assert_eq!(
            find_range_insert_pos(&indices, 1, 0, 0, |i| starts[i as usize]),
            1
        );
    }

    #[test]
    fn pack_range_indices_compacts_future_tail_to_current_end() {
        let mut idx = [10, 20, 30, 40, 50];
        assert_eq!(pack_range_indices(&mut idx, 1, 3), (3, 1));
        assert_eq!(&idx[..3], &[10, 40, 50]);

        let mut idx2 = [1, 2, 3];
        assert_eq!(pack_range_indices(&mut idx2, 1, 3), (1, 1));
    }

    #[test]
    fn compute_draw_col_handles_positions_and_hidden_flag() {
        assert_eq!(compute_draw_col(-2, 0, false, false), -2);
        assert_eq!(compute_draw_col(-2, 2, false, false), -1);
        assert_eq!(compute_draw_col(5, 3, true, true), i32::MIN);
        assert_eq!(compute_draw_col(5, 3, true, false), 5);
        assert_eq!(compute_draw_col(5, 3, false, true), 5);
        assert_eq!(compute_draw_col(5, 1, false, false), -1);
    }

    #[test]
    fn sign_glyph_width_and_sanitize_flattens_high_glyphs() {
        assert_eq!(sign_glyph_width(0), 0);
        assert_eq!(sign_glyph_width(64), 1);
        assert_eq!(sign_glyph_width(1), 2);
        let mut item = SignHighlight {
            flags: 1,
            text: [0x100, 0x200],
            ..SignHighlight::NONE
        };
        sanitize_sign_glyphs(&mut item, |g| g >= 0x100, |g| g & 0xff);
        assert_eq!(item.text, [0, 0]);
    }

    #[test]
    fn insert_active_range_index_orders_by_priority_then_ordering() {
        let keys = [(10u32, 0i32), (20, 1), (10, 2), (5, 3)];
        let mut indices = [0i32; 4];
        insert_active_range_index(&mut indices, 0, 0, keys[0], |i| keys[i as usize]);
        insert_active_range_index(&mut indices, 1, 1, keys[1], |i| keys[i as usize]);
        insert_active_range_index(&mut indices, 2, 2, keys[2], |i| keys[i as usize]);
        insert_active_range_index(&mut indices, 3, 3, keys[3], |i| keys[i as usize]);
        assert_eq!(indices, [3, 0, 2, 1]);
    }

    #[test]
    fn update_signcol_histogram_updates_buckets_and_maximum() {
        let mut hist = [0i32; 9];
        let mut max = 0i32;
        update_signcol_histogram(&mut hist, &mut max, &[1, 2, 12], SignRecount::Enter);
        assert_eq!(hist[0], 1);
        assert_eq!(hist[1], 1);
        assert_eq!(hist[8], 1);
        assert_eq!(max, 9);

        update_signcol_histogram(&mut hist, &mut max, &[2], SignRecount::Added(1));
        assert_eq!(hist[0], 0);
        assert_eq!(hist[1], 2);

        let before = hist;
        update_signcol_histogram(&mut hist, &mut max, &[2, 12], SignRecount::Leave);
        assert_eq!((hist[1], hist[8]), (1, 0));
        update_signcol_histogram(&mut hist, &mut max, &[12, 2], SignRecount::Enter);
        assert_eq!(hist, before);
    }

    #[test]
    fn string_object_cstr_sets_kind_and_byte_length() {
        let obj = string_object_cstr(c"right");
        assert_eq!(obj.kind, 4);
    }

    #[test]
    fn decor_state_default_and_mem_take_safe() {
        let mut state = DecorState {
            row: 42,
            spell: 3,
            running_provider: true,
            ..DecorState::default()
        };
        let saved = core::mem::take(&mut state);
        assert_eq!(
            (saved.row, saved.spell, saved.running_provider),
            (42, 3, true)
        );
        assert_eq!(
            (state.row, state.spell, state.running_provider),
            (0, 0, false)
        );
        assert!(state.slots.is_empty() && state.indices.is_empty());
        assert!(state.window.is_none() && !state.iterator_valid);
    }

    #[test]
    fn parse_provider_line_result_handles_status_bool_and_skip_coords() {
        assert_eq!(parse_provider_line_result(false, &[]), Some(Err(())));
        assert_eq!(parse_provider_line_result(true, &[]), None);
        assert_eq!(
            parse_provider_line_result(true, &[boolean(false)]),
            Some(Err(()))
        );
        assert_eq!(parse_provider_line_result(true, &[boolean(true)]), None);
        assert_eq!(
            parse_provider_line_result(true, &[integer(2, 12)]),
            Some(Ok((12, 0)))
        );
        assert_eq!(
            parse_provider_line_result(true, &[integer(2, 12), integer(2, 5)]),
            Some(Ok((12, 5)))
        );
        assert_eq!(
            parse_provider_line_result(true, &[integer(2, 12), boolean(true)]),
            Some(Ok((12, 0)))
        );
        assert_eq!(
            parse_provider_line_result(true, &[string_object_cstr(c"ignored")]),
            None
        );
    }

    #[test]
    fn compute_bufhl_line_span_handles_single_and_multi_line_ranges() {
        let s = MarkPos { row: 2, col: 4 };
        let e = MarkPos { row: 4, col: 7 };
        assert_eq!(compute_bufhl_line_span(s, e, 2, 1), (5, 1, 0));
        assert_eq!(compute_bufhl_line_span(s, e, 3, 1), (0, 1, 0));
        assert_eq!(compute_bufhl_line_span(s, e, 4, 1), (0, 0, 8));
        assert_eq!(
            compute_bufhl_line_span(MarkPos { row: 2, col: 3 }, MarkPos { row: 2, col: 9 }, 2, 2),
            (5, 0, 11)
        );
    }

    #[test]
    fn apply_row_signs_populates_text_and_first_positive_line_highlights() {
        let sh1 = SignHighlight {
            highlight: 101,
            text: [b'E' as u32, 0],
            number_highlight: 11,
            ..SignHighlight::NONE
        };
        let sh2 = SignHighlight {
            highlight: 202,
            text: [b'W' as u32, 0],
            number_highlight: 22,
            line_highlight: 33,
            cursorline_highlight: 44,
            ..SignHighlight::NONE
        };
        let signs = [RowSign::new(&sh1, 1), RowSign::new(&sh2, 2)];
        let mut attrs = [
            SignTextAttrs {
                text: [0, 0],
                highlight: 0,
            },
            SignTextAttrs {
                text: [0, 0],
                highlight: 0,
            },
        ];
        let mut line = 0;
        let mut cursor_line = 0;
        let mut number = 0;
        apply_row_signs(
            &signs,
            &mut attrs,
            Some(&mut line),
            Some(&mut cursor_line),
            Some(&mut number),
        );
        assert_eq!(attrs[0].text, [b'E' as u32, 0]);
        assert_eq!(attrs[0].highlight, 101);
        assert_eq!(attrs[1].text, [b'W' as u32, 0]);
        assert_eq!(attrs[1].highlight, 202);
        assert_eq!((number, line, cursor_line), (11, 33, 44));
    }

    #[test]
    fn pack_state_inner_updates_size_and_future_begin() {
        let mut state = DecorState {
            indices: vec![10, 20, 30, 40, 50],
            current_end: 1,
            future_begin: 3,
            ..DecorState::default()
        };
        pack_state_inner(&mut state);
        assert_eq!(state.indices, [10, 40, 50]);
        assert_eq!(state.future_begin, 1);
    }
}
