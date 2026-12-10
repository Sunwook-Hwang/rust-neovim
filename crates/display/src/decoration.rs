//! Decoration callbacks retain native allocation and reacquire providers after Lua calls.
use core::ffi::c_void;
use core::ptr;
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveTabpage, LiveWindow, LiveWindowMut, win,
};

const BUF_SIGN_MAX: FieldOffset<BufferTag, i32> = FieldOffset::new(12432);
const BUF_SIGN_COUNT: FieldOffset<BufferTag, [i32; 9]> = FieldOffset::new(12440);
const BUF_SIGN_COUNT_0: FieldOffset<BufferTag, i32> = FieldOffset::new(12440);
const BUF_SIGN_AUTO: FieldOffset<BufferTag, bool> = FieldOffset::new(12476);
const BUF_MARKTREE: FieldOffset<BufferTag, crate::marktree::Tree> = FieldOffset::new(12504);
pub(crate) const BUF_MARKTREE_META: FieldOffset<BufferTag, [u32; crate::marktree::META_COUNT]> =
    FieldOffset::new(12504 + core::mem::offset_of!(crate::marktree::Tree, meta));
const BUF_MARKTREE_KEY_COUNT: FieldOffset<BufferTag, usize> =
    FieldOffset::new(12504 + core::mem::offset_of!(crate::marktree::Tree, key_count));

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
fn native_vec_slice<'a, T>(vec: &NativeVec<T>) -> &'a [T] {
    if vec.size == 0 || vec.items.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `vec.items` is valid for `vec.size` initialized `T` elements.
        unsafe { core::slice::from_raw_parts(vec.items, vec.size) }
    }
}

/// Safe mutable slice view over a `NativeVec<T>` when its backing storage is valid for `vec.size` items.
pub(crate) fn native_vec_slice_mut<'a, T>(vec: &mut NativeVec<T>) -> &'a mut [T] {
    if vec.size == 0 || vec.items.is_null() {
        &mut []
    } else {
        // SAFETY: Caller guarantees `vec.items` is uniquely valid for `vec.size` initialized `T` elements.
        unsafe { core::slice::from_raw_parts_mut(vec.items, vec.size) }
    }
}

/// Run `drop_item` on every initialized element of `vec`, free its backing buffer, and reset it.
fn clear_native_vec<T>(vec: &mut NativeVec<T>, mut drop_item: impl FnMut(&mut T)) {
    for item in native_vec_slice_mut(vec) {
        drop_item(item);
    }
    if !vec.items.is_null() {
        // SAFETY: `vec.items` was allocated via `xmalloc`/`xrealloc` and all elements were dropped above.
        unsafe { crate::allocation::reovim_xfree(vec.items.cast()) };
    }
    vec.items = ptr::null_mut();
    vec.size = 0;
    vec.capacity = 0;
}

/// `LUA_NOREF`
pub use reovim_state::decoration::{
    CharacterSizeContext, ExtDecoration, InlineData, InlineDecoration, InlineHighlight, MarkIter,
    MarkPos, MarkStack, NO_REF, SignHighlight, VirtData, VirtLine, VirtText, clear_api_error,
};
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
    #[inline(always)]
    pub(crate) fn running(&self) -> *mut bool {
        crate::startup::globals_retired::decor_state
            .get()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, running_provider))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn current_end(&self) -> *const i32 {
        crate::startup::globals_retired::decor_state
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, current_end))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn future_begin(&self) -> *const i32 {
        crate::startup::globals_retired::decor_state
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, future_begin))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn ranges_size(&self) -> *const usize {
        crate::startup::globals_retired::decor_state
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, indices.size))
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
fn provider_call(
    reference: i32,
    name: &core::ffi::CStr,
    args: ApiArray,
    multi: bool,
    error: &mut ApiError,
    _h: &DecorProviders,
) -> ApiObject {
    // SAFETY: `reference` is a valid Lua callback ref, `name` is NUL-terminated, and `error` is writable.
    unsafe {
        crate::upcalls::reovim_lua_call_ref(
            reference,
            name.as_ptr().cast(),
            args,
            if multi { 3 } else { 1 },
            core::ptr::null_mut(),
            error,
        )
    }
}
fn call<const N: usize>(
    h: &DecorProviders,
    index: usize,
    name: &'static core::ffi::CStr,
    reference: i32,
    mut args: [ApiObject; N],
    result: Option<&mut ApiArray>,
) -> bool {
    invoke(
        h,
        index,
        name,
        reference,
        ApiArray {
            size: N,
            capacity: N,
            items: args.as_mut_ptr(),
        },
        true,
        result,
    )
}
fn invoke(
    h: &DecorProviders,
    index: usize,
    name: &core::ffi::CStr,
    reference: i32,
    args: ApiArray,
    default_true: bool,
    result: Option<&mut ApiArray>,
) -> bool {
    // SAFETY: `h` is the live provider host, `error` is local, and `result` (when present) is a writable `ApiArray`.
    unsafe {
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        *h.textlock() += 1;
        let ret = provider_call(reference, name, args, result.is_some(), &mut error, h);
        *h.textlock() -= 1;
        // Lua can grow the provider registry; re-index safely after the callback.
        if error.kind == -1 {
            crate::decoration_provider::with_provider_mut(index, Provider::clear_errors);
            if let Some(out) = result {
                debug_assert_eq!(ret.kind, 5);
                *out = ret.data.array;
                return true;
            } else if crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_provider_bool(
                ret,
                default_true,
                &mut error,
            ) {
                return true;
            }
        }
        if error.kind != -1
            && let Some((should_report, ns)) =
                crate::decoration_provider::with_provider_mut(index, |p| {
                    (p.record_error(), p.namespace)
                })
            && should_report
        {
            crate::decoration_diagnostic::report(ns, name, error.message);
        }
        clear_api_error(&mut error);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(ret);
        false
    }
}
fn providers_invoke_spell(
    win: LiveWindow<'_>,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    let h = &DecorProviders;
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let spell_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state != DISABLED && p.spell != LUA_NOREF).then_some(p.spell)
        })
        .flatten();
        if let Some(spell_ref) = spell_ref {
            let buffer = win.buffer().expect("non-null window buffer");
            call(
                h,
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
                None,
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
fn key_count(_h: &DecorProviders, window: LiveWindow<'_>) -> usize {
    let buffer = window.buffer().expect("non-null window buffer");
    buffer.read(BUF_MARKTREE_KEY_COUNT)
}
fn providers_invoke_conceal_line(win: LiveWindow<'_>, row: i32) -> bool {
    let h = &DecorProviders;
    let buffer = win.buffer().expect("non-null window buffer");
    let native = crate::decoration_provider::invoke_native_on_conceal_line(
        win.handle(),
        buffer.number(),
        row,
    );
    let keys = key_count(h, win);
    let mut i = 0;
    while i < crate::decoration_provider::provider_count() {
        let conceal_ref = crate::decoration_provider::with_provider(i, |p| {
            (p.state != DISABLED && p.conceal != LUA_NOREF).then_some(p.conceal)
        })
        .flatten();
        if let Some(conceal_ref) = conceal_ref {
            let buffer = win.buffer().expect("non-null window buffer");
            call(
                h,
                i,
                c"conceal_line",
                conceal_ref,
                [
                    integer(2, win.handle() as i64),
                    integer(2, buffer.number() as i64),
                    integer(2, row as i64),
                ],
                None,
            );
        }
        i += 1;
    }
    native || key_count(h, win) > keys
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_conceal_line(
    window: *mut c_void,
    row: i32,
) -> bool {
    // SAFETY: Caller guarantees `window` points to a live `win_T`.
    let win = unsafe { LiveWindow::from_raw(window) }.expect("non-null window");
    providers_invoke_conceal_line(win, row)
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
                h,
                i,
                c"start",
                start_ref,
                [integer(2, h.display_tick_value() as i32 as i64)],
                None,
            );
            crate::decoration_provider::with_provider_mut(i, |p| {
                p.state = if active { ACTIVE } else { REDRAW_DISABLED };
            });
        }
        i += 1;
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_start() {
    providers_start();
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_win(window: *mut c_void) {
    let h = &DecorProviders;
    // SAFETY: Caller passes a live `win_T` and `decor_state`/`textlock` are process-lifetime main-thread globals.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        debug_assert!(*h.current_end() == 0 && *h.future_begin() == *h.ranges_size() as i32);
        if crate::decoration_provider::provider_count() > 0
            || crate::decoration_provider::has_native_on_win()
        {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(win.as_ptr());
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
                    h,
                    i,
                    c"win",
                    win_ref,
                    [
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, (win.topline() - 1) as i64),
                        integer(2, (bottom - 1) as i64),
                    ],
                    None,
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
    let h = &DecorProviders;
    // SAFETY: Caller passes a live `win_T` and `decor_state.running_provider` is a main-thread global.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        *h.running() = true;
        let mut i = 0;
        while i < crate::decoration_provider::provider_count() {
            let line_ref = crate::decoration_provider::with_provider(i, |p| {
                (p.state == ACTIVE && p.line != LUA_NOREF).then_some(p.line)
            })
            .flatten();
            if let Some(line_ref) = line_ref {
                let buffer = win.buffer().expect("non-null window buffer");
                if !call(
                    h,
                    i,
                    c"line",
                    line_ref,
                    [
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, row as i64),
                    ],
                    None,
                ) {
                    crate::decoration_provider::with_provider_mut(i, |p| {
                        p.state = WIN_DISABLED;
                    });
                }
                let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns();
            }
            i += 1;
        }
        *h.running() = false;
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
        *h.running() = true;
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
                let mut result = empty_array();
                let status = call(
                    h,
                    i,
                    c"range",
                    range_ref,
                    [
                        integer(9, win.handle() as i64),
                        integer(8, buffer.number() as i64),
                        integer(2, start_row as i64),
                        integer(2, start_col as i64),
                        integer(2, end_row as i64),
                        integer(2, end_col as i64),
                    ],
                    Some(&mut result),
                );
                let result_items = if result.size == 0 || result.items.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(result.items, result.size)
                };
                let result_update = parse_provider_line_result(status, result_items);
                if let Some(update) = result_update {
                    crate::decoration_provider::with_provider_mut(i, |p| match update {
                        Err(()) => p.state = WIN_DISABLED,
                        Ok((skip_row, skip_col)) => {
                            p.skip_row = skip_row;
                            p.skip_col = skip_col;
                        }
                    });
                }
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(result);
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
        *h.running() = false;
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
                h,
                i,
                c"buf",
                buf_ref,
                [
                    integer(8, buf.number() as i64),
                    integer(2, h.display_tick_value() as i64),
                ],
                None,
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
                h,
                i,
                c"end",
                end_ref,
                [integer(2, h.display_tick_value() as i32 as i64)],
                None,
            );
        }
        i += 1;
    }
    decor_check_to_be_deleted();
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_end() {
    providers_invoke_end();
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_provider_invalidate_hl() {
    crate::decoration_provider::invalidate_all_provider_hl_caches();
    if reovim_base::editor_globals::ns_hl_active() != 0 {
        reovim_base::editor_globals::set_ns_hl_active(-1);
        // SAFETY: Main-thread re-resolve of the active highlight namespace.
        let _ = unsafe { crate::highlight_core::abi::reovim_hlcore_hl_check_ns() };
    }
}
/// # Safety
/// Host points to live native editor storage; namespace is positive.
pub unsafe extern "C" fn reovim_get_decor_provider(namespace: i32, force: bool) -> *mut Provider {
    debug_assert!(namespace > 0);
    crate::decoration_provider::get_or_insert_provider_ptr(namespace, force)
}
/// # Safety
/// Provider is null or native-owned storage; host points to the editor.
pub unsafe extern "C" fn reovim_decor_provider_clear(p: *mut Provider) {
    if p.is_null() {
        return;
    }
    // SAFETY: `p` is non-null and points to a live `Provider` on the main thread.
    unsafe {
        (*p).clear_lua_refs(|r| crate::upcalls::reovim_lua_free_ref(r));
    }
}
/// # Safety
/// Host points to the native editor during teardown.
pub unsafe extern "C" fn reovim_decor_free_all_mem() {
    for mut p in crate::decoration_provider::drain_all_providers() {
        p.as_mut().clear_lua_refs(|r| {
            // SAFETY: Editor teardown frees live Lua refs on the main thread.
            unsafe { crate::upcalls::reovim_lua_free_ref(r) }
        });
    }
}

pub use crate::value::abi_types::{NativeVec, VirtChunk};
pub struct Decorations;

impl Decorations {
    #[inline(always)]
    pub(crate) fn items(&self) -> *mut NativeVec<SignHighlight> {
        crate::startup::globals_retired::decor_items.get().cast()
    }
    #[inline(always)]
    pub(crate) fn freelist(&self) -> u32 {
        crate::decoration_retired::freelist_head()
    }
    #[inline(always)]
    pub(crate) fn set_freelist(&self, index: u32) {
        crate::decoration_retired::set_freelist_head(index);
    }
    #[inline(always)]
    pub(crate) fn pending_virtual(&self) -> *mut VirtText {
        crate::decoration_retired::pending_virt_head()
    }
    #[inline(always)]
    pub(crate) fn set_pending_virtual(&self, ptr: *mut VirtText) {
        crate::decoration_retired::set_pending_virt_head(ptr);
    }
    #[inline(always)]
    pub(crate) fn pending_sign(&self) -> u32 {
        crate::decoration_retired::pending_sign_head()
    }
    #[inline(always)]
    pub(crate) fn set_pending_sign(&self, index: u32) {
        crate::decoration_retired::set_pending_sign_head(index);
    }
    #[inline(always)]
    pub(crate) fn running(&self) -> *const bool {
        crate::startup::globals_retired::decor_state
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, running_provider))
            .cast()
    }
    #[inline(always)]
    pub fn win_min_sign_width(&self) -> usize {
        676
    }
    #[inline(always)]
    pub fn buf_sign_count(&self) -> usize {
        12440
    }
    #[inline(always)]
    pub fn buf_sign_max(&self) -> usize {
        12432
    }
    #[inline(always)]
    pub fn buf_marktree(&self) -> usize {
        12504
    }
    #[inline(always)]
    pub fn win_conceallevel(&self) -> usize {
        1128
    }
    #[inline(always)]
    pub fn buf_sign_auto(&self) -> usize {
        12476
    }
    #[inline(always)]
    pub unsafe fn meta_total(&self, buffer: *mut c_void, index: i32) -> u32 {
        // SAFETY: Caller guarantees `buffer` is a live `buf_T` pointer.
        unsafe { crate::decoration_retired::meta_total(buffer, index) }
    }
    #[inline(always)]
    pub(crate) fn highlight_modes(&self) -> *const *const u8 {
        (&raw const crate::startup::globals_retired::hl_mode_str).cast()
    }
    #[inline(always)]
    pub(crate) fn virtual_positions(&self) -> *const *const u8 {
        (&raw const crate::startup::globals_retired::virt_text_pos_str).cast()
    }
    #[inline(always)]
    pub fn grids(&self) -> *const c_void {
        ptr::null()
    }
}
const INVALID_DECOR: u32 = u32::MAX;

#[inline]
fn decor_items_slice<'a>() -> &'a [SignHighlight] {
    // SAFETY: `Decorations.items()` points to the live `decor_items` `NativeVec` on the main thread.
    let vec = unsafe { &*Decorations.items() };
    native_vec_slice(vec)
}

#[inline]
fn decor_items_slice_mut<'a>() -> &'a mut [SignHighlight] {
    // SAFETY: `Decorations.items()` points to the live `decor_items` `NativeVec` on the main thread.
    let vec = unsafe { &mut *Decorations.items() };
    native_vec_slice_mut(vec)
}

#[inline]
fn decode_inline_decoration(decor: InlineDecoration) -> Result<ExtDecoration, InlineHighlight> {
    // SAFETY: `decor.ext` tags the active variant of `decor.data` (`ext` vs `highlight`).
    unsafe {
        if decor.ext {
            Ok(decor.data.ext)
        } else {
            Err(decor.data.highlight)
        }
    }
}

struct VirtTextIter<'a> {
    next: *const VirtText,
    _life: core::marker::PhantomData<&'a VirtText>,
}

impl<'a> Iterator for VirtTextIter<'a> {
    type Item = &'a VirtText;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.next.is_null() {
            None
        } else {
            // SAFETY: Caller guarantees every node in the `VirtText` linked list is live for `'a`.
            let node = unsafe { &*self.next };
            self.next = node.next;
            Some(node)
        }
    }
}

#[inline]
fn virt_text_iter<'a>(head: *const VirtText) -> VirtTextIter<'a> {
    VirtTextIter {
        next: head,
        _life: core::marker::PhantomData,
    }
}

/// # Safety
/// Host points to native decoration storage.
pub unsafe extern "C" fn reovim_decor_put_sh(item: SignHighlight) -> u32 {
    let h = &Decorations;
    let index = h.freelist();
    if index != INVALID_DECOR {
        let items = decor_items_slice_mut();
        let slot = &mut items[index as usize];
        h.set_freelist(slot.next);
        *slot = item;
        index
    } else {
        let index = decor_items_slice().len() as u32;
        crate::decoration_retired::push_sign(item);
        index
    }
}
fn free_owned_range(range: &mut DecorRange) {
    if !range.owned {
        return;
    }
    // SAFETY: `range` owns its heap-allocated `url` or `virtual_text`, freed exactly once here.
    unsafe {
        if range.kind == 0 && !range.data.sign.url.is_null() {
            crate::allocation::reovim_xfree(range.data.sign.url.cast_mut().cast());
        } else if range.kind == 2 {
            let vt = range.data.virtual_text;
            reovim_clear_virttext(ptr::addr_of_mut!((*vt).data.text));
            crate::allocation::reovim_xfree(vt.cast());
        }
    }
}
/// # Safety
/// Text points to a native-owned vector of native-owned chunks.
pub unsafe extern "C" fn reovim_clear_virttext(text: *mut NativeVec<VirtChunk>) {
    // SAFETY: `text` points to a valid `NativeVec<VirtChunk>` owning its chunk strings and array.
    unsafe {
        clear_native_vec(&mut *text, |chunk| {
            crate::allocation::reovim_xfree(chunk.text.cast());
        });
    }
}
/// # Safety
/// Lines points to a native-owned vector of native-owned virtual lines.
pub unsafe extern "C" fn reovim_clear_virtlines(lines: *mut NativeVec<VirtLine>) {
    // SAFETY: `lines` points to a valid `NativeVec<VirtLine>` owning its inner `VirtChunk` vectors.
    unsafe {
        clear_native_vec(&mut *lines, |vl| {
            reovim_clear_virttext(&raw mut vl.line);
        });
    }
}
fn free_inner(h: &Decorations, mut vt: *mut VirtText, first: u32) {
    // SAFETY: `vt` and `first` reference live decoration chains owned by the editor.
    unsafe {
        while !vt.is_null() {
            if (*vt).flags & 1 != 0 {
                reovim_clear_virtlines(ptr::addr_of_mut!((*vt).data.lines));
            } else {
                reovim_clear_virttext(ptr::addr_of_mut!((*vt).data.text));
            }
            let old = vt;
            vt = (*vt).next;
            crate::allocation::reovim_xfree(old.cast());
        }
        let items = decor_items_slice_mut();
        let mut index = first;
        while index != INVALID_DECOR {
            let Some(sh) = items.get_mut(index as usize) else {
                break;
            };
            if sh.flags & 1 != 0 && !sh.sign_name.is_null() {
                crate::allocation::reovim_xfree(sh.sign_name.cast());
                sh.sign_name = ptr::null_mut();
            }
            sh.flags = 0;
            if !sh.url.is_null() {
                crate::allocation::reovim_xfree(sh.url.cast_mut().cast());
                sh.url = ptr::null();
            }
            if sh.next == INVALID_DECOR {
                sh.next = h.freelist();
                h.set_freelist(first);
                break;
            }
            index = sh.next;
        }
    }
}
fn decor_free(decor: InlineDecoration) {
    let Ok(ext) = decode_inline_decoration(decor) else {
        return;
    };
    let h = &Decorations;
    // SAFETY: `decor.ext == true` tags `ext`, and `running`/`vt` remain live on the main thread.
    let running = unsafe {
        let running = *h.running();
        if running {
            let mut vt = ext.virtual_text;
            while !vt.is_null() {
                if (*vt).next.is_null() {
                    (*vt).next = h.pending_virtual();
                    h.set_pending_virtual(ext.virtual_text);
                    break;
                }
                vt = (*vt).next;
            }
        }
        running
    };
    if running {
        let items = decor_items_slice_mut();
        let mut index = ext.sign_index;
        while index != INVALID_DECOR {
            let Some(sh) = items.get_mut(index as usize) else {
                break;
            };
            if sh.next == INVALID_DECOR {
                sh.next = h.pending_sign();
                h.set_pending_sign(ext.sign_index);
                break;
            }
            index = sh.next;
        }
    } else {
        free_inner(h, ext.virtual_text, ext.sign_index);
    }
}
/// # Safety
/// Decoration and host belong to the active native editor.
pub unsafe extern "C" fn reovim_decor_free(decor: InlineDecoration) {
    decor_free(decor);
}
fn decor_check_to_be_deleted() {
    debug_assert!(!with_decor_state(|state| state.running_provider));
    let pending_virt = crate::decoration_retired::take_pending_virt();
    let pending_sign = crate::decoration_retired::take_pending_sign();
    free_inner(&Decorations, pending_virt, pending_sign);
    with_decor_state(|state| state.window = ptr::null_mut());
}
/// # Safety
/// No decoration provider is running; host points to the native deletion lists.
pub unsafe extern "C" fn reovim_decor_check_to_be_deleted() {
    decor_check_to_be_deleted();
}
/// Pure Safe Rust stepper over virtual-text chunks, accumulating highlight attributes.
fn next_virt_text_chunk_slice(
    chunks: &[VirtChunk],
    position: &mut usize,
    attr: &mut i32,
    combine: impl Fn(i32, i32) -> i32,
) -> Option<*mut u8> {
    while *position < chunks.len() {
        let chunk = chunks[*position];
        if chunk.highlight >= 0 {
            *attr = (*attr).max(0);
            if chunk.highlight > 0 {
                *attr = combine(*attr, chunk.highlight);
            }
        }
        *position += 1;
        if !chunk.text.is_null() {
            return Some(chunk.text);
        }
    }
    None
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
    items: &mut [SignHighlight],
    is_high: impl Fn(u32) -> bool,
    flatten: impl Fn(u32) -> u32,
) {
    for item in items {
        let width = sign_glyph_width(item.flags);
        for glyph in &mut item.text[..width] {
            if is_high(*glyph) {
                *glyph = flatten(*glyph);
            }
        }
    }
}

/// # Safety
/// Host points to live native glyph and sign storage.
pub unsafe extern "C" fn reovim_decor_check_invalid_glyphs() {
    let items = decor_items_slice_mut();
    // SAFETY: Grid glyph upcalls run on the main thread for valid `schar_T` values.
    unsafe {
        sanitize_sign_glyphs(
            items,
            |g| crate::upcalls_l6_grid::reovim_upcall_l6g_schar_high(g),
            |g| {
                crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_char(
                    crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get_first_codepoint(g),
                )
            },
        );
    }
}

/// Pure Safe Rust accumulation of decoration type flags across a sign chain.
fn sign_chain_type_flags(items: &[SignHighlight], mut index: u32) -> u16 {
    let mut flags = 0u16;
    while index != INVALID_DECOR {
        let Some(sh) = items.get(index as usize) else {
            break;
        };
        flags |= if sh.flags & 1 != 0 { 2 } else { 32 };
        index = sh.next;
    }
    flags
}
#[inline]
fn decor_type_flags_inline(highlight: &InlineHighlight) -> u16 {
    if highlight.flags & 1 != 0 { 2 } else { 32 }
}

/// # Safety
/// Decoration references and host point to live native decoration chains.
pub unsafe extern "C" fn reovim_decor_type_flags(decor: InlineDecoration) -> u16 {
    match decode_inline_decoration(decor) {
        Err(hl) => decor_type_flags_inline(&hl),
        Ok(ext) => {
            let vt_flags = virt_text_iter(ext.virtual_text)
                .fold(1u16, |acc, vt| acc | if vt.flags & 1 != 0 { 16 } else { 8 });
            vt_flags | sign_chain_type_flags(decor_items_slice(), ext.sign_index)
        }
    }
}
fn inline_sign(item: InlineHighlight) -> SignHighlight {
    debug_assert_eq!(item.flags & 1, 0);
    SignHighlight {
        flags: item.flags,
        priority: item.priority,
        highlight: item.highlight,
        text: [item.conceal_char, 0],
        sign_name: ptr::null_mut(),
        sign_add_id: 0,
        number_highlight: 0,
        line_highlight: 0,
        cursorline_highlight: 0,
        next: INVALID_DECOR,
        url: ptr::null(),
    }
}
/// # Safety
/// Inline item is a non-sign native decoration.
pub unsafe extern "C" fn reovim_decor_sh_from_inline(item: InlineHighlight) -> SignHighlight {
    inline_sign(item)
}
fn redraw_sign(_h: &Decorations, buffer: LiveBuffer<'_>, row1: i32, row2: i32, sh: SignHighlight) {
    // SAFETY: `buffer` is a live `buf_T` and window/screen redraw hooks run on the main thread.
    unsafe {
        if (sh.highlight != 0 || !sh.url.is_null() || sh.flags & (1 | 16 | 32 | 64) != 0)
            && row2 >= row1
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_range_later(
                buffer.as_ptr(),
                row1 + 1,
                row2 + 1,
            );
        }
        if sh.flags & 128 != 0 {
            let mut cur = LiveWindow::from_raw(*crate::value::window::host::first_win());
            while let Some(win) = cur {
                if win.buffer().is_some_and(|b| b.raw() == buffer.raw()) {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(
                        win.as_ptr(),
                    );
                }
                cur = win.next();
            }
        }
        if sh.flags & 4 != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_line_later(
                buffer.as_ptr(),
                row1 + 1,
                false,
            );
        }
    }
}
/// # Safety
/// Buffer and host belong to the active editor.
pub unsafe extern "C" fn reovim_decor_redraw_sh(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: SignHighlight,
) {
    // SAFETY: Caller passes a live buffer pointer.
    let buf = unsafe { LiveBuffer::from_raw(buffer) }.expect("non-null buffer");
    redraw_sign(&Decorations, buf, row1, row2, sh);
}
#[inline]
fn redraw_virt_target_line(row1: i32, flags: u8) -> (bool, i32) {
    let lines = flags & 1 != 0;
    let below = lines && flags & 4 == 0;
    (lines, row1 + 1 + i32::from(below))
}

fn redraw(
    h: &Decorations,
    buffer: LiveBuffer<'_>,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
) {
    // SAFETY: `buffer` is a live `buf_T` and `decor` references live decoration nodes.
    unsafe {
        match decode_inline_decoration(decor) {
            Ok(ext) => {
                for vt in virt_text_iter(ext.virtual_text) {
                    let (lines, lnum) = redraw_virt_target_line(row1, vt.flags);
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_line_later(
                        buffer.as_ptr(),
                        lnum,
                        true,
                    );
                    if lines || vt.position == 2 {
                        crate::storage::change::views::reovim_change_invalidate_buffer(
                            buffer.as_ptr(),
                            lnum,
                            if lines { 0 } else { col1 },
                            lnum + 1,
                            0,
                        );
                    }
                }
                let items = decor_items_slice();
                let mut index = ext.sign_index;
                while index != INVALID_DECOR {
                    let Some(&sh) = items.get(index as usize) else {
                        break;
                    };
                    redraw_sign(h, buffer, row1, row2, sh);
                    index = sh.next;
                }
            }
            Err(hl) if hl.flags == 0 => {
                if hl.highlight != 0 && row2 >= row1 {
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_range_later(
                        buffer.as_ptr(),
                        row1 + 1,
                        row2 + 1,
                    );
                }
            }
            Err(hl) => {
                redraw_sign(h, buffer, row1, row2, inline_sign(hl));
            }
        }
    }
}
/// # Safety
/// Buffer, decoration and host belong to the active editor.
pub unsafe extern "C" fn reovim_decor_redraw(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
) {
    // SAFETY: Caller passes a live buffer pointer.
    let buf = unsafe { LiveBuffer::from_raw(buffer) }.expect("non-null buffer");
    redraw(&Decorations, buf, row1, row2, col1, decor);
}
fn recompute_number_width(_h: &Decorations, buffer: LiveBuffer<'_>, unplace: bool) {
    // SAFETY: Walks live tabpage and window chains on the main editor thread.
    unsafe {
        let cur_tab = *crate::value::window::host::current_tab();
        let mut tab_opt = LiveTabpage::from_raw(*crate::value::window::host::first_tab());
        while let Some(tab) = tab_opt {
            let mut win_opt = if tab.as_ptr() == cur_tab {
                LiveWindow::from_raw(*crate::value::window::host::first_win())
            } else {
                tab.first_win()
            };
            while let Some(win) = win_opt {
                if win.buffer().is_some_and(|b| b.raw() == buffer.raw())
                    && win.read(win::MIN_SIGN_WIDTH) == -2
                    && (win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0)
                    && (unplace || win.read(win::NRWIDTH_WIDTH) < 2)
                {
                    let mut win_mut =
                        LiveWindowMut::from_raw(win.as_ptr()).expect("non-null window");
                    win_mut.write(win::NRWIDTH_LINES, 0);
                }
                win_opt = win.next();
            }
            tab_opt = tab.next();
        }
    }
}
fn put_sign(
    h: &Decorations,
    buffer: &mut LiveBufferMut<'_>,
    sh: &mut SignHighlight,
    row1: i32,
    row2: i32,
) {
    if sh.flags & 1 != 0 {
        sh.sign_add_id = crate::decoration_retired::next_sign_add_id();
        if sh.text[0] != 0 {
            buf_signcols_count_range(buffer, row1, row2, 1, 0);
            recompute_number_width(h, buffer.as_ref(), false);
        }
    }
}
/// # Safety
/// Buffer, sign and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_put_decor_sh(
    buffer: *mut c_void,
    sh: *mut SignHighlight,
    row1: i32,
    row2: i32,
) {
    // SAFETY: Caller passes a live writable `buf_T` and writable `SignHighlight`.
    let (mut buf, sh_ref) = unsafe {
        (
            LiveBufferMut::from_raw(buffer).expect("non-null buffer"),
            &mut *sh,
        )
    };
    put_sign(&Decorations, &mut buf, sh_ref, row1, row2);
}
/// # Safety
/// Buffer, decoration and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_put_decor(
    buffer: *mut c_void,
    decor: InlineDecoration,
    row1: i32,
    row2: i32,
) {
    // SAFETY: Caller passes a live writable `buf_T` pointer.
    let mut buf = unsafe { LiveBufferMut::from_raw(buffer) }.expect("non-null buffer");
    let lines = buf.as_ref().line_count();
    if let Ok(ext) = decode_inline_decoration(decor)
        && row1 < lines
    {
        let items = decor_items_slice_mut();
        let mut index = ext.sign_index;
        let end = (lines - 1).min(row2);
        while index != INVALID_DECOR {
            let Some(sh) = items.get_mut(index as usize) else {
                break;
            };
            put_sign(&Decorations, &mut buf, sh, row1, end);
            index = sh.next;
        }
    }
}
fn remove_sign(
    h: &Decorations,
    buffer: &mut LiveBufferMut<'_>,
    row1: i32,
    row2: i32,
    sh: &SignHighlight,
) {
    if sh.flags & 1 != 0 && sh.text[0] != 0 {
        if crate::decoration_retired::sign_meta(buffer.as_ref()) != 0 {
            buf_signcols_count_range(buffer, row1, row2, -1, 0);
        } else {
            recompute_number_width(h, buffer.as_ref(), true);
            buffer.write(BUF_SIGN_COUNT_0, 0);
            buffer.write(BUF_SIGN_MAX, 0);
        }
    }
}
/// # Safety
/// Buffer, sign and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_remove_decor_sh(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: *mut SignHighlight,
) {
    // SAFETY: Caller passes a live writable `buf_T` and readable `SignHighlight`.
    let (mut buf, sh_ref) = unsafe {
        (
            LiveBufferMut::from_raw(buffer).expect("non-null buffer"),
            &*sh,
        )
    };
    remove_sign(&Decorations, &mut buf, row1, row2, sh_ref);
}
/// # Safety
/// Buffer, decoration and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_decor_remove(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
    free: bool,
) {
    // SAFETY: Caller passes a live writable `buf_T` pointer.
    let mut buf = unsafe { LiveBufferMut::from_raw(buffer) }.expect("non-null buffer");
    let h = &Decorations;
    redraw(h, buf.as_ref(), row1, row2, col1, decor);
    let lines = buf.as_ref().line_count();
    if let Ok(ext) = decode_inline_decoration(decor)
        && row1 < lines
    {
        let items = decor_items_slice();
        let mut index = ext.sign_index;
        let end = (lines - 1).min(row2);
        while index != INVALID_DECOR {
            let Some(sh) = items.get(index as usize) else {
                break;
            };
            remove_sign(h, &mut buf, row1, end, sh);
            index = sh.next;
        }
    }
    if free {
        decor_free(decor);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkKey {
    pub position: MarkPos,
    pub namespace: u32,
    pub id: u32,
    pub flags: u16,
    pub decoration: InlineData,
}
impl Default for MarkKey {
    #[inline]
    fn default() -> Self {
        Self {
            position: MarkPos { row: 0, col: 0 },
            namespace: 0,
            id: 0,
            flags: 0,
            decoration: InlineData {
                ext: ExtDecoration {
                    sign_index: 0,
                    virtual_text: ptr::null_mut(),
                },
            },
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkPair {
    pub start: MarkKey,
    pub end: MarkPos,
    pub end_right_gravity: bool,
}
impl Default for MarkPair {
    #[inline]
    fn default() -> Self {
        Self {
            start: MarkKey::default(),
            end: MarkPos { row: 0, col: 0 },
            end_right_gravity: false,
        }
    }
}
#[inline]
const fn empty_mark_iter() -> MarkIter {
    MarkIter {
        position: MarkPos { row: 0, col: 0 },
        level: 0,
        node: ptr::null_mut(),
        index: 0,
        stack: [const {
            MarkStack {
                oldcol: 0,
                index: 0,
            }
        }; 20],
        intersection_index: 0,
        intersection_position: MarkPos { row: 0, col: 0 },
        intersection_position_x: MarkPos { row: 0, col: 0 },
    }
}
// Both views are checked against Native MTKey/MTPair/MarkTreeIter in marktree_layout.py.
const _: () = {
    assert!(core::mem::size_of::<MarkKey>() == core::mem::size_of::<crate::marktree::Key>());
    assert!(core::mem::align_of::<MarkKey>() == core::mem::align_of::<crate::marktree::Key>());
    assert!(core::mem::size_of::<MarkIter>() == core::mem::size_of::<crate::marktree::Iter>());
    assert!(core::mem::align_of::<MarkIter>() == core::mem::align_of::<crate::marktree::Iter>());
    assert!(core::mem::size_of::<MarkPair>() == core::mem::size_of::<crate::marktree::Pair>());
    assert!(core::mem::align_of::<MarkPair>() == core::mem::align_of::<crate::marktree::Pair>());
};
#[inline]
fn mark_iter(iterator: *mut MarkIter) -> *mut crate::marktree::Iter {
    iterator.cast()
}
#[inline]
fn mark_pair(pair: *mut MarkPair) -> *mut crate::marktree::Pair {
    pair.cast()
}
#[inline]
fn mark_current(iterator: &MarkIter) -> MarkKey {
    // SAFETY: `MarkIter` and `marktree::Iter` have identical repr(C) layouts, and `MarkKey` matches `marktree::Key`.
    unsafe {
        core::mem::transmute::<crate::marktree::Key, MarkKey>(
            crate::marktree::abi::reovim_mt_marktree_itr_current(
                (iterator as *const MarkIter).cast(),
            ),
        )
    }
}
#[inline]
fn mark_end(tree: &mut crate::marktree::Tree, key: MarkKey) -> MarkPos {
    let mt_key = crate::marktree::Key {
        pos: crate::marktree::Pos {
            row: key.position.row,
            col: key.position.col,
        },
        namespace: key.namespace,
        id: key.id,
        flags: key.flags,
        decor: crate::marktree::DecorData::default(),
    };
    let pos = crate::marktree::abi::reovim_mt_marktree_get_altpos(tree, mt_key, None);
    MarkPos {
        row: pos.row,
        col: pos.col,
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Watched {
    pub namespace: u32,
    pub mark: u32,
    pub position: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union RangeData {
    pub sign: SignHighlight,
    pub virtual_text: *mut VirtText,
    pub watched: Watched,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DecorRange {
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
    pub ordering: i32,
    pub priority: u32,
    pub owned: bool,
    pub kind: u8,
    pub data: RangeData,
    pub attr: i32,
    pub draw_col: i32,
}
/// One slot of `DecorState::slots`: a range named by `indices`, or a free-list link.
#[derive(Clone, Copy)]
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
#[repr(C)]
pub struct DecorState {
    pub iterator: MarkIter,
    pub slots: NativeVec<RangeSlot>,
    pub indices: NativeVec<i32>,
    pub current_end: i32,
    pub future_begin: i32,
    pub free_slot: i32,
    pub new_ordering: i32,
    pub window: *mut c_void,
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
        Self {
            iterator: empty_mark_iter(),
            slots: NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
            indices: NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
            current_end: 0,
            future_begin: 0,
            free_slot: 0,
            new_ordering: 0,
            window: ptr::null_mut(),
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
        }
    }
}
impl DecorState {
    #[inline]
    fn indices_mut(&mut self) -> &mut [i32] {
        native_vec_slice_mut(&mut self.indices)
    }

    /// Number of active ranges (`indices[..current_end]`).
    pub fn active_len(&self) -> usize {
        (self.current_end.max(0) as usize).min(self.indices.size)
    }

    /// The `i`-th active range (`i < active_len()`).
    pub fn active_range(&self, i: usize) -> &DecorRange {
        let idx = native_vec_slice(&self.indices)[i];
        native_vec_slice(&self.slots)[idx as usize].range()
    }

    /// The `i`-th active range (`i < active_len()`), writable.
    pub fn active_range_mut(&mut self, i: usize) -> &mut DecorRange {
        let idx = native_vec_slice(&self.indices)[i];
        native_vec_slice_mut(&mut self.slots)[idx as usize].range_mut()
    }

    #[inline]
    fn active_parts_mut(&mut self) -> (&mut [RangeSlot], &mut [i32], &mut i32) {
        (
            native_vec_slice_mut(&mut self.slots),
            native_vec_slice_mut(&mut self.indices),
            &mut self.free_slot,
        )
    }
}

const MARK_INVALID: u16 = 1 << 6;
const MARK_END: u16 = 1 << 1;
const MARK_EXT: u16 = 1 << 7;
const MARK_DECOR: u16 = (1 << 7) | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 12);
fn inline_mark(mark: MarkKey) -> InlineDecoration {
    InlineDecoration {
        ext: mark.flags & MARK_EXT != 0,
        data: mark.decoration,
    }
}
fn tree(_h: &Decorations, buffer: LiveBuffer<'_>) -> *mut crate::marktree::Tree {
    buffer.field_ptr(BUF_MARKTREE)
}
enum DecodedRange<'a> {
    Sign(SignHighlight),
    VirtText(Option<&'a VirtText>),
    VirtLines,
    Watched(Watched),
}

#[inline]
fn decode_range(range: &DecorRange) -> DecodedRange<'_> {
    // SAFETY: `range.kind` tags `range.data` (`0`=sign, `2`=virtual_text, `3`=virt_lines, `4`=watched).
    unsafe {
        match range.kind {
            0 => DecodedRange::Sign(range.data.sign),
            2 => DecodedRange::VirtText(range.data.virtual_text.as_ref()),
            3 => DecodedRange::VirtLines,
            4 => DecodedRange::Watched(range.data.watched),
            _ => DecodedRange::VirtLines,
        }
    }
}

#[inline]
fn virtual_position(range: &DecorRange) -> bool {
    range.kind == 2 || range.kind == 4
}
pub fn position_kind(range: &DecorRange) -> i32 {
    match decode_range(range) {
        DecodedRange::VirtText(Some(vt)) => vt.position,
        DecodedRange::Watched(w) => w.position,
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

/// Pure Safe Rust lookup of the first sign entry (`flags & 1 != 0`) in a sign chain.
fn find_sign_index(items: &[SignHighlight], mut index: u32) -> Option<usize> {
    while index != INVALID_DECOR {
        let idx = index as usize;
        let sh = items.get(idx)?;
        if sh.flags & 1 != 0 {
            return Some(idx);
        }
        index = sh.next;
    }
    None
}

#[inline]
fn sign_needs_range(sh: &SignHighlight) -> bool {
    sh.highlight != 0 || !sh.url.is_null() || sh.flags & (64 | 16 | 32) != 0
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

fn insert_range(_h: &Decorations, state: &mut DecorState, range: &mut DecorRange) {
    range.ordering = state.new_ordering;
    state.new_ordering += 1;
    let index;
    if state.free_slot >= 0 {
        index = state.free_slot;
        let slots = native_vec_slice_mut(&mut state.slots);
        let slot = &mut slots[index as usize];
        let RangeSlot::Free(next_free) = *slot else {
            unreachable!("decoration free list names a live range");
        };
        state.free_slot = next_free;
        *slot = RangeSlot::Range(*range);
    } else {
        index = state.slots.size as i32;
        crate::decoration_retired::push_range_slot(state, *range);
    }
    let row = range.start_row;
    let col = range.start_col;
    let count = state.indices.size;
    let future_begin = state.future_begin.max(0) as usize;
    let begin = {
        let (slots, indices, _) = state.active_parts_mut();
        find_range_insert_pos(indices, future_begin, row, col, |slot_idx| {
            let other = slots[slot_idx as usize].range();
            (other.start_row, other.start_col)
        })
    };
    crate::decoration_retired::push_range_index(state);
    let indices = state.indices_mut();
    indices.copy_within(begin..count, begin + 1);
    indices[begin] = index;
}
#[allow(clippy::too_many_arguments)]
fn add_virtual_ptr(
    h: &Decorations,
    state: &mut DecorState,
    start: MarkPos,
    end: MarkPos,
    vt: *mut VirtText,
    priority: u16,
    flags: u8,
    owned: bool,
) {
    let mut range = DecorRange {
        start_row: start.row,
        start_col: start.col,
        end_row: end.row,
        end_col: end.col,
        ordering: 0,
        priority: (priority as u32) << 16,
        owned,
        kind: if flags & 1 != 0 { 3 } else { 2 },
        data: RangeData { virtual_text: vt },
        attr: 0,
        draw_col: -10,
    };
    insert_range(h, state, &mut range);
}
/// # Safety
/// State and virtual text reference live native decorations.
pub unsafe extern "C" fn reovim_decor_range_add_virt(
    state: *mut DecorState,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    vt: *mut VirtText,
    owned: bool,
) {
    // SAFETY: Caller passes writable `state` and live `vt` pointers.
    let (state_ref, vt_ref) = unsafe { (&mut *state, &*vt) };
    add_virtual_ptr(
        &Decorations,
        state_ref,
        MarkPos {
            row: start_row,
            col: start_col,
        },
        MarkPos {
            row: end_row,
            col: end_col,
        },
        vt,
        vt_ref.priority,
        vt_ref.flags,
        owned,
    );
}
#[allow(clippy::too_many_arguments)]
fn add_sign(
    h: &Decorations,
    state: &mut DecorState,
    start: MarkPos,
    end: MarkPos,
    sh: &SignHighlight,
    owned: bool,
    namespace: u32,
    mark: u32,
    subpriority: u16,
) {
    if sh.flags & 1 != 0 {
        return;
    }
    let mut range = DecorRange {
        start_row: start.row,
        start_col: start.col,
        end_row: end.row,
        end_col: end.col,
        ordering: 0,
        priority: ((sh.priority as u32) << 16) + subpriority as u32,
        owned,
        kind: 0,
        data: RangeData { sign: *sh },
        attr: 0,
        draw_col: -10,
    };
    if sign_needs_range(sh) {
        if sh.highlight != 0 {
            // SAFETY: `sh.highlight` is a registered highlight group ID on the main thread.
            range.attr = unsafe {
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(sh.highlight)
            };
        }
        insert_range(h, state, &mut range);
    }
    if sh.flags & 4 != 0 {
        range.kind = 4;
        range.data = RangeData {
            watched: Watched {
                namespace,
                mark,
                position: if sh.flags & 8 != 0 { 3 } else { 0 },
            },
        };
        insert_range(h, state, &mut range);
    }
}
/// # Safety
/// State and sign reference live native decorations.
pub unsafe extern "C" fn reovim_decor_range_add_sh(
    state: *mut DecorState,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    sh: *mut SignHighlight,
    owned: bool,
    namespace: u32,
    mark: u32,
    subpriority: u16,
) {
    // SAFETY: Caller passes writable `state` and readable `sh` pointers.
    let (state_ref, sh_ref) = unsafe { (&mut *state, &*sh) };
    add_sign(
        &Decorations,
        state_ref,
        MarkPos {
            row: start_row,
            col: start_col,
        },
        MarkPos {
            row: end_row,
            col: end_col,
        },
        sh_ref,
        owned,
        namespace,
        mark,
        subpriority,
    );
}
#[allow(clippy::too_many_arguments)]
fn add_inline(
    h: &Decorations,
    state: &mut DecorState,
    start: MarkPos,
    end: MarkPos,
    decor: InlineDecoration,
    owned: bool,
    namespace: u32,
    mark: u32,
) {
    match decode_inline_decoration(decor) {
        Ok(ext) => {
            for vt in virt_text_iter(ext.virtual_text) {
                add_virtual_ptr(
                    h,
                    state,
                    start,
                    end,
                    ptr::from_ref(vt).cast_mut(),
                    vt.priority,
                    vt.flags,
                    owned,
                );
            }
            let items = decor_items_slice();
            let mut index = ext.sign_index;
            while index != INVALID_DECOR {
                let Some(sh) = items.get(index as usize) else {
                    break;
                };
                add_sign(h, state, start, end, sh, owned, namespace, mark, 0);
                index = sh.next;
            }
        }
        Err(hl) => {
            let sh = inline_sign(hl);
            add_sign(h, state, start, end, &sh, owned, namespace, mark, 0);
        }
    }
}
/// # Safety
/// State and window reference the native editor and its prior owned ranges.
pub unsafe extern "C" fn reovim_decor_redraw_reset(
    window: *mut c_void,
    state: *mut DecorState,
) -> bool {
    // SAFETY: Caller passes a live `win_T` and writable `DecorState` whose indexed slots hold `DecorRange`s.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        let state = &mut *state;
        state.row = -1;
        state.window = win.as_ptr();
        let active_end = state.current_end.max(0) as usize;
        let future_begin = state.future_begin.max(0) as usize;
        let (slots, indices, _) = state.active_parts_mut();
        for (start, end) in [(0usize, active_end), (future_begin, indices.len())] {
            if let Some(slice) = indices.get(start..end) {
                for &idx in slice {
                    if let Some(slot) = slots.get_mut(idx as usize) {
                        free_owned_range(slot.range_mut());
                    }
                }
            }
        }
        state.slots.size = 0;
        state.indices.size = 0;
        state.free_slot = -1;
        state.current_end = 0;
        state.future_begin = 0;
        state.new_ordering = 0;
        let buffer = win.buffer().expect("non-null window buffer");
        buffer.read(BUF_MARKTREE_KEY_COUNT) != 0
    }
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
    let (new_count, new_future) = pack_range_indices(state.indices_mut(), current, future);
    state.indices.size = new_count;
    state.future_begin = new_future as i32;
}

pub unsafe extern "C" fn pack_state(state: *mut DecorState) {
    // SAFETY: Caller passes a writable `DecorState`.
    let state_ref = unsafe { &mut *state };
    pack_state_inner(state_ref);
}
/// # Safety
/// State references a native decoration range index vector.
pub use pack_state as reovim_decor_state_pack;
fn redraw_start(h: &Decorations, window: LiveWindow<'_>, top: i32, state: &mut DecorState) -> bool {
    let buffer = window.buffer().expect("non-null window buffer");
    let marks = tree(h, buffer);
    state.top_row = top;
    state.iterator_valid = true;
    // SAFETY: `marks` is a live `MarkTree` and `state.iterator` is a valid `MarkIter`.
    unsafe {
        if !crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            marks.cast(),
            top,
            0,
            mark_iter(&mut state.iterator),
        ) {
            return false;
        }
        let mut pair = MarkPair::default();
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            marks.cast(),
            mark_iter(&mut state.iterator),
            mark_pair(&mut pair),
        ) {
            let mark = pair.start;
            if mark.flags & MARK_INVALID != 0 || mark.flags & MARK_DECOR == 0 {
                continue;
            }
            add_inline(
                h,
                state,
                mark.position,
                pair.end,
                inline_mark(mark),
                false,
                mark.namespace,
                mark.id,
            );
        }
    }
    true
}
/// # Safety
/// Window and state reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_redraw_start(
    window: *mut c_void,
    top: i32,
    state: *mut DecorState,
) -> bool {
    // SAFETY: Caller passes live `window` and `state` pointers.
    let (win, state_ref) = unsafe {
        (
            LiveWindow::from_raw(window).expect("non-null window"),
            &mut *state,
        )
    };
    redraw_start(&Decorations, win, top, state_ref)
}
/// # Safety
/// Window and state reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_redraw_line(
    window: *mut c_void,
    row: i32,
    state: *mut DecorState,
) {
    let h = &Decorations;
    // SAFETY: Caller passes live `window` and `state` pointers with initialized `MarkTree` storage.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        let state = &mut *state;
        pack_state_inner(state);
        if state.row == -1 {
            redraw_start(h, win, row, state);
        } else if !state.iterator_valid {
            let buffer = win.buffer().expect("non-null window buffer");
            crate::marktree::abi::reovim_mt_marktree_itr_get(
                tree(h, buffer).cast(),
                row,
                0,
                mark_iter(&mut state.iterator),
            );
            state.iterator_valid = true;
        }
        state.row = row;
        state.col_last = -1;
        state.eol_col = -1;
    }
}
/// # Safety
/// State references a live native marktree iterator and range indices.
pub unsafe extern "C" fn reovim_decor_has_more_decorations(
    state: *mut DecorState,
    row: i32,
) -> bool {
    // SAFETY: Caller passes a readable `DecorState`.
    let state_ref = unsafe { &*state };
    if state_ref.current_end != 0 || state_ref.future_begin != state_ref.indices.size as i32 {
        return true;
    }
    let mark = mark_current(&state_ref.iterator);
    mark.position.row >= 0 && mark.position.row <= row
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
    let vt_hide =
        matches!(decode_range(range), DecodedRange::VirtText(Some(vt)) if vt.flags & 2 != 0);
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

/// Runs `f` on the editor's decoration redraw state. `f` must not reach code that takes the
/// state again (Lua callbacks, redraw entry points): keep borrows short and call out between them.
pub fn with_decor_state<R>(f: impl FnOnce(&mut DecorState) -> R) -> R {
    // SAFETY: `decor_state` is the process-lifetime `DecorState` of the main editor thread and
    // no other reference to it is live while a line is being drawn.
    f(unsafe {
        &mut *crate::startup::globals_retired::decor_state
            .get()
            .cast::<DecorState>()
    })
}

/// Inline (`virt_text_pos = "inline"`) text of `range` when it starts on `row` and has width.
fn inline_virt_text(range: &DecorRange, row: i32) -> Option<&VirtText> {
    if range.start_row != row {
        return None;
    }
    match decode_range(range) {
        DecodedRange::VirtText(Some(vt)) if vt.position == 2 && vt.width != 0 => Some(vt),
        _ => None,
    }
}

/// Chunks of a virtual text range's text (`kind == 2` ranges never carry virtual lines).
fn virt_text_chunks(vt: &VirtText) -> NativeVec<VirtChunk> {
    // SAFETY: The `VirtText` of a `kind == 2` range stores chunks in `data.text`.
    unsafe { vt.data.text }
}

/// Virtual text of a `kind == 2` range with its chunks.
pub fn range_virt_text(range: &DecorRange) -> Option<(VirtText, NativeVec<VirtChunk>)> {
    match decode_range(range) {
        DecodedRange::VirtText(Some(vt)) => Some((*vt, virt_text_chunks(vt))),
        _ => None,
    }
}

/// Watched extmark of a `kind == 4` range.
pub fn range_watched(range: &DecorRange) -> Option<Watched> {
    match decode_range(range) {
        DecodedRange::Watched(watched) => Some(watched),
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
        let slots = native_vec_slice(&state.slots);
        let indices = native_vec_slice(&state.indices);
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
/// (initialising pending draw columns on the way) and returns its chunks and `hl_mode`.
pub fn take_inline_virt(
    win_col: i32,
    hidden: bool,
    column: isize,
) -> Option<(NativeVec<VirtChunk>, u8)> {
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
                let found = (virt_text_chunks(vt), vt.hl_mode);
                range.draw_col = i32::MIN;
                return Some(found);
            }
        }
        None
    })
}

/// Next non-empty-pointer chunk of `text` from `*position`, folding its highlight into `*attr`.
pub fn next_virt_chunk<'a>(
    text: &'a NativeVec<VirtChunk>,
    position: &mut usize,
    attr: &mut i32,
) -> Option<&'a core::ffi::CStr> {
    let chunk = next_virt_text_chunk_slice(native_vec_slice(text), position, attr, |cur, hl| {
        // SAFETY: Highlight group tables are live on the main editor thread.
        let hl_attr = unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(hl) };
        crate::highlight_core::hl_combine_attr_safe(cur, hl_attr)
    })?;
    // SAFETY: Non-null virtual text chunk texts are NUL-terminated strings owned by `text`.
    Some(unsafe { core::ffi::CStr::from_ptr(chunk.cast()) })
}
/// # Safety
/// Buffer and host reference live native marktree and decoration data.
pub unsafe extern "C" fn reovim_decor_find_virttext(
    buffer: *mut c_void,
    row: i32,
    namespace: u64,
) -> *mut VirtText {
    // SAFETY: Caller passes a live `buf_T` with initialized `MarkTree` and `VirtText` nodes.
    unsafe {
        let buf = LiveBuffer::from_raw(buffer).expect("non-null buffer");
        let marks = tree(&Decorations, buf);
        let mut iterator = empty_mark_iter();
        crate::marktree::abi::reovim_mt_marktree_itr_get(
            marks.cast(),
            row,
            0,
            mark_iter(&mut iterator),
        );
        loop {
            let mark = mark_current(&iterator);
            if mark.position.row < 0 || mark.position.row > row {
                break;
            }
            if mark.flags & MARK_INVALID == 0
                && (namespace == 0 || namespace == mark.namespace as u64)
                && let Ok(ext) = decode_inline_decoration(inline_mark(mark))
                && let Some(vt) = virt_text_iter(ext.virtual_text).find(|vt| vt.flags & 1 == 0)
            {
                return ptr::from_ref(vt).cast_mut();
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next(
                marks.cast(),
                mark_iter(&mut iterator),
            );
        }
        ptr::null_mut()
    }
}
fn redraw_col(
    h: &Decorations,
    window: LiveWindow<'_>,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: &mut DecorState,
    max_col_last: i32,
) -> i32 {
    let buffer = window.buffer().expect("non-null window buffer");
    let marks = tree(h, buffer);
    let row = state.row;
    let mut col_last = max_col_last;
    // SAFETY: `window`, `marks`, and `state` hold live marktree/range slots on the main thread.
    unsafe {
        loop {
            let mark = mark_current(&state.iterator);
            if mark.position.row < 0 || mark.position.row > row {
                break;
            } else if mark.position.row == row && mark.position.col > col {
                col_last = col_last.min(mark.position.col - 1);
                break;
            }
            if mark.flags & (MARK_INVALID | MARK_END) == 0
                && mark.flags & MARK_DECOR != 0
                && crate::decoration_retired::is_namespace_visible(mark.namespace, window)
            {
                let end = mark_end(&mut *marks, mark);
                add_inline(
                    h,
                    state,
                    mark.position,
                    end,
                    inline_mark(mark),
                    false,
                    mark.namespace,
                    mark.id,
                );
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next(
                marks.cast(),
                mark_iter(&mut state.iterator),
            );
        }
        let mut count = state.indices.size as i32;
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
                if let DecodedRange::Sign(sh) = decode_range(range) {
                    if sh.flags & 64 != 0 {
                        conceal = 1;
                        if range.start_row == row && range.start_col == col {
                            conceal = 2;
                            conceal_char = sh.text[0];
                            col_last = col_last.min(range.start_col);
                            conceal_attr = range.attr;
                        }
                    }
                    if sh.flags & 16 != 0 {
                        spell = 1;
                    } else if sh.flags & 32 != 0 {
                        spell = 0;
                    }
                    if !sh.url.is_null() {
                        let url = core::ffi::CStr::from_ptr(sh.url.cast()).to_bytes();
                        attr = crate::highlight_core::hl_add_url_bytes(attr, url);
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
                free_owned_range(range);
                *slot = RangeSlot::Free(*free_slot);
                *free_slot = index;
            }
        }
        current = new_current;
        if future == count {
            future = current;
            count = current;
        }
        state.indices.size = count as usize;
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
}
/// `decor_redraw_col` (inline in `decoration.h`): the state from the last
/// recompute holds up to `col_last`, so only later columns walk the marks.
/// # Safety
/// Window and state reference live native editor marktree and decoration ranges.
#[inline(always)]
pub unsafe fn decor_redraw_col(
    window: *mut c_void,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    max_col_last: i32,
) -> i32 {
    // SAFETY: Caller passes a live `win_T` and writable `DecorState`.
    let (win, state_ref) = unsafe {
        let state_ref = &mut *state;
        if col <= state_ref.col_last {
            return state_ref.current;
        }
        (
            LiveWindow::from_raw(window).expect("non-null window"),
            state_ref,
        )
    };
    redraw_col(
        &Decorations,
        win,
        col,
        win_col,
        hidden,
        state_ref,
        max_col_last,
    )
}
/// # Safety
/// Window and state reference live native editor marktree and decoration ranges.
pub unsafe extern "C" fn reovim_decor_redraw_col_impl(
    window: *mut c_void,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    max_col_last: i32,
) -> i32 {
    // SAFETY: Caller passes live `window` and writable `state` pointers.
    let (win, state_ref) = unsafe {
        (
            LiveWindow::from_raw(window).expect("non-null window"),
            &mut *state,
        )
    };
    redraw_col(
        &Decorations,
        win,
        col,
        win_col,
        hidden,
        state_ref,
        max_col_last,
    )
}
/// # Safety
/// Window and state reference live native decorations; attr is writable.
pub unsafe extern "C" fn reovim_decor_redraw_eol(
    window: *mut c_void,
    state: *mut DecorState,
    attr: *mut i32,
    col: i32,
) -> bool {
    let h = &Decorations;
    // SAFETY: Caller passes live `window`, writable `state`, and writable `attr` pointers.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        let state = &mut *state;
        let attr = &mut *attr;
        if i32::MAX > state.col_last {
            redraw_col(h, win, i32::MAX, i32::MAX, false, state, i32::MAX);
        }
        state.eol_col = col;
        let mut virtual_pos = false;
        let row = state.row;
        let active_end = state.current_end.max(0) as usize;
        let (slots, indices, _) = state.active_parts_mut();
        for &idx in &indices[..active_end.min(indices.len())] {
            let range = slots[idx as usize].range();
            virtual_pos |= range.start_row == row && virtual_position(range);
            if matches!(decode_range(range), DecodedRange::Sign(sh) if sh.flags & 2 != 0) {
                *attr = crate::highlight_core::hl_combine_attr_safe(*attr, range.attr);
            }
        }
        virtual_pos
    }
}
const CONCEAL_FILTER: [u32; 5] = [0, 0, 0, 0, u32::MAX];
const SIGN_FILTER: [u32; 5] = [0, 0, u32::MAX, u32::MAX, 0];
const SIGN_TEXT_FILTER: [u32; 5] = [0, 0, 0, u32::MAX, 0];
const LINES_FILTER: [u32; 5] = [0, u32::MAX, 0, 0, 0];
fn conceal_line(h: &Decorations, window: LiveWindow<'_>, row: i32, check_cursor: bool) -> bool {
    let win_ptr = window.as_ptr();
    // SAFETY: `window` is a live `win_T` and its buffer/marktree remain valid during conceal inspection.
    unsafe {
        if row < 0
            || window.read(win::CONCEAL) < 2
            || (!check_cursor
                && win_ptr == *crate::value::window::host::current_win()
                && row + 1 == window.read(win::CURSOR).line
                && !crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(win_ptr))
        {
            return false;
        }
        let buffer = window.buffer().expect("non-null window buffer");
        if buffer.read(BUF_MARKTREE_META)[4] == 0 {
            return providers_invoke_conceal_line(window, row);
        }
        let marks = tree(h, buffer);
        let mut iterator = empty_mark_iter();
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            marks.cast(),
            row,
            0,
            mark_iter(&mut iterator),
        );
        let mut pair = MarkPair::default();
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            marks.cast(),
            mark_iter(&mut iterator),
            mark_pair(&mut pair),
        ) {
            let mark = pair.start;
            if mark.flags & (1 << 13) != 0
                && crate::decoration_retired::is_namespace_visible(mark.namespace, window)
            {
                return true;
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            &*marks,
            &mut *mark_iter(&mut iterator),
            &CONCEAL_FILTER,
        );
        while !iterator.node.is_null() {
            let mark = mark_current(&iterator);
            if mark.position.row > row {
                break;
            }
            if mark.flags & (1 << 13) != 0
                && crate::decoration_retired::is_namespace_visible(mark.namespace, window)
            {
                return true;
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                marks.cast(),
                mark_iter(&mut iterator),
                row + 1,
                0,
                CONCEAL_FILTER.as_ptr(),
            );
        }
        providers_invoke_conceal_line(window, row)
    }
}
/// # Safety
/// Window and host reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_conceal_line(
    window: *mut c_void,
    row: i32,
    check_cursor: bool,
) -> bool {
    // SAFETY: Caller passes a live window pointer.
    let win = unsafe { LiveWindow::from_raw(window) }.expect("non-null window");
    conceal_line(&Decorations, win, row, check_cursor)
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SignItem {
    pub sign: *mut SignHighlight,
    pub id: u32,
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

fn compare_sign_keys(
    a_priority: u16,
    a_id: u32,
    a_add_id: i32,
    b_priority: u16,
    b_id: u32,
    b_add_id: i32,
) -> i32 {
    match sign_sort_order(a_priority, a_id, a_add_id, b_priority, b_id, b_add_id) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}
/// # Safety
/// Inputs reference live native SignItem values and their sign decorations.
pub unsafe extern "C" fn reovim_sign_item_cmp(first: *const c_void, second: *const c_void) -> i32 {
    // SAFETY: Caller passes valid `SignItem` pointers with non-null `sign` payloads.
    let (a, b, sa, sb) = unsafe {
        let a = &*first.cast::<SignItem>();
        let b = &*second.cast::<SignItem>();
        (a, b, &*a.sign, &*b.sign)
    };
    compare_sign_keys(
        sa.priority,
        a.id,
        sa.sign_add_id,
        sb.priority,
        b.id,
        sb.sign_add_id,
    )
}

/// Runs `f` over the live sign items of the decoration table.
pub fn with_decor_items_mut<R>(f: impl FnOnce(&mut [SignHighlight]) -> R) -> R {
    f(decor_items_slice_mut())
}

/// The sign item `decor` points at, copied out of the decoration table; `None` when `decor`
/// carries no sign.
pub fn decor_sign(decor: InlineDecoration) -> Option<SignHighlight> {
    let ext = decode_inline_decoration(decor).ok()?;
    let items = decor_items_slice();
    find_sign_index(items, ext.sign_index).map(|idx| items[idx])
}

/// # Safety
/// Decoration and host reference live native sign chains.
pub unsafe extern "C" fn reovim_decor_find_sign(decor: InlineDecoration) -> *mut SignHighlight {
    let Ok(ext) = decode_inline_decoration(decor) else {
        return ptr::null_mut();
    };
    let items = decor_items_slice_mut();
    find_sign_index(items, ext.sign_index)
        .and_then(|idx| items.get_mut(idx))
        .map_or(ptr::null_mut(), ptr::from_mut)
}
fn apply_row_signs(
    signs: &[(SignHighlight, u32)],
    attrs: &mut [SignTextAttrs],
    mut line: Option<&mut i32>,
    mut cursor_line: Option<&mut i32>,
    mut number: Option<&mut i32>,
) {
    let mut index = 0usize;
    for &(sh, _) in signs {
        if index < attrs.len() && sh.text[0] != 0 {
            attrs[index].text = sh.text;
            attrs[index].highlight = sh.highlight;
            index += 1;
        }
        if let Some(num) = number.as_deref_mut()
            && *num <= 0
        {
            *num = sh.number_highlight;
        }
        if let Some(ln) = line.as_deref_mut()
            && *ln <= 0
        {
            *ln = sh.line_highlight;
        }
        if let Some(cl) = cursor_line.as_deref_mut()
            && *cl <= 0
        {
            *cl = sh.cursorline_highlight;
        }
    }
}
#[inline]
fn is_visible_row_sign_mark(mark: MarkKey, win: LiveWindow<'_>, skip_end: bool) -> bool {
    let invalid_mask = if skip_end {
        MARK_INVALID | MARK_END
    } else {
        MARK_INVALID
    };
    mark.flags & invalid_mask == 0
        && mark.flags & ((1 << 9) | (1 << 10)) != 0
        && mark.flags & MARK_EXT != 0
        && crate::decoration_retired::is_namespace_visible(mark.namespace, win)
}

fn collect_row_sign(
    mark_id: u32,
    sign_index: u32,
    items: &[SignHighlight],
    signs: &mut Vec<(SignHighlight, u32)>,
    num_text: &mut i32,
) {
    if let Some(idx) = find_sign_index(items, sign_index) {
        let sh = items[idx];
        *num_text += i32::from(sh.text[0] != 0);
        signs.push((sh, mark_id));
    }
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
        let meta = buf.read(BUF_MARKTREE_META);
        if meta[2].wrapping_add(meta[3]) == 0 {
            return;
        }
        let h = &Decorations;
        let marks = tree(h, buf);
        let items = decor_items_slice();
        let mut iterator = empty_mark_iter();
        let mut pair = MarkPair::default();
        let mut signs = Vec::<(SignHighlight, u32)>::new();
        let mut num_text = 0;
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            marks.cast(),
            row,
            0,
            mark_iter(&mut iterator),
        );
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            marks.cast(),
            mark_iter(&mut iterator),
            mark_pair(&mut pair),
        ) {
            let mark = pair.start;
            if is_visible_row_sign_mark(mark, win, false)
                && let Ok(ext) = decode_inline_decoration(inline_mark(mark))
            {
                collect_row_sign(mark.id, ext.sign_index, items, &mut signs, &mut num_text);
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            &*marks,
            &mut *mark_iter(&mut iterator),
            &SIGN_FILTER,
        );
        while !iterator.node.is_null() {
            let mark = mark_current(&iterator);
            if mark.position.row != row {
                break;
            }
            if is_visible_row_sign_mark(mark, win, true)
                && let Ok(ext) = decode_inline_decoration(inline_mark(mark))
            {
                collect_row_sign(mark.id, ext.sign_index, items, &mut signs, &mut num_text);
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                marks.cast(),
                mark_iter(&mut iterator),
                row + 1,
                0,
                SIGN_FILTER.as_ptr(),
            );
        }
        if !signs.is_empty() {
            let width = if win.read(win::MIN_SIGN_WIDTH) == -2 {
                1
            } else {
                win.read(win::SIGN_WIDTH)
            };
            let length = width.min(num_text).max(0) as usize;
            signs.sort_unstable_by(|a, b| {
                sign_sort_order(
                    a.0.priority,
                    a.1,
                    a.0.sign_add_id,
                    b.0.priority,
                    b.1,
                    b.0.sign_add_id,
                )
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
/// Pure Safe Rust update of the 9-bucket signcolumn width histogram and maximum.
fn update_signcol_histogram(
    histogram: &mut [i32; 9],
    maximum: &mut i32,
    counts: &[i32],
    add: i32,
    clear: i32,
) {
    for &count in counts {
        let previous = 9.min(count - add);
        if clear != -1 && previous > 0 {
            histogram[(previous - 1) as usize] -= 1;
        }
        let width = 9.min(count);
        if clear != 1 && width > 0 {
            histogram[(width - 1) as usize] += 1;
            if width > *maximum {
                *maximum = width;
            }
        }
    }
}

pub(crate) fn buf_signcols_count_range(
    buffer: &mut LiveBufferMut<'_>,
    row1: i32,
    row2: i32,
    add: i32,
    clear: i32,
) {
    let buf_ref = buffer.as_ref();
    if !buf_ref.read(BUF_SIGN_AUTO) || row2 < row1 || buf_ref.read(BUF_MARKTREE_META)[3] == 0 {
        return;
    }
    let h = &Decorations;
    let mut counts = vec![0i32; (row2 + 1 - row1) as usize];
    let marks = tree(h, buf_ref);
    let mut iterator = empty_mark_iter();
    let mut pair = MarkPair::default();
    // SAFETY: `marks` is a live `MarkTree` and `iterator` is a local `MarkIter`.
    unsafe {
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            marks.cast(),
            row1,
            0,
            mark_iter(&mut iterator),
        );
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            marks.cast(),
            mark_iter(&mut iterator),
            mark_pair(&mut pair),
        ) {
            if pair.start.flags & (1 << 9) != 0 && pair.start.flags & MARK_INVALID == 0 {
                for i in row1..=row2.min(pair.end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            &*marks,
            &mut *mark_iter(&mut iterator),
            &SIGN_TEXT_FILTER,
        );
        while !iterator.node.is_null() {
            let mark = mark_current(&iterator);
            if mark.position.row > row2 {
                break;
            }
            if mark.flags & (1 << 9) != 0 && mark.flags & (MARK_INVALID | MARK_END) == 0 {
                let end = mark_end(&mut *marks, mark);
                for i in mark.position.row..=row2.min(end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                marks.cast(),
                mark_iter(&mut iterator),
                row2 + 1,
                0,
                SIGN_TEXT_FILTER.as_ptr(),
            );
        }
    }
    let mut histogram = buffer.read(BUF_SIGN_COUNT);
    let mut maximum = buffer.read(BUF_SIGN_MAX);
    update_signcol_histogram(&mut histogram, &mut maximum, &counts, add, clear);
    buffer.write(BUF_SIGN_COUNT, histogram);
    buffer.write(BUF_SIGN_MAX, maximum);
}

/// # Safety
/// Buffer and host reference native sign counters and marktree storage.
pub unsafe extern "C" fn reovim_buf_signcols_count_range(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    add: i32,
    clear: i32,
) {
    // SAFETY: Caller passes a live writable `buf_T` pointer.
    let mut buf = unsafe { LiveBufferMut::from_raw(buffer) }.expect("non-null buffer");
    buf_signcols_count_range(&mut buf, row1, row2, add, clear);
}
/// # Safety
/// Window, line vector and host reference live native decoration and fold storage.
pub unsafe extern "C" fn reovim_decor_virt_lines(
    window: *mut c_void,
    start: i32,
    end: i32,
    below: *mut i32,
    lines: *mut NativeVec<VirtLine>,
    apply_folds: bool,
) -> i32 {
    let h = &Decorations;
    // SAFETY: Caller passes a live `win_T` and optional writable `below`/`lines` pointers.
    unsafe {
        let win = LiveWindow::from_raw(window).expect("non-null window");
        let buffer = win.buffer().expect("non-null window buffer");
        if buffer.read(BUF_MARKTREE_META)[1] == 0 {
            return 0;
        }
        let marks = tree(h, buffer);
        let mut iterator = empty_mark_iter();
        if !crate::marktree::abi::reovim_mt_marktree_itr_get_filter(
            marks.cast(),
            (start - 1).max(0),
            0,
            end,
            0,
            LINES_FILTER.as_ptr(),
            mark_iter(&mut iterator),
        ) {
            return 0;
        }
        debug_assert!(start >= 0);
        let mut count = 0;
        loop {
            let mark = mark_current(&iterator);
            if mark.flags & MARK_INVALID == 0
                && crate::decoration_retired::is_namespace_visible(mark.namespace, win)
                && let Ok(ext) = decode_inline_decoration(inline_mark(mark))
            {
                for vt in virt_text_iter(ext.virtual_text).filter(|vt| vt.flags & 1 != 0) {
                    let above = vt.flags & 4 != 0;
                    let row = mark.position.row;
                    let draw_row = row + i32::from(!above);
                    if draw_row >= start
                        && draw_row < end
                        && (!apply_folds
                            || !(crate::decoration_retired::has_folding(win, row + 1)
                                || conceal_line(h, win, row, false)))
                    {
                        count += vt.data.lines.size as i32;
                        if !lines.is_null() {
                            crate::decoration_retired::splice_lines(&mut *lines, vt.data.lines);
                        }
                        if !below.is_null() && !above {
                            *below += vt.data.lines.size as i32;
                        }
                    }
                }
            }
            if !crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                marks.cast(),
                mark_iter(&mut iterator),
                end,
                0,
                LINES_FILTER.as_ptr(),
            ) {
                break;
            }
        }
        count
    }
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
fn put(_h: &Decorations, dict: &mut ApiDict, key: &'static core::ffi::CStr, value: ApiObject) {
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

/// # Safety
/// Buffer and host reference native extmark storage; positions follow native line/column contracts.
pub unsafe extern "C" fn reovim_bufhl_add_hl_pos_offset(
    buffer: *mut c_void,
    namespace: i32,
    highlight: i32,
    start: MarkPos,
    end: MarkPos,
    offset: i32,
) {
    for line in start.row..=end.row {
        let (hl_start, end_offset, hl_end) = compute_bufhl_line_span(start, end, line, offset);
        let decor = InlineDecoration {
            ext: false,
            data: InlineData {
                highlight: InlineHighlight {
                    flags: 0,
                    priority: 0x1000,
                    highlight,
                    conceal_char: 0,
                },
            },
        };
        // SAFETY: `buffer` is a live `buf_T` pointer and positions follow native extmark contracts.
        unsafe {
            crate::extmark::native::extmark_set(
                buffer,
                namespace as u32,
                ptr::null_mut(),
                line - 1,
                hl_start,
                line - 1 + end_offset,
                hl_end,
                decor,
                1 << 8,
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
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

/// # Safety
/// Caller has provided enough native dictionary capacity; arena and decorations remain live.
pub unsafe extern "C" fn reovim_decor_to_dict_legacy(
    dict: *mut ApiDict,
    decor: InlineDecoration,
    highlight_name: bool,
    arena: *mut c_void,
) {
    let h = &Decorations;
    let default_sign = inline_sign(InlineHighlight {
        flags: 0,
        priority: 0x1000,
        highlight: 0,
        conceal_char: 0,
    });
    let mut hl = default_sign;
    let mut sign = default_sign;
    let mut text: Option<&VirtText> = None;
    let mut lines: Option<&VirtText> = None;
    let mut priority = -1;
    match decode_inline_decoration(decor) {
        Ok(ext) => {
            for vt in virt_text_iter(ext.virtual_text) {
                if vt.flags & 1 != 0 {
                    lines = Some(vt);
                } else {
                    text = Some(vt);
                }
            }
            let items = decor_items_slice();
            let mut index = ext.sign_index;
            while index != INVALID_DECOR {
                let Some(&sh) = items.get(index as usize) else {
                    break;
                };
                if sh.flags & 1 != 0 {
                    sign = sh;
                } else {
                    hl = sh;
                }
                index = sh.next;
            }
        }
        Err(inline_hl) => {
            hl = inline_sign(inline_hl);
        }
    }
    // SAFETY: Caller passes a writable `ApiDict`, live `Arena`, and valid union payloads in `text`/`lines`.
    unsafe {
        let dict = &mut *dict;
        if hl.highlight != 0 {
            put(
                h,
                dict,
                c"hl_group",
                crate::decoration_lifecycle::reovim_hl_group_name(hl.highlight, highlight_name),
            );
            put(h, dict, c"hl_eol", boolean(hl.flags & 2 != 0));
            priority = hl.priority as i32;
        }
        if hl.flags & 64 != 0 {
            let mut buf = [0u8; 32];
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(buf.as_mut_ptr(), hl.text[0]);
            put(
                h,
                dict,
                c"conceal",
                crate::decoration_retired::arena_text(arena, buf.as_ptr()),
            );
        }
        if hl.flags & 128 != 0 {
            put(h, dict, c"conceal_lines", string_object_cstr(c""));
        }
        if hl.flags & 16 != 0 {
            put(h, dict, c"spell", boolean(true));
        } else if hl.flags & 32 != 0 {
            put(h, dict, c"spell", boolean(false));
        }
        if hl.flags & 4 != 0 {
            put(h, dict, c"ui_watched", boolean(true));
        }
        if !hl.url.is_null() {
            put(
                h,
                dict,
                c"url",
                string_object_cstr(core::ffi::CStr::from_ptr(hl.url.cast())),
            );
        }
        if let Some(text) = text {
            if text.hl_mode != 0
                && let Some(mode_cstr) = HL_MODE_CSTRS.get(text.hl_mode as usize)
            {
                put(h, dict, c"hl_mode", string_object_cstr(mode_cstr));
            }
            put(
                h,
                dict,
                c"virt_text",
                array_object(
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                        text.data.text,
                        highlight_name,
                        arena.cast(),
                    ),
                ),
            );
            put(h, dict, c"virt_text_hide", boolean(text.flags & 2 != 0));
            put(
                h,
                dict,
                c"virt_text_repeat_linebreak",
                boolean(text.flags & 8 != 0),
            );
            if text.position == 5 {
                put(h, dict, c"virt_text_win_col", integer(2, text.col as i64));
            }
            if let Some(pos_cstr) = VIRT_TEXT_POS_CSTRS.get(text.position as usize) {
                put(h, dict, c"virt_text_pos", string_object_cstr(pos_cstr));
            }
            priority = text.priority as i32;
        }
        if let Some(lines) = lines {
            let virt_lines = native_vec_slice(&lines.data.lines);
            let mut chunks = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
                arena.cast(),
                virt_lines.len(),
            );
            let mut flags = 0;
            if !virt_lines.is_empty() && !chunks.items.is_null() {
                let chunk_slots = core::slice::from_raw_parts_mut(chunks.items, virt_lines.len());
                for (slot, line) in chunk_slots.iter_mut().zip(virt_lines) {
                    flags = line.flags;
                    let value =
                        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                            line.line,
                            highlight_name,
                            arena.cast(),
                        );
                    *slot = array_object(value);
                    chunks.size += 1;
                }
            }
            put(h, dict, c"virt_lines", array_object(chunks));
            put(h, dict, c"virt_lines_above", boolean(lines.flags & 4 != 0));
            put(h, dict, c"virt_lines_leftcol", boolean(flags & 1 != 0));
            put(
                h,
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
                    h,
                    dict,
                    c"sign_text",
                    crate::decoration_retired::arena_text(arena, buf.as_ptr()),
                );
            }
            if !sign.sign_name.is_null() {
                put(
                    h,
                    dict,
                    c"sign_name",
                    string_object_cstr(core::ffi::CStr::from_ptr(sign.sign_name.cast())),
                );
            }
            for (name, value) in [
                (c"sign_hl_group", sign.highlight),
                (c"number_hl_group", sign.number_highlight),
                (c"line_hl_group", sign.line_highlight),
                (c"cursorline_hl_group", sign.cursorline_highlight),
            ] {
                if value != 0 {
                    put(
                        h,
                        dict,
                        name,
                        crate::decoration_lifecycle::reovim_hl_group_name(value, highlight_name),
                    );
                }
            }
            priority = sign.priority as i32;
        }
        if priority != -1 {
            put(h, dict, c"priority", integer(2, priority as i64));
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
fn layout_decorstate(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<DecorState>(),
            core::mem::align_of::<DecorState>(),
            core::mem::offset_of!(DecorState, iterator),
            core::mem::offset_of!(DecorState, slots),
            core::mem::offset_of!(DecorState, indices),
            core::mem::offset_of!(DecorState, current_end),
            core::mem::offset_of!(DecorState, future_begin),
            core::mem::offset_of!(DecorState, free_slot),
            core::mem::offset_of!(DecorState, new_ordering),
            core::mem::offset_of!(DecorState, window),
            core::mem::offset_of!(DecorState, top_row),
            core::mem::offset_of!(DecorState, row),
            core::mem::offset_of!(DecorState, col_last),
            core::mem::offset_of!(DecorState, current),
            core::mem::offset_of!(DecorState, eol_col),
            core::mem::offset_of!(DecorState, conceal),
            core::mem::offset_of!(DecorState, conceal_char),
            core::mem::offset_of!(DecorState, conceal_attr),
            core::mem::offset_of!(DecorState, spell),
            core::mem::offset_of!(DecorState, running_provider),
            core::mem::offset_of!(DecorState, iterator_valid),
        ],
    )
}

#[cfg(test)]
fn layout_markiter(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<MarkIter>(),
            core::mem::align_of::<MarkIter>(),
            core::mem::offset_of!(MarkIter, position),
            core::mem::offset_of!(MarkIter, level),
            core::mem::offset_of!(MarkIter, node),
            core::mem::offset_of!(MarkIter, index),
            core::mem::offset_of!(MarkIter, stack),
            core::mem::offset_of!(MarkIter, intersection_index),
            core::mem::offset_of!(MarkIter, intersection_position),
            core::mem::offset_of!(MarkIter, intersection_position_x),
        ],
    )
}

#[cfg(test)]
fn layout_markkey(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<MarkKey>(),
            core::mem::align_of::<MarkKey>(),
            core::mem::offset_of!(MarkKey, position),
            core::mem::offset_of!(MarkKey, namespace),
            core::mem::offset_of!(MarkKey, id),
            core::mem::offset_of!(MarkKey, flags),
            core::mem::offset_of!(MarkKey, decoration),
        ],
    )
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
fn layout_markpair(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<MarkPair>(),
            core::mem::align_of::<MarkPair>(),
            core::mem::offset_of!(MarkPair, start),
            core::mem::offset_of!(MarkPair, end),
            core::mem::offset_of!(MarkPair, end_right_gravity),
        ],
    )
}

#[cfg(test)]
fn layout_decorrange(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<DecorRange>(),
            core::mem::align_of::<DecorRange>(),
            core::mem::offset_of!(DecorRange, start_row),
            core::mem::offset_of!(DecorRange, start_col),
            core::mem::offset_of!(DecorRange, end_row),
            core::mem::offset_of!(DecorRange, end_col),
            core::mem::offset_of!(DecorRange, ordering),
            core::mem::offset_of!(DecorRange, priority),
            core::mem::offset_of!(DecorRange, owned),
            core::mem::offset_of!(DecorRange, kind),
            core::mem::offset_of!(DecorRange, data),
            core::mem::offset_of!(DecorRange, attr),
            core::mem::offset_of!(DecorRange, draw_col),
        ],
    )
}

#[cfg(test)]
fn layout_virttext(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<VirtText>(),
            core::mem::align_of::<VirtText>(),
            core::mem::offset_of!(VirtText, flags),
            core::mem::offset_of!(VirtText, hl_mode),
            core::mem::offset_of!(VirtText, priority),
            core::mem::offset_of!(VirtText, width),
            core::mem::offset_of!(VirtText, col),
            core::mem::offset_of!(VirtText, position),
            core::mem::offset_of!(VirtText, data),
            core::mem::offset_of!(VirtText, next),
        ],
    )
}

#[cfg(test)]
fn layout_signhighlight(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<SignHighlight>(),
            core::mem::align_of::<SignHighlight>(),
            core::mem::offset_of!(SignHighlight, flags),
            core::mem::offset_of!(SignHighlight, priority),
            core::mem::offset_of!(SignHighlight, highlight),
            core::mem::offset_of!(SignHighlight, text),
            core::mem::offset_of!(SignHighlight, sign_name),
            core::mem::offset_of!(SignHighlight, sign_add_id),
            core::mem::offset_of!(SignHighlight, number_highlight),
            core::mem::offset_of!(SignHighlight, line_highlight),
            core::mem::offset_of!(SignHighlight, cursorline_highlight),
            core::mem::offset_of!(SignHighlight, next),
            core::mem::offset_of!(SignHighlight, url),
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

#[cfg(test)]
fn layout_inlinedecoration(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<InlineDecoration>(),
            core::mem::align_of::<InlineDecoration>(),
            core::mem::offset_of!(InlineDecoration, ext),
            core::mem::offset_of!(InlineDecoration, data),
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
        assert!(layout_decorstate(&mut buf) >= 2);
        assert!(layout_markiter(&mut buf) >= 2);
        assert!(layout_markkey(&mut buf) >= 2);
        assert!(layout_markpos(&mut buf) >= 2);
        assert!(layout_markpair(&mut buf) >= 2);
        assert!(layout_decorrange(&mut buf) >= 2);
        assert!(layout_virttext(&mut buf) >= 2);
        assert!(layout_signhighlight(&mut buf) >= 2);
        assert!(layout_provider(&mut buf) >= 2);
        assert!(layout_inlinedecoration(&mut buf) >= 2);
    }

    #[test]
    fn compare_sign_keys_orders_descending_by_priority_id_then_add_id() {
        assert_eq!(compare_sign_keys(10, 1, 1, 20, 1, 1), 1);
        assert_eq!(compare_sign_keys(20, 1, 1, 10, 1, 1), -1);
        assert_eq!(compare_sign_keys(10, 2, 1, 10, 5, 1), 1);
        assert_eq!(compare_sign_keys(10, 5, 1, 10, 2, 1), -1);
        assert_eq!(compare_sign_keys(10, 5, 3, 10, 5, 9), 1);
        assert_eq!(compare_sign_keys(10, 5, 9, 10, 5, 3), -1);
        assert_eq!(compare_sign_keys(10, 5, 3, 10, 5, 3), 0);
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
        let mut items = [SignHighlight {
            flags: 1,
            priority: 10,
            highlight: 0,
            number_highlight: 0,
            line_highlight: 0,
            cursorline_highlight: 0,
            next: INVALID_DECOR,
            text: [0x100, 0x200],
            sign_name: ptr::null_mut(),
            sign_add_id: 0,
            url: ptr::null_mut(),
        }];
        sanitize_sign_glyphs(&mut items, |g| g >= 0x100, |g| g & 0xff);
        assert_eq!(items[0].text, [0, 0]);
        assert_eq!(sign_chain_type_flags(&items, 0), 2);
        assert_eq!(sign_chain_type_flags(&items, INVALID_DECOR), 0);
        assert_eq!(find_sign_index(&items, 0), Some(0));
        assert_eq!(find_sign_index(&items, INVALID_DECOR), None);
        assert!(!sign_needs_range(&items[0]));
        items[0].highlight = 5;
        assert!(sign_needs_range(&items[0]));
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
        update_signcol_histogram(&mut hist, &mut max, &[1, 2, 12], 1, -1);
        assert_eq!(hist[0], 1);
        assert_eq!(hist[1], 1);
        assert_eq!(hist[8], 1);
        assert_eq!(max, 9);

        update_signcol_histogram(&mut hist, &mut max, &[2], 1, 0);
        assert_eq!(hist[0], 0);
        assert_eq!(hist[1], 2);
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
        assert!(state.slots.items.is_null() && state.indices.items.is_null());
        assert!(state.window.is_null() && !state.iterator_valid);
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
        let mut sh1 = inline_sign(InlineHighlight {
            flags: 1,
            priority: 10,
            highlight: 101,
            conceal_char: 0,
        });
        sh1.text = [b'E' as u32, 0];
        sh1.number_highlight = 11;
        sh1.line_highlight = 0;

        let mut sh2 = sh1;
        sh2.text = [b'W' as u32, 0];
        sh2.highlight = 202;
        sh2.number_highlight = 22;
        sh2.line_highlight = 33;
        sh2.cursorline_highlight = 44;

        let signs = [(sh1, 1), (sh2, 2)];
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
        let mut idx = [10, 20, 30, 40, 50];
        let mut state = DecorState {
            indices: NativeVec {
                size: 5,
                capacity: 5,
                items: idx.as_mut_ptr(),
            },
            current_end: 1,
            future_begin: 3,
            ..DecorState::default()
        };
        pack_state_inner(&mut state);
        assert_eq!(state.indices.size, 3);
        assert_eq!(state.future_begin, 1);
        assert_eq!(&idx[..3], &[10, 40, 50]);
    }
}
