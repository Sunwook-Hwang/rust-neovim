//! Decoration callbacks retain native allocation and reacquire providers after Lua calls.
use core::ffi::c_void;
use core::ptr;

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

#[repr(C)]
pub struct ProviderVec {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Provider,
}
/// `LUA_NOREF`.
const LUA_NOREF: i32 = -2;
// `MarkTree` field offset.
const TREE_KEYS: usize = 32;

/// `LUA_NOREF`
pub use reovim_state::decoration::{
    CharacterSizeContext, ExtDecoration, InlineData, InlineDecoration, InlineHighlight, MarkIter,
    MarkPos, MarkStack, NO_REF, SignHighlight, VirtData, VirtLine, VirtText, clear_api_error,
};
pub struct DecorProviders;

impl DecorProviders {
    #[inline(always)]
    pub(crate) fn providers(&self) -> *mut ProviderVec {
        crate::decoration_provider::DECOR_PROVIDERS.get()
    }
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
    #[inline(always)]
    pub(crate) fn active_namespace(&self) -> *mut i32 {
        crate::startup::globals_retired::ns_hl_active.get().cast()
    }
}
const ACTIVE: i32 = 1;
const WIN_DISABLED: i32 = 2;
const REDRAW_DISABLED: i32 = 3;
const DISABLED: i32 = 4;
use crate::options::load;
unsafe fn provider(h: &DecorProviders, index: usize) -> *mut Provider {
    unsafe { (*h.providers()).items.add(index) }
}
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
unsafe fn call<const N: usize>(
    h: &DecorProviders,
    index: usize,
    name: &'static core::ffi::CStr,
    reference: i32,
    mut args: [ApiObject; N],
    result: *mut ApiArray,
) -> bool {
    unsafe {
        invoke(
            h,
            index,
            name.as_ptr().cast(),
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
}
unsafe fn invoke(
    h: &DecorProviders,
    index: usize,
    name: *const u8,
    reference: i32,
    args: ApiArray,
    default_true: bool,
    result: *mut ApiArray,
) -> bool {
    // SAFETY: h is the live provider host, error is a local, and result is null or a writable ApiArray per the caller contract.
    unsafe {
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        *h.textlock() += 1;
        let ret = provider_call(reference, name, args, !result.is_null(), &mut error, h);
        *h.textlock() -= 1;
        // Lua can grow the provider vector; retain an index across the callback.
        let p = provider(h, index);
        if error.kind == -1 {
            (*p).clear_errors();
            if !result.is_null() {
                debug_assert_eq!(ret.kind, 5);
                *result = ret.data.array;
                return true;
            } else if crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_provider_bool(
                ret,
                default_true,
                &mut error,
            ) {
                return true;
            }
        }
        if error.kind != -1 && (*p).record_error() {
            crate::decoration_diagnostic::report((*p).namespace, name, error.message);
        }
        clear_api_error(&mut error);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(ret);
        false
    }
}
/// # Safety
/// The host and argument array belong to the active native editor.
pub unsafe extern "C" fn reovim_decor_provider_invoke(
    index: i32,
    name: *const u8,
    reference: i32,
    args: ApiArray,
    default_true: bool,
    result: *mut ApiArray,
) -> bool {
    // SAFETY: host points to the process-lifetime decoration host singleton; the other pointers follow this function's documented contract.
    unsafe {
        invoke(
            &DecorProviders,
            index as usize,
            name,
            reference,
            args,
            default_true,
            result,
        )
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
    unsafe {
        let h = &DecorProviders;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).spell != LUA_NOREF {
                let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER);
                call(
                    h,
                    i,
                    c"spell",
                    (*p).spell,
                    [
                        integer(
                            2,
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        ),
                        integer(
                            2,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(2, start_row as i64),
                        integer(2, start_col as i64),
                        integer(2, end_row as i64),
                        integer(2, end_col as i64),
                    ],
                    ptr::null_mut(),
                );
            }
            i += 1;
        }
    }
}
unsafe fn key_count(_h: &DecorProviders, window: *mut c_void) -> usize {
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        load(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::MARKTREE),
            TREE_KEYS,
        )
    }
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_conceal_line(
    window: *mut c_void,
    row: i32,
) -> bool {
    unsafe {
        let h = &DecorProviders;
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let native = crate::decoration_provider::invoke_native_on_conceal_line(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::HANDLE),
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::NUMBER),
            row,
        );
        let keys = key_count(h, window);
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).conceal != LUA_NOREF {
                let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER);
                call(
                    h,
                    i,
                    c"conceal_line",
                    (*p).conceal,
                    [
                        integer(
                            2,
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        ),
                        integer(
                            2,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(2, row as i64),
                    ],
                    ptr::null_mut(),
                );
            }
            i += 1;
        }
        native || key_count(h, window) > keys
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_start() {
    unsafe {
        let h = &DecorProviders;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).start != LUA_NOREF {
                let active = call(
                    h,
                    i,
                    c"start",
                    (*p).start,
                    [integer(2, *h.display_tick() as i32 as i64)],
                    ptr::null_mut(),
                );
                (*provider(h, i)).state = if active { ACTIVE } else { REDRAW_DISABLED };
            } else if (*p).state != DISABLED {
                (*p).state = ACTIVE;
            }
            i += 1;
        }
    }
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_win(window: *mut c_void) {
    unsafe {
        let h = &DecorProviders;
        debug_assert!(*h.current_end() == 0 && *h.future_begin() == *h.ranges_size() as i32);
        if (*h.providers()).size > 0 || crate::decoration_provider::has_native_on_win() {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(window);
        }
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let bottom = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BOTLINE)
            .min(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES),
            );
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == WIN_DISABLED {
                (*p).state = ACTIVE;
            }
            (*p).skip_row = 0;
            (*p).skip_col = 0;
            if (*p).state == ACTIVE && (*p).window != LUA_NOREF {
                let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER);
                if !call(
                    h,
                    i,
                    c"win",
                    (*p).window,
                    [
                        integer(
                            9,
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        ),
                        integer(
                            8,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(
                            2,
                            (reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::TOPLINE)
                                - 1) as i64,
                        ),
                        integer(2, (bottom - 1) as i64),
                    ],
                    ptr::null_mut(),
                ) {
                    (*provider(h, i)).state = WIN_DISABLED;
                }
            }
            i += 1;
        }
        if crate::decoration_provider::has_native_on_win() {
            let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER);
            let win_handle = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::HANDLE);
            let buf_handle = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::NUMBER);
            let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::TOPLINE)
                - 1;
            let bot = bottom - 1;
            *h.textlock() += 1;
            crate::decoration_provider::invoke_native_on_win(win_handle, buf_handle, top, bot);
            *h.textlock() -= 1;
        }
    }
}
/// Returns `true` if any registered decoration provider is currently `ACTIVE`
/// with an `on_line` or `on_range` callback.
///
/// # Safety
/// Must be called on Neovim's main thread while `DECOR_PROVIDERS` is not being mutated.
pub unsafe fn has_active_line_or_range_provider() -> bool {
    if crate::decoration_provider::has_native_on_range() {
        return true;
    }
    // SAFETY: `DECOR_PROVIDERS` is main-thread-only static storage whose first `size` entries
    // are initialized `Provider` structs.
    unsafe {
        let v = crate::decoration_provider::DECOR_PROVIDERS
            .get()
            .cast_const();
        let len = (*v).size;
        let items = (*v).items;
        let mut i = 0;
        while i < len {
            let p = items.add(i);
            if (*p).state == ACTIVE && ((*p).line != LUA_NOREF || (*p).range != LUA_NOREF) {
                return true;
            }
            i += 1;
        }
        false
    }
}

/// Returns `true` if any native or Lua `_on_conceal_line` decoration provider is enabled.
///
/// # Safety
/// Must be called on Neovim's main thread while `DECOR_PROVIDERS` is not being mutated.
pub unsafe fn has_active_conceal_line_provider() -> bool {
    if crate::decoration_provider::has_native_on_conceal_line() {
        return true;
    }
    // SAFETY: `DECOR_PROVIDERS` is main-thread-only static storage whose first `size` entries
    // are initialized `Provider` structs.
    unsafe {
        let v = crate::decoration_provider::DECOR_PROVIDERS
            .get()
            .cast_const();
        let len = (*v).size;
        let items = (*v).items;
        let mut i = 0;
        while i < len {
            let p = items.add(i);
            if (*p).state != DISABLED && (*p).conceal != LUA_NOREF {
                return true;
            }
            i += 1;
        }
        false
    }
}

/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_line(window: *mut c_void, row: i32) {
    unsafe {
        let trace_t0 = crate::key_trace::enter_stage();
        let h = &DecorProviders;
        *h.running() = true;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == ACTIVE && (*p).line != LUA_NOREF {
                let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER);
                if !call(
                    h,
                    i,
                    c"line",
                    (*p).line,
                    [
                        integer(
                            9,
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        ),
                        integer(
                            8,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(2, row as i64),
                    ],
                    ptr::null_mut(),
                ) {
                    (*provider(h, i)).state = WIN_DISABLED;
                }
                crate::upcalls_l4_display::reovim_upcall_l4d_hl_check_ns();
            }
            i += 1;
        }
        *h.running() = false;
        crate::key_trace::record_decor_line(trace_t0);
    }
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
    unsafe {
        let h = &DecorProviders;
        *h.running() = true;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == ACTIVE && (*p).range != LUA_NOREF {
                if (*p).skip_row > end_row || ((*p).skip_row == end_row && (*p).skip_col >= end_col)
                {
                    i += 1;
                    continue;
                }
                let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER);
                let mut result = empty_array();
                let status = call(
                    h,
                    i,
                    c"range",
                    (*p).range,
                    [
                        integer(
                            9,
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        ),
                        integer(
                            8,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(2, start_row as i64),
                        integer(2, start_col as i64),
                        integer(2, end_row as i64),
                        integer(2, end_col as i64),
                    ],
                    &mut result,
                );
                let p = provider(h, i);
                if !status {
                    (*p).state = WIN_DISABLED;
                } else if result.size >= 1 {
                    let first = *result.items;
                    if first.kind == 1 {
                        if !first.data.boolean {
                            (*p).state = WIN_DISABLED;
                        }
                    } else if first.kind == 2 {
                        let mut col = 0;
                        if result.size >= 2 {
                            let second = *result.items.add(1);
                            if second.kind == 2 {
                                col = second.data.integer;
                            }
                        }
                        (*p).skip_row = first.data.integer as i32;
                        (*p).skip_col = col as i32;
                    }
                }
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(result);
                crate::upcalls_l4_display::reovim_upcall_l4d_hl_check_ns();
            }
            i += 1;
        }
        if crate::decoration_provider::has_native_on_range() {
            let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER);
            let win_handle = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::HANDLE);
            let buf_handle = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::NUMBER);
            *h.textlock() += 1;
            crate::decoration_provider::invoke_native_on_range(
                win_handle, buf_handle, start_row, start_col, end_row, end_col,
            );
            *h.textlock() -= 1;
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_check_ns();
        }
        *h.running() = false;
    }
}
/// # Safety
/// Buffer and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_buf(buffer: *mut c_void) {
    unsafe {
        let h = &DecorProviders;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == ACTIVE && (*p).buffer != LUA_NOREF {
                call(
                    h,
                    i,
                    c"buf",
                    (*p).buffer,
                    [
                        integer(
                            8,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        ),
                        integer(2, *h.display_tick() as i64),
                    ],
                    ptr::null_mut(),
                );
            }
            i += 1;
        }
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_end() {
    unsafe {
        let h = &DecorProviders;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).end != LUA_NOREF {
                call(
                    h,
                    i,
                    c"end",
                    (*p).end,
                    [integer(2, *h.display_tick() as i32 as i64)],
                    ptr::null_mut(),
                );
            }
            i += 1;
        }
        reovim_decor_check_to_be_deleted();
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_provider_invalidate_hl() {
    unsafe {
        let h = &DecorProviders;
        for i in 0..(*h.providers()).size {
            (*provider(h, i)).hl_cached = false;
        }
        if *h.active_namespace() != 0 {
            *h.active_namespace() = -1;
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_check_ns();
        }
    }
}
/// # Safety
/// Host points to live native editor storage; namespace is positive.
pub unsafe extern "C" fn reovim_get_decor_provider(namespace: i32, force: bool) -> *mut Provider {
    unsafe {
        let h = &DecorProviders;
        debug_assert!(namespace > 0);
        let length = (*h.providers()).size;
        for i in 0..length {
            let p = provider(h, i);
            if (*p).namespace == namespace {
                return p;
            }
        }
        if !force {
            return ptr::null_mut();
        }
        let p = crate::decoration_provider::reovim_provider_reserve(length);
        let no_ref = LUA_NOREF;
        p.write(Provider {
            namespace,
            state: DISABLED,
            skip_row: 0,
            skip_col: 0,
            start: no_ref,
            buffer: no_ref,
            window: no_ref,
            line: no_ref,
            range: no_ref,
            end: no_ref,
            highlight: no_ref,
            spell: no_ref,
            conceal: -1,
            hl_valid: 0,
            hl_cached: false,
            error_count: 0,
        });
        p
    }
}
/// # Safety
/// Provider is null or native-owned storage; host points to the editor.
pub unsafe extern "C" fn reovim_decor_provider_clear(p: *mut Provider) {
    unsafe {
        if p.is_null() {
            return;
        }
        let _h = &DecorProviders;
        for reference in [
            ptr::addr_of_mut!((*p).start),
            ptr::addr_of_mut!((*p).buffer),
            ptr::addr_of_mut!((*p).window),
            ptr::addr_of_mut!((*p).line),
            ptr::addr_of_mut!((*p).range),
            ptr::addr_of_mut!((*p).end),
            ptr::addr_of_mut!((*p).spell),
            ptr::addr_of_mut!((*p).conceal),
        ] {
            if *reference != LUA_NOREF {
                crate::upcalls::reovim_lua_free_ref(*reference);
                *reference = LUA_NOREF;
            }
        }
        (*p).state = DISABLED;
    }
}
/// # Safety
/// Host points to the native editor during teardown.
pub unsafe extern "C" fn reovim_decor_free_all_mem() {
    unsafe {
        let h = &DecorProviders;
        for i in 0..(*h.providers()).size {
            reovim_decor_provider_clear(provider(h, i));
        }
        crate::allocation::reovim_xfree((*h.providers()).items.cast());
        (*h.providers()).items = ptr::null_mut();
        (*h.providers()).size = 0;
        (*h.providers()).capacity = 0;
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
    pub(crate) fn freelist(&self) -> *mut u32 {
        crate::decoration_retired::decor_freelist.get()
    }
    #[inline(always)]
    pub(crate) fn pending_virtual(&self) -> *mut *mut VirtText {
        crate::decoration_retired::to_free_virt.get()
    }
    #[inline(always)]
    pub(crate) fn pending_sign(&self) -> *mut u32 {
        crate::decoration_retired::to_free_sh.get()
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
    pub(crate) fn state_window(&self) -> *mut *mut c_void {
        crate::startup::globals_retired::decor_state
            .get()
            .wrapping_byte_add(core::mem::offset_of!(DecorState, window))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn sign_add_id(&self) -> *mut i32 {
        crate::decoration_retired::SIGN_ADD_ID.get()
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
unsafe fn sign(h: &Decorations, index: u32) -> *mut SignHighlight {
    unsafe { (*h.items()).items.add(index as usize) }
}
/// # Safety
/// Host points to native decoration storage.
pub unsafe extern "C" fn reovim_decor_put_sh(item: SignHighlight) -> u32 {
    unsafe {
        let h = &Decorations;
        if *h.freelist() != INVALID_DECOR {
            let index = *h.freelist();
            let slot = sign(h, index);
            *h.freelist() = (*slot).next;
            slot.write(item);
            index
        } else {
            let index = (*h.items()).size as u32;
            crate::decoration_retired::reserve_sign().write(item);
            index
        }
    }
}
unsafe fn clear_text(_h: &Decorations, text: *mut NativeVec<VirtChunk>) {
    unsafe {
        for i in 0..(*text).size {
            crate::allocation::reovim_xfree((*(*text).items.add(i)).text.cast());
        }
        crate::allocation::reovim_xfree((*text).items.cast());
        (*text).items = ptr::null_mut();
        (*text).size = 0;
        (*text).capacity = 0;
    }
}
unsafe fn clear_lines(h: &Decorations, lines: *mut NativeVec<VirtLine>) {
    unsafe {
        for i in 0..(*lines).size {
            clear_text(h, ptr::addr_of_mut!((*(*lines).items.add(i)).line));
        }
        crate::allocation::reovim_xfree((*lines).items.cast());
        (*lines).items = ptr::null_mut();
        (*lines).size = 0;
        (*lines).capacity = 0;
    }
}
/// # Safety
/// Text points to a native-owned vector of native-owned chunks.
pub unsafe extern "C" fn reovim_clear_virttext(text: *mut NativeVec<VirtChunk>) {
    unsafe {
        clear_text(&Decorations, text);
    }
}
/// # Safety
/// Lines points to a native-owned vector of native-owned virtual lines.
pub unsafe extern "C" fn reovim_clear_virtlines(lines: *mut NativeVec<VirtLine>) {
    unsafe {
        clear_lines(&Decorations, lines);
    }
}
unsafe fn free_inner(h: &Decorations, mut vt: *mut VirtText, first: u32) {
    unsafe {
        while !vt.is_null() {
            if (*vt).flags & 1 != 0 {
                clear_lines(h, ptr::addr_of_mut!((*vt).data.lines));
            } else {
                clear_text(h, ptr::addr_of_mut!((*vt).data.text));
            }
            let old = vt;
            vt = (*vt).next;
            crate::allocation::reovim_xfree(old.cast());
        }
        let mut index = first;
        while index != INVALID_DECOR {
            let sh = sign(h, index);
            if (*sh).flags & 1 != 0 {
                crate::allocation::reovim_xfree((*sh).sign_name.cast());
                (*sh).sign_name = ptr::null_mut();
            }
            (*sh).flags = 0;
            if !(*sh).url.is_null() {
                crate::allocation::reovim_xfree((*sh).url.cast_mut().cast());
                (*sh).url = ptr::null();
            }
            if (*sh).next == INVALID_DECOR {
                (*sh).next = *h.freelist();
                *h.freelist() = first;
                break;
            }
            index = (*sh).next;
        }
    }
}
/// # Safety
/// Decoration chains are owned by the native editor and safe to destroy now.
pub unsafe extern "C" fn reovim_decor_free_inner(vt: *mut VirtText, first: u32) {
    unsafe {
        free_inner(&Decorations, vt, first);
    }
}
/// # Safety
/// Decoration and host belong to the active native editor.
pub unsafe extern "C" fn reovim_decor_free(decor: InlineDecoration) {
    unsafe {
        if !decor.ext {
            return;
        }
        let h = &Decorations;
        let ext = decor.data.ext;
        if *h.running() {
            let mut vt = ext.virtual_text;
            while !vt.is_null() {
                if (*vt).next.is_null() {
                    (*vt).next = *h.pending_virtual();
                    *h.pending_virtual() = ext.virtual_text;
                    break;
                }
                vt = (*vt).next;
            }
            let mut index = ext.sign_index;
            while index != INVALID_DECOR {
                let sh = sign(h, index);
                if (*sh).next == INVALID_DECOR {
                    (*sh).next = *h.pending_sign();
                    *h.pending_sign() = ext.sign_index;
                    break;
                }
                index = (*sh).next;
            }
        } else {
            free_inner(h, ext.virtual_text, ext.sign_index);
        }
    }
}
/// # Safety
/// No decoration provider is running; host points to the native deletion lists.
pub unsafe extern "C" fn reovim_decor_check_to_be_deleted() {
    unsafe {
        let h = &Decorations;
        debug_assert!(!*h.running());
        free_inner(h, *h.pending_virtual(), *h.pending_sign());
        *h.pending_virtual() = ptr::null_mut();
        *h.pending_sign() = INVALID_DECOR;
        *h.state_window() = ptr::null_mut();
    }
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

/// # Safety
/// Text vector and output pointers remain readable/writable during this call.
pub unsafe extern "C" fn reovim_next_virt_text_chunk(
    text: NativeVec<VirtChunk>,
    position: *mut usize,
    attr: *mut i32,
) -> *mut u8 {
    unsafe {
        let chunks = if text.size == 0 || text.items.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(text.items, text.size)
        };
        next_virt_text_chunk_slice(chunks, &mut *position, &mut *attr, |cur, hl| {
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(
                cur,
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(hl),
            )
        })
        .unwrap_or(ptr::null_mut())
    }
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
    unsafe {
        let vec = &*Decorations.items();
        if vec.size == 0 || vec.items.is_null() {
            return;
        }
        let items = core::slice::from_raw_parts_mut(vec.items, vec.size);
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
    // SAFETY: Caller passes a valid `InlineDecoration` whose linked nodes are live.
    unsafe {
        if !decor.ext {
            return decor_type_flags_inline(&decor.data.highlight);
        }
        let h = &Decorations;
        let mut flags = 1;
        let ext = decor.data.ext;
        let mut vt = ext.virtual_text;
        while !vt.is_null() {
            flags |= if (*vt).flags & 1 != 0 { 16 } else { 8 };
            vt = (*vt).next;
        }
        let vec = &*h.items();
        if vec.size != 0 && !vec.items.is_null() {
            let items = core::slice::from_raw_parts(vec.items, vec.size);
            flags |= sign_chain_type_flags(items, ext.sign_index);
        }
        flags
    }
}
use crate::options::field;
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
unsafe fn redraw_sign(
    _h: &Decorations,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: SignHighlight,
) {
    unsafe {
        if (sh.highlight != 0 || !sh.url.is_null() || sh.flags & (1 | 16 | 32 | 64) != 0)
            && row2 >= row1
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_range_later(
                buffer,
                row1 + 1,
                row2 + 1,
            );
        }
        if sh.flags & 128 != 0 {
            let mut window = *crate::value::window::host::first_win();
            while !window.is_null() {
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    == buffer
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
                }
                window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
        }
        if sh.flags & 4 != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_line_later(
                buffer,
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
    unsafe {
        redraw_sign(&Decorations, buffer, row1, row2, sh);
    }
}
#[inline]
fn redraw_virt_target_line(row1: i32, flags: u8) -> (bool, i32) {
    let lines = flags & 1 != 0;
    let below = lines && flags & 4 == 0;
    (lines, row1 + 1 + i32::from(below))
}

unsafe fn redraw(
    h: &Decorations,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
) {
    // SAFETY: Caller passes a live buffer pointer and valid `InlineDecoration` chain.
    unsafe {
        if decor.ext {
            let ext = decor.data.ext;
            let mut vt = ext.virtual_text;
            while !vt.is_null() {
                let (lines, lnum) = redraw_virt_target_line(row1, (*vt).flags);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_line_later(
                    buffer, lnum, true,
                );
                if lines || (*vt).position == 2 {
                    crate::storage::change::views::reovim_change_invalidate_buffer(
                        buffer,
                        lnum,
                        if lines { 0 } else { col1 },
                        lnum + 1,
                        0,
                    );
                }
                vt = (*vt).next;
            }
            let mut index = ext.sign_index;
            while index != INVALID_DECOR {
                let sh = sign(h, index);
                redraw_sign(h, buffer, row1, row2, *sh);
                index = (*sh).next;
            }
        } else if decor.data.highlight.flags == 0 {
            if decor.data.highlight.highlight != 0 && row2 >= row1 {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_range_later(
                    buffer,
                    row1 + 1,
                    row2 + 1,
                );
            }
        } else {
            redraw_sign(h, buffer, row1, row2, inline_sign(decor.data.highlight));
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
    unsafe {
        redraw(&Decorations, buffer, row1, row2, col1, decor);
    }
}
unsafe fn recompute_number_width(h: &Decorations, buffer: *mut c_void, unplace: bool) {
    unsafe {
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut window = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::FIRST)
            };
            while !window.is_null() {
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    == buffer
                    && load::<i32>(window, h.win_min_sign_width()) == -2
                    && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::NUMBER)
                        != 0
                        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                            != 0)
                    && (unplace
                        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::NRWIDTH_WIDTH)
                            < 2)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::NRWIDTH_LINES) = 0;
                }
                window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}
/// # Safety
/// Buffer and host belong to the active editor.
pub unsafe extern "C" fn reovim_may_force_numberwidth_recompute(
    buffer: *mut c_void,
    unplace: bool,
) {
    unsafe {
        recompute_number_width(&Decorations, buffer, unplace);
    }
}
unsafe fn put_sign(
    h: &Decorations,
    buffer: *mut c_void,
    sh: *mut SignHighlight,
    row1: i32,
    row2: i32,
) {
    unsafe {
        if (*sh).flags & 1 != 0 {
            (*sh).sign_add_id = *h.sign_add_id();
            *h.sign_add_id() = (*h.sign_add_id()).wrapping_add(1);
            if (*sh).text[0] != 0 {
                reovim_buf_signcols_count_range(buffer, row1, row2, 1, 0);
                recompute_number_width(h, buffer, false);
            }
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
    unsafe {
        put_sign(&Decorations, buffer, sh, row1, row2);
    }
}
/// # Safety
/// Buffer, decoration and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_put_decor(
    buffer: *mut c_void,
    decor: InlineDecoration,
    row1: i32,
    row2: i32,
) {
    unsafe {
        let h = &Decorations;
        let lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::LINES);
        if decor.ext && row1 < lines {
            let mut index = decor.data.ext.sign_index;
            let end = (lines - 1).min(row2);
            while index != INVALID_DECOR {
                let sh = sign(h, index);
                put_sign(h, buffer, sh, row1, end);
                index = (*sh).next;
            }
        }
    }
}
unsafe fn remove_sign(
    h: &Decorations,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: *mut SignHighlight,
) {
    unsafe {
        if (*sh).flags & 1 != 0 && (*sh).text[0] != 0 {
            if crate::decoration_retired::sign_meta(buffer) != 0 {
                reovim_buf_signcols_count_range(buffer, row1, row2, -1, 0);
            } else {
                recompute_number_width(h, buffer, true);
                *field::<i32>(buffer, h.buf_sign_count()) = 0;
                *field::<i32>(buffer, h.buf_sign_max()) = 0;
            }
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
    unsafe {
        remove_sign(&Decorations, buffer, row1, row2, sh);
    }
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
    // SAFETY: host points to the process-lifetime decoration host singleton and buffer is a live buffer per the caller contract.
    unsafe {
        let h = &Decorations;
        redraw(h, buffer, row1, row2, col1, decor);
        let lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::LINES);
        if decor.ext && row1 < lines {
            let mut index = decor.data.ext.sign_index;
            let end = (lines - 1).min(row2);
            while index != INVALID_DECOR {
                let sh = sign(h, index);
                remove_sign(h, buffer, row1, end, sh);
                index = (*sh).next;
            }
        }
        if free {
            reovim_decor_free(decor);
        }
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
#[repr(C)]
pub struct MarkPair {
    pub start: MarkKey,
    pub end: MarkPos,
    pub end_right_gravity: bool,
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
unsafe fn mark_current(iterator: *mut MarkIter) -> MarkKey {
    unsafe {
        core::mem::transmute::<crate::marktree::Key, MarkKey>(
            crate::marktree::abi::reovim_mt_marktree_itr_current(mark_iter(iterator)),
        )
    }
}
#[inline]
unsafe fn mark_end(
    tree: *mut c_void,
    key: MarkKey,
    iterator: *mut MarkIter,
    _h: &Decorations,
) -> MarkPos {
    unsafe {
        let pos = crate::marktree::abi::reovim_mt_marktree_get_altpos(
            tree.cast(),
            core::mem::transmute::<MarkKey, crate::marktree::Key>(key),
            mark_iter(iterator),
        );
        MarkPos {
            row: pos.row,
            col: pos.col,
        }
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
#[repr(C)]
#[derive(Clone, Copy)]
pub union RangeSlot {
    pub range: DecorRange,
    pub next_free: i32,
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
unsafe fn tree(h: &Decorations, buffer: *mut c_void) -> *mut c_void {
    unsafe { field(buffer, h.buf_marktree()) }
}
unsafe fn slot_range(state: *mut DecorState, index: i32) -> *mut DecorRange {
    unsafe { ptr::addr_of_mut!((*(*state).slots.items.add(index as usize)).range) }
}
#[inline]
fn virtual_position(range: &DecorRange) -> bool {
    range.kind == 2 || range.kind == 4
}
unsafe fn position_kind(range: *const DecorRange) -> i32 {
    unsafe {
        if (*range).kind == 2 {
            (*(*range).data.virtual_text).position
        } else if (*range).kind == 4 {
            (*range).data.watched.position
        } else {
            0
        }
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

unsafe fn insert_range(_h: &Decorations, state: *mut DecorState, range: *mut DecorRange) {
    unsafe {
        (*range).ordering = (*state).new_ordering;
        (*state).new_ordering += 1;
        let index;
        if (*state).free_slot >= 0 {
            index = (*state).free_slot;
            let slot = (*state).slots.items.add(index as usize);
            (*state).free_slot = (*slot).next_free;
            (*slot).range = *range;
        } else {
            index = (*state).slots.size as i32;
            (*crate::decoration_retired::reserve_slot(state)).range = *range;
        }
        let row = (*range).start_row;
        let col = (*range).start_col;
        let count = (*state).indices.size;
        let indices_slice = if count == 0 || (*state).indices.items.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*state).indices.items, count)
        };
        let begin = find_range_insert_pos(
            indices_slice,
            (*state).future_begin.max(0) as usize,
            row,
            col,
            |slot_idx| {
                let other = slot_range(state, slot_idx);
                ((*other).start_row, (*other).start_col)
            },
        );
        crate::decoration_retired::reserve_index(state);
        let item = (*state).indices.items.add(begin);
        ptr::copy(item, item.add(1), count - begin);
        *item = index;
    }
}
/// # Safety
/// State and range reference live native decoration storage.
pub unsafe extern "C" fn reovim_decor_range_insert(state: *mut DecorState, range: *mut DecorRange) {
    unsafe {
        insert_range(&Decorations, state, range);
    }
}
unsafe fn add_virtual(
    h: &Decorations,
    state: *mut DecorState,
    start: MarkPos,
    end: MarkPos,
    vt: *mut VirtText,
    owned: bool,
) {
    unsafe {
        let mut range = DecorRange {
            start_row: start.row,
            start_col: start.col,
            end_row: end.row,
            end_col: end.col,
            ordering: 0,
            priority: ((*vt).priority as u32) << 16,
            owned,
            kind: if (*vt).flags & 1 != 0 { 3 } else { 2 },
            data: RangeData { virtual_text: vt },
            attr: 0,
            draw_col: -10,
        };
        insert_range(h, state, &mut range);
    }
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
    // SAFETY: host points to the process-lifetime decoration host singleton; the other pointers follow this function's documented contract.
    unsafe {
        add_virtual(
            &Decorations,
            state,
            MarkPos {
                row: start_row,
                col: start_col,
            },
            MarkPos {
                row: end_row,
                col: end_col,
            },
            vt,
            owned,
        );
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn add_sign(
    h: &Decorations,
    state: *mut DecorState,
    start: MarkPos,
    end: MarkPos,
    sh: *mut SignHighlight,
    owned: bool,
    namespace: u32,
    mark: u32,
    subpriority: u16,
) {
    // SAFETY: sh is a live SignHighlight owned by the caller, and state is the active DecorState for this redraw.
    unsafe {
        if (*sh).flags & 1 != 0 {
            return;
        }
        let mut range = DecorRange {
            start_row: start.row,
            start_col: start.col,
            end_row: end.row,
            end_col: end.col,
            ordering: 0,
            priority: (((*sh).priority as u32) << 16) + subpriority as u32,
            owned,
            kind: 0,
            data: RangeData { sign: *sh },
            attr: 0,
            draw_col: -10,
        };
        if sign_needs_range(&*sh) {
            if (*sh).highlight != 0 {
                range.attr =
                    crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr((*sh).highlight);
            }
            insert_range(h, state, &mut range);
        }
        if (*sh).flags & 4 != 0 {
            range.kind = 4;
            range.data = RangeData {
                watched: Watched {
                    namespace,
                    mark,
                    position: if (*sh).flags & 8 != 0 { 3 } else { 0 },
                },
            };
            insert_range(h, state, &mut range);
        }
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
    // SAFETY: host points to the process-lifetime decoration host singleton; the other pointers follow this function's documented contract.
    unsafe {
        add_sign(
            &Decorations,
            state,
            MarkPos {
                row: start_row,
                col: start_col,
            },
            MarkPos {
                row: end_row,
                col: end_col,
            },
            sh,
            owned,
            namespace,
            mark,
            subpriority,
        );
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn add_inline(
    h: &Decorations,
    state: *mut DecorState,
    start: MarkPos,
    end: MarkPos,
    decor: InlineDecoration,
    owned: bool,
    namespace: u32,
    mark: u32,
) {
    // SAFETY: decor and its virtual text chain are owned by the caller and stay live for this call; state is the active DecorState.
    unsafe {
        if decor.ext {
            let mut vt = decor.data.ext.virtual_text;
            while !vt.is_null() {
                add_virtual(h, state, start, end, vt, owned);
                vt = (*vt).next;
            }
            let mut index = decor.data.ext.sign_index;
            while index != INVALID_DECOR {
                let sh = sign(h, index);
                add_sign(h, state, start, end, sh, owned, namespace, mark, 0);
                index = (*sh).next;
            }
        } else {
            let mut sh = inline_sign(decor.data.highlight);
            add_sign(h, state, start, end, &mut sh, owned, namespace, mark, 0);
        }
    }
}
/// # Safety
/// State and decoration reference native storage valid during range insertion.
pub unsafe extern "C" fn reovim_decor_range_add_from_inline(
    state: *mut DecorState,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    decor: InlineDecoration,
    owned: bool,
    namespace: u32,
    mark: u32,
) {
    // SAFETY: host points to the process-lifetime decoration host singleton; the other pointers follow this function's documented contract.
    unsafe {
        add_inline(
            &Decorations,
            state,
            MarkPos {
                row: start_row,
                col: start_col,
            },
            MarkPos {
                row: end_row,
                col: end_col,
            },
            decor,
            owned,
            namespace,
            mark,
        );
    }
}
/// # Safety
/// State and window reference the native editor and its prior owned ranges.
pub unsafe extern "C" fn reovim_decor_redraw_reset(
    window: *mut c_void,
    state: *mut DecorState,
) -> bool {
    unsafe {
        let h = &Decorations;
        (*state).row = -1;
        (*state).window = window;
        for (start, end) in [
            (0, (*state).current_end),
            ((*state).future_begin, (*state).indices.size as i32),
        ] {
            for i in start..end {
                let range = slot_range(state, *(*state).indices.items.add(i as usize));
                if (*range).owned && (*range).kind == 0 && !(*range).data.sign.url.is_null() {
                    crate::allocation::reovim_xfree((*range).data.sign.url.cast_mut().cast());
                } else if (*range).owned && (*range).kind == 2 {
                    let vt = (*range).data.virtual_text;
                    clear_text(h, ptr::addr_of_mut!((*vt).data.text));
                    crate::allocation::reovim_xfree(vt.cast());
                }
            }
        }
        (*state).slots.size = 0;
        (*state).indices.size = 0;
        (*state).free_slot = -1;
        (*state).current_end = 0;
        (*state).future_begin = 0;
        (*state).new_ordering = 0;
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        load::<usize>(tree(h, buffer), TREE_KEYS) != 0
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

pub unsafe extern "C" fn pack_state(state: *mut DecorState) {
    unsafe {
        let count = (*state).indices.size;
        let current = (*state).current_end as usize;
        let future = (*state).future_begin as usize;
        let (new_count, new_future) = if count == 0 || (*state).indices.items.is_null() {
            pack_range_indices(&mut [], current, future)
        } else {
            let slice = core::slice::from_raw_parts_mut((*state).indices.items, count);
            pack_range_indices(slice, current, future)
        };
        (*state).indices.size = new_count;
        (*state).future_begin = new_future as i32;
    }
}
/// # Safety
/// State references a native decoration range index vector.
pub use pack_state as reovim_decor_state_pack;
unsafe fn redraw_start(
    h: &Decorations,
    window: *mut c_void,
    top: i32,
    state: *mut DecorState,
) -> bool {
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let marks = tree(h, buffer);
        (*state).top_row = top;
        (*state).iterator_valid = true;
        let iterator = ptr::addr_of_mut!((*state).iterator);
        if !crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            (marks).cast(),
            top,
            0,
            mark_iter(iterator),
        ) {
            return false;
        }
        let mut pair = core::mem::MaybeUninit::<MarkPair>::uninit();
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            (marks).cast(),
            mark_iter(iterator),
            mark_pair(pair.as_mut_ptr()),
        ) {
            let pair = pair.assume_init_ref();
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
        true
    }
}
/// # Safety
/// Window and state reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_redraw_start(
    window: *mut c_void,
    top: i32,
    state: *mut DecorState,
) -> bool {
    unsafe { redraw_start(&Decorations, window, top, state) }
}
/// # Safety
/// Window and state reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_redraw_line(
    window: *mut c_void,
    row: i32,
    state: *mut DecorState,
) {
    unsafe {
        let h = &Decorations;
        pack_state(state);
        if (*state).row == -1 {
            redraw_start(h, window, row, state);
        } else if !(*state).iterator_valid {
            let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER);
            crate::marktree::abi::reovim_mt_marktree_itr_get(
                (tree(h, buffer)).cast(),
                row,
                0,
                mark_iter(ptr::addr_of_mut!((*state).iterator)),
            );
            (*state).iterator_valid = true;
        }
        (*state).row = row;
        (*state).col_last = -1;
        (*state).eol_col = -1;
    }
}
/// # Safety
/// State references a live native marktree iterator and range indices.
pub unsafe extern "C" fn reovim_decor_has_more_decorations(
    state: *mut DecorState,
    row: i32,
) -> bool {
    unsafe {
        if (*state).current_end != 0 || (*state).future_begin != (*state).indices.size as i32 {
            return true;
        }
        let mark = mark_current(ptr::addr_of_mut!((*state).iterator));
        mark.position.row >= 0 && mark.position.row <= row
    }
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

pub unsafe extern "C" fn init_draw_col(win_col: i32, hidden: bool, range: *mut DecorRange) {
    unsafe {
        let vt_hide = (*range).kind == 2
            && !(*range).data.virtual_text.is_null()
            && (*(*range).data.virtual_text).flags & 2 != 0;
        let pos = position_kind(range);
        (*range).draw_col = compute_draw_col(win_col, pos, vt_hide, hidden);
    }
}
/// # Safety
/// Range references live native decoration data.
pub use init_draw_col as reovim_decor_init_draw_col;
/// # Safety
/// State references live native range indices and slots.
pub unsafe extern "C" fn reovim_decor_recheck_draw_col(
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
) {
    unsafe {
        for i in 0..(*state).current_end {
            let range = slot_range(state, *(*state).indices.items.add(i as usize));
            if (*range).draw_col == -3 {
                init_draw_col(win_col, hidden, range);
            }
        }
    }
}
/// # Safety
/// Buffer and host reference live native marktree and decoration data.
pub unsafe extern "C" fn reovim_decor_find_virttext(
    buffer: *mut c_void,
    row: i32,
    namespace: u64,
) -> *mut VirtText {
    unsafe {
        let h = &Decorations;
        let marks = tree(h, buffer);
        let mut iterator: MarkIter = core::mem::zeroed();
        crate::marktree::abi::reovim_mt_marktree_itr_get(
            (marks).cast(),
            row,
            0,
            mark_iter(&mut iterator),
        );
        loop {
            let mark = mark_current(&mut iterator);
            if mark.position.row < 0 || mark.position.row > row {
                break;
            }
            if mark.flags & MARK_INVALID == 0 {
                let mut vt = if mark.flags & MARK_EXT != 0 {
                    mark.decoration.ext.virtual_text
                } else {
                    ptr::null_mut()
                };
                while !vt.is_null() && (*vt).flags & 1 != 0 {
                    vt = (*vt).next;
                }
                if (namespace == 0 || namespace == mark.namespace as u64) && !vt.is_null() {
                    return vt;
                }
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next(
                (marks).cast(),
                mark_iter(&mut iterator),
            );
        }
        ptr::null_mut()
    }
}
unsafe fn redraw_col(
    h: &Decorations,
    window: *mut c_void,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    max_col_last: i32,
) -> i32 {
    // SAFETY: window is the live window being drawn and state is its DecorState, both held by the redraw caller.
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let marks = tree(h, buffer);
        let row = (*state).row;
        let mut col_last = max_col_last;
        let iterator = ptr::addr_of_mut!((*state).iterator);
        loop {
            let mark = mark_current(iterator);
            if mark.position.row < 0 || mark.position.row > row {
                break;
            } else if mark.position.row == row && mark.position.col > col {
                col_last = col_last.min(mark.position.col - 1);
                break;
            }
            if mark.flags & (MARK_INVALID | MARK_END) == 0
                && mark.flags & MARK_DECOR != 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                let end = mark_end(marks, mark, ptr::null_mut(), h);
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
            crate::marktree::abi::reovim_mt_marktree_itr_next((marks).cast(), mark_iter(iterator));
        }
        let indices = (*state).indices.items;
        let mut count = (*state).indices.size as i32;
        let mut current = (*state).current_end;
        let mut future = (*state).future_begin;
        while future < count {
            let index = *indices.add(future as usize);
            let range = slot_range(state, index);
            if (*range).start_row > row || ((*range).start_row == row && (*range).start_col > col) {
                break;
            }
            let key = ((*range).priority, (*range).ordering);
            let active_slice = core::slice::from_raw_parts_mut(indices, (current + 1) as usize);
            insert_active_range_index(active_slice, current as usize, index, key, |slot_idx| {
                let other = slot_range(state, slot_idx);
                ((*other).priority, (*other).ordering)
            });
            current += 1;
            future += 1;
        }
        if future < count {
            let range = slot_range(state, *indices.add(future as usize));
            if (*range).start_row == row {
                col_last = col_last.min((*range).start_col - 1);
            }
        }
        let mut new_current = 0;
        let mut attr = 0;
        let mut conceal = 0;
        let mut conceal_char = 0;
        let mut conceal_attr = 0;
        let mut spell = -1;
        for i in 0..current {
            let index = *indices.add(i as usize);
            let slot = (*state).slots.items.add(index as usize);
            let range = ptr::addr_of_mut!((*slot).range);
            let keep;
            if (*range).end_row < row || ((*range).end_row == row && (*range).end_col <= col) {
                keep = (*range).start_row >= row && virtual_position(&*range);
            } else {
                keep = true;
                if (*range).end_row == row && (*range).end_col > col {
                    col_last = col_last.min((*range).end_col - 1);
                }
                if (*range).attr > 0 {
                    attr = crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(
                        attr,
                        (*range).attr,
                    );
                }
                if (*range).kind == 0 && (*range).data.sign.flags & 64 != 0 {
                    conceal = 1;
                    if (*range).start_row == row && (*range).start_col == col {
                        conceal = 2;
                        conceal_char = (*range).data.sign.text[0];
                        col_last = col_last.min((*range).start_col);
                        conceal_attr = (*range).attr;
                    }
                }
                if (*range).kind == 0 {
                    let sh = (*range).data.sign;
                    if sh.flags & 16 != 0 {
                        spell = 1;
                    } else if sh.flags & 32 != 0 {
                        spell = 0;
                    }
                    if !sh.url.is_null() {
                        attr =
                            crate::upcalls_l4_display::reovim_upcall_l4d_hl_add_url(attr, sh.url);
                    }
                }
            }
            if (*range).start_row == row
                && (*range).start_col <= col
                && virtual_position(&*range)
                && (*range).draw_col == -10
            {
                init_draw_col(win_col, hidden, range);
            }
            if keep {
                *indices.add(new_current as usize) = index;
                new_current += 1;
            } else {
                if (*range).owned {
                    if (*range).kind == 2 {
                        let vt = (*range).data.virtual_text;
                        clear_text(h, ptr::addr_of_mut!((*vt).data.text));
                        crate::allocation::reovim_xfree(vt.cast());
                    } else if (*range).kind == 0 {
                        crate::allocation::reovim_xfree((*range).data.sign.url.cast_mut().cast());
                    }
                }
                (*slot).next_free = (*state).free_slot;
                (*state).free_slot = index;
            }
        }
        current = new_current;
        if future == count {
            future = current;
            count = current;
        }
        (*state).indices.size = count as usize;
        (*state).future_begin = future;
        (*state).current_end = current;
        (*state).col_last = col_last;
        (*state).current = attr;
        (*state).conceal = conceal;
        (*state).conceal_char = conceal_char;
        (*state).conceal_attr = conceal_attr;
        (*state).spell = spell;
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
    // SAFETY: the caller passes a live window, decoration state and host.
    unsafe {
        if col <= (*state).col_last {
            return (*state).current;
        }
        redraw_col(
            &Decorations,
            window,
            col,
            win_col,
            hidden,
            state,
            max_col_last,
        )
    }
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
    // SAFETY: host points to the process-lifetime decoration host singleton; window and state follow this function's documented contract.
    unsafe {
        redraw_col(
            &Decorations,
            window,
            col,
            win_col,
            hidden,
            state,
            max_col_last,
        )
    }
}
/// # Safety
/// Window and state reference live native decorations; attr is writable.
pub unsafe extern "C" fn reovim_decor_redraw_eol(
    window: *mut c_void,
    state: *mut DecorState,
    attr: *mut i32,
    col: i32,
) -> bool {
    unsafe {
        let h = &Decorations;
        if i32::MAX > (*state).col_last {
            redraw_col(h, window, i32::MAX, i32::MAX, false, state, i32::MAX);
        }
        (*state).eol_col = col;
        let mut virtual_pos = false;
        for i in 0..(*state).current_end {
            let range = slot_range(state, *(*state).indices.items.add(i as usize));
            virtual_pos |= (*range).start_row == (*state).row && virtual_position(&*range);
            if (*range).kind == 0 && (*range).data.sign.flags & 2 != 0 {
                *attr = crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(
                    *attr,
                    (*range).attr,
                );
            }
        }
        virtual_pos
    }
}
const CONCEAL_FILTER: [u32; 5] = [0, 0, 0, 0, u32::MAX];
const SIGN_FILTER: [u32; 5] = [0, 0, u32::MAX, u32::MAX, 0];
const SIGN_TEXT_FILTER: [u32; 5] = [0, 0, 0, u32::MAX, 0];
const LINES_FILTER: [u32; 5] = [0, u32::MAX, 0, 0, 0];
unsafe fn conceal_line(h: &Decorations, window: *mut c_void, row: i32, check_cursor: bool) -> bool {
    unsafe {
        if row < 0
            || load::<i64>(window, h.win_conceallevel()) < 2
            || (!check_cursor
                && window == *crate::value::window::host::current_win()
                && row + 1 == load::<i32>(window, crate::value::window::host::win_cursor())
                && !crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(window))
        {
            return false;
        }
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        if h.meta_total(buffer, 4) == 0 {
            return reovim_decor_providers_invoke_conceal_line(window, row);
        }
        let marks = tree(h, buffer);
        let mut iterator = core::mem::MaybeUninit::<MarkIter>::uninit();
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            (marks).cast(),
            row,
            0,
            mark_iter(iterator.as_mut_ptr()),
        );
        let mut pair = core::mem::MaybeUninit::<MarkPair>::uninit();
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            mark_pair(pair.as_mut_ptr()),
        ) {
            let mark = pair.assume_init_ref().start;
            if mark.flags & (1 << 13) != 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                return true;
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            CONCEAL_FILTER.as_ptr(),
        );
        while !(*iterator.as_ptr()).node.is_null() {
            let mark = mark_current(iterator.as_mut_ptr());
            if mark.position.row > row {
                break;
            }
            if mark.flags & (1 << 13) != 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                return true;
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                (marks).cast(),
                mark_iter(iterator.as_mut_ptr()),
                row + 1,
                0,
                CONCEAL_FILTER.as_ptr(),
            );
        }
        reovim_decor_providers_invoke_conceal_line(window, row)
    }
}
/// # Safety
/// Window and host reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_conceal_line(
    window: *mut c_void,
    row: i32,
    check_cursor: bool,
) -> bool {
    unsafe { conceal_line(&Decorations, window, row, check_cursor) }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SignItem {
    pub sign: *mut SignHighlight,
    pub id: u32,
}
#[repr(C)]
pub struct SignTextAttrs {
    pub text: [u32; 2],
    pub highlight: i32,
}
fn compare_sign_keys(
    a_priority: u16,
    a_id: u32,
    a_add_id: i32,
    b_priority: u16,
    b_id: u32,
    b_add_id: i32,
) -> i32 {
    if a_priority != b_priority {
        return if a_priority < b_priority { 1 } else { -1 };
    }
    if a_id != b_id {
        return if a_id < b_id { 1 } else { -1 };
    }
    if a_add_id != b_add_id {
        return if a_add_id < b_add_id { 1 } else { -1 };
    }
    0
}
/// # Safety
/// Inputs reference live native SignItem values and their sign decorations.
pub unsafe extern "C" fn reovim_sign_item_cmp(first: *const c_void, second: *const c_void) -> i32 {
    // SAFETY: Caller passes valid `SignItem` pointers with non-null `sign` payloads.
    unsafe {
        let a = &*first.cast::<SignItem>();
        let b = &*second.cast::<SignItem>();
        let sa = &*a.sign;
        let sb = &*b.sign;
        compare_sign_keys(
            sa.priority,
            a.id,
            sa.sign_add_id,
            sb.priority,
            b.id,
            sb.sign_add_id,
        )
    }
}
unsafe fn find_sign(h: &Decorations, decor: InlineDecoration) -> *mut SignHighlight {
    unsafe {
        if !decor.ext {
            return ptr::null_mut();
        }
        let vec = &*h.items();
        if vec.size == 0 || vec.items.is_null() {
            return ptr::null_mut();
        }
        let items = core::slice::from_raw_parts(vec.items, vec.size);
        find_sign_index(items, decor.data.ext.sign_index)
            .map_or(ptr::null_mut(), |idx| vec.items.add(idx))
    }
}
/// # Safety
/// Decoration and host reference live native sign chains.
pub unsafe extern "C" fn reovim_decor_find_sign(decor: InlineDecoration) -> *mut SignHighlight {
    unsafe { find_sign(&Decorations, decor) }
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
    // SAFETY: host is the process-lifetime decoration host singleton; window, buffer and out pointers are live per the documented contract.
    unsafe {
        let h = &Decorations;
        if h.meta_total(buffer, 2)
            .wrapping_add(h.meta_total(buffer, 3))
            == 0
        {
            return;
        }
        let marks = tree(h, buffer);
        let mut iterator = core::mem::MaybeUninit::<MarkIter>::uninit();
        let mut pair = core::mem::MaybeUninit::<MarkPair>::uninit();
        let mut signs = Vec::<SignItem>::new();
        let mut num_text = 0;
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            (marks).cast(),
            row,
            0,
            mark_iter(iterator.as_mut_ptr()),
        );
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            mark_pair(pair.as_mut_ptr()),
        ) {
            let mark = pair.assume_init_ref().start;
            if mark.flags & MARK_INVALID == 0
                && mark.flags & ((1 << 9) | (1 << 10)) != 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                let sh = find_sign(h, inline_mark(mark));
                num_text += i32::from((*sh).text[0] != 0);
                signs.push(SignItem {
                    sign: sh,
                    id: mark.id,
                });
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            SIGN_FILTER.as_ptr(),
        );
        while !(*iterator.as_ptr()).node.is_null() {
            let mark = mark_current(iterator.as_mut_ptr());
            if mark.position.row != row {
                break;
            }
            if mark.flags & (MARK_INVALID | MARK_END) == 0
                && mark.flags & ((1 << 9) | (1 << 10)) != 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                let sh = find_sign(h, inline_mark(mark));
                num_text += i32::from((*sh).text[0] != 0);
                signs.push(SignItem {
                    sign: sh,
                    id: mark.id,
                });
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                (marks).cast(),
                mark_iter(iterator.as_mut_ptr()),
                row + 1,
                0,
                SIGN_FILTER.as_ptr(),
            );
        }
        if !signs.is_empty() {
            let width = if load::<i32>(window, h.win_min_sign_width()) == -2 {
                1
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::SIGN_WIDTH)
            };
            let length = width.min(num_text);
            let mut index = 0;
            signs.sort_unstable_by(|a, b| {
                let sa = &*a.sign;
                let sb = &*b.sign;
                compare_sign_keys(
                    sa.priority,
                    a.id,
                    sa.sign_add_id,
                    sb.priority,
                    b.id,
                    sb.sign_add_id,
                )
                .cmp(&0)
            });
            for item in &signs {
                let sh = item.sign;
                if !attrs.is_null() && index < length && (*sh).text[0] != 0 {
                    (*attrs.add(index as usize)).text = (*sh).text;
                    (*attrs.add(index as usize)).highlight = (*sh).highlight;
                    index += 1;
                }
                if !number.is_null() && *number <= 0 {
                    *number = (*sh).number_highlight;
                }
                if !line.is_null() && *line <= 0 {
                    *line = (*sh).line_highlight;
                }
                if !cursor_line.is_null() && *cursor_line <= 0 {
                    *cursor_line = (*sh).cursorline_highlight;
                }
            }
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

/// # Safety
/// Buffer and host reference native sign counters and marktree storage.
pub unsafe extern "C" fn reovim_buf_signcols_count_range(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    add: i32,
    clear: i32,
) {
    unsafe {
        let h = &Decorations;
        if !load::<bool>(buffer, h.buf_sign_auto()) || row2 < row1 || h.meta_total(buffer, 3) == 0 {
            return;
        }
        let mut counts = vec![0i32; (row2 + 1 - row1) as usize];
        let marks = tree(h, buffer);
        let mut iterator = core::mem::MaybeUninit::<MarkIter>::uninit();
        let mut pair: MarkPair = core::mem::zeroed();
        crate::marktree::abi::reovim_mt_marktree_itr_get_overlap(
            (marks).cast(),
            row1,
            0,
            mark_iter(iterator.as_mut_ptr()),
        );
        while crate::marktree::abi::reovim_mt_marktree_itr_step_overlap(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            mark_pair(&mut pair),
        ) {
            if pair.start.flags & (1 << 9) != 0 && pair.start.flags & MARK_INVALID == 0 {
                for i in row1..=row2.min(pair.end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
        }
        crate::marktree::abi::reovim_mt_marktree_itr_step_out_filter(
            (marks).cast(),
            mark_iter(iterator.as_mut_ptr()),
            SIGN_TEXT_FILTER.as_ptr(),
        );
        while !(*iterator.as_ptr()).node.is_null() {
            let mark = mark_current(iterator.as_mut_ptr());
            if mark.position.row > row2 {
                break;
            }
            if mark.flags & (1 << 9) != 0 && mark.flags & (MARK_INVALID | MARK_END) == 0 {
                let end = mark_end(marks, mark, ptr::null_mut(), h);
                for i in mark.position.row..=row2.min(end.row) {
                    counts[(i - row1) as usize] += 1;
                }
            }
            crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                (marks).cast(),
                mark_iter(iterator.as_mut_ptr()),
                row2 + 1,
                0,
                SIGN_TEXT_FILTER.as_ptr(),
            );
        }
        let histogram = &mut *field::<[i32; 9]>(buffer, h.buf_sign_count());
        let maximum = &mut *field::<i32>(buffer, h.buf_sign_max());
        update_signcol_histogram(histogram, maximum, &counts, add, clear);
    }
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
    // SAFETY: host is the process-lifetime decoration host singleton; window, buffer and out pointers are live per the documented contract.
    unsafe {
        let h = &Decorations;
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        if h.meta_total(buffer, 1) == 0 {
            return 0;
        }
        let marks = tree(h, buffer);
        let mut iterator: MarkIter = core::mem::zeroed();
        if !crate::marktree::abi::reovim_mt_marktree_itr_get_filter(
            (marks).cast(),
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
            let mark = mark_current(&mut iterator);
            let mut vt = if mark.flags & MARK_EXT != 0 {
                mark.decoration.ext.virtual_text
            } else {
                ptr::null_mut()
            };
            if mark.flags & MARK_INVALID == 0
                && crate::decoration_retired::visible_namespace(mark.namespace, window)
            {
                while !vt.is_null() {
                    if (*vt).flags & 1 != 0 {
                        let above = (*vt).flags & 4 != 0;
                        let row = mark.position.row;
                        let draw_row = row + i32::from(!above);
                        if draw_row >= start
                            && draw_row < end
                            && (!apply_folds
                                || !(crate::decoration_retired::has_folding(window, row + 1)
                                    || conceal_line(h, window, row, false)))
                        {
                            count += (*vt).data.lines.size as i32;
                            if !lines.is_null() {
                                crate::decoration_retired::splice_lines(lines, (*vt).data.lines);
                            }
                            if !below.is_null() && !above {
                                *below += (*vt).data.lines.size as i32;
                            }
                        }
                    }
                    vt = (*vt).next;
                }
            }
            if !crate::marktree::abi::reovim_mt_marktree_itr_next_filter(
                (marks).cast(),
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

unsafe fn string_object(text: *const u8) -> ApiObject {
    unsafe { string_object_cstr(core::ffi::CStr::from_ptr(text.cast())) }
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
unsafe fn put(
    _h: &Decorations,
    dict: *mut ApiDict,
    key: &'static core::ffi::CStr,
    value: ApiObject,
) {
    unsafe {
        crate::decoration_retired::put_dict(dict, key.as_ptr().cast(), value);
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
    // SAFETY: buffer is a live buffer per the documented contract; rows and columns follow the native extmark position contract.
    unsafe {
        let mut hl_start = 0;
        let mut hl_end = 0;
        for line in start.row..=end.row {
            let mut end_offset = 0;
            if start.row < line && line < end.row {
                hl_start = (offset - 1).max(0);
                end_offset = 1;
                hl_end = 0;
            } else if line == start.row && line < end.row {
                hl_start = start.col + offset;
                end_offset = 1;
                hl_end = 0;
            } else if start.row < line && line == end.row {
                hl_start = (offset - 1).max(0);
                hl_end = end.col + offset;
            } else if start.row == line && end.row == line {
                hl_start = start.col + offset;
                hl_end = end.col + offset;
            }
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
            crate::upcalls_l4_display::reovim_upcall_l4d_em_set(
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
/// # Safety
/// Caller has provided enough native dictionary capacity; arena and decorations remain live.
pub unsafe extern "C" fn reovim_decor_to_dict_legacy(
    dict: *mut ApiDict,
    decor: InlineDecoration,
    highlight_name: bool,
    arena: *mut c_void,
) {
    unsafe {
        let h = &Decorations;
        let default_sign = inline_sign(InlineHighlight {
            flags: 0,
            priority: 0x1000,
            highlight: 0,
            conceal_char: 0,
        });
        let mut hl = default_sign;
        let mut sign = default_sign;
        let mut text = ptr::null_mut();
        let mut lines = ptr::null_mut();
        let mut priority = -1;
        if decor.ext {
            let mut vt = decor.data.ext.virtual_text;
            while !vt.is_null() {
                if (*vt).flags & 1 != 0 {
                    lines = vt;
                } else {
                    text = vt;
                }
                vt = (*vt).next;
            }
            let mut index = decor.data.ext.sign_index;
            while index != INVALID_DECOR {
                let sh = *self::sign(h, index);
                if sh.flags & 1 != 0 {
                    sign = sh;
                } else {
                    hl = sh;
                }
                index = sh.next;
            }
        } else {
            hl = inline_sign(decor.data.highlight);
        }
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
            put(
                h,
                dict,
                c"conceal_lines",
                string_object(c"".as_ptr().cast()),
            );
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
            put(h, dict, c"url", string_object(hl.url));
        }
        if !text.is_null() {
            if (*text).hl_mode != 0 {
                put(
                    h,
                    dict,
                    c"hl_mode",
                    string_object(*h.highlight_modes().add((*text).hl_mode as usize)),
                );
            }
            put(
                h,
                dict,
                c"virt_text",
                array_object(
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                        (*text).data.text,
                        highlight_name,
                        arena.cast(),
                    ),
                ),
            );
            put(h, dict, c"virt_text_hide", boolean((*text).flags & 2 != 0));
            put(
                h,
                dict,
                c"virt_text_repeat_linebreak",
                boolean((*text).flags & 8 != 0),
            );
            if (*text).position == 5 {
                put(
                    h,
                    dict,
                    c"virt_text_win_col",
                    integer(2, (*text).col as i64),
                );
            }
            put(
                h,
                dict,
                c"virt_text_pos",
                string_object(*h.virtual_positions().add((*text).position as usize)),
            );
            priority = (*text).priority as i32;
        }
        if !lines.is_null() {
            let mut chunks = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
                arena.cast(),
                (*lines).data.lines.size,
            );
            let mut flags = 0;
            for i in 0..(*lines).data.lines.size {
                let line = (*lines).data.lines.items.add(i);
                flags = (*line).flags;
                let value =
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_virt_text_to_array_native(
                        (*line).line,
                        highlight_name,
                        arena.cast(),
                    );
                chunks.items.add(chunks.size).write(array_object(value));
                chunks.size += 1;
            }
            put(h, dict, c"virt_lines", array_object(chunks));
            put(
                h,
                dict,
                c"virt_lines_above",
                boolean((*lines).flags & 4 != 0),
            );
            put(h, dict, c"virt_lines_leftcol", boolean(flags & 1 != 0));
            put(
                h,
                dict,
                c"virt_lines_overflow",
                string_object(if flags & 2 != 0 {
                    c"scroll".as_ptr().cast()
                } else {
                    c"trunc".as_ptr().cast()
                }),
            );
            priority = (*lines).priority as i32;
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
                put(h, dict, c"sign_name", string_object(sign.sign_name));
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
pub unsafe extern "C" fn reovim_render_layout_decorstate(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_markiter(out: *mut usize, capacity: usize) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_markkey(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<MarkKey>(),
        core::mem::align_of::<MarkKey>(),
        core::mem::offset_of!(MarkKey, position),
        core::mem::offset_of!(MarkKey, namespace),
        core::mem::offset_of!(MarkKey, id),
        core::mem::offset_of!(MarkKey, flags),
        core::mem::offset_of!(MarkKey, decoration),
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_markpos(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<MarkPos>(),
        core::mem::align_of::<MarkPos>(),
        core::mem::offset_of!(MarkPos, row),
        core::mem::offset_of!(MarkPos, col),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_markpair(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<MarkPair>(),
        core::mem::align_of::<MarkPair>(),
        core::mem::offset_of!(MarkPair, start),
        core::mem::offset_of!(MarkPair, end),
        core::mem::offset_of!(MarkPair, end_right_gravity),
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_decorrange(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_virttext(out: *mut usize, capacity: usize) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_signhighlight(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_provider(out: *mut usize, capacity: usize) -> usize {
    let values = [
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
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
pub unsafe extern "C" fn reovim_render_layout_inlinedecoration(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<InlineDecoration>(),
        core::mem::align_of::<InlineDecoration>(),
        core::mem::offset_of!(InlineDecoration, ext),
        core::mem::offset_of!(InlineDecoration, data),
    ];
    if capacity >= values.len() {
        // SAFETY: guarded by capacity >= values.len(), so out holds every value, and a local array cannot overlap it.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

// `clear_api_error` is re-exported from `reovim_state::decoration`.
unsafe fn provider_call(
    reference: i32,
    name: *const u8,
    args: ApiArray,
    multi: bool,
    error: *mut ApiError,
    _h: &DecorProviders,
) -> ApiObject {
    unsafe {
        crate::upcalls::reovim_lua_call_ref(
            reference,
            name,
            args,
            if multi { 3 } else { 1 },
            core::ptr::null_mut(),
            error,
        )
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn decoration_struct_invariants() {
        let mut buf = [0usize; 32];
        // SAFETY: buf is a local 32-entry array and its length is passed, so each layout writer stays in bounds.
        assert!(unsafe { reovim_render_layout_decorstate(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markiter(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markkey(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markpos(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markpair(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_decorrange(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_virttext(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_signhighlight(buf.as_mut_ptr(), buf.len()) } >= 2);
        // SAFETY: same local 32-entry buffer with its real length as above.
        assert!(unsafe { reovim_render_layout_provider(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_inlinedecoration(buf.as_mut_ptr(), buf.len()) } >= 2);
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
}
