//! Decoration callbacks retain native allocation and reacquire providers after Lua calls.
use core::ffi::c_void;
use core::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiArray {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiObject,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union ApiData {
    pub floating: f64,
    pub lua_ref: i32,
    pub boolean: bool,
    pub integer: i64,
    pub array: ApiArray,
    pub string: ApiString,
    pub dict: ApiDict,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiObject {
    pub kind: i32,
    pub data: ApiData,
}
#[repr(C)]
pub struct ApiError {
    pub kind: i32,
    pub message: *mut u8,
}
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
#[repr(C)]
pub struct ProviderVec {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Provider,
}
/// `LUA_NOREF`.
const LUA_NOREF: i32 = -2;
// `win_T`, `buf_T`, and `MarkTree` field offsets.
const WIN_HANDLE: usize = 0;
const WIN_BUFFER: usize = 8;
const WIN_TOPLINE: usize = 364;
const WIN_BOTLINE: usize = 608;
const WIN_SIGN_WIDTH: usize = 672;
const WIN_NRWIDTH_LINE_COUNT: usize = 10912;
const WIN_NRWIDTH_WIDTH: usize = 10920;
pub(crate) const BUF_HANDLE: usize = 0;
const BUF_LINES: usize = 8;
const BUF_MARKTREE: usize = 12504;
const TREE_KEYS: usize = 32;

/// `LUA_NOREF`
pub(crate) const NO_REF: i32 = -2;
#[repr(C)]
pub struct ProviderHost(pub u8);

impl ProviderHost {
    #[inline(always)]
    pub(crate) fn providers(&self) -> *mut ProviderVec {
        &raw mut crate::decoration_provider::DECOR_PROVIDERS
    }
    #[inline(always)]
    pub(crate) fn textlock(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::textlock).cast()
    }
    #[inline(always)]
    pub(crate) fn display_tick(&self) -> *const u64 {
        (&raw const crate::startup::globals_retired::display_tick).cast()
    }
    #[inline(always)]
    pub(crate) fn running(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, running_provider))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn current_end(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, current_end))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn future_begin(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, future_begin))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn ranges_size(&self) -> *const usize {
        (&raw const crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, indices.size))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn active_namespace(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ns_hl_active).cast()
    }
    #[inline(always)]
    pub(crate) fn decorations(&self) -> *const DecorationHost {
        (&raw const crate::decoration_retired::reovim_decoration_host).cast()
    }
    #[inline(always)]
    pub(crate) fn highlight(&self) -> *const crate::highlight::core::Host {
        (&raw const crate::highlight::core::retired::reovim_highlight_core_host).cast()
    }
}
const ACTIVE: i32 = 1;
const WIN_DISABLED: i32 = 2;
const REDRAW_DISABLED: i32 = 3;
const DISABLED: i32 = 4;
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn provider(h: &ProviderHost, index: usize) -> *mut Provider {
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
    h: &ProviderHost,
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
    h: &ProviderHost,
    index: usize,
    name: *const u8,
    reference: i32,
    args: ApiArray,
    default_true: bool,
    result: *mut ApiArray,
) -> bool {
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
            (*p).error_count = 0;
            if !result.is_null() {
                debug_assert_eq!(ret.kind, 5);
                *result = ret.data.array;
                return true;
            } else if crate::api::incoming::reovim_api_indirect_reovim_provider_bool(
                ret,
                default_true,
                &mut error,
            ) {
                return true;
            }
        }
        if error.kind != -1 && (*p).error_count < 3 {
            crate::decoration_diagnostic::report((*p).namespace, name, error.message);
            (*p).error_count += 1;
            if (*p).error_count >= 3 {
                (*p).state = DISABLED;
            }
        }
        clear_api_error(
            &mut error,
            (*(*(*h.decorations()).screen()).messages()).allocation(),
        );
        crate::api::incoming::reovim_api_direct_api_free_object(ret);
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
    host: *const ProviderHost,
) -> bool {
    unsafe {
        invoke(
            &*host,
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
    host: *const ProviderHost,
) {
    unsafe {
        let h = &*host;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).spell != LUA_NOREF {
                let buffer = load::<*mut c_void>(window, WIN_BUFFER);
                call(
                    h,
                    i,
                    c"spell",
                    (*p).spell,
                    [
                        integer(2, load::<i32>(window, WIN_HANDLE) as i64),
                        integer(2, load::<i32>(buffer, BUF_HANDLE) as i64),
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
unsafe fn key_count(_h: &ProviderHost, window: *mut c_void) -> usize {
    unsafe {
        let buffer = load::<*mut c_void>(window, WIN_BUFFER);
        load(field::<c_void>(buffer, BUF_MARKTREE), TREE_KEYS)
    }
}
/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_conceal_line(
    window: *mut c_void,
    row: i32,
    host: *const ProviderHost,
) -> bool {
    unsafe {
        let h = &*host;
        let keys = key_count(h, window);
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state != DISABLED && (*p).conceal != LUA_NOREF {
                let buffer = load::<*mut c_void>(window, WIN_BUFFER);
                call(
                    h,
                    i,
                    c"conceal_line",
                    (*p).conceal,
                    [
                        integer(2, load::<i32>(window, WIN_HANDLE) as i64),
                        integer(2, load::<i32>(buffer, BUF_HANDLE) as i64),
                        integer(2, row as i64),
                    ],
                    ptr::null_mut(),
                );
            }
            i += 1;
        }
        key_count(h, window) > keys
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_start(host: *const ProviderHost) {
    unsafe {
        let h = &*host;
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
pub unsafe extern "C" fn reovim_decor_providers_invoke_win(
    window: *mut c_void,
    host: *const ProviderHost,
) {
    unsafe {
        let h = &*host;
        debug_assert!(*h.current_end() == 0 && *h.future_begin() == *h.ranges_size() as i32);
        if (*h.providers()).size > 0 || crate::decoration_provider::has_native_on_win() {
            h.validate_botline(window);
        }
        let buffer = load::<*mut c_void>(window, WIN_BUFFER);
        let bottom = load::<i32>(window, WIN_BOTLINE).min(load::<i32>(buffer, BUF_LINES));
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == WIN_DISABLED {
                (*p).state = ACTIVE;
            }
            (*p).skip_row = 0;
            (*p).skip_col = 0;
            if (*p).state == ACTIVE && (*p).window != LUA_NOREF {
                let buffer = load::<*mut c_void>(window, WIN_BUFFER);
                if !call(
                    h,
                    i,
                    c"win",
                    (*p).window,
                    [
                        integer(9, load::<i32>(window, WIN_HANDLE) as i64),
                        integer(8, load::<i32>(buffer, BUF_HANDLE) as i64),
                        integer(2, (load::<i32>(window, WIN_TOPLINE) - 1) as i64),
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
            let buffer = load::<*mut c_void>(window, WIN_BUFFER);
            let win_handle = load::<i32>(window, WIN_HANDLE);
            let buf_handle = load::<i32>(buffer, BUF_HANDLE);
            let top = load::<i32>(window, WIN_TOPLINE) - 1;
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
pub(crate) unsafe fn has_active_line_or_range_provider() -> bool {
    if crate::decoration_provider::has_native_on_range() {
        return true;
    }
    // SAFETY: `DECOR_PROVIDERS` is main-thread-only static storage whose first `size` entries
    // are initialized `Provider` structs.
    unsafe {
        let v = &raw const crate::decoration_provider::DECOR_PROVIDERS;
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

/// # Safety
/// Window and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_line(
    window: *mut c_void,
    row: i32,
    host: *const ProviderHost,
) {
    unsafe {
        let trace_t0 = crate::key_trace::enter_stage();
        let h = &*host;
        *h.running() = true;
        let mut i = 0;
        while i < (*h.providers()).size {
            let p = provider(h, i);
            if (*p).state == ACTIVE && (*p).line != LUA_NOREF {
                let buffer = load::<*mut c_void>(window, WIN_BUFFER);
                if !call(
                    h,
                    i,
                    c"line",
                    (*p).line,
                    [
                        integer(9, load::<i32>(window, WIN_HANDLE) as i64),
                        integer(8, load::<i32>(buffer, BUF_HANDLE) as i64),
                        integer(2, row as i64),
                    ],
                    ptr::null_mut(),
                ) {
                    (*provider(h, i)).state = WIN_DISABLED;
                }
                crate::highlight::core::abi::reovim_hlcore_hl_check_ns(h.highlight());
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
    host: *const ProviderHost,
) {
    unsafe {
        let h = &*host;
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
                let buffer = load::<*mut c_void>(window, WIN_BUFFER);
                let mut result = empty_array();
                let status = call(
                    h,
                    i,
                    c"range",
                    (*p).range,
                    [
                        integer(9, load::<i32>(window, WIN_HANDLE) as i64),
                        integer(8, load::<i32>(buffer, BUF_HANDLE) as i64),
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
                crate::api::incoming::reovim_api_direct_api_free_array(result);
                crate::highlight::core::abi::reovim_hlcore_hl_check_ns(h.highlight());
            }
            i += 1;
        }
        if crate::decoration_provider::has_native_on_range() {
            let buffer = load::<*mut c_void>(window, WIN_BUFFER);
            let win_handle = load::<i32>(window, WIN_HANDLE);
            let buf_handle = load::<i32>(buffer, BUF_HANDLE);
            *h.textlock() += 1;
            crate::decoration_provider::invoke_native_on_range(
                win_handle, buf_handle, start_row, start_col, end_row, end_col,
            );
            *h.textlock() -= 1;
            crate::highlight::core::abi::reovim_hlcore_hl_check_ns(h.highlight());
        }
        *h.running() = false;
    }
}
/// # Safety
/// Buffer and host point to live native editor storage.
pub unsafe extern "C" fn reovim_decor_providers_invoke_buf(
    buffer: *mut c_void,
    host: *const ProviderHost,
) {
    unsafe {
        let h = &*host;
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
                        integer(8, load::<i32>(buffer, BUF_HANDLE) as i64),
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
pub unsafe extern "C" fn reovim_decor_providers_invoke_end(host: *const ProviderHost) {
    unsafe {
        let h = &*host;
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
        reovim_decor_check_to_be_deleted(h.decorations());
    }
}
/// # Safety
/// Host points to live native editor storage.
pub unsafe extern "C" fn reovim_decor_provider_invalidate_hl(host: *const ProviderHost) {
    unsafe {
        let h = &*host;
        for i in 0..(*h.providers()).size {
            (*provider(h, i)).hl_cached = false;
        }
        if *h.active_namespace() != 0 {
            *h.active_namespace() = -1;
            crate::highlight::core::abi::reovim_hlcore_hl_check_ns(h.highlight());
        }
    }
}
/// # Safety
/// Host points to live native editor storage; namespace is positive.
pub unsafe extern "C" fn reovim_get_decor_provider(
    namespace: i32,
    force: bool,
    host: *const ProviderHost,
) -> *mut Provider {
    unsafe {
        let h = &*host;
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
pub unsafe extern "C" fn reovim_decor_provider_clear(p: *mut Provider, host: *const ProviderHost) {
    unsafe {
        if p.is_null() {
            return;
        }
        let h = &*host;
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
                crate::lua::converter::executor::reovim_lua_free_ref(
                    *reference,
                    (*(*(*(*h.decorations()).screen()).messages()).ui()).lua_runtime(),
                );
                *reference = LUA_NOREF;
            }
        }
        (*p).state = DISABLED;
    }
}
/// # Safety
/// Host points to the native editor during teardown.
pub unsafe extern "C" fn reovim_decor_free_all_mem(host: *const ProviderHost) {
    unsafe {
        let h = &*host;
        for i in 0..(*h.providers()).size {
            reovim_decor_provider_clear(provider(h, i), host);
        }
        crate::allocation::reovim_xfree(
            (*h.providers()).items.cast(),
            (*(*(*h.decorations()).screen()).messages()).allocation(),
        );
        (*h.providers()).items = ptr::null_mut();
        (*h.providers()).size = 0;
        (*h.providers()).capacity = 0;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeVec<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtChunk {
    pub text: *mut u8,
    pub highlight: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtLine {
    pub line: NativeVec<VirtChunk>,
    pub flags: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union VirtData {
    pub text: NativeVec<VirtChunk>,
    pub lines: NativeVec<VirtLine>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtText {
    pub flags: u8,
    pub hl_mode: u8,
    pub priority: u16,
    pub width: i32,
    pub col: i32,
    pub position: i32,
    pub data: VirtData,
    pub next: *mut VirtText,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SignHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    pub text: [u32; 2],
    pub sign_name: *mut u8,
    pub sign_add_id: i32,
    pub number_highlight: i32,
    pub line_highlight: i32,
    pub cursorline_highlight: i32,
    pub next: u32,
    pub url: *const u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct InlineHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    pub conceal_char: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ExtDecoration {
    pub sign_index: u32,
    pub virtual_text: *mut VirtText,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union InlineData {
    pub highlight: InlineHighlight,
    pub ext: ExtDecoration,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct InlineDecoration {
    pub ext: bool,
    pub data: InlineData,
}
#[repr(C)]
pub struct DecorationHost(pub u8);

impl DecorationHost {
    #[inline(always)]
    pub(crate) fn items(&self) -> *mut NativeVec<SignHighlight> {
        (&raw mut crate::startup::globals_retired::decor_items).cast()
    }
    #[inline(always)]
    pub(crate) fn freelist(&self) -> *mut u32 {
        &raw mut crate::decoration_retired::decor_freelist
    }
    #[inline(always)]
    pub(crate) fn pending_virtual(&self) -> *mut *mut VirtText {
        &raw mut crate::decoration_retired::to_free_virt
    }
    #[inline(always)]
    pub(crate) fn pending_sign(&self) -> *mut u32 {
        &raw mut crate::decoration_retired::to_free_sh
    }
    #[inline(always)]
    pub(crate) fn running(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, running_provider))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn state_window(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::decor_state)
            .wrapping_byte_add(core::mem::offset_of!(DecorState, window))
            .cast()
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn sign_add_id(&self) -> *mut i32 {
        &raw mut crate::decoration_retired::SIGN_ADD_ID
    }
    #[inline(always)]
    pub(crate) fn win_min_sign_width(&self) -> usize {
        676
    }
    #[inline(always)]
    pub(crate) fn buf_sign_count(&self) -> usize {
        12440
    }
    #[inline(always)]
    pub(crate) fn buf_sign_max(&self) -> usize {
        12432
    }
    #[inline(always)]
    pub(crate) fn views(&self) -> *const crate::storage::change::views::ViewHost {
        &raw const crate::storage::change::retired::reovim_storage_view_host
    }
    #[inline(always)]
    pub(crate) fn buf_marktree(&self) -> usize {
        12504
    }
    #[inline(always)]
    pub(crate) fn win_conceallevel(&self) -> usize {
        1128
    }
    #[inline(always)]
    pub(crate) fn buf_sign_auto(&self) -> usize {
        12476
    }
    #[inline(always)]
    pub(crate) unsafe fn meta_total(&self, buffer: *mut c_void, index: i32) -> u32 {
        unsafe { crate::decoration_retired::meta_total(buffer, index) }
    }
    #[inline(always)]
    pub(crate) fn provider_host(&self) -> *const ProviderHost {
        (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST.0).cast()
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
    pub(crate) fn groups(&self) -> *const crate::highlight_group::GroupHost {
        (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast()
    }
    #[inline(always)]
    pub(crate) fn grids(&self) -> *const crate::grid::controller::Host {
        (&raw const crate::decoration_retired::reovim_grid_host).cast()
    }
    #[inline(always)]
    pub(crate) fn screen(&self) -> *const crate::screen::ScreenHost {
        (&raw const crate::screen::retired::reovim_screen_host).cast()
    }
    #[inline(always)]
    pub(crate) fn marktree(&self) -> *const crate::marktree::TreeHost {
        (&raw const crate::marktree::retired::REOVIM_MARKTREE_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn signs(&self) -> *const crate::signs::Host {
        (&raw const crate::signs::retired::reovim_sign_host).cast()
    }
}
const INVALID_DECOR: u32 = u32::MAX;
unsafe fn sign(h: &DecorationHost, index: u32) -> *mut SignHighlight {
    unsafe { (*h.items()).items.add(index as usize) }
}
/// # Safety
/// Host points to native decoration storage.
pub unsafe extern "C" fn reovim_decor_put_sh(
    item: SignHighlight,
    host: *const DecorationHost,
) -> u32 {
    unsafe {
        let h = &*host;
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
unsafe fn clear_text(h: &DecorationHost, text: *mut NativeVec<VirtChunk>) {
    unsafe {
        for i in 0..(*text).size {
            crate::allocation::reovim_xfree(
                (*(*text).items.add(i)).text.cast(),
                (*(*h.screen()).messages()).allocation(),
            );
        }
        crate::allocation::reovim_xfree(
            (*text).items.cast(),
            (*(*h.screen()).messages()).allocation(),
        );
        (*text).items = ptr::null_mut();
        (*text).size = 0;
        (*text).capacity = 0;
    }
}
unsafe fn clear_lines(h: &DecorationHost, lines: *mut NativeVec<VirtLine>) {
    unsafe {
        for i in 0..(*lines).size {
            clear_text(h, ptr::addr_of_mut!((*(*lines).items.add(i)).line));
        }
        crate::allocation::reovim_xfree(
            (*lines).items.cast(),
            (*(*h.screen()).messages()).allocation(),
        );
        (*lines).items = ptr::null_mut();
        (*lines).size = 0;
        (*lines).capacity = 0;
    }
}
/// # Safety
/// Text points to a native-owned vector of native-owned chunks.
pub unsafe extern "C" fn reovim_clear_virttext(
    text: *mut NativeVec<VirtChunk>,
    host: *const DecorationHost,
) {
    unsafe {
        clear_text(&*host, text);
    }
}
/// # Safety
/// Lines points to a native-owned vector of native-owned virtual lines.
pub unsafe extern "C" fn reovim_clear_virtlines(
    lines: *mut NativeVec<VirtLine>,
    host: *const DecorationHost,
) {
    unsafe {
        clear_lines(&*host, lines);
    }
}
unsafe fn free_inner(h: &DecorationHost, mut vt: *mut VirtText, first: u32) {
    unsafe {
        while !vt.is_null() {
            if (*vt).flags & 1 != 0 {
                clear_lines(h, ptr::addr_of_mut!((*vt).data.lines));
            } else {
                clear_text(h, ptr::addr_of_mut!((*vt).data.text));
            }
            let old = vt;
            vt = (*vt).next;
            crate::allocation::reovim_xfree(old.cast(), (*(*h.screen()).messages()).allocation());
        }
        let mut index = first;
        while index != INVALID_DECOR {
            let sh = sign(h, index);
            if (*sh).flags & 1 != 0 {
                crate::allocation::reovim_xfree(
                    (*sh).sign_name.cast(),
                    (*(*h.screen()).messages()).allocation(),
                );
                (*sh).sign_name = ptr::null_mut();
            }
            (*sh).flags = 0;
            if !(*sh).url.is_null() {
                crate::allocation::reovim_xfree(
                    (*sh).url.cast_mut().cast(),
                    (*(*h.screen()).messages()).allocation(),
                );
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
pub unsafe extern "C" fn reovim_decor_free_inner(
    vt: *mut VirtText,
    first: u32,
    host: *const DecorationHost,
) {
    unsafe {
        free_inner(&*host, vt, first);
    }
}
/// # Safety
/// Decoration and host belong to the active native editor.
pub unsafe extern "C" fn reovim_decor_free(decor: InlineDecoration, host: *const DecorationHost) {
    unsafe {
        if !decor.ext {
            return;
        }
        let h = &*host;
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
pub unsafe extern "C" fn reovim_decor_check_to_be_deleted(host: *const DecorationHost) {
    unsafe {
        let h = &*host;
        debug_assert!(!*h.running());
        free_inner(h, *h.pending_virtual(), *h.pending_sign());
        *h.pending_virtual() = ptr::null_mut();
        *h.pending_sign() = INVALID_DECOR;
        *h.state_window() = ptr::null_mut();
    }
}
/// # Safety
/// Text vector and output pointers remain readable/writable during this call.
pub unsafe extern "C" fn reovim_next_virt_text_chunk(
    text: NativeVec<VirtChunk>,
    position: *mut usize,
    attr: *mut i32,
    host: *const DecorationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut result: *mut u8 = ptr::null_mut();
        while result.is_null() && *position < text.size {
            let chunk = *text.items.add(*position);
            result = chunk.text;
            if chunk.highlight >= 0 {
                *attr = (*attr).max(0);
                if chunk.highlight > 0 {
                    *attr = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                        *attr,
                        crate::highlight_group::boundary::reovim_group_syn_id2attr(chunk.highlight),
                        (*h.groups()).core(),
                    );
                }
            }
            *position += 1;
        }
        result
    }
}
/// # Safety
/// Host points to live native glyph and sign storage.
pub unsafe extern "C" fn reovim_decor_check_invalid_glyphs(host: *const DecorationHost) {
    unsafe {
        let h = &*host;
        for i in 0..(*h.items()).size {
            let item = (*h.items()).items.add(i);
            let width = if (*item).flags & 1 != 0 {
                2
            } else if (*item).flags & 64 != 0 {
                1
            } else {
                0
            };
            for j in 0..width {
                let glyph = (*item).text[j];
                if crate::grid::controller::abi::reovim_grid_schar_high(glyph, h.grids()) {
                    (*item).text[j] = crate::grid::controller::abi::reovim_grid_schar_from_char(
                        crate::grid::controller::abi::reovim_grid_schar_get_first_codepoint(
                            glyph,
                            h.grids(),
                        ),
                        h.grids(),
                    );
                }
            }
        }
    }
}
/// # Safety
/// Decoration references and host point to live native decoration chains.
pub unsafe extern "C" fn reovim_decor_type_flags(
    decor: InlineDecoration,
    host: *const DecorationHost,
) -> u16 {
    unsafe {
        if !decor.ext {
            return if decor.data.highlight.flags & 1 != 0 {
                2
            } else {
                32
            };
        }
        let h = &*host;
        let mut flags = 1;
        let ext = decor.data.ext;
        let mut vt = ext.virtual_text;
        while !vt.is_null() {
            flags |= if (*vt).flags & 1 != 0 { 16 } else { 8 };
            vt = (*vt).next;
        }
        let mut index = ext.sign_index;
        while index != INVALID_DECOR {
            let sh = sign(h, index);
            flags |= if (*sh).flags & 1 != 0 { 2 } else { 32 };
            index = (*sh).next;
        }
        flags
    }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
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
pub unsafe extern "C" fn reovim_decor_sh_from_inline(
    item: InlineHighlight,
    _host: *const DecorationHost,
) -> SignHighlight {
    inline_sign(item)
}
unsafe fn redraw_sign(
    h: &DecorationHost,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: SignHighlight,
) {
    unsafe {
        if (sh.highlight != 0 || !sh.url.is_null() || sh.flags & (1 | 16 | 32 | 64) != 0)
            && row2 >= row1
        {
            crate::screen::reovim_redraw_buf_range_later(buffer, row1 + 1, row2 + 1, h.screen());
        }
        if sh.flags & 128 != 0 {
            let w = &*h.windows();
            let mut window = *w.first_win();
            while !window.is_null() {
                if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                    h.changed_window(window);
                }
                window = load(window, crate::value::window::WIN_NEXT);
            }
        }
        if sh.flags & 4 != 0 {
            crate::screen::reovim_redraw_buf_line_later(buffer, row1 + 1, false, h.screen());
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
    host: *const DecorationHost,
) {
    unsafe {
        redraw_sign(&*host, buffer, row1, row2, sh);
    }
}
unsafe fn redraw(
    h: &DecorationHost,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    col1: i32,
    decor: InlineDecoration,
) {
    unsafe {
        if decor.ext {
            let ext = decor.data.ext;
            let mut vt = ext.virtual_text;
            while !vt.is_null() {
                let lines = (*vt).flags & 1 != 0;
                let below = lines && (*vt).flags & 4 == 0;
                let lnum = row1 + 1 + i32::from(below);
                crate::screen::reovim_redraw_buf_line_later(buffer, lnum, true, h.screen());
                if lines || (*vt).position == 2 {
                    crate::storage::change::views::reovim_change_invalidate_buffer(
                        buffer,
                        lnum,
                        if lines { 0 } else { col1 },
                        lnum + 1,
                        0,
                        h.views(),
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
    host: *const DecorationHost,
) {
    unsafe {
        redraw(&*host, buffer, row1, row2, col1, decor);
    }
}
unsafe fn recompute_number_width(h: &DecorationHost, buffer: *mut c_void, unplace: bool) {
    unsafe {
        let w = &*h.windows();
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            let mut window = if tab == *w.current_tab() {
                *w.first_win()
            } else {
                load::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !window.is_null() {
                if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer
                    && load::<i32>(window, h.win_min_sign_width()) == -2
                    && (load::<i32>(window, crate::value::window::WIN_NUMBER) != 0
                        || load::<i32>(window, crate::value::window::WIN_RELATIVENUMBER) != 0)
                    && (unplace || load::<i32>(window, WIN_NRWIDTH_WIDTH) < 2)
                {
                    *field::<i32>(window, WIN_NRWIDTH_LINE_COUNT) = 0;
                }
                window = load(window, crate::value::window::WIN_NEXT);
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
    }
}
/// # Safety
/// Buffer and host belong to the active editor.
pub unsafe extern "C" fn reovim_may_force_numberwidth_recompute(
    buffer: *mut c_void,
    unplace: bool,
    host: *const DecorationHost,
) {
    unsafe {
        recompute_number_width(&*host, buffer, unplace);
    }
}
unsafe fn put_sign(
    h: &DecorationHost,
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
                reovim_buf_signcols_count_range(buffer, row1, row2, 1, 0, h);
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
    host: *const DecorationHost,
) {
    unsafe {
        put_sign(&*host, buffer, sh, row1, row2);
    }
}
/// # Safety
/// Buffer, decoration and host belong to the active editor.
pub unsafe extern "C" fn reovim_buf_put_decor(
    buffer: *mut c_void,
    decor: InlineDecoration,
    row1: i32,
    row2: i32,
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
        let lines = load::<i32>(buffer, crate::value::window::BUF_LINES);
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
    h: &DecorationHost,
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    sh: *mut SignHighlight,
) {
    unsafe {
        if (*sh).flags & 1 != 0 && (*sh).text[0] != 0 {
            if crate::decoration_retired::sign_meta(buffer) != 0 {
                reovim_buf_signcols_count_range(buffer, row1, row2, -1, 0, h);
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
    host: *const DecorationHost,
) {
    unsafe {
        remove_sign(&*host, buffer, row1, row2, sh);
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
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
        redraw(h, buffer, row1, row2, col1, decor);
        let lines = load::<i32>(buffer, crate::value::window::BUF_LINES);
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
            reovim_decor_free(decor, host);
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkPos {
    pub row: i32,
    pub col: i32,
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
#[repr(C)]
pub struct MarkStack {
    pub oldcol: i32,
    pub index: i32,
}
#[repr(C)]
pub struct MarkIter {
    pub position: MarkPos,
    pub level: i32,
    pub node: *mut c_void,
    pub index: i32,
    pub stack: [MarkStack; 20],
    pub intersection_index: usize,
    pub intersection_position: MarkPos,
    pub intersection_position_x: MarkPos,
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
    h: &DecorationHost,
) -> MarkPos {
    unsafe {
        let pos = crate::marktree::abi::reovim_mt_marktree_get_altpos(
            tree.cast(),
            core::mem::transmute::<MarkKey, crate::marktree::Key>(key),
            mark_iter(iterator),
            h.marktree(),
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
unsafe fn tree(h: &DecorationHost, buffer: *mut c_void) -> *mut c_void {
    unsafe { field(buffer, h.buf_marktree()) }
}
unsafe fn slot_range(state: *mut DecorState, index: i32) -> *mut DecorRange {
    unsafe { ptr::addr_of_mut!((*(*state).slots.items.add(index as usize)).range) }
}
fn virtual_position(range: *const DecorRange) -> bool {
    unsafe { (*range).kind == 2 || (*range).kind == 4 }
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
unsafe fn insert_range(_h: &DecorationHost, state: *mut DecorState, range: *mut DecorRange) {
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
        let count = (*state).indices.size as i32;
        let indices = (*state).indices.items;
        let mut begin = (*state).future_begin;
        if begin < count {
            let last = slot_range(state, *indices.add((count - 1) as usize));
            if ((*last).start_row, (*last).start_col) < (row, col) {
                begin = count;
            }
        }
        let mut end = count;
        while begin < end {
            let mid = begin + ((end - begin) >> 1);
            let other = slot_range(state, *indices.add(mid as usize));
            if (*other).start_row < row || ((*other).start_row == row && (*other).start_col <= col)
            {
                begin = mid + 1;
                if (*other).start_row == row && (*other).start_col == col {
                    break;
                }
            } else {
                end = mid;
            }
        }
        crate::decoration_retired::reserve_index(state);
        let item = (*state).indices.items.add(begin as usize);
        ptr::copy(item, item.add(1), (count - begin) as usize);
        *item = index;
    }
}
/// # Safety
/// State and range reference live native decoration storage.
pub unsafe extern "C" fn reovim_decor_range_insert(
    state: *mut DecorState,
    range: *mut DecorRange,
    host: *const DecorationHost,
) {
    unsafe {
        insert_range(&*host, state, range);
    }
}
unsafe fn add_virtual(
    h: &DecorationHost,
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
    host: *const DecorationHost,
) {
    unsafe {
        add_virtual(
            &*host,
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
    h: &DecorationHost,
    state: *mut DecorState,
    start: MarkPos,
    end: MarkPos,
    sh: *mut SignHighlight,
    owned: bool,
    namespace: u32,
    mark: u32,
    subpriority: u16,
) {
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
        if (*sh).highlight != 0 || !(*sh).url.is_null() || (*sh).flags & (64 | 16 | 32) != 0 {
            if (*sh).highlight != 0 {
                range.attr =
                    crate::highlight_group::boundary::reovim_group_syn_id2attr((*sh).highlight);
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
    host: *const DecorationHost,
) {
    unsafe {
        add_sign(
            &*host,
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
    h: &DecorationHost,
    state: *mut DecorState,
    start: MarkPos,
    end: MarkPos,
    decor: InlineDecoration,
    owned: bool,
    namespace: u32,
    mark: u32,
) {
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
    host: *const DecorationHost,
) {
    unsafe {
        add_inline(
            &*host,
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
    host: *const DecorationHost,
) -> bool {
    unsafe {
        let h = &*host;
        (*state).row = -1;
        (*state).window = window;
        for (start, end) in [
            (0, (*state).current_end),
            ((*state).future_begin, (*state).indices.size as i32),
        ] {
            for i in start..end {
                let range = slot_range(state, *(*state).indices.items.add(i as usize));
                if (*range).owned && (*range).kind == 0 && !(*range).data.sign.url.is_null() {
                    crate::allocation::reovim_xfree(
                        (*range).data.sign.url.cast_mut().cast(),
                        (*(*h.screen()).messages()).allocation(),
                    );
                } else if (*range).owned && (*range).kind == 2 {
                    let vt = (*range).data.virtual_text;
                    clear_text(h, ptr::addr_of_mut!((*vt).data.text));
                    crate::allocation::reovim_xfree(
                        vt.cast(),
                        (*(*h.screen()).messages()).allocation(),
                    );
                }
            }
        }
        (*state).slots.size = 0;
        (*state).indices.size = 0;
        (*state).free_slot = -1;
        (*state).current_end = 0;
        (*state).future_begin = 0;
        (*state).new_ordering = 0;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        load::<usize>(tree(h, buffer), TREE_KEYS) != 0
    }
}
unsafe fn pack_state(state: *mut DecorState) {
    unsafe {
        let mut count = (*state).indices.size as i32;
        let current = (*state).current_end;
        let mut future = (*state).future_begin;
        if future == count {
            future = current;
            count = current;
        } else if future != current {
            let indices = (*state).indices.items;
            ptr::copy(
                indices.add(future as usize),
                indices.add(current as usize),
                (count - future) as usize,
            );
            count = current + (count - future);
            future = current;
        }
        (*state).indices.size = count as usize;
        (*state).future_begin = future;
    }
}
/// # Safety
/// State references a native decoration range index vector.
pub unsafe extern "C" fn reovim_decor_state_pack(
    state: *mut DecorState,
    _host: *const DecorationHost,
) {
    unsafe {
        pack_state(state);
    }
}
unsafe fn redraw_start(
    h: &DecorationHost,
    window: *mut c_void,
    top: i32,
    state: *mut DecorState,
) -> bool {
    unsafe {
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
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
            h.marktree(),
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
    host: *const DecorationHost,
) -> bool {
    unsafe { redraw_start(&*host, window, top, state) }
}
/// # Safety
/// Window and state reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_redraw_line(
    window: *mut c_void,
    row: i32,
    state: *mut DecorState,
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
        pack_state(state);
        if (*state).row == -1 {
            redraw_start(h, window, row, state);
        } else if !(*state).iterator_valid {
            let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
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
    _host: *const DecorationHost,
) -> bool {
    unsafe {
        if (*state).current_end != 0 || (*state).future_begin != (*state).indices.size as i32 {
            return true;
        }
        let mark = mark_current(ptr::addr_of_mut!((*state).iterator));
        mark.position.row >= 0 && mark.position.row <= row
    }
}
unsafe fn init_draw_col(win_col: i32, hidden: bool, range: *mut DecorRange) {
    unsafe {
        let vt = if (*range).kind == 2 {
            (*range).data.virtual_text
        } else {
            ptr::null_mut()
        };
        let pos = position_kind(range);
        (*range).draw_col = if win_col < 0 && pos != 2 {
            win_col
        } else if pos == 3 {
            if !vt.is_null() && (*vt).flags & 2 != 0 && hidden {
                i32::MIN
            } else {
                win_col
            }
        } else {
            -1
        };
    }
}
/// # Safety
/// Range references live native decoration data.
pub unsafe extern "C" fn reovim_decor_init_draw_col(
    win_col: i32,
    hidden: bool,
    range: *mut DecorRange,
    _host: *const DecorationHost,
) {
    unsafe {
        init_draw_col(win_col, hidden, range);
    }
}
/// # Safety
/// State references live native range indices and slots.
pub unsafe extern "C" fn reovim_decor_recheck_draw_col(
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    _host: *const DecorationHost,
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
    host: *const DecorationHost,
) -> *mut VirtText {
    unsafe {
        let h = &*host;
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
    h: &DecorationHost,
    window: *mut c_void,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    max_col_last: i32,
) -> i32 {
    unsafe {
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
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
            let ordering = (*range).ordering;
            let priority = (*range).priority;
            let mut begin = 0;
            if current > 0 {
                let last = slot_range(state, *indices.add((current - 1) as usize));
                if ((*last).priority, (*last).ordering) < (priority, ordering) {
                    begin = current;
                }
            }
            let mut end = current;
            while begin < end {
                let mid = begin + ((end - begin) >> 1);
                let other = slot_range(state, *indices.add(mid as usize));
                if (*other).priority < priority
                    || ((*other).priority == priority && (*other).ordering < ordering)
                {
                    begin = mid + 1;
                } else {
                    end = mid;
                }
            }
            let item = indices.add(begin as usize);
            ptr::copy(item, item.add(1), (current - begin) as usize);
            *item = index;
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
                keep = (*range).start_row >= row && virtual_position(range);
            } else {
                keep = true;
                if (*range).end_row == row && (*range).end_col > col {
                    col_last = col_last.min((*range).end_col - 1);
                }
                if (*range).attr > 0 {
                    attr = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                        attr,
                        (*range).attr,
                        (*h.groups()).core(),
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
                        attr = crate::highlight::core::abi::reovim_hlcore_hl_add_url(
                            attr,
                            sh.url,
                            (*h.groups()).core(),
                        );
                    }
                }
            }
            if (*range).start_row == row
                && (*range).start_col <= col
                && virtual_position(range)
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
                        crate::allocation::reovim_xfree(
                            vt.cast(),
                            (*(*h.screen()).messages()).allocation(),
                        );
                    } else if (*range).kind == 0 {
                        crate::allocation::reovim_xfree(
                            (*range).data.sign.url.cast_mut().cast(),
                            (*(*h.screen()).messages()).allocation(),
                        );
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
pub(crate) unsafe fn decor_redraw_col(
    window: *mut c_void,
    col: i32,
    win_col: i32,
    hidden: bool,
    state: *mut DecorState,
    max_col_last: i32,
    host: *const DecorationHost,
) -> i32 {
    // SAFETY: the caller passes a live window, decoration state and host.
    unsafe {
        if col <= (*state).col_last {
            return (*state).current;
        }
        redraw_col(&*host, window, col, win_col, hidden, state, max_col_last)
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
    host: *const DecorationHost,
) -> i32 {
    unsafe { redraw_col(&*host, window, col, win_col, hidden, state, max_col_last) }
}
/// # Safety
/// Window and state reference live native decorations; attr is writable.
pub unsafe extern "C" fn reovim_decor_redraw_eol(
    window: *mut c_void,
    state: *mut DecorState,
    attr: *mut i32,
    col: i32,
    host: *const DecorationHost,
) -> bool {
    unsafe {
        let h = &*host;
        if i32::MAX > (*state).col_last {
            redraw_col(h, window, i32::MAX, i32::MAX, false, state, i32::MAX);
        }
        (*state).eol_col = col;
        let mut virtual_pos = false;
        for i in 0..(*state).current_end {
            let range = slot_range(state, *(*state).indices.items.add(i as usize));
            virtual_pos |= (*range).start_row == (*state).row && virtual_position(range);
            if (*range).kind == 0 && (*range).data.sign.flags & 2 != 0 {
                *attr = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                    *attr,
                    (*range).attr,
                    (*h.groups()).core(),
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
unsafe fn conceal_line(
    h: &DecorationHost,
    window: *mut c_void,
    row: i32,
    check_cursor: bool,
) -> bool {
    unsafe {
        let w = &*h.windows();
        if row < 0
            || load::<i64>(window, h.win_conceallevel()) < 2
            || (!check_cursor
                && window == *w.current_win()
                && row + 1 == load::<i32>(window, w.win_cursor())
                && !crate::screen::reovim_conceal_cursor_line(window, h.screen()))
        {
            return false;
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if h.meta_total(buffer, 4) == 0 {
            return reovim_decor_providers_invoke_conceal_line(window, row, h.provider_host());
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
            h.marktree(),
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
        reovim_decor_providers_invoke_conceal_line(window, row, h.provider_host())
    }
}
/// # Safety
/// Window and host reference live native editor storage.
pub unsafe extern "C" fn reovim_decor_conceal_line(
    window: *mut c_void,
    row: i32,
    check_cursor: bool,
    host: *const DecorationHost,
) -> bool {
    unsafe { conceal_line(&*host, window, row, check_cursor) }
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
unsafe fn compare_signs(a: *const SignItem, b: *const SignItem) -> i32 {
    unsafe {
        let first = (*a).sign;
        let second = (*b).sign;
        if (*first).priority != (*second).priority {
            return if (*first).priority < (*second).priority {
                1
            } else {
                -1
            };
        }
        if (*a).id != (*b).id {
            return if (*a).id < (*b).id { 1 } else { -1 };
        }
        if (*first).sign_add_id != (*second).sign_add_id {
            return if (*first).sign_add_id < (*second).sign_add_id {
                1
            } else {
                -1
            };
        }
        0
    }
}
/// # Safety
/// Inputs reference live native SignItem values and their sign decorations.
pub unsafe extern "C" fn reovim_sign_item_cmp(
    first: *const c_void,
    second: *const c_void,
    _host: *const DecorationHost,
) -> i32 {
    unsafe { compare_signs(first.cast(), second.cast()) }
}
unsafe fn find_sign(h: &DecorationHost, decor: InlineDecoration) -> *mut SignHighlight {
    unsafe {
        if !decor.ext {
            return ptr::null_mut();
        }
        let mut index = decor.data.ext.sign_index;
        while index != INVALID_DECOR {
            let sh = sign(h, index);
            if (*sh).flags & 1 != 0 {
                return sh;
            }
            index = (*sh).next;
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Decoration and host reference live native sign chains.
pub unsafe extern "C" fn reovim_decor_find_sign(
    decor: InlineDecoration,
    host: *const DecorationHost,
) -> *mut SignHighlight {
    unsafe { find_sign(&*host, decor) }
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
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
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
            h.marktree(),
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
                load::<i32>(window, WIN_SIGN_WIDTH)
            };
            let length = width.min(num_text);
            let mut index = 0;
            signs.sort_unstable_by(|a, b| compare_signs(a, b).cmp(&0));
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
/// # Safety
/// Buffer and host reference native sign counters and marktree storage.
pub unsafe extern "C" fn reovim_buf_signcols_count_range(
    buffer: *mut c_void,
    row1: i32,
    row2: i32,
    add: i32,
    clear: i32,
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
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
            h.marktree(),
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
        let histogram = field::<i32>(buffer, h.buf_sign_count());
        let maximum = field::<i32>(buffer, h.buf_sign_max());
        for count in counts {
            let previous = 9.min(count - add);
            if clear != -1 && previous > 0 {
                *histogram.add((previous - 1) as usize) -= 1;
            }
            let width = 9.min(count);
            if clear != 1 && width > 0 {
                *histogram.add((width - 1) as usize) += 1;
                if width > *maximum {
                    *maximum = width;
                }
            }
        }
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
    host: *const DecorationHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiString {
    pub data: *mut u8,
    pub size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiDict {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiPair,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiPair {
    pub key: ApiString,
    pub value: ApiObject,
}
unsafe fn string_object(text: *const u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: text.cast_mut(),
                    size: core::ffi::CStr::from_ptr(text.cast()).count_bytes(),
                },
            },
        }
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
unsafe fn put(
    _h: &DecorationHost,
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
    _host: *const DecorationHost,
) {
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
            crate::extmark::abi::reovim_em_extmark_set(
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
    host: *const DecorationHost,
) {
    unsafe {
        let h = &*host;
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
            crate::grid::controller::abi::reovim_grid_schar_get(
                buf.as_mut_ptr(),
                hl.text[0],
                h.grids(),
            );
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
                array_object(crate::api::extmark::reovim_api_virt_text_to_array_native(
                    (*text).data.text,
                    highlight_name,
                    arena.cast(),
                )),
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
            let mut chunks = crate::api::incoming::reovim_api_direct_arena_array(
                arena.cast(),
                (*lines).data.lines.size,
            );
            let mut flags = 0;
            for i in 0..(*lines).data.lines.size {
                let line = (*lines).data.lines.items.add(i);
                flags = (*line).flags;
                let value = crate::api::extmark::reovim_api_virt_text_to_array_native(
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
                crate::signs::abi::reovim_sign_describe_sign_text(
                    buf.as_mut_ptr(),
                    sign.text.as_mut_ptr(),
                    h.signs(),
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
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

// Native api_clear_error preserves unset errors and frees the message before resetting its tag.
pub(crate) unsafe fn clear_api_error(
    error: *mut ApiError,
    allocation: *const crate::allocation::AllocationHost,
) {
    unsafe {
        if (*error).kind == -1 {
            return;
        }
        crate::allocation::reovim_xfree((*error).message.cast(), allocation);
        (*error).message = core::ptr::null_mut();
        (*error).kind = -1;
    }
}
unsafe fn provider_call(
    reference: i32,
    name: *const u8,
    args: ApiArray,
    multi: bool,
    error: *mut ApiError,
    h: &ProviderHost,
) -> ApiObject {
    unsafe {
        crate::lua::converter::executor::reovim_lua_call_ref(
            reference,
            name,
            args,
            if multi { 3 } else { 1 },
            core::ptr::null_mut(),
            error,
            (*(*(*(*h.decorations()).screen()).messages()).ui()).lua_runtime(),
        )
    }
}

impl DecorationHost {
    #[inline]
    pub(crate) unsafe fn changed_window(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_changed_window_setting(a0, v)
        }
    }
}

impl ProviderHost {
    #[inline]
    pub(crate) unsafe fn validate_botline(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_validate_botline_win(a0, v)
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn decoration_struct_invariants() {
        let mut buf = [0usize; 32];
        assert!(unsafe { reovim_render_layout_decorstate(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markiter(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markkey(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markpos(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_markpair(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_decorrange(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_virttext(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_signhighlight(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_provider(buf.as_mut_ptr(), buf.len()) } >= 2);
        assert!(unsafe { reovim_render_layout_inlinedecoration(buf.as_mut_ptr(), buf.len()) } >= 2);
    }
}
