//! Window and tab queries traverse borrowed editor objects inside Rust.
use super::*;
use core::ffi::CStr;
pub(crate) const WIN_CURSOR: usize = reovim_base::typed_refs::win::CURSOR.offset();
#[repr(C)]
pub struct BufferRef {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}

impl Default for BufferRef {
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        }
    }
}
#[repr(C)]
pub struct ApiError {
    kind: i32,
    message: *mut u8,
}
macro_rules! export {
    (safe $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (live_buf $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(buffer: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `buffer` is null or a live `buf_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(buffer) }, $($arg),*)
        }
    };
    (live_buf_mut $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(buffer: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `buffer` is null or a live writable `buf_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveBufferMut::from_raw(buffer) }, $($arg),*)
        }
    };
    (live_exarg $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(args: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `args` is null or a live `exarg_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveExarg::from_raw(args) }, $($arg),*)
        }
    };
    (live_win $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `window` is null or a live `win_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveWindow::from_raw(window) }, $($arg),*)
        }
    };
    (live_win_mut $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `window` is null or a live writable `win_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveWindowMut::from_raw(window) }, $($arg),*)
        }
    };
    (live_tab $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(tab: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `tab` is null or a live `tabpage_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveTabpage::from_raw(tab) }, $($arg),*)
        }
    };
    (live_frame $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(fr: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `fr` is null or a live `frame_T*` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveFrame::from_raw(fr) }, $($arg),*)
        }
    };
    (live_frame_mut_bool $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `fr` must be null or a live writable `frame_T*` on the editor main thread.
        pub unsafe extern "C" fn $symbol(fr: *mut c_void) -> bool {
            // SAFETY: Caller passes null or a live writable `frame_T*` on the editor main thread.
            let Some(mut live_fr) = (unsafe { reovim_base::typed_refs::LiveFrameMut::from_raw(fr) }) else {
                return false;
            };
            $kernel(&mut live_fr)
        }
    };
    (live_win_tab $symbol:ident, $kernel:ident, ($a1:ident: $t1:ty $(, $arg:ident: $ty:ty)*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, $a1: $t1, tab: *mut c_void $(, $arg: $ty)*) -> $ret {
            // SAFETY: Caller guarantees `window` and `tab` are null or live pointers on the editor main thread.
            let (live_win, live_tab) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(window),
                    reovim_base::typed_refs::LiveTabpage::from_raw(tab),
                )
            };
            $kernel(live_win, $a1, live_tab $(, $arg)*)
        }
    };
    (bufref_opt $symbol:ident, $kernel:ident, () -> $ret:ty) => {
        /// # Safety
        /// `reference` is null or a valid `BufferRef*` on the editor main thread.
        pub unsafe extern "C" fn $symbol(reference: *mut BufferRef) -> $ret {
            // SAFETY: Caller guarantees `reference` is null or a valid `BufferRef*`.
            $kernel(unsafe { reference.as_ref() })
        }
    };
    (cstr_opt $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `name` is null or a valid NUL-terminated C string on the editor main thread.
        pub unsafe extern "C" fn $symbol(name: *mut u8, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `name` is null or a valid NUL-terminated C string.
            let cstr = unsafe { (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast())) };
            $kernel(cstr, $($arg),*)
        }
    };
    (i32_cstr_opt $symbol:ident, $kernel:ident, () -> $ret:ty) => {
        /// # Safety
        /// `name` is null or a valid NUL-terminated C string on the editor main thread.
        pub unsafe extern "C" fn $symbol(number: i32, name: *mut u8) -> $ret {
            // SAFETY: Caller guarantees `name` is null or a valid NUL-terminated C string.
            let cstr = unsafe { (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast())) };
            $kernel(number, cstr)
        }
    };
    (bool_live_exarg $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `args` is null or a live `exarg_T*` on the editor main thread.
        pub unsafe extern "C" fn $symbol(stdin: bool, args: *mut c_void, flags: i32) -> i32 {
            // SAFETY: Caller guarantees `args` is null or a live `exarg_T*` on the editor main thread.
            $kernel(stdin, unsafe { reovim_base::typed_refs::LiveExarg::from_raw(args) }, flags)
        }
    };
    (cstr_pair $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `full` and `short` are null or valid NUL-terminated C strings on the editor main thread.
        pub unsafe extern "C" fn $symbol(full: *mut u8, short: *mut u8, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `full` and `short` are null or valid NUL-terminated C strings.
            let (full_cstr, short_cstr) = unsafe {
                (
                    (!full.is_null()).then(|| core::ffi::CStr::from_ptr(full.cast())),
                    (!short.is_null()).then(|| core::ffi::CStr::from_ptr(short.cast())),
                )
            };
            $kernel(full_cstr, short_cstr, $($arg),*)
        }
    };
    (live_win_buf_cap $symbol:ident, $kernel:ident, $cap:ty) => {
        /// # Safety
        /// `window` is null or a live `win_T*`, and `buffer` has at least `capacity` writable bytes.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, buffer: *mut u8, capacity: $cap) -> i32 {
            let cap = usize::try_from(capacity).unwrap_or(0);
            // SAFETY: Caller guarantees `window` is null or live and `buffer[..cap]` is writable.
            let (live_win, out) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(window),
                    if cap == 0 || buffer.is_null() {
                        &mut []
                    } else {
                        core::slice::from_raw_parts_mut(buffer, cap)
                    },
                )
            };
            $kernel(live_win, out)
        }
    };
    (i32_live_win_mut $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(value: i32, window: *mut c_void) {
            // SAFETY: Caller guarantees `window` is null or a live writable `win_T*` on the editor main thread.
            $kernel(value, unsafe { reovim_base::typed_refs::LiveWindowMut::from_raw(window) })
        }
    };
    (live_win_mut_win $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe extern "C" fn $symbol(new: *mut c_void, old: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `new` and `old` are null or live `win_T*` pointers on the editor main thread.
            let (live_new, live_old) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindowMut::from_raw(new),
                    reovim_base::typed_refs::LiveWindow::from_raw(old),
                )
            };
            $kernel(live_new, live_old, $($arg),*)
        }
    };
    (live_win_dir_tab $symbol:ident, $kernel:ident $(, out $out:ident)?) => {
        /// # Safety
        /// `window` and `tab` are null or live pointers, `direction` is null or writable, and any out-slot is null or writable.
        pub unsafe extern "C" fn $symbol(
            window: *mut c_void,
            direction: *mut i32,
            tab: *mut c_void
            $(, $out: *mut *mut c_void)?
        ) -> *mut c_void {
            // SAFETY: Caller guarantees `window`/`tab` are null or live and out-pointers are null or writable on the main thread.
            let (live_win, dir_ref, live_tab $(, $out)?) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(window),
                    direction.as_mut(),
                    reovim_base::typed_refs::LiveTabpage::from_raw(tab)
                    $(, $out.as_mut())?
                )
            };
            $kernel(live_win, dir_ref, live_tab $(, $out)?)
        }
    };
    (garray_mut $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `array` is null or a live writable `garray_T*` on the editor main thread.
        pub unsafe extern "C" fn $symbol(array: *mut GArray) {
            // SAFETY: Caller guarantees `array` is null or a live writable `garray_T*`.
            $kernel(unsafe { array.as_mut() })
        }
    };
    (live_buf_mut_win $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `buffer` and `window` are null or live writable pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(buffer: *mut c_void, window: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `buffer` and `window` are null or live writable pointers on the main thread.
            let (live_buf, live_win) = unsafe {
                (
                    reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                    reovim_base::typed_refs::LiveWindowMut::from_raw(window),
                )
            };
            $kernel(live_buf, live_win, $($arg),*)
        }
    };
    (live_tab_mut $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `tp` must be null or a live writable `tabpage_T` on the editor main thread.
        pub unsafe extern "C" fn $symbol(tp: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller passes null or a live writable `tabpage_T` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveTabpageMut::from_raw(tp) }, $($arg),*)
        }
    };
    (live_frame_mut $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `fr` must be null or a live writable `frame_T` on the editor main thread.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(fr: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller passes null or a live writable `frame_T` on the editor main thread.
            $kernel(unsafe { reovim_base::typed_refs::LiveFrameMut::from_raw(fr) }, $($arg),*)
        }
    };
    (live_win_append $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `after`, `wp`, and `tp` are null or live writable pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
            // SAFETY: Caller guarantees `after`, `wp`, and `tp` are null or live writable pointers.
            let (live_after, live_wp, live_tp) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindowMut::from_raw(after),
                    reovim_base::typed_refs::LiveWindowMut::from_raw(wp),
                    reovim_base::typed_refs::LiveTabpageMut::from_raw(tp),
                )
            };
            $kernel(live_after, live_wp, live_tp);
        }
    };
    (live_win_i32_frame $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `win` and `alternate` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(win: *mut c_void, direction: i32, alternate: *mut c_void) {
            // SAFETY: Caller guarantees `win` and `alternate` are null or live pointers.
            let (live_win, live_alt) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(win),
                    reovim_base::typed_refs::LiveFrame::from_raw(alternate),
                )
            };
            $kernel(live_win, direction, live_alt);
        }
    };
    (live_tab_buf $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `tab` and `buffer` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(tab: *mut c_void, buffer: *mut c_void, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `tab` and `buffer` are null or live pointers.
            let (live_tab, live_buf) = unsafe {
                (
                    reovim_base::typed_refs::LiveTabpage::from_raw(tab),
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                )
            };
            $kernel(live_tab, live_buf, $($arg),*)
        }
    };
    (live_wininfo_buf $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `info` and `buffer` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(info: *mut c_void, buffer: *mut c_void) {
            // SAFETY: Caller guarantees `info` and `buffer` are null or live pointers.
            let (live_info, live_buf) = unsafe {
                (
                    reovim_base::typed_refs::LiveWinInfoMut::from_raw(info),
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                )
            };
            $kernel(live_info, live_buf);
        }
    };
    (cstr_const_live_win $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `setting` is null or a NUL-terminated C string and `window` is null or a live writable `win_T*`.
        pub unsafe extern "C" fn $symbol(setting: *const u8, window: *mut c_void) -> *const u8 {
            // SAFETY: Caller guarantees `setting` is null or NUL-terminated and `window` is null or live.
            let (setting_cstr, live_win) = unsafe {
                (
                    (!setting.is_null()).then(|| core::ffi::CStr::from_ptr(setting.cast())),
                    reovim_base::typed_refs::LiveWindowMut::from_raw(window),
                )
            };
            $kernel(setting_cstr, live_win)
        }
    };
    (live_win_mut_bufref $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `window` is null or a live writable `win_T*` and `reference` is null or a valid `BufferRef*`.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, reference: *mut BufferRef, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees `window` is null or live and `reference` is null or valid.
            let (live_win, buf_ref) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindowMut::from_raw(window),
                    reference.as_ref(),
                )
            };
            $kernel(live_win, buf_ref, $($arg),*)
        }
    };
    (live_win_buf_api_err $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `window`, `buffer`, and `error` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(window: *mut c_void, buffer: *mut c_void, error: *mut ApiError) {
            // SAFETY: Caller guarantees `window`/`buffer` are null or live and `error` is null or writable.
            let (live_win, live_buf, err_ref) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(window),
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    error.as_mut(),
                )
            };
            $kernel(live_win, live_buf, err_ref);
        }
    };
    (live_win_opt_tab $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `win` and `tp` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(win: *mut c_void, tp: *mut c_void) -> bool {
            // SAFETY: Caller guarantees `win` and `tp` are null or live on the main thread.
            let (live_win, live_tp) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(win),
                    reovim_base::typed_refs::LiveTabpage::from_raw(tp),
                )
            };
            $kernel(live_win, live_tp)
        }
    };
    (switch_win_restore $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `s` must be a valid `SwitchWin` previously populated by `reovim_switch_win*`.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(s: *mut SwitchWin, no_display: bool) {
            // SAFETY: Caller passes a valid `SwitchWin` on the editor main thread.
            $kernel(unsafe { &mut *s }, no_display);
        }
    };
    (scroll_resize $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// Out-pointers, `windows`, and `event` are null or valid writable pointers on the main thread.
        pub unsafe extern "C" fn $symbol(
            size_count: *mut i32,
            first_scroll: *mut *mut c_void,
            first_size: *mut *mut c_void,
            windows: *mut List,
            event: *mut Dict,
        ) {
            // SAFETY: Caller guarantees optional out-pointers and container pointers are null or valid on the main thread.
            let (count_ref, scroll_ref, size_ref, windows_mut, event_mut) = unsafe {
                (
                    size_count.as_mut(),
                    first_scroll.as_mut(),
                    first_size.as_mut(),
                    crate::value::ListMut::from_raw(windows),
                    crate::value::DictMut::from_raw(event),
                )
            };
            $kernel(count_ref, scroll_ref, size_ref, windows_mut, event_mut);
        }
    };
    (new_tabpage $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `filename` is null or NUL-terminated and `first` is null or writable on the main thread.
        pub unsafe extern "C" fn $symbol(
            after: i32,
            filename: *const u8,
            enter: bool,
            first: *mut *mut c_void,
        ) -> *mut c_void {
            // SAFETY: Caller guarantees `filename` is null or NUL-terminated and `first` is null or writable.
            let (name_cstr, first_ref) = unsafe {
                (
                    (!filename.is_null()).then(|| core::ffi::CStr::from_ptr(filename.cast())),
                    first.as_mut(),
                )
            };
            $kernel(after, name_cstr, enter, first_ref)
        }
    };
    (win_split_ins $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `new` and `flatten` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(
            size: i32,
            flags: i32,
            new: *mut c_void,
            direction: i32,
            flatten: *mut c_void,
        ) -> *mut c_void {
            // SAFETY: Caller guarantees `new` and `flatten` are null or live pointers on the main thread.
            let (live_new, live_flatten) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(new),
                    reovim_base::typed_refs::LiveFrame::from_raw(flatten),
                )
            };
            $kernel(size, flags, live_new, direction, live_flatten)
        }
    };
    (otherfile_buf $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `buffer` is null or live, `filename` is null or NUL-terminated, and `id` is null or a valid `BufferFileId*`.
        pub unsafe extern "C" fn $symbol(
            buffer: *mut c_void,
            filename: *mut u8,
            id: *mut c_void,
            valid: bool,
        ) -> bool {
            // SAFETY: Caller guarantees `buffer`/`filename`/`id` are null or valid on the main thread.
            let (live_buf, name_cstr, file_id) = unsafe {
                (
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    (!filename.is_null()).then(|| core::ffi::CStr::from_ptr(filename.cast())),
                    id.cast::<BufferFileId>().as_ref(),
                )
            };
            $kernel(live_buf, name_cstr, file_id, valid)
        }
    };
    (findname_file_id $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `filename` is null or NUL-terminated and `id` is null or a valid `BufferFileId*`.
        pub unsafe extern "C" fn $symbol(
            filename: *mut u8,
            id: *mut c_void,
            valid: bool,
        ) -> *mut c_void {
            // SAFETY: Caller guarantees `filename`/`id` are null or valid on the main thread.
            let (name_cstr, file_id) = unsafe {
                (
                    (!filename.is_null()).then(|| core::ffi::CStr::from_ptr(filename.cast())),
                    id.cast::<BufferFileId>().as_ref(),
                )
            };
            $kernel(name_cstr, file_id, valid)
        }
    };
    (switch_win $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `s` must be a valid writable `SwitchWin`, and `w`/`t` must be null or live editor pointers.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(
            s: *mut SwitchWin,
            w: *mut c_void,
            t: *mut c_void,
            no_display: bool,
        ) -> i32 {
            // SAFETY: Caller passes writable `s` and null/live `t` on the editor main thread.
            let (s_ref, target_tab) = unsafe { (&mut *s, LiveTabpage::from_raw(t)) };
            $kernel(s_ref, WindowRef::from_raw(w), target_tab, no_display)
        }
    };
    (buflist_name_nr $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `name` and `line` are null or writable out-pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(number: i32, name: *mut *mut u8, line: *mut i32) -> i32 {
            // SAFETY: Caller guarantees `name` and `line` are null or writable.
            let (name_ref, line_ref) = unsafe { (name.as_mut(), line.as_mut()) };
            $kernel(number, name_ref, line_ref)
        }
    };
    (cstr_opt_out_ptr $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `text` is null or NUL-terminated and `last` is null or writable on the main thread.
        pub unsafe extern "C" fn $symbol(text: *mut u8, last: *mut *mut u8) -> bool {
            // SAFETY: Caller guarantees `text` is null or NUL-terminated and `last` is null or writable.
            let (text_cstr, last_ref) = unsafe {
                (
                    (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast())),
                    last.as_mut(),
                )
            };
            $kernel(text_cstr, last_ref)
        }
    };
    (live_buf_ptr_pair $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `buffer` is null or live and `full`/`short` are null or writable out-pointers.
        pub unsafe extern "C" fn $symbol(buffer: *mut c_void, full: *mut *mut u8, short: *mut *mut u8) {
            // SAFETY: Caller guarantees `buffer` is null or live and `full`/`short` are null or writable.
            let (live_buf, full_ref, short_ref) = unsafe {
                (
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    full.as_mut(),
                    short.as_mut(),
                )
            };
            $kernel(live_buf, full_ref, short_ref);
        }
    };
    (read_buffer_into $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `buffer` is null or live and `builder` is null or a valid writable `StringBuilder`.
        pub unsafe extern "C" fn $symbol(buffer: *mut c_void, start: i32, end: i32, builder: *mut c_void) {
            // SAFETY: Caller guarantees `buffer` is null or live and `builder` is null or a writable `StringBuilder`.
            let (live_buf, builder_ref) = unsafe {
                (
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    builder.cast::<eval_retired::StringBuilder>().as_mut(),
                )
            };
            $kernel(live_buf, start, end, builder_ref);
        }
    };
    (live_regmatch_cstr $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `regex` is null or a live writable `regmatch_T*` and `name` is null or NUL-terminated.
        pub unsafe extern "C" fn $symbol(regex: *mut c_void, name: *mut u8, ignore_case: bool) -> *mut u8 {
            // SAFETY: Caller guarantees `regex` is null or live and `name` is null or NUL-terminated.
            let (mut rm, name_cstr) = unsafe {
                (
                    reovim_base::typed_refs::LiveRegMatchMut::from_raw(regex),
                    (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast())),
                )
            };
            $kernel(rm.as_mut(), name_cstr, ignore_case)
        }
    };
    (live_regmatch_buf $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `regex` is null or a live writable `regmatch_T*` and `buffer` is null or live `buf_T*`.
        pub unsafe extern "C" fn $symbol(regex: *mut c_void, buffer: *mut c_void, ignore_case: bool) -> *mut u8 {
            // SAFETY: Caller guarantees `regex` and `buffer` are null or live on the main thread.
            let (mut rm, live_buf) = unsafe {
                (
                    reovim_base::typed_refs::LiveRegMatchMut::from_raw(regex),
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                )
            };
            $kernel(rm.as_mut(), live_buf, ignore_case)
        }
    };
    (byte_range_pat $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `pattern..pattern_end` is a valid byte range on the editor main thread.
        pub unsafe extern "C" fn $symbol(
            pattern: *const u8,
            pattern_end: *const u8,
            unlisted: bool,
            diffmode: bool,
            current_tab_only: bool,
        ) -> i32 {
            let pat_len = (pattern_end as usize).saturating_sub(pattern as usize);
            // SAFETY: Caller guarantees `pattern..pattern_end` is a readable byte range.
            let pat_bytes = unsafe {
                if pattern.is_null() || pat_len == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(pattern, pat_len)
                }
            };
            $kernel(pat_bytes, unlisted, diffmode, current_tab_only)
        }
    };
    (live_buf_mut_cstr_pair $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `buffer` is null or live writable and `full`/`short` are null or NUL-terminated.
        pub unsafe extern "C" fn $symbol(
            buffer: *mut c_void,
            full: *mut u8,
            short: *mut u8,
            message: bool,
        ) -> i32 {
            // SAFETY: Caller guarantees `buffer` is null or live and `full`/`short` are null or NUL-terminated.
            let (live_buf, full_cstr, short_cstr) = unsafe {
                (
                    reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                    (!full.is_null()).then(|| core::ffi::CStr::from_ptr(full.cast())),
                    (!short.is_null()).then(|| core::ffi::CStr::from_ptr(short.cast())),
                )
            };
            $kernel(live_buf, full_cstr, short_cstr, message)
        }
    };
    (do_bufdel $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `argument` is null or a valid NUL-terminated Ex argument string on the main thread.
        pub unsafe extern "C" fn $symbol(
            command: i32,
            argument: *mut u8,
            address_count: i32,
            first_number: i32,
            last_number: i32,
            force: i32,
        ) -> *mut u8 {
            // SAFETY: Caller guarantees `argument` is null or NUL-terminated on the main thread.
            let arg_cstr = unsafe { (!argument.is_null()).then(|| core::ffi::CStr::from_ptr(argument.cast())) };
            $kernel(command, arg_cstr, address_count, first_number, last_number, force)
        }
    };
    (live_win_buf_mut $symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// `window` and `buffer` are null or live pointers on the editor main thread.
        pub unsafe extern "C" fn $symbol(
            window: *mut c_void,
            buffer: *mut c_void,
            $($arg: $ty),*
        ) -> $ret {
            // SAFETY: Caller guarantees `window` and `buffer` are null or live on the main thread.
            let (live_win, live_buf) = unsafe {
                (
                    reovim_base::typed_refs::LiveWindow::from_raw(window),
                    reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                )
            };
            $kernel(live_win, live_buf, $($arg),*)
        }
    };
    (expand_bufnames $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// `pattern` is null or NUL-terminated and `count_out`/`files` are null or writable.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(
            pattern: *mut u8,
            count_out: *mut i32,
            files: *mut *mut *mut u8,
            options: i32,
        ) -> i32 {
            // SAFETY: Caller guarantees `pattern` is null or NUL-terminated and out-pointers are null or writable.
            let (pat_cstr, count_ref, files_ref) = unsafe {
                (
                    (!pattern.is_null()).then(|| core::ffi::CStr::from_ptr(pattern.cast())),
                    count_out.as_mut(),
                    files.as_mut(),
                )
            };
            $kernel(pat_cstr, count_ref, files_ref, options)
        }
    };
    (eval $symbol:ident, $kernel:ident) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol(a: *mut Value, r: *mut Value, _d: *mut c_void) {
            // SAFETY: Caller passes valid `UNKNOWN`-terminated `argvars` and writable `rettv` on the main thread.
            let (args, mut ret) = unsafe { (EvalArgs::from_raw(a), ValueMut::from_raw(r)) };
            $kernel(args, &mut ret);
        }
    };
    (entry_custom $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
use reovim_base::typed_refs::{
    FrameTag, LiveFrame, LiveFrameMut, LiveTabpage, LiveTabpageMut, LiveWindow, LiveWindowMut,
    TabpageRef, WindowRef, buf, frame as frame_field, tab, win,
};

fn is_window_numbered(is_current: bool, hidden: bool, focusable: bool) -> bool {
    is_current || (!hidden && focusable)
}

/// Pure Safe Rust lookup of the first window in `tp` (using `firstwin` when `tp == curtab`).
#[inline]
fn first_win_live<'a>(
    tp: reovim_base::typed_refs::LiveTabpage<'a>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    if host::curtab_live() == Some(tp) {
        host::firstwin_live()
    } else {
        tp.first_win()
    }
}

fn first_win_live_mut<'a>(
    tp: &'a mut reovim_base::typed_refs::LiveTabpageMut<'_>,
) -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
    if Some(tp.as_ref()) == host::curtab_live() {
        host::firstwin_live_mut()
    } else {
        tp.first_win_mut()
    }
}

/// Pure Safe Rust check whether `wp` has a window number in `tp`.
pub fn win_has_winnr_live(
    wp: reovim_base::typed_refs::LiveWindow<'_>,
    tp: reovim_base::typed_refs::LiveTabpage<'_>,
) -> bool {
    use reovim_base::typed_refs::win;
    let current = if host::curtab_live() == Some(tp) {
        host::curwin_live()
    } else {
        tp.current_win()
    };
    let is_current = Some(wp) == current;
    let hidden = !is_current && wp.read(win::HIDE);
    let focusable = !is_current && !hidden && wp.read(win::FOCUSABLE);
    is_window_numbered(is_current, hidden, focusable)
}

fn win_has_winnr_opt(
    live_win: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    live_tab: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> bool {
    let (Some(w), Some(t)) = (live_win, live_tab) else {
        return false;
    };
    win_has_winnr_live(w, t)
}
export!(live_win_opt_tab reovim_win_has_winnr, win_has_winnr_opt);
/// Pure Safe Rust `win_getid([nr [, tabnr]])` lookup.
fn win_getid_live(nr: Option<i32>, tab_nr: Option<i32>) -> i32 {
    let Some(mut n) = nr else {
        return host::curwin_live().map_or(0, |w| w.handle());
    };
    if n <= 0 {
        return 0;
    }
    let tab = if let Some(mut tabnr) = tab_nr {
        let mut tp = host::firsttab_live();
        while let Some(cur) = tp {
            tabnr -= 1;
            if tabnr == 0 {
                break;
            }
            tp = cur.next();
        }
        let Some(found) = tp else {
            return -1;
        };
        found
    } else {
        let Some(cur) = host::curtab_live() else {
            return 0;
        };
        cur
    };
    let mut cur = first_win_live(tab);
    while let Some(win) = cur {
        n -= i32::from(win_has_winnr_live(win, tab));
        if n == 0 {
            return win.handle();
        }
        cur = win.next();
    }
    0
}

/// Pure Safe Rust lookup of `(LiveWindow, LiveTabpage)` by window handle `id`.
fn win_id_to_live<'a>(
    id: i32,
) -> Option<(
    reovim_base::typed_refs::LiveWindow<'a>,
    reovim_base::typed_refs::LiveTabpage<'a>,
)> {
    let mut tab_cur = host::firsttab_live();
    while let Some(tab) = tab_cur {
        let mut win_cur = first_win_live(tab);
        while let Some(win) = win_cur {
            if win.handle() == id {
                return Some((win, tab));
            }
            win_cur = win.next();
        }
        tab_cur = tab.next();
    }
    None
}

/// Pure Safe Rust lookup of `(WindowRef, TabpageRef)` by window handle `id`.
fn win_id_to_refs(id: i32) -> Option<(WindowRef, TabpageRef)> {
    win_id_to_live(id).map(|(w, t)| (w.raw(), t.raw()))
}
/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_win_id2wp_tp(id: i32, tpp: *mut *mut c_void) -> *mut c_void {
    let Some((win, tab)) = win_id_to_refs(id) else {
        return ptr::null_mut();
    };
    if !tpp.is_null() {
        // SAFETY: Caller guarantees non-null `tpp` is writable.
        unsafe {
            *tpp = tab.as_ptr();
        }
    }
    win.as_ptr()
}
fn win_id2wp(id: i32) -> *mut c_void {
    win_id_to_refs(id).map_or(ptr::null_mut(), |(win, _)| win.as_ptr())
}
pub fn reovim_win_id2wp(id: i32) -> *mut c_void {
    win_id2wp(id)
}
/// Pure Safe Rust lookup of the 1-based window number for `id` in the current tabpage.
fn win_id2win_live(id: i32) -> i32 {
    let mut n = 1;
    let Some(tab) = host::curtab_live() else {
        return 0;
    };
    let mut cur = first_win_live(tab);
    while let Some(win) = cur {
        let visible = win_has_winnr_live(win, tab);
        if win.handle() == id {
            return if visible { n } else { 0 };
        }
        n += i32::from(visible);
        cur = win.next();
    }
    0
}
/// Pure Safe Rust collector of window handles displaying buffer `bufnr`.
fn win_findbuf_live(arg: Option<ValueRef<'_>>, list: &mut ListMut<'_>) {
    let n = arg.map_or(0, ValueRef::number_or_zero) as i32;
    let mut tp_cur = host::firsttab_live();
    while let Some(tp) = tp_cur {
        let mut wp_cur = first_win_live(tp);
        while let Some(wp) = wp_cur {
            if wp.buffer().is_some_and(|b| b.number() == n) {
                list.append_number(i64::from(wp.handle()));
            }
            wp_cur = wp.next();
        }
        tp_cur = tp.next();
    }
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_win_findbuf(args: *mut Value, list: *mut List) {
    // SAFETY: Caller passes valid `Value` and `List` pointers on the editor main thread.
    let (arg, list) = unsafe { (ValueRef::from_raw(args), ListMut::from_raw(list)) };
    if let Some(mut list) = list {
        win_findbuf_live(arg, &mut list);
    }
}
/// Pure Safe Rust lookup of a live window in `tp` (defaulting to current tabpage) by 1-based number
/// or window handle (`nr >= 1000`).
fn find_win_by_nr_live_view<'a>(
    mut nr: i32,
    tp: Option<reovim_base::typed_refs::LiveTabpage<'a>>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    if nr < 0 {
        return None;
    }
    if nr == 0 {
        return host::curwin_live();
    }
    let tab = tp.or_else(host::curtab_live)?;
    let mut cur = first_win_live(tab);
    while let Some(wp) = cur {
        if nr >= 1000 {
            if wp.handle() == nr {
                return Some(wp);
            }
        } else {
            nr -= 1;
            if nr <= 0 {
                return Some(wp);
            }
        }
        cur = wp.next();
    }
    None
}

/// Pure Safe Rust lookup of a window by 1-based number or window handle (`>= 1000`).
fn find_win_by_nr_or_id_live<'a>(
    arg: Option<ValueRef<'_>>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    let Some(val) = arg else {
        return host::curwin_live();
    };
    if val.number_strict() as i32 >= 1000 {
        win_id_to_live(val.number_or_zero() as i32).map(|(w, _)| w)
    } else {
        find_win_by_nr_live_view(val.number_strict() as i32, None)
    }
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_find_win_by_nr(arg: *mut Value, tp: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes valid `Value` and optional live `tabpage_T` on the editor main thread.
    let (val, live_tp) = unsafe {
        (
            ValueRef::from_raw(arg),
            reovim_base::typed_refs::LiveTabpage::from_raw(tp),
        )
    };
    let nr = val.map_or(0, ValueRef::number_strict) as i32;
    find_win_by_nr_live_view(nr, live_tp).map_or(ptr::null_mut(), |w| w.as_ptr())
}
/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_find_win_by_nr_or_id(arg: *mut Value) -> *mut c_void {
    // SAFETY: Caller passes a valid `Value` pointer on the editor main thread.
    let val = unsafe { ValueRef::from_raw(arg) };
    find_win_by_nr_or_id_live(val).map_or(ptr::null_mut(), |w| w.as_ptr())
}
/// Pure Safe Rust lookup of a window by `(winnr, tabnr)` Vimscript arguments.
fn find_tabwin_live<'a>(
    w: Option<ValueRef<'_>>,
    t: Option<ValueRef<'_>>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    let w = match w {
        Some(v) if !v.is_unknown() => v,
        _ => return host::curwin_live(),
    };
    let tp = match t {
        Some(v) if !v.is_unknown() => {
            let n = v.number_or_zero() as i32;
            if n < 0 {
                return None;
            }
            find_tabpage_live(n)?
        }
        _ => host::curtab_live()?,
    };
    find_win_by_nr_live_view(w.number_strict() as i32, Some(tp))
}
/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_find_tabwin(w: *mut Value, t: *mut Value) -> *mut c_void {
    // SAFETY: Caller passes valid `Value` pointers on the editor main thread.
    let (wv, tv) = unsafe { (ValueRef::from_raw(w), ValueRef::from_raw(t)) };
    find_tabwin_live(wv, tv).map_or(ptr::null_mut(), |win| win.as_ptr())
}
/// Pure Safe Rust recursive serializer for `winlayout()` frame trees.
fn get_framelayout_live(
    fr: reovim_base::typed_refs::LiveFrame<'_>,
    list: &mut ListMut<'_>,
    outer: bool,
) {
    if !outer {
        if let Some(mut inner) = list.append_new_list(2) {
            get_framelayout_live(fr, &mut inner, true);
        }
        return;
    }
    match fr.layout() {
        Some(reovim_base::typed_refs::FrameLayout::Leaf) => {
            if let Some(wp) = fr.win() {
                list.append_bytes(b"leaf");
                list.append_number(i64::from(wp.handle()));
            }
        }
        layout => {
            let label: &[u8] = if layout == Some(reovim_base::typed_refs::FrameLayout::Row) {
                b"row"
            } else {
                b"col"
            };
            list.append_bytes(label);
            if let Some(mut children) = list.append_new_list(-1) {
                let mut child = fr.child();
                while let Some(c) = child {
                    get_framelayout_live(c, &mut children, false);
                    child = c.next();
                }
            }
        }
    }
}
#[cfg(unix)]
pub(super) use crate::startup::globals_retired::need_diff_redraw;
pub const BUFFER_FULL_NAME: usize = reovim_base::typed_refs::buf::FULL_NAME.offset();

/// Parsed selector for `winnr([expr])` and `tabpagewinnr(tabnr [, arg])`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WinNrQuery {
    Current,
    Last,
    Prev,
    Neighbor {
        vertical: bool,
        backward: bool,
        count: i32,
    },
}

/// Pure Safe Rust parser for `winnr()`/`tabpagewinnr()` argument strings (`"$"`, `"#"`, `"[N]j|k|h|l"`).
/// Preserves C `strtol(..., 10)` leading-whitespace, sign, saturation, and no-digit fallback rules.
fn parse_winnr_query(bytes: &[u8]) -> Option<WinNrQuery> {
    if bytes == b"$" {
        return Some(WinNrQuery::Last);
    }
    if bytes == b"#" {
        return Some(WinNrQuery::Prev);
    }
    let ws = bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .count();
    let (neg, digit_start) = match bytes.get(ws) {
        Some(b'+') => (false, ws + 1),
        Some(b'-') => (true, ws + 1),
        _ => (false, ws),
    };
    let mut digit_end = digit_start;
    while digit_end < bytes.len() && bytes[digit_end].is_ascii_digit() {
        digit_end += 1;
    }
    let (count, tail) = if digit_end == digit_start {
        (1, bytes)
    } else {
        let mut acc: i64 = 0;
        for &b in &bytes[digit_start..digit_end] {
            let d = i64::from(b - b'0');
            acc = if neg {
                acc.saturating_mul(10).saturating_sub(d)
            } else {
                acc.saturating_mul(10).saturating_add(d)
            };
        }
        ((acc as i32).max(1), &bytes[digit_end..])
    };
    match tail {
        b"j" => Some(WinNrQuery::Neighbor {
            vertical: true,
            backward: false,
            count,
        }),
        b"k" => Some(WinNrQuery::Neighbor {
            vertical: true,
            backward: true,
            count,
        }),
        b"h" => Some(WinNrQuery::Neighbor {
            vertical: false,
            backward: true,
            count,
        }),
        b"l" => Some(WinNrQuery::Neighbor {
            vertical: false,
            backward: false,
            count,
        }),
        _ => None,
    }
}

/// Pure Safe Rust resolution of a `WinNrQuery` to its 1-based window number in `tp`.
fn resolve_winnr_live(tp: reovim_base::typed_refs::LiveTabpage<'_>, query: WinNrQuery) -> i32 {
    let is_curtab = host::curtab_live() == Some(tp);
    let current = if is_curtab {
        host::curwin_live()
    } else {
        tp.current_win()
    };
    let target = match query {
        WinNrQuery::Current => {
            let Some(win) = current else {
                return 0;
            };
            if !win_has_winnr_live(win, tp) {
                return 0;
            }
            win
        }
        WinNrQuery::Last => {
            let last = if is_curtab {
                host::lastwin_live()
            } else {
                tp.last_win()
            };
            let Some(win) = last else {
                return 0;
            };
            win
        }
        WinNrQuery::Prev => {
            let prev = if is_curtab {
                host::prevwin_live()
            } else {
                tp.prev_win()
            };
            let Some(win) = prev else {
                return 0;
            };
            win
        }
        WinNrQuery::Neighbor {
            vertical,
            backward,
            count,
        } => {
            let Some(win) = current else {
                return 0;
            };
            let found = if vertical {
                frame::neighbor_frame_live::<true>(tp, win, backward, count)
            } else {
                frame::neighbor_frame_live::<false>(tp, win, backward, count)
            };
            let Some(found_win) = found else {
                return 0;
            };
            found_win
        }
    };
    let mut nr = 0;
    let mut cur = first_win_live(tp);
    while let Some(wp) = cur {
        nr += i32::from(win_has_winnr_live(wp, tp));
        if wp == target {
            return nr;
        }
        cur = wp.next();
    }
    0
}

/// Pure Safe Rust `winnr()`/`tabpagewinnr()` resolver for a live tabpage and optional selector arg.
fn get_winnr_live(tp: reovim_base::typed_refs::LiveTabpage<'_>, arg: Option<ValueRef<'_>>) -> i32 {
    let query = match arg {
        None => WinNrQuery::Current,
        Some(val) => {
            let mut buffer = [0u8; 65];
            let Some(s) = val.str_bytes(&mut buffer) else {
                return 0;
            };
            let Some(parsed) = parse_winnr_query(s) else {
                host::error(0, core::str::from_utf8(s).unwrap_or(""));
                return 0;
            };
            parsed
        }
    };
    resolve_winnr_live(tp, query)
}
/// Builds a `getwininfo()` dictionary entry for a live window.
fn get_win_info_live(
    wp: reovim_base::typed_refs::LiveWindow<'_>,
    tab: i16,
    win: i16,
) -> Option<DictMut<'static>> {
    let mut d = DictMut::alloc()?;
    host::validate_botline_win_live(wp);
    // SAFETY: `wp` is a liveness-validated `win_T` on the editor main thread.
    let textoff = unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_win_col_off(wp.as_ptr()) };
    d.add_number(b"tabnr", i64::from(tab));
    d.add_number(b"winnr", i64::from(win));
    d.add_number(b"winid", i64::from(wp.handle()));
    d.add_number(b"height", i64::from(wp.view_height()));
    d.add_number(b"status_height", i64::from(wp.status_height()));
    d.add_number(b"winrow", i64::from(wp.row() + 1));
    d.add_number(b"topline", i64::from(wp.topline()));
    d.add_number(b"botline", i64::from(wp.botline() - 1));
    d.add_number(b"leftcol", i64::from(wp.leftcol()));
    d.add_number(b"winbar", i64::from(wp.bar_height()));
    d.add_number(b"width", i64::from(wp.view_width()));
    d.add_number(b"wincol", i64::from(wp.col() + 1));
    let (bufnr, terminal, quick) = if let Some(buf) = wp.buffer() {
        (
            buf.number(),
            host::buffer_type_live(buf, true),
            host::buffer_type_live(buf, false),
        )
    } else {
        (0, false, false)
    };
    d.add_number(b"bufnr", i64::from(bufnr));
    d.add_number(b"textoff", i64::from(textoff));
    d.add_number(b"terminal", i64::from(terminal));
    d.add_number(b"quickfix", i64::from(quick));
    d.add_number(
        b"loclist",
        i64::from(quick && !wp.read(reovim_base::typed_refs::win::LLIST_REF).is_null()),
    );
    d.add_vars(b"variables", wp);
    Some(d)
}

fn get_win_info_ptr(
    wp: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    tab: i16,
    win: i16,
) -> *mut Dict {
    wp.and_then(|live_wp| get_win_info_live(live_wp, tab, win))
        .map_or(ptr::null_mut(), DictMut::into_raw)
}
export!(live_win reovim_get_win_info, get_win_info_ptr, (tab: i16, win: i16) -> *mut Dict);
/// Pure Safe Rust builder for a `gettabinfo()` dictionary entry.
fn get_tabpage_info_live(
    tp: reovim_base::typed_refs::LiveTabpage<'_>,
    index: i32,
) -> Option<DictMut<'static>> {
    let mut d = DictMut::alloc()?;
    d.add_number(b"tabnr", i64::from(index));
    d.add_new_list(b"windows", -2, |list| {
        let mut wp = first_win_live(tp);
        while let Some(win) = wp {
            list.append_number(i64::from(win.handle()));
            wp = win.next();
        }
    });
    d.add_vars(b"variables", tp);
    Some(d)
}

fn f_gettabinfo(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut list) = ret.alloc_list(if args.is_empty() { 1 } else { -2 }) else {
        return;
    };
    let target = match args.get(0) {
        None => None,
        Some(arg) => {
            let Some(t) = find_tabpage_live(arg.number_strict() as i32) else {
                return;
            };
            Some(t)
        }
    };
    let mut tp = host::firsttab_live();
    let mut nr = 0;
    while let Some(live_tp) = tp {
        nr += 1;
        if target.is_none() || target == Some(live_tp) {
            if let Some(d) = get_tabpage_info_live(live_tp, nr) {
                list.append_dict(d);
            }
            if target.is_some() {
                return;
            }
        }
        tp = live_tp.next();
    }
}
export!(eval reovim_f_gettabinfo, f_gettabinfo);
fn f_getwininfo(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut list) = ret.alloc_list(-2) else {
        return;
    };
    let target = args.get(0).map(|v| v.number_or_zero() as i32);
    let mut tp = host::firsttab_live();
    let mut tab = 0i16;
    while let Some(live_tp) = tp {
        tab = tab.wrapping_add(1);
        let mut win = 0i16;
        let mut wp = first_win_live(live_tp);
        while let Some(live_wp) = wp {
            let visible = win_has_winnr_live(live_wp, live_tp);
            win = win.wrapping_add(i16::from(visible));
            if target.is_none_or(|id| live_wp.handle() == id) {
                if let Some(d) = get_win_info_live(live_wp, tab, if visible { win } else { 0 }) {
                    list.append_dict(d);
                }
                if target.is_some() {
                    return;
                }
            }
            wp = live_wp.next();
        }
        tp = live_tp.next();
    }
}
export!(eval reovim_f_getwininfo, f_getwininfo);
fn f_tabpagenr(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let n = match args.get(0) {
        None => tabpage_index(host::curtab_live().map_or(ptr::null_mut(), |tp| tp.as_ptr())),
        Some(arg) => {
            let mut buffer = [0u8; 65];
            match arg.str_bytes(&mut buffer) {
                None => 0,
                Some(b"$") => tabpage_index(ptr::null_mut()) - 1,
                Some(b"#") => {
                    let last = host::lastused_tabpage_ptr();
                    if frame::valid_tabpage(last) {
                        tabpage_index(last)
                    } else {
                        0
                    }
                }
                Some(other) => {
                    host::error(0, core::str::from_utf8(other).unwrap_or(""));
                    0
                }
            }
        }
    };
    ret.set_number(i64::from(n));
}
export!(eval reovim_f_tabpagenr, f_tabpagenr);
fn f_tabpagewinnr(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let n = find_tabpage_live(args.number_or_zero(0) as i32)
        .map_or(0, |tp| get_winnr_live(tp, args.get(1)));
    ret.set_number(i64::from(n));
}
export!(eval reovim_f_tabpagewinnr, f_tabpagewinnr);
fn f_win_findbuf(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    if let Some(mut list) = ret.alloc_list(-2) {
        win_findbuf_live(args.get(0), &mut list);
    }
}
export!(eval reovim_f_win_findbuf, f_win_findbuf);
fn f_win_getid(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let nr = args.get(0).map(|v| v.number_or_zero() as i32);
    let tab_nr = if nr.is_some() {
        args.get(1).map(|v| v.number_or_zero() as i32)
    } else {
        None
    };
    ret.set_number(i64::from(win_getid_live(nr, tab_nr)));
}
export!(eval reovim_f_win_getid, f_win_getid);
fn f_win_id2win(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(i64::from(win_id2win_live(args.number_or_zero(0) as i32)));
}
export!(eval reovim_f_win_id2win, f_win_id2win);
fn f_win_id2tabwin(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let (tab, win) = win_get_tabwin_live(args.number_or_zero(0) as i32);
    if let Some(mut l) = ret.alloc_list(2) {
        l.append_number(i64::from(tab));
        l.append_number(i64::from(win));
    }
}
export!(eval reovim_f_win_id2tabwin, f_win_id2tabwin);
fn f_win_gotoid(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let id = args.number_or_zero(0) as i32;
    if host::curwin_live().is_some_and(|w| w.handle() == id) {
        ret.set_number(1);
        return;
    }
    if host::locked() {
        return;
    }
    if let Some((wp, tp)) = win_id_to_live(id) {
        if host::visual_active_val() && wp.buffer() != host::curbuf_live() {
            // SAFETY: Ends visual mode on the editor main thread before switching buffers.
            unsafe {
                crate::value::window::eval_retired::end_visual_mode();
            }
        }
        crate::value::window::frame::goto_tabpage_win_live(tp, wp);
        ret.set_number(1);
    }
}
export!(eval reovim_f_win_gotoid, f_win_gotoid);

fn drag_window(args: EvalArgs<'_>, ret: &mut ValueMut<'_>, status: bool) {
    ret.set_number(0);
    let Some(wp) = find_win_by_nr_or_id_live(args.get(0)) else {
        return;
    };
    if wp.is_floating() {
        return;
    }
    if !host::curtab_live().is_some_and(|tp| tabpage_win_valid_live(tp, wp.raw())) {
        host::error(1, "");
        return;
    }
    let offset = args.number_or_zero(1) as i32;
    if status {
        frame::win_drag_status_line(Some(wp), offset);
    } else {
        frame::win_drag_vsep_line(Some(wp), offset);
    }
    ret.set_number(1);
}
fn f_win_move_separator(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    drag_window(args, ret, false);
}
export!(eval reovim_f_win_move_separator, f_win_move_separator);
fn f_win_move_statusline(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    drag_window(args, ret, true);
}
export!(eval reovim_f_win_move_statusline, f_win_move_statusline);
fn f_win_screenpos(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut list) = ret.alloc_list(2) else {
        return;
    };
    let (row, col) = match find_win_by_nr_or_id_live(args.get(0)) {
        Some(wp) => (i64::from(wp.row() + 1), i64::from(wp.col() + 1)),
        None => (0, 0),
    };
    list.append_number(row);
    list.append_number(col);
}
export!(eval reovim_f_win_screenpos, f_win_screenpos);
/// Window classification inputs for `win_gettype()`.
#[derive(Debug, Clone, Copy, Default)]
struct WindowTypeFlags {
    exists: bool,
    is_autocmd: bool,
    is_preview: bool,
    is_floating: bool,
    is_command: bool,
    is_quickfix_buf: bool,
    has_llist: bool,
}

/// Pure Safe Rust classifier for `win_gettype()` labels, preserving Neovim's precedence order.
fn classify_window_type(flags: WindowTypeFlags) -> Option<&'static CStr> {
    if !flags.exists {
        Some(c"unknown")
    } else if flags.is_autocmd {
        Some(c"autocmd")
    } else if flags.is_preview {
        Some(c"preview")
    } else if flags.is_floating {
        Some(c"popup")
    } else if flags.is_command {
        Some(c"command")
    } else if flags.is_quickfix_buf {
        Some(if flags.has_llist {
            c"loclist"
        } else {
            c"quickfix"
        })
    } else {
        None
    }
}

fn f_win_gettype(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
    let wp = match args.get(0) {
        None => host::curwin_live(),
        Some(arg) => find_win_by_nr_or_id_live(Some(arg)),
    };
    let flags = if let Some(win) = wp {
        let is_quickfix_buf = win
            .buffer()
            .is_some_and(|b| host::buffer_type_live(b, false));
        let is_command = win.as_ptr() == host::command_win_ptr();
        let is_autocmd = host::is_window_aucmd(win);
        WindowTypeFlags {
            exists: true,
            is_autocmd,
            is_preview: win.read(reovim_base::typed_refs::win::PREVIEW) != 0,
            is_floating: win.is_floating(),
            is_command,
            is_quickfix_buf,
            has_llist: !win.read(reovim_base::typed_refs::win::LLIST_REF).is_null(),
        }
    } else {
        WindowTypeFlags::default()
    };
    if let Some(s) = classify_window_type(flags) {
        ret.set_bytes(s.to_bytes());
    }
}
export!(eval reovim_f_win_gettype, f_win_gettype);
fn window_metric(
    args: EvalArgs<'_>,
    ret: &mut ValueMut<'_>,
    pick: impl FnOnce(reovim_base::typed_refs::LiveWindow<'_>) -> Option<i32>,
) {
    let val = find_win_by_nr_or_id_live(args.get(0))
        .and_then(pick)
        .unwrap_or(-1);
    ret.set_number(i64::from(val));
}
fn f_winbufnr(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    window_metric(args, ret, |wp| wp.buffer().map(|b| b.number()));
}
export!(eval reovim_f_winbufnr, f_winbufnr);
fn f_winheight(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    window_metric(args, ret, |wp| Some(wp.view_height()));
}
export!(eval reovim_f_winheight, f_winheight);
fn f_winwidth(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    window_metric(args, ret, |wp| Some(wp.view_width()));
}
export!(eval reovim_f_winwidth, f_winwidth);
fn current_win_screen_coord(is_row: bool) -> i64 {
    let Some(wp) = host::curwin_live() else {
        return 1;
    };
    // SAFETY: `wp` is the live current window on the editor main thread.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(wp.as_ptr()) };
    let val = if is_row {
        wp.read(reovim_base::typed_refs::win::WROW)
    } else {
        wp.read(reovim_base::typed_refs::win::WCOL)
    };
    i64::from(val + 1)
}
fn f_wincol(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(current_win_screen_coord(false));
}
export!(eval reovim_f_wincol, f_wincol);
fn f_winline(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(current_win_screen_coord(true));
}
export!(eval reovim_f_winline, f_winline);
fn f_winnr(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let n = host::curtab_live().map_or(0, |tp| get_winnr_live(tp, args.get(0)));
    ret.set_number(i64::from(n));
}
export!(eval reovim_f_winnr, f_winnr);
fn f_winlayout(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut l) = ret.alloc_list(2) else {
        return;
    };
    let tp = match args.get(0) {
        None => host::curtab_live(),
        Some(arg) => find_tabpage_live(arg.number_or_zero() as i32),
    };
    if let Some(fr) = tp.and_then(|t| t.frame()) {
        get_framelayout_live(fr, &mut l, true);
    }
}
export!(eval reovim_f_winlayout, f_winlayout);
/// Pure Safe Rust formatter for `winrestcmd()`, duplicating the command sequence as Neovim does.
fn format_winrestcmd(dims: impl IntoIterator<Item = (i32, i32)>) -> String {
    use core::fmt::Write;
    let mut text = String::new();
    for (idx, (height, width)) in dims.into_iter().enumerate() {
        let n = (idx + 1) as i32;
        let _ = write!(text, "{n}resize {height}|vert {n}resize {width}|");
    }
    text.extend_from_within(..);
    text
}

/// Pure Safe Rust `winrestcmd()` collector over the current tabpage's numbered windows.
fn build_winrestcmd_live() -> String {
    let Some(curtab) = host::curtab_live() else {
        return String::new();
    };
    let mut dims = Vec::new();
    let mut cur = host::firstwin_live();
    while let Some(wp) = cur {
        if win_has_winnr_live(wp, curtab) {
            dims.push((wp.height(), wp.width()));
        }
        cur = wp.next();
    }
    format_winrestcmd(dims)
}

fn f_winrestcmd(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let text = build_winrestcmd_live();
    ret.set_bytes(text.as_bytes());
}
export!(eval reovim_f_winrestcmd, f_winrestcmd);
/// Pure Safe Rust clamp for `winrestview()` topline bounds (`1..=max_lines`, or `0` if `max_lines <= 0`).
fn clamp_topline(topline: i32, max_lines: i32) -> i32 {
    let clamped = if topline <= 0 { 1 } else { topline };
    clamped.min(max_lines)
}

fn f_winsaveview(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut d) = ret.alloc_dict() else {
        return;
    };
    let Some(wp) = host::curwin_live() else {
        return;
    };
    let pos = wp.read(reovim_base::typed_refs::win::CURSOR);
    d.add_number(b"lnum", i64::from(pos.line));
    d.add_number(b"col", i64::from(pos.col));
    d.add_number(b"coladd", i64::from(pos.extra));
    // SAFETY: Editor main-thread cursor-want refresh.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant() };
    d.add_number(
        b"curswant",
        i64::from(wp.read(reovim_base::typed_refs::win::CURSWANT)),
    );
    d.add_number(b"topline", i64::from(wp.topline()));
    d.add_number(b"topfill", i64::from(wp.topfill()));
    d.add_number(b"leftcol", i64::from(wp.leftcol()));
    d.add_number(b"skipcol", i64::from(wp.skipcol()));
}
export!(eval reovim_f_winsaveview, f_winsaveview);

fn f_winrestview(args: EvalArgs<'_>, _ret: &mut ValueMut<'_>) {
    use reovim_base::typed_refs::win;
    let Some(d) = args.check_dict(0) else {
        return;
    };
    let Some(mut wp) = host::curwin_live_mut() else {
        return;
    };
    let mut pos = wp.read(win::CURSOR);
    let mut cursor_dirty = false;
    if let Some(n) = d.get_number(b"lnum") {
        pos.line = n as i32;
        cursor_dirty = true;
    }
    if let Some(n) = d.get_number(b"col") {
        pos.col = n as i32;
        cursor_dirty = true;
    }
    if let Some(n) = d.get_number(b"coladd") {
        pos.extra = n as i32;
        cursor_dirty = true;
    }
    if cursor_dirty {
        wp.write(win::CURSOR, pos);
    }
    if let Some(n) = d.get_number(b"curswant") {
        wp.write(win::CURSWANT, n as i32);
        wp.write(win::SET_CURSWANT, 0);
    }
    if let Some(n) = d.get_number(b"topline") {
        // SAFETY: `wp` is the live current window on the editor main thread.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(wp.as_ptr(), n as i32) };
    }
    if let Some(n) = d.get_number(b"topfill") {
        wp.write(win::TOPFILL, n as i32);
    }
    if let Some(n) = d.get_number(b"leftcol") {
        wp.write(win::LEFTCOL, n as i32);
    }
    if let Some(n) = d.get_number(b"skipcol") {
        wp.write(win::SKIPCOL, n as i32);
    }
    let w_ptr = wp.as_ptr();
    let height = wp.read(win::HEIGHT);
    let width = wp.read(win::WIDTH);
    host::check_cursor_live(wp.as_ref());
    win_new_height_live(&mut wp, height);
    win_new_width_live(&mut wp, width);
    // SAFETY: `w_ptr` is the live current window on the editor main thread.
    unsafe {
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(w_ptr);
    }
    if let (Some(mut curwin), Some(curbuf)) = (host::curwin_live_mut(), host::curbuf_live()) {
        let clamped = clamp_topline(curwin.read(win::TOPLINE), curbuf.line_count());
        curwin.write(win::TOPLINE, clamped);
        // SAFETY: `curwin` is the live current window on the editor main thread.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(curwin.as_ptr(), true) };
    }
}
export!(eval reovim_f_winrestview, f_winrestview);
// DEFAULT_MAXPATHL in the pinned editor; unusual larger host paths use heap storage.
#[repr(C)]
struct ExecuteContext {
    window: *mut c_void,
    position: reovim_base::Position,
    cwd: [u8; 4096],
    status: i32,
    acd: bool,
    short_name: *mut u8,
    switch: SwitchWin,
}

impl Default for ExecuteContext {
    fn default() -> Self {
        Self {
            window: ptr::null_mut(),
            position: reovim_base::Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            cwd: [0; 4096],
            status: 0,
            acd: false,
            short_name: ptr::null_mut(),
            switch: SwitchWin::default(),
        }
    }
}

#[repr(C)]
pub struct SwitchWin {
    window: *mut c_void,
    tab: *mut c_void,
    same: bool,
    visual: bool,
}

impl Default for SwitchWin {
    fn default() -> Self {
        Self {
            window: ptr::null_mut(),
            tab: ptr::null_mut(),
            same: false,
            visual: false,
        }
    }
}
/// Safe kernel switching the active window/tabpage without blocking window autocommands.
fn switch_win_noblock_live(
    s: &mut SwitchWin,
    target_win: Option<WindowRef>,
    target_tab: Option<LiveTabpage<'_>>,
    no_display: bool,
) -> i32 {
    *s = SwitchWin::default();
    let cur_win_ptr = host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    s.window = cur_win_ptr;
    if target_win.map_or(ptr::null_mut(), WindowRef::as_ptr) == cur_win_ptr {
        s.same = true;
    } else {
        s.visual = host::visual_active_val();
        host::set_visual_active(false);
    }
    if let Some(tab) = target_tab {
        s.tab = host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
        if no_display {
            if let Some(mut cur_tab) = host::curtab_live_mut() {
                unuse_tabpage_live(&mut cur_tab);
            }
            use_tabpage_live(Some(tab));
        } else {
            host::goto_tabpage_live(tab, false, false);
        }
    }
    let Some(live_w) = target_win
        .and_then(|wref| host::curtab_live().and_then(|tp| find_tabpage_win_live(tp, wref)))
    else {
        return 0;
    };
    host::set_current_win_and_buf(live_w);
    1
}

fn switch_win_live(
    s: &mut SwitchWin,
    target_win: Option<WindowRef>,
    target_tab: Option<LiveTabpage<'_>>,
    no_display: bool,
) -> i32 {
    crate::value::window::eval_retired::reovim_window_block(true);
    switch_win_noblock_live(s, target_win, target_tab, no_display)
}
export!(switch_win reovim_switch_win_noblock, switch_win_noblock_live);
export!(switch_win reovim_switch_win, switch_win_live);

/// Safe kernel restoring the window/tabpage saved by `switch_win_noblock_live`.
pub(super) fn restore_win_noblock_live(s: &mut SwitchWin, no_display: bool) {
    if let Some(target_tab) = TabpageRef::from_raw(s.tab)
        && let Some(tab) = host::tabpages_live_iter().find(|t| t.raw() == target_tab)
    {
        if no_display {
            let saved = host::curtab_live().expect("live curtab").read(tab::CURRENT);
            if let Some(mut cur_tab) = host::curtab_live_mut() {
                unuse_tabpage_live(&mut cur_tab);
                cur_tab.write(tab::CURRENT, saved);
            }
            use_tabpage_live(Some(tab));
        } else {
            host::goto_tabpage_live(tab, false, false);
        }
    }
    if !s.same {
        host::set_visual_active(s.visual);
    }
    if let Some(live_w) = WindowRef::from_raw(s.window)
        .and_then(|wref| host::curtab_live().and_then(|tp| find_tabpage_win_live(tp, wref)))
    {
        host::set_current_win_and_buf(live_w);
    }
}

fn restore_win_live(s: &mut SwitchWin, no_display: bool) {
    restore_win_noblock_live(s, no_display);
    crate::value::window::eval_retired::reovim_window_block(false);
}
export!(switch_win_restore reovim_restore_win_noblock, restore_win_noblock_live);
export!(switch_win_restore reovim_restore_win, restore_win_live);

/// Pure Safe Rust prefix slice up to the first NUL byte in a fixed C buffer.
fn c_bytes(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

/// Safe kernel preparing `ctx` and switching to `(target_win, target_tab)` for `win_execute()`.
fn win_execute_before_live(
    ctx: &mut ExecuteContext,
    target_win: LiveWindow<'_>,
    target_tab: LiveTabpage<'_>,
) -> bool {
    ctx.window = target_win.as_ptr();
    ctx.position = target_win.read(win::CURSOR);
    ctx.status = 0;
    ctx.acd = false;
    ctx.short_name = ptr::null_mut();
    let cur_win = host::curwin_live().expect("live curwin");
    let cur_tab = host::curtab_live().expect("live curtab");
    if cur_win != target_win
        && (!cur_win.read(win::LOCALDIR).is_null()
            || !target_win.read(win::LOCALDIR).is_null()
            || (cur_tab != target_tab
                && (!cur_tab.read(tab::LOCALDIR).is_null()
                    || !target_tab.read(tab::LOCALDIR).is_null()))
            || host::acd_val())
    {
        ctx.status = host::dirname_buf(&mut ctx.cwd);
    }
    if ctx.status == 1 && host::acd_val() {
        let cur_buf = host::curbuf_live().expect("live curbuf");
        let short = cur_buf.read(buf::SFNAME);
        if !short.is_null() && cur_buf.read(buf::FNAME) == short {
            ctx.short_name = duplicate_bytes(cur_buf.read_cstr_bytes(buf::SFNAME));
        }
        host::autochdir();
        let mut autocwd = vec![0u8; ctx.cwd.len()];
        if host::dirname_buf(&mut autocwd) == 1 {
            ctx.acd = c_bytes(&ctx.cwd) == c_bytes(&autocwd);
        }
    }
    if switch_win_noblock_live(
        &mut ctx.switch,
        Some(target_win.raw()),
        Some(target_tab),
        true,
    ) == 1
    {
        if let Some(cur_win) = host::curwin_live() {
            host::check_cursor_live(cur_win);
        }
        true
    } else {
        false
    }
}

/// # Safety
/// `args` must be writable `ExecuteContext` storage, and `wp`/`tp` live editor pointers.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_win_execute_before(
    args: *mut c_void,
    wp: *mut c_void,
    tp: *mut c_void,
) -> bool {
    // SAFETY: Caller passes writable `ExecuteContext` storage and live `wp`/`tp` on the main thread.
    let (ctx, target_win, target_tab) = unsafe {
        (
            &mut *args.cast::<ExecuteContext>(),
            LiveWindow::from_raw(wp).expect("live target win"),
            LiveTabpage::from_raw(tp).expect("live target tab"),
        )
    };
    win_execute_before_live(ctx, target_win, target_tab)
}

/// Safe kernel restoring state saved by `win_execute_before_live`.
fn win_execute_after_live(ctx: &mut ExecuteContext) {
    restore_win_noblock_live(&mut ctx.switch, true);
    let saved = ctx.short_name;
    if ctx.acd {
        // SAFETY: `saved` is null or an owned `xmemdupz` copy from `win_execute_before_live`.
        unsafe {
            crate::allocation::xfree(saved.cast());
        }
        host::autochdir();
    } else if ctx.status == 1 {
        if let Ok(cwd) = core::ffi::CStr::from_bytes_until_nul(&ctx.cwd) {
            host::chdir(cwd);
        }
        if !saved.is_null() {
            let mut cur_buf = host::curbuf_live_mut().expect("live curbuf");
            // SAFETY: Replacing the owned `b_sfname`/`b_fname` allocation with `saved`.
            unsafe {
                crate::allocation::xfree(cur_buf.read(buf::SFNAME).cast());
            }
            cur_buf.write(buf::SFNAME, saved);
            cur_buf.write(buf::FNAME, saved);
        }
    }
    if let Some(wref) = WindowRef::from_raw(ctx.window)
        && let Some(mut cur_tab) = host::curtab_live_mut()
        && let Some(mut win_mut) = find_tabpage_win_live_mut(&mut cur_tab, wref)
    {
        let old = ctx.position;
        let now = win_mut.read(win::CURSOR);
        if (old.line, old.col, old.extra) != (now.line, now.col, now.extra) {
            win_mut.write(win::REDR_STATUS, true);
        }
    }
    if let Some(cur_win) = host::curwin_live() {
        host::check_cursor_live(cur_win);
    }
    if host::visual_active_val()
        && let Some(cur_buf) = host::curbuf_live()
    {
        // SAFETY: `cur_buf` is the live current buffer and `host::visual()` is a valid editor global.
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos(cur_buf.as_ptr(), host::visual());
        }
    }
}

/// # Safety
/// `args` must point to an `ExecuteContext` initialized by `reovim_win_execute_before`.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_win_execute_after(args: *mut c_void) {
    // SAFETY: Caller passes an `ExecuteContext` initialized by `reovim_win_execute_before`.
    let ctx = unsafe { &mut *args.cast::<ExecuteContext>() };
    win_execute_after_live(ctx);
}
/// Pure Safe Rust flag encoder for `win_splitmove()` option dictionary.
fn encode_splitmove_flags(vertical: bool, rightbelow: Option<bool>) -> i32 {
    let mut flags = if vertical { 2 } else { 0 };
    if let Some(rb) = rightbelow {
        flags |= if rb { 0x40 } else { 0x80 };
    }
    flags
}

fn f_win_execute(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
    let id = args.number_or_zero(0) as i32;
    let Some((wp, tp)) = win_id_to_live(id) else {
        return;
    };
    let mut local = ExecuteContext::default();
    if win_execute_before_live(&mut local, wp, tp) {
        // SAFETY: `args` and `ret` are valid builtin slots on the editor main thread.
        unsafe {
            eval_retired::execute_common(args.as_ptr(), ret.as_ptr(), 1);
        }
    }
    win_execute_after_live(&mut local);
}
export!(eval reovim_f_win_execute, f_win_execute);

/// Switches focus to a validated live window on the editor main thread.
#[inline]
fn goto_window_live(win: reovim_base::typed_refs::LiveWindow<'_>) {
    crate::value::window::frame::win_goto(Some(win));
}

fn f_win_splitmove(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let wp = find_win_by_nr_or_id_live(args.get(0));
    let target = find_win_by_nr_or_id_live(args.get(1));
    let old = host::curwin_live();
    let curtab = host::curtab_live();
    ret.set_number(-1);
    let (Some(wp), Some(target), Some(curtab)) = (wp, target, curtab) else {
        host::error(2, "");
        return;
    };
    if wp == target
        || !tabpage_win_valid_live(curtab, wp.raw())
        || !tabpage_win_valid_live(curtab, target.raw())
        || target.is_floating()
    {
        host::error(2, "");
        return;
    }
    let (flags, size) = if args.get(2).is_some() {
        let Some(d) = args.check_dict(2) else {
            return;
        };
        let vertical = d.get_number_or(b"vertical", 0) != 0;
        let rightbelow = d.get_number(b"rightbelow").map(|v| v != 0);
        let size = d.get_number_or(b"size", 0) as i32;
        (encode_splitmove_flags(vertical, rightbelow), size)
    } else {
        (0, 0)
    };
    let disallowed = host::is_window_aucmd(wp)
        || host::locked()
        || crate::value::window::frame::check_split_disallowed_live(Some(wp)) == 0;
    if disallowed {
        return;
    }
    if host::curwin_live() != Some(target) {
        goto_window_live(target);
    }
    if host::curwin_live() == Some(target)
        && let Some(mut cur_tab) = host::curtab_live_mut()
        && let Some(wp_mut) = find_tabpage_win_live_mut(&mut cur_tab, wp.raw())
    {
        if crate::value::window::frame::win_splitmove(Some(wp_mut), size, flags) == 1 {
            ret.set_number(0);
        }
    } else {
        host::error(3, "");
    }
    if let Some(old_win) = old
        && host::curwin_live() != Some(old_win)
        && host::curtab_live().is_some_and(|tp| tabpage_win_valid_live(tp, old_win.raw()))
    {
        goto_window_live(old_win);
    }
}
export!(eval reovim_f_win_splitmove, f_win_splitmove);
fn f_getcmdwintype(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let bytes = [reovim_base::editor_globals::cmdwin_type() as u8];
    ret.set_bytes(&bytes);
}
export!(eval reovim_f_getcmdwintype, f_getcmdwintype);
fn f_getwinpos(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    if let Some(mut l) = ret.alloc_list(2) {
        l.append_number(-1);
        l.append_number(-1);
    }
}
export!(eval reovim_f_getwinpos, f_getwinpos);
fn f_getwinposx(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(-1);
}
export!(eval reovim_f_getwinposx, f_getwinposx);
fn f_getwinposy(_args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(-1);
}
export!(eval reovim_f_getwinposy, f_getwinposy);
fn tabpage_win_valid_raw(
    live_tp: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
    win: *mut c_void,
) -> bool {
    let (Some(live_tp), Some(target_win)) = (live_tp, WindowRef::from_raw(win)) else {
        return false;
    };
    tabpage_win_valid_live(live_tp, target_win)
}
export!(live_tab reovim_tabpage_win_valid, tabpage_win_valid_raw, (win: *mut c_void) -> bool);
use reovim_tabpage_win_valid as tabpage_win_valid;
fn win_find_by_handle(id: i32) -> *mut c_void {
    let mut cur = host::firstwin_live();
    while let Some(wp) = cur {
        if wp.handle() == id {
            return wp.as_ptr();
        }
        cur = wp.next();
    }
    ptr::null_mut()
}
pub fn reovim_win_find_by_handle(id: i32) -> *mut c_void {
    win_find_by_handle(id)
}
fn win_count() -> i32 {
    host::windows_iter().count() as i32
}
pub fn reovim_win_count() -> i32 {
    win_count()
}
fn one_window_live(
    live_win: reovim_base::typed_refs::LiveWindow<'_>,
    tp: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> bool {
    let first = match tp {
        None => host::firstwin_live(),
        Some(tab) => tab.first_win(),
    };
    first == Some(live_win)
        && live_win
            .next()
            .is_none_or(reovim_base::typed_refs::LiveWindow::is_floating)
}
/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
fn one_window_opt(
    live_win: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    live_tp: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> bool {
    live_win.is_some_and(|w| one_window_live(w, live_tp))
}
export!(live_win_opt_tab reovim_one_window, one_window_opt);
use reovim_one_window as one_window;
pub(super) fn frame2win_live(
    mut fr: reovim_base::typed_refs::LiveFrame<'_>,
) -> Option<reovim_base::typed_refs::LiveWindow<'_>> {
    loop {
        if let Some(wp) = fr.win() {
            return Some(wp);
        }
        fr = fr.child()?;
    }
}
/// Pure Safe Rust recursive search for `target` inside a live frame subtree.
fn frame_has_win_live(fr: reovim_base::typed_refs::LiveFrame<'_>, target: WindowRef) -> bool {
    if fr.is_leaf() {
        return fr.win().map(reovim_base::typed_refs::LiveWindow::raw) == Some(target);
    }
    let mut child = fr.child();
    while let Some(c) = child {
        if frame_has_win_live(c, target) {
            return true;
        }
        child = c.next();
    }
    false
}

/// Pure Safe Rust check whether `wp` sits at the bottom of its frame hierarchy.
pub(super) fn is_bottom_win_live(wp: reovim_base::typed_refs::LiveWindow<'_>) -> bool {
    let Some(mut fr) = wp.frame() else {
        return true;
    };
    while let Some(parent) = fr.parent() {
        if parent.layout() == Some(reovim_base::typed_refs::FrameLayout::Col) && fr.next().is_some()
        {
            return false;
        }
        fr = parent;
    }
    true
}

/// Pure Safe Rust check whether a frame subtree has fixed height (`HEIGHT = true`) or fixed width.
fn fixed_frame_live<const HEIGHT: bool>(fr: reovim_base::typed_refs::LiveFrame<'_>) -> bool {
    if let Some(wp) = fr.win() {
        return if HEIGHT {
            wp.fixheight()
        } else {
            wp.fixwidth()
        };
    }
    let any_layout = if HEIGHT {
        reovim_base::typed_refs::FrameLayout::Row
    } else {
        reovim_base::typed_refs::FrameLayout::Col
    };
    let any = fr.layout() == Some(any_layout);
    let mut child = fr.child();
    while let Some(c) = child {
        if fixed_frame_live::<HEIGHT>(c) == any {
            return any;
        }
        child = c.next();
    }
    !any
}

/// Pure Safe Rust sync of a leaf window's enclosing frame width to `w_width + w_vsep`.
pub(super) fn frame_fix_width_live(wp: &mut reovim_base::typed_refs::LiveWindowMut<'_>) {
    use reovim_base::typed_refs::{FrameTag, win};
    let width = wp.as_ref().width() + wp.as_ref().vsep();
    if let Some(mut fr) = wp.linked_mut::<FrameTag>(win::FRAME) {
        fr.set_width(width);
    }
}

/// Pure Safe Rust sync of a leaf window's enclosing frame height to `w_height + w_hsep + w_status_height`.
pub(super) fn frame_fix_height_live(wp: &mut reovim_base::typed_refs::LiveWindowMut<'_>) {
    use reovim_base::typed_refs::{FrameTag, win};
    let height = wp.as_ref().height() + wp.as_ref().hsep() + wp.as_ref().status_height();
    if let Some(mut fr) = wp.linked_mut::<FrameTag>(win::FRAME) {
        fr.set_height(height);
    }
}
pub(super) fn unuse_tabpage_live(tab_mut: &mut LiveTabpageMut<'_>) {
    tab_mut.write(
        tab::FRAME,
        host::topframe_live().map_or(ptr::null_mut(), LiveFrame::as_ptr),
    );
    tab_mut.write(
        tab::FIRST,
        host::firstwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
    );
    tab_mut.write(
        tab::LAST,
        host::lastwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
    );
    tab_mut.write(
        tab::CURRENT,
        host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
    );
}

fn unuse_tabpage_opt(tab_mut: Option<LiveTabpageMut<'_>>) {
    if let Some(mut tab_mut) = tab_mut {
        unuse_tabpage_live(&mut tab_mut);
    }
}
export!(live_tab_mut reovim_unuse_tabpage, unuse_tabpage_opt, () -> ());

pub(super) fn use_tabpage_live(live_tp: Option<LiveTabpage<'_>>) {
    host::set_current_tab(live_tp.map_or(ptr::null_mut(), LiveTabpage::as_ptr));
    if let Some(tp) = live_tp {
        host::set_topframe(tp.read(tab::FRAME));
        host::set_first_win(tp.read(tab::FIRST));
        host::set_last_win(tp.read(tab::LAST));
        host::set_current_win(tp.read(tab::CURRENT));
    }
}

export!(live_tab reovim_use_tabpage, use_tabpage_live, () -> ());
fn find_tabpage_live<'a>(n: i32) -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
    if n == 0 {
        return host::curtab_live();
    }
    let mut cur = host::firsttab_live();
    let mut i = 1;
    while let Some(tp) = cur {
        if i == n {
            return Some(tp);
        }
        i += 1;
        cur = tp.next();
    }
    None
}
fn find_tabpage(n: i32) -> *mut c_void {
    find_tabpage_live(n).map_or(ptr::null_mut(), |tp| tp.as_ptr())
}
pub fn reovim_find_tabpage(n: i32) -> *mut c_void {
    find_tabpage(n)
}
fn tabpage_index(target: *mut c_void) -> i32 {
    let target_ref = TabpageRef::from_raw(target);
    let mut i = 1;
    for tp in host::tabpages_iter() {
        if Some(tp) == target_ref {
            return i;
        }
        i += 1;
    }
    i
}
pub fn reovim_tabpage_index(target: *mut c_void) -> i32 {
    tabpage_index(target)
}
fn win_find_tabpage(target: *mut c_void) -> *mut c_void {
    let Some(target_win) = WindowRef::from_raw(target) else {
        return ptr::null_mut();
    };
    let mut tab_cur = host::firsttab_live();
    while let Some(tp) = tab_cur {
        let mut win_cur = first_win_live(tp);
        while let Some(wp) = win_cur {
            if wp.raw() == target_win {
                return tp.as_ptr();
            }
            win_cur = wp.next();
        }
        tab_cur = tp.next();
    }
    ptr::null_mut()
}
pub fn reovim_win_find_tabpage(target: *mut c_void) -> *mut c_void {
    win_find_tabpage(target)
}
/// Pure Safe Rust helper appending `fr_mut` immediately after `after_mut` in a sibling list.
fn frame_append_live(mut after_mut: LiveFrameMut<'_>, mut fr_mut: LiveFrameMut<'_>) {
    let after_ref = after_mut.raw();
    let fr_ref = fr_mut.raw();
    let next_ref = after_mut.as_ref().next().map(LiveFrame::raw);
    if let Some(mut next_mut) = after_mut.linked_mut::<FrameTag>(frame_field::NEXT) {
        next_mut.set_prev(Some(fr_ref));
    }
    fr_mut.set_next(next_ref);
    after_mut.set_next(Some(fr_ref));
    fr_mut.set_prev(Some(after_ref));
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_frame_append(after: *mut c_void, fr: *mut c_void) {
    // SAFETY: Caller guarantees `after` and `fr` are live writable `frame_T` on the main thread.
    let (Some(after_mut), Some(fr_mut)) =
        (unsafe { (LiveFrameMut::from_raw(after), LiveFrameMut::from_raw(fr)) })
    else {
        return;
    };
    frame_append_live(after_mut, fr_mut);
}

/// Pure Safe Rust helper inserting `fr_mut` immediately before `before_mut` in a sibling list.
fn frame_insert_live(mut before_mut: LiveFrameMut<'_>, mut fr_mut: LiveFrameMut<'_>) {
    let before_ref = before_mut.raw();
    let fr_ref = fr_mut.raw();
    let prev_ref = before_mut.as_ref().prev().map(LiveFrame::raw);
    fr_mut.set_next(Some(before_ref));
    fr_mut.set_prev(prev_ref);
    if let Some(mut prev_mut) = before_mut.linked_mut::<FrameTag>(frame_field::PREV) {
        prev_mut.set_next(Some(fr_ref));
    } else if let Some(mut parent_mut) = fr_mut.linked_mut::<FrameTag>(frame_field::PARENT) {
        parent_mut.set_child(Some(fr_ref));
    }
    before_mut.set_prev(Some(fr_ref));
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_frame_insert(before: *mut c_void, fr: *mut c_void) {
    // SAFETY: Caller guarantees `before` and `fr` are live writable `frame_T` on the main thread.
    let (Some(before_mut), Some(fr_mut)) =
        (unsafe { (LiveFrameMut::from_raw(before), LiveFrameMut::from_raw(fr)) })
    else {
        return;
    };
    frame_insert_live(before_mut, fr_mut);
}

/// Pure Safe Rust helper unlinking `fr_mut` from its sibling and parent links.
fn frame_remove_live(mut fr_mut: LiveFrameMut<'_>) {
    let prev_ref = fr_mut.as_ref().prev().map(LiveFrame::raw);
    let next_ref = fr_mut.as_ref().next().map(LiveFrame::raw);
    if let Some(mut prev_mut) = fr_mut.linked_mut::<FrameTag>(frame_field::PREV) {
        prev_mut.set_next(next_ref);
    } else if let Some(mut parent_mut) = fr_mut.linked_mut::<FrameTag>(frame_field::PARENT) {
        parent_mut.set_child(next_ref);
    }
    if let Some(mut next_mut) = fr_mut.linked_mut::<FrameTag>(frame_field::NEXT) {
        next_mut.set_prev(prev_ref);
    }
}

fn frame_remove_opt(fr: Option<LiveFrameMut<'_>>) {
    if let Some(fr_mut) = fr {
        frame_remove_live(fr_mut);
    }
}
export!(live_frame_mut reovim_frame_remove, frame_remove_opt, () -> ());
/// Pure Safe Rust cursor vertical fraction computation for `set_fraction`.
fn compute_window_fraction(wrow: i32, view_height: i32) -> Option<i32> {
    (view_height > 1).then(|| (wrow * FRACTION_MULT + FRACTION_MULT / 2) / view_height)
}

/// Pure Safe Rust `set_fraction` update on a live window.
pub(super) fn set_fraction_live(wp: &mut reovim_base::typed_refs::LiveWindowMut<'_>) {
    use reovim_base::typed_refs::win;
    let height = wp.read(win::VIEW_HEIGHT);
    let wrow = wp.read(win::WROW);
    if let Some(fraction) = compute_window_fraction(wrow, height) {
        wp.write(win::FRACTION, fraction);
    }
}

fn set_fraction_opt(live_win: Option<reovim_base::typed_refs::LiveWindowMut<'_>>) {
    if let Some(mut live_win) = live_win {
        set_fraction_live(&mut live_win);
    }
}
export!(live_win_mut reovim_set_fraction, set_fraction_opt, () -> ());

/// Pure Safe Rust lookup of the last non-floating window in `tp` (or current tabpage when `None`).
pub(super) fn lastwin_nofloating_live<'a>(tp: Option<LiveTabpage<'a>>) -> Option<LiveWindow<'a>> {
    let mut cur = match tp {
        None => host::lastwin_live(),
        Some(tab) => tab.last_win(),
    };
    while let Some(wp) = cur {
        if !wp.is_floating() {
            return Some(wp);
        }
        cur = wp.prev();
    }
    None
}

fn lastwin_nofloating_ptr(live_tp: Option<LiveTabpage<'_>>) -> *mut c_void {
    lastwin_nofloating_live(live_tp).map_or(ptr::null_mut(), LiveWindow::as_ptr)
}
export!(live_tab reovim_lastwin_nofloating, lastwin_nofloating_ptr, () -> *mut c_void);
use reovim_lastwin_nofloating as lastwin_nofloating;
/// Pure Safe Rust lookup of `(tabnr, winnr)` for window handle `id`.
fn win_get_tabwin_live(id: i32) -> (i32, i32) {
    let mut tab_cur = host::firsttab_live();
    let mut t = 1;
    while let Some(tp) = tab_cur {
        let mut win_cur = first_win_live(tp);
        let mut w = 1;
        while let Some(wp) = win_cur {
            let visible = win_has_winnr_live(wp, tp);
            if wp.handle() == id {
                return if visible { (t, w) } else { (0, 0) };
            }
            w += i32::from(visible);
            win_cur = wp.next();
        }
        tab_cur = tp.next();
        t += 1;
    }
    (0, 0)
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_win_get_tabwin(id: i32, tab: *mut i32, win: *mut i32) {
    let (t, w) = win_get_tabwin_live(id);
    // SAFETY: Caller provides writable `tab` and `win` out-pointers.
    unsafe {
        *tab = t;
        *win = w;
    }
}
fn check_can_set_curbuf_forceit(force: i32) -> bool {
    if force == 0
        && host::curwin_live().is_some_and(|w| w.read(reovim_base::typed_refs::win::FIXBUF) != 0)
    {
        host::winfixbuf_error();
        false
    } else {
        true
    }
}
pub fn reovim_check_can_set_curbuf_forceit(force: i32) -> bool {
    check_can_set_curbuf_forceit(force)
}
fn check_can_set_curbuf_disabled() -> bool {
    check_can_set_curbuf_forceit(0)
}
pub fn reovim_check_can_set_curbuf_disabled() -> bool {
    check_can_set_curbuf_disabled()
}
/// Allocates a freshly zeroed `frame_T` wrapped as a `LiveFrameMut`.
fn alloc_snapshot_frame() -> Option<LiveFrameMut<'static>> {
    // SAFETY: `FRAME_SIZE` matches `sizeof(frame_T)` and `xcalloc` returns zeroed memory (or null) on the main thread.
    unsafe { LiveFrameMut::from_raw(crate::allocation::xcalloc(1, FRAME_SIZE)) }
}

/// Deep-clones a live frame tree into a newly allocated snapshot `frame_T` root.
fn make_snapshot_rec_live(src: LiveFrame<'_>) -> *mut c_void {
    let Some(mut dst) = alloc_snapshot_frame() else {
        return ptr::null_mut();
    };
    let copy = dst.as_ptr();
    dst.write(frame_field::LAYOUT, src.layout_raw());
    dst.set_width(src.width());
    dst.set_height(src.height());
    if let Some(next) = src.next() {
        let next_copy = make_snapshot_rec_live(next);
        dst.write(frame_field::NEXT, next_copy);
    }
    if let Some(child) = src.child() {
        let child_copy = make_snapshot_rec_live(child);
        dst.write(frame_field::CHILD, child_copy);
    }
    if src.layout_raw() == 0
        && let (Some(src_win), Some(cur_win)) = (src.win(), host::curwin_live())
        && src_win.raw() == cur_win.raw()
    {
        dst.write(frame_field::WIN, cur_win.as_ptr());
    }
    copy
}

/// # Safety
/// `fr` must be null or a live `frame_T`, and `out` must be a writable `*mut c_void` slot.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_make_snapshot_rec(fr: *mut c_void, out: *mut *mut c_void) {
    // SAFETY: Caller passes null or a live `frame_T` and a writable `out` slot on the editor main thread.
    let (Some(src), Some(out_slot)) = (unsafe { (LiveFrame::from_raw(fr), out.as_mut()) }) else {
        return;
    };
    *out_slot = make_snapshot_rec_live(src);
}

/// Recursively frees an owned snapshot `frame_T` tree in post-order.
fn clear_snapshot_rec_live(fr: Option<LiveFrame<'_>>) {
    let Some(live_fr) = fr else {
        return;
    };
    clear_snapshot_rec_live(live_fr.next());
    clear_snapshot_rec_live(live_fr.child());
    // SAFETY: `live_fr` is an owned snapshot `frame_T` allocated by `make_snapshot_rec_live`.
    unsafe {
        crate::allocation::xfree(live_fr.as_ptr());
    }
}

export!(live_frame reovim_clear_snapshot_rec, clear_snapshot_rec_live, () -> ());

/// Pure Safe Rust lookup of `target` in `tab`'s live window list.
pub(super) fn find_tabpage_win_live<'a>(
    tab: LiveTabpage<'a>,
    target: WindowRef,
) -> Option<LiveWindow<'a>> {
    let mut cur = first_win_live(tab);
    while let Some(w) = cur {
        if w.raw() == target {
            return Some(w);
        }
        cur = w.next();
    }
    None
}

/// Pure Safe Rust mutable lookup of `target` in `tab`'s live window list.
fn find_tabpage_win_live_mut<'a>(
    tab: &'a mut LiveTabpageMut<'_>,
    target: WindowRef,
) -> Option<LiveWindowMut<'a>> {
    let mut cur = first_win_live_mut(tab);
    while let Some(w) = cur {
        if w.as_ref().raw() == target {
            return Some(w);
        }
        cur = w.into_next();
    }
    None
}

/// Pure Safe Rust check whether `target` is a live window in `tab`.
pub(super) fn tabpage_win_valid_live(
    tab: reovim_base::typed_refs::LiveTabpage<'_>,
    target: WindowRef,
) -> bool {
    find_tabpage_win_live(tab, target).is_some()
}

/// Pure Safe Rust recursive search for the saved current window in a snapshot frame tree.
fn get_snapshot_curwin_rec_live<'a>(
    fr: reovim_base::typed_refs::LiveFrame<'a>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    if let Some(next) = fr.next()
        && let Some(wp) = get_snapshot_curwin_rec_live(next)
    {
        return Some(wp);
    }
    if let Some(child) = fr.child()
        && let Some(wp) = get_snapshot_curwin_rec_live(child)
    {
        return Some(wp);
    }
    fr.win()
}
const TAB_SNAPSHOT_SLOTS: [reovim_base::typed_refs::FieldOffset<
    reovim_base::typed_refs::TabpageTag,
    *mut c_void,
>; SNAPSHOT_COUNT as usize] = [
    reovim_base::typed_refs::FieldOffset::new(tab::SNAPSHOT.offset()),
    reovim_base::typed_refs::FieldOffset::new(
        tab::SNAPSHOT.offset() + core::mem::size_of::<*mut c_void>(),
    ),
    reovim_base::typed_refs::FieldOffset::new(
        tab::SNAPSHOT.offset() + 2 * core::mem::size_of::<*mut c_void>(),
    ),
];

const _: () = assert!(SNAPSHOT_COUNT == 3);

/// Pure Safe Rust typed field offset for `tp_snapshot[index]` when `index` is in `0..SNAPSHOT_COUNT`.
#[inline]
fn tab_snapshot_slot_offset(
    index: i32,
) -> Option<reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::TabpageTag, *mut c_void>>
{
    let idx = usize::try_from(index).ok()?;
    TAB_SNAPSHOT_SLOTS.get(idx).copied()
}

/// Returns the live snapshot root frame for `index` in `tab`'s `tp_snapshot[SNAPSHOT_COUNT]` array.
fn tab_snapshot_frame<'a>(tab: LiveTabpage<'a>, index: i32) -> Option<LiveFrame<'a>> {
    tab_snapshot_slot_offset(index).and_then(|offset| tab.read_linked(offset))
}

/// Pure Safe Rust lookup of the saved current window in snapshot `index` of the current tabpage.
pub(super) fn get_snapshot_curwin_live(index: i32) -> *mut c_void {
    host::curtab_live()
        .and_then(|tab| tab_snapshot_frame(tab, index))
        .and_then(get_snapshot_curwin_rec_live)
        .map_or(ptr::null_mut(), LiveWindow::as_ptr)
}
pub fn reovim_get_snapshot_curwin(index: i32) -> *mut c_void {
    get_snapshot_curwin_live(index)
}

/// Pure Safe Rust structural verification that snapshot tree `sn` matches live frame tree `fr`
/// and every referenced window is still valid in the current tabpage.
fn check_snapshot_rec_live(
    sn: reovim_base::typed_refs::LiveFrame<'_>,
    fr: reovim_base::typed_refs::LiveFrame<'_>,
) -> bool {
    if sn.layout_raw() != fr.layout_raw() {
        return false;
    }
    match (sn.next(), fr.next()) {
        (Some(a), Some(b)) if check_snapshot_rec_live(a, b) => {}
        (None, None) => {}
        _ => return false,
    }
    match (sn.child(), fr.child()) {
        (Some(a), Some(b)) if check_snapshot_rec_live(a, b) => {}
        (None, None) => {}
        _ => return false,
    }
    match sn.win() {
        None => true,
        Some(wp) => host::curtab_live().is_some_and(|ct| tabpage_win_valid_live(ct, wp.raw())),
    }
}
/// Pure Safe Rust check that `fr` (and, when laid out along the orthogonal axis, all its
/// immediate children) match `value` on the requested dimension (`height == true` -> height,
/// `false` -> width).
pub(super) fn frame_check_dimension_live(
    fr: reovim_base::typed_refs::LiveFrame<'_>,
    value: i32,
    height: bool,
) -> bool {
    if fr.size(height) != value {
        return false;
    }
    if fr.layout_raw() == if height { 1 } else { 2 } {
        let mut child = fr.child();
        while let Some(cur) = child {
            if cur.size(height) != value {
                return false;
            }
            child = cur.next();
        }
    }
    true
}
pub(super) fn frame_minimum_live<const HEIGHT: bool>(
    fr: reovim_base::typed_refs::LiveFrame<'_>,
    next: Option<WindowRef>,
) -> i32 {
    if let Some(wp) = fr.win() {
        let min = if HEIGHT {
            host::min_height_val()
        } else {
            host::min_width_val()
        };
        let wanted = if HEIGHT {
            host::wanted_height_val()
        } else {
            host::wanted_width_val()
        };
        let extra = if HEIGHT {
            wp.bar_height() + wp.hsep() + wp.status_height()
        } else {
            wp.vsep()
        };
        let is_next = Some(wp.raw()) == next;
        let mut value = (if is_next { wanted } else { min }) as i32 + extra;
        if !is_next && Some(wp) == host::curwin_live() && next.is_none() && min == 0 {
            value += 1;
        }
        return value;
    }
    let maximum = fr.layout_raw() == if HEIGHT { 1 } else { 2 };
    let mut value = 0;
    let mut child = fr.child();
    while let Some(cur) = child {
        let n = frame_minimum_live::<HEIGHT>(cur, next);
        value = if maximum { value.max(n) } else { value + n };
        child = cur.next();
    }
    value
}
/// Safe kernel updating a window's height and notifying its inner size layout.
pub(super) fn win_new_height_live(win: &mut LiveWindowMut<'_>, height: i32) {
    let height = height.max(0);
    if win.read(win::HEIGHT) == height {
        return;
    }
    win.set_height(height);
    win.write(win::POS_CHANGED, true);
    host::win_set_inner_size_live(win, true);
}

fn win_new_height_opt(win: Option<LiveWindowMut<'_>>, height: i32) {
    if let Some(mut win) = win {
        win_new_height_live(&mut win, height);
    }
}
export!(live_win_mut reovim_win_new_height, win_new_height_opt, (height: i32) -> ());

/// Safe kernel updating a window's width and notifying its inner size layout.
pub(super) fn win_new_width_live(win: &mut LiveWindowMut<'_>, width: i32) {
    win.set_width(width.max(0));
    win.write(win::POS_CHANGED, true);
    host::win_set_inner_size_live(win, true);
}

fn win_new_width_opt(win: Option<LiveWindowMut<'_>>, width: i32) {
    if let Some(mut win) = win {
        win_new_width_live(&mut win, width);
    }
}
export!(live_win_mut reovim_win_new_width, win_new_width_opt, (width: i32) -> ());

/// Pure Safe Rust recursive frame width distributor.
pub(super) fn frame_new_width_live(
    fr: &mut LiveFrameMut<'_>,
    mut width: i32,
    leftfirst: bool,
    fixed: bool,
) {
    let layout = fr.as_ref().layout_raw();
    if layout == 0 {
        let mut clear_vsep = false;
        let mut current = fr.as_ref();
        loop {
            let Some(parent) = current.parent() else {
                clear_vsep = true;
                break;
            };
            if parent.layout_raw() == 1 && current.next().is_some() {
                break;
            }
            current = parent;
        }
        let mut wp = fr.win_mut().expect("leaf frame win");
        if clear_vsep {
            wp.set_vsep(0);
        }
        let vsep = wp.as_ref().vsep();
        win_new_width_live(&mut wp, width - vsep);
    } else if layout == 2 {
        loop {
            let mut restarted = false;
            let mut child = fr.child_mut();
            while let Some(mut cur) = child {
                frame_new_width_live(&mut cur, width, leftfirst, fixed);
                let actual = cur.as_ref().width();
                if actual > width {
                    width = actual;
                    restarted = true;
                    break;
                }
                child = cur.into_next();
            }
            if !restarted {
                break;
            }
        }
    } else {
        let old_width = fr.as_ref().width();
        let mut child = fr.child_mut();
        if fixed {
            while let Some(cur) = child {
                if !fixed_frame_live::<false>(cur.as_ref()) {
                    child = Some(cur);
                    break;
                }
                child = cur.into_next();
                if child.is_none() {
                    return;
                }
            }
        }
        if !leftfirst {
            while let Some(cur) = child {
                if cur.as_ref().next().is_some() {
                    child = cur.into_next();
                } else {
                    child = Some(cur);
                    break;
                }
            }
            if fixed {
                while let Some(cur) = child {
                    if fixed_frame_live::<false>(cur.as_ref()) {
                        child = cur.into_linked_mut::<FrameTag>(frame_field::PREV);
                    } else {
                        child = Some(cur);
                        break;
                    }
                }
            }
        }
        let mut extra = width - old_width;
        if extra < 0 {
            while let Some(mut cur) = child {
                let minimum = frame_minimum_live::<false>(cur.as_ref(), None);
                let old = cur.as_ref().width();
                if old + extra < minimum {
                    extra += old - minimum;
                    frame_new_width_live(&mut cur, minimum, leftfirst, fixed);
                } else {
                    frame_new_width_live(&mut cur, old + extra, leftfirst, fixed);
                    break;
                }
                child = Some(cur);
                loop {
                    child = child.and_then(|c| {
                        if leftfirst {
                            c.into_next()
                        } else {
                            c.into_linked_mut::<FrameTag>(frame_field::PREV)
                        }
                    });
                    if !fixed
                        || !child
                            .as_ref()
                            .is_some_and(|c| fixed_frame_live::<false>(c.as_ref()))
                    {
                        break;
                    }
                }
                if child.is_none() {
                    width -= extra;
                }
            }
        } else if extra > 0
            && let Some(mut cur) = child
        {
            let target = cur.as_ref().width() + extra;
            frame_new_width_live(&mut cur, target, leftfirst, fixed);
        }
    }
    fr.set_width(width);
}

fn frame_new_width_opt(fr: Option<LiveFrameMut<'_>>, width: i32, leftfirst: bool, fixed: bool) {
    if let Some(mut fr_mut) = fr {
        frame_new_width_live(&mut fr_mut, width, leftfirst, fixed);
    }
}
export!(live_frame_mut reovim_frame_new_width, frame_new_width_opt, (width: i32, leftfirst: bool, fixed: bool) -> ());
/// Pure Safe Rust tree walk setting `w_status_height = 1` (`status == true`) or `w_hsep = 1`
/// (`status == false`) on the bottom-most leaf windows of `fr`.
pub(super) fn frame_add_edge_live(
    fr: &mut reovim_base::typed_refs::LiveFrameMut<'_>,
    status: bool,
) {
    let layout = fr.as_ref().layout_raw();
    if layout == 0 {
        if let Some(mut wp) = fr.win_mut() {
            if status {
                wp.set_status_height(1);
            } else {
                wp.set_hsep(1);
            }
        }
    } else if layout == 1 {
        let mut child = fr.child_mut();
        while let Some(mut cur) = child {
            frame_add_edge_live(&mut cur, status);
            child = cur.into_next();
        }
    } else if let Some(mut cur) = fr.child_mut() {
        loop {
            if cur.as_ref().next().is_none() {
                frame_add_edge_live(&mut cur, status);
                break;
            }
            let Some(next) = cur.into_next() else {
                break;
            };
            cur = next;
        }
    }
}
/// Pure Safe Rust tree walk adding or removing the vertical separator on right-most leaves.
pub(super) fn frame_set_vsep_live(fr: &mut LiveFrameMut<'_>, add: bool) {
    let layout = fr.as_ref().layout_raw();
    if layout == 0 {
        let mut wp = fr.win_mut().expect("leaf frame win");
        let width = wp.as_ref().width();
        let separator = wp.as_ref().vsep();
        if add && separator == 0 {
            if width > 0 {
                win_new_width_live(&mut wp, width - 1);
            }
            wp.set_vsep(1);
        } else if !add && separator == 1 {
            win_new_width_live(&mut wp, width + 1);
            wp.set_vsep(0);
        }
    } else if layout == 2 {
        let mut child = fr.child_mut();
        while let Some(mut cur) = child {
            frame_set_vsep_live(&mut cur, add);
            child = cur.into_next();
        }
    } else if let Some(mut cur) = fr.child_mut() {
        loop {
            if cur.as_ref().next().is_none() {
                frame_set_vsep_live(&mut cur, add);
                break;
            }
            let Some(next) = cur.into_next() else {
                break;
            };
            cur = next;
        }
    }
}

fn frame_set_vsep_opt(fr: Option<LiveFrameMut<'_>>, add: bool) {
    if let Some(mut fr_mut) = fr {
        frame_set_vsep_live(&mut fr_mut, add);
    }
}
export!(live_frame_mut reovim_frame_set_vsep, frame_set_vsep_opt, (add: bool) -> ());

/// Safe kernel clearing a tabpage snapshot slot at `index` (if in range).
pub(super) fn clear_snapshot_live(tab_mut: &mut LiveTabpageMut<'_>, index: i32) {
    if let Some(offset) = tab_snapshot_slot_offset(index) {
        let snap = tab_mut.as_ref().read_linked::<FrameTag>(offset);
        clear_snapshot_rec_live(snap);
        tab_mut.write(offset, ptr::null_mut());
    }
}

fn clear_snapshot_opt(tab: Option<LiveTabpageMut<'_>>, index: i32) {
    if let Some(mut tab_mut) = tab {
        clear_snapshot_live(&mut tab_mut, index);
    }
}
export!(live_tab_mut reovim_clear_snapshot, clear_snapshot_opt, (index: i32) -> ());

/// Safe kernel replacing `curtab`'s snapshot slot `index` with a copy of `topframe`.
pub(super) fn make_snapshot_live(index: i32) {
    if let Some(mut cur_tab) = host::curtab_live_mut() {
        clear_snapshot_live(&mut cur_tab, index);
        if let Some(top) = host::topframe_live()
            && let Some(offset) = tab_snapshot_slot_offset(index)
        {
            cur_tab.write(offset, make_snapshot_rec_live(top));
        }
    }
}

/// # Safety
/// Called on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_make_snapshot(index: i32) {
    make_snapshot_live(index);
}
fn tabline_height() -> i32 {
    if host::ui_tabline() {
        return 0;
    }
    match host::show_tabline() {
        0 => 0,
        1 => i32::from(
            host::firsttab_live()
                .and_then(reovim_base::typed_refs::LiveTabpage::next)
                .is_some(),
        ),
        _ => 1,
    }
}
pub fn reovim_tabline_height() -> i32 {
    tabline_height()
}
fn global_winbar_height() -> i32 {
    i32::from(host::winbar_nonempty())
}
pub fn reovim_global_winbar_height() -> i32 {
    global_winbar_height()
}
fn global_stl_height() -> i32 {
    i32::from(host::last_status_val() == 3)
}
pub fn reovim_global_stl_height() -> i32 {
    global_stl_height()
}
fn last_stl_height(more: bool) -> i32 {
    let last_status = host::last_status_val();
    i32::from(
        last_status > 1
            || (last_status == 1
                && (more || !host::firstwin_live().is_some_and(|w| one_window_live(w, None)))),
    )
}
pub fn reovim_last_stl_height(more: bool) -> i32 {
    last_stl_height(more)
}
/// Pure Safe Rust computation of the new `cmdheight` when resizing the top frame.
fn compute_topframe_cmdheight(
    cur_min: i64,
    cur_ch: i64,
    frame_height: i32,
    requested_height: i32,
) -> i64 {
    cur_min.max(cur_ch + i64::from(frame_height) - i64::from(requested_height))
}

/// Pure Safe Rust clamp of a top-frame height against available screen rows.
fn clamp_topframe_height(
    rows: i32,
    cur_ch: i64,
    tabline_h: i32,
    global_stl_h: i32,
    requested_height: i32,
) -> i32 {
    let available = i64::from(rows) - cur_ch - i64::from(tabline_h + global_stl_h);
    available.min(i64::from(requested_height)) as i32
}

/// Pure Safe Rust recursive frame height distributor.
pub(super) fn frame_new_height_live(
    fr: &mut LiveFrameMut<'_>,
    mut height: i32,
    topfirst: bool,
    fixed: bool,
    set_ch: bool,
) {
    if fr.as_ref().parent().is_none() && set_ch {
        let min = retired::reovim_window_min_ch();
        let cur_min = min.load(core::sync::atomic::Ordering::Relaxed);
        let cur_ch = host::command_height_val();
        let new = compute_topframe_cmdheight(cur_min, cur_ch, fr.as_ref().height(), height);
        if new != cur_ch {
            host::set_ch(new);
            min.store(cur_min, core::sync::atomic::Ordering::Relaxed);
        }
        height = clamp_topframe_height(
            host::rows_val(),
            host::command_height_val(),
            tabline_height(),
            global_stl_height(),
            height,
        );
    }
    if let Some(mut wp) = fr.win_mut() {
        if is_bottom_win_live(wp.as_ref()) {
            wp.set_hsep(0);
        }
        let hsep = wp.as_ref().hsep();
        let stl = wp.as_ref().status_height();
        win_new_height_live(&mut wp, height - hsep - stl);
    } else if fr.as_ref().layout_raw() == 1 {
        loop {
            let mut restarted = false;
            let mut child = fr.child_mut();
            while let Some(mut cur) = child {
                frame_new_height_live(&mut cur, height, topfirst, fixed, set_ch);
                let actual = cur.as_ref().height();
                if actual > height {
                    height = actual;
                    restarted = true;
                    break;
                }
                child = cur.into_next();
            }
            if !restarted {
                break;
            }
        }
    } else {
        let old_height = fr.as_ref().height();
        let mut child = fr.child_mut();
        if fixed {
            while let Some(cur) = child {
                if !fixed_frame_live::<true>(cur.as_ref()) {
                    child = Some(cur);
                    break;
                }
                child = cur.into_next();
                if child.is_none() {
                    return;
                }
            }
        }
        if !topfirst {
            while let Some(cur) = child {
                if cur.as_ref().next().is_some() {
                    child = cur.into_next();
                } else {
                    child = Some(cur);
                    break;
                }
            }
            if fixed {
                while let Some(cur) = child {
                    if fixed_frame_live::<true>(cur.as_ref()) {
                        child = cur.into_linked_mut::<FrameTag>(frame_field::PREV);
                    } else {
                        child = Some(cur);
                        break;
                    }
                }
            }
        }
        let mut extra = height - old_height;
        if extra < 0 {
            while let Some(mut cur) = child {
                let minimum = frame_minimum_live::<true>(cur.as_ref(), None);
                let old = cur.as_ref().height();
                if old + extra < minimum {
                    extra += old - minimum;
                    frame_new_height_live(&mut cur, minimum, topfirst, fixed, set_ch);
                } else {
                    frame_new_height_live(&mut cur, old + extra, topfirst, fixed, set_ch);
                    break;
                }
                child = Some(cur);
                loop {
                    child = child.and_then(|c| {
                        if topfirst {
                            c.into_next()
                        } else {
                            c.into_linked_mut::<FrameTag>(frame_field::PREV)
                        }
                    });
                    if !fixed
                        || !child
                            .as_ref()
                            .is_some_and(|c| fixed_frame_live::<true>(c.as_ref()))
                    {
                        break;
                    }
                }
                if child.is_none() {
                    height -= extra;
                }
            }
        } else if extra > 0
            && let Some(mut cur) = child
        {
            let target = cur.as_ref().height() + extra;
            frame_new_height_live(&mut cur, target, topfirst, fixed, set_ch);
        }
    }
    fr.set_height(height);
}

fn frame_new_height_opt(
    fr: Option<LiveFrameMut<'_>>,
    height: i32,
    topfirst: bool,
    fixed: bool,
    set_ch: bool,
) {
    if let Some(mut fr_mut) = fr {
        frame_new_height_live(&mut fr_mut, height, topfirst, fixed, set_ch);
    }
}
export!(live_frame_mut reovim_frame_new_height, frame_new_height_opt, (height: i32, topfirst: bool, fixed: bool, set_ch: bool) -> ());

/// Pure Safe Rust helper adjusting a frame's height by `n` and propagating up to ancestors.
pub(super) fn frame_add_height_live(fr_mut: &mut LiveFrameMut<'_>, n: i32) {
    let initial_height = fr_mut.as_ref().height();
    frame_new_height_live(fr_mut, initial_height + n, false, false, false);
    let mut parent = fr_mut.linked_mut::<FrameTag>(frame_field::PARENT);
    while let Some(mut cur) = parent {
        let h = cur.as_ref().height();
        cur.set_height(h + n);
        parent = cur.into_linked_mut::<FrameTag>(frame_field::PARENT);
    }
}

fn frame_add_height_opt(fr: Option<LiveFrameMut<'_>>, n: i32) {
    if let Some(mut fr_mut) = fr {
        frame_add_height_live(&mut fr_mut, n);
    }
}
export!(live_frame_mut reovim_frame_add_height, frame_add_height_opt, (n: i32) -> ());
fn frame_comp_pos_live(
    fr: &mut reovim_base::typed_refs::LiveFrameMut<'_>,
    row: &mut i32,
    col: &mut i32,
) {
    let fr_height = fr.as_ref().height();
    let fr_layout = fr.as_ref().layout_raw();
    if let Some(mut wp) = fr.win_mut() {
        if wp.as_ref().row() != *row || wp.as_ref().col() != *col {
            wp.set_row(*row);
            wp.set_col(*col);
            host::redraw_live(Some(wp.as_ref()));
            wp.set_redr_status(true);
            wp.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        let height = wp.as_ref().height() + wp.as_ref().hsep() + wp.as_ref().status_height();
        *row += height.min(fr_height);
        *col += wp.as_ref().width() + wp.as_ref().vsep();
    } else {
        let (startrow, startcol) = (*row, *col);
        let mut child = fr.child_mut();
        while let Some(mut c) = child {
            if fr_layout == 1 {
                *row = startrow;
            } else {
                *col = startcol;
            }
            frame_comp_pos_live(&mut c, row, col);
            child = c.into_next();
        }
    }
}
fn win_comp_pos() -> i32 {
    let mut row = tabline_height();
    let mut col = 0;
    if let Some(mut top) = host::topframe_live_mut() {
        frame_comp_pos_live(&mut top, &mut row, &mut col);
    }
    let mut wp = host::lastwin_live_mut();
    while let Some(mut win) = wp {
        if !win.as_ref().is_floating() {
            break;
        }
        if win.read(reovim_base::typed_refs::win::RELATIVE) == RELATIVE_WINDOW {
            win.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        wp = win.into_prev();
    }
    row + global_stl_height()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_win_comp_pos() -> i32 {
    win_comp_pos()
}
pub(crate) fn min_rows_for_all_tabpages() -> i32 {
    if host::firstwin_live().is_none() {
        return 2;
    }
    let cur_tab = host::curtab_live();
    let mut total = 0;
    let mut tp = host::firsttab_live();
    while let Some(live_tp) = tp {
        let mut n = live_tp
            .frame()
            .map_or(0, |fr| frame_minimum_live::<true>(fr, None));
        let ch = if Some(live_tp) == cur_tab {
            host::command_height_val()
        } else {
            live_tp.read(reovim_base::typed_refs::tab::CH_USED)
        };
        if ch > 0 {
            n += 1;
        }
        total = total.max(n);
        tp = live_tp.next();
    }
    total + tabline_height() + global_stl_height()
}
pub extern "C" fn reovim_min_rows_for_all_tabpages() -> i32 {
    min_rows_for_all_tabpages()
}
/// Pure Safe Rust recursive snapshot restore returning the saved focus window (if any).
fn restore_snapshot_rec_live(
    live_sn: LiveFrame<'_>,
    mut live_fr: LiveFrameMut<'_>,
) -> Option<WindowRef> {
    let mut wp = None;
    let height = live_sn.height();
    let width = live_sn.width();
    live_fr.set_height(height);
    live_fr.set_width(width);
    if live_fr.as_ref().layout_raw() == 0 {
        frame_new_height_live(&mut live_fr, height, false, false, false);
        frame_new_width_live(&mut live_fr, width, false, false);
        wp = live_sn.win().map(LiveWindow::raw);
    }
    let child_found =
        if let (Some(sn_child), Some(fr_child)) = (live_sn.child(), live_fr.child_mut()) {
            restore_snapshot_rec_live(sn_child, fr_child)
        } else {
            None
        };
    if let (Some(sn_next), Some(fr_next)) = (live_sn.next(), live_fr.into_next())
        && let Some(found) = restore_snapshot_rec_live(sn_next, fr_next)
    {
        wp = Some(found);
    }
    if let Some(found) = child_found {
        wp = Some(found);
    }
    wp
}

/// # Safety
/// `sn` and `fr` must be null or live `frame_T` trees on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_restore_snapshot_rec(
    sn: *mut c_void,
    fr: *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller passes null or live `frame_T` pointers on the editor main thread.
    let (Some(live_sn), Some(live_fr)) =
        (unsafe { (LiveFrame::from_raw(sn), LiveFrameMut::from_raw(fr)) })
    else {
        return ptr::null_mut();
    };
    restore_snapshot_rec_live(live_sn, live_fr).map_or(ptr::null_mut(), WindowRef::as_ptr)
}

/// Safe kernel restoring `curtab`'s snapshot at `index` (if compatible with `topframe`) and clearing it.
pub(super) fn restore_snapshot_live(index: i32, close: i32) {
    let Some(cur_tab) = host::curtab_live() else {
        return;
    };
    if let (Some(live_sn), Some(live_fr)) =
        (tab_snapshot_frame(cur_tab, index), host::topframe_live())
        && live_sn.width() == live_fr.width()
        && live_sn.height() == live_fr.height()
        && check_snapshot_rec_live(live_sn, live_fr)
        && let Some(top_mut) = host::topframe_live_mut()
    {
        let wp = restore_snapshot_rec_live(live_sn, top_mut);
        win_comp_pos();
        if let Some(target_win) = wp
            && close != 0
            && let Some(live_target) = find_tabpage_win_live(cur_tab, target_win)
        {
            goto_window_live(live_target);
        }
        host::redraw_live(None);
    }
    if let Some(mut cur_tab_mut) = host::curtab_live_mut() {
        clear_snapshot_live(&mut cur_tab_mut, index);
    }
}

/// # Safety
/// Called on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_restore_snapshot(index: i32, close: i32) {
    restore_snapshot_live(index, close);
}

pub mod buffer_store;
mod consts;
mod direct;
pub mod editor_state;
pub mod eval_retired;
pub mod ffi_bridge;
pub mod frame;
pub mod frame_store;
pub mod retired;
pub mod tabpage_store;
pub mod win_store;
pub use consts::*;
mod refs;
pub use frame::{
    reovim_buf_write, reovim_do_modelines, reovim_fileinfo, reovim_goto_tabpage_lastused,
    reovim_may_make_initial_scroll_size_snapshot, reovim_scroll_to_fraction,
};
pub(crate) use refs::*;
pub mod control;
pub use frame::reovim_win_comp_scroll;

pub use frame::reovim_win_fdccol_count;

pub use frame::{configure_float_copy, reovim_win_set_inner_size};

pub use frame::{reovim_append_arg_number, reovim_calc_percentage};

pub use frame::{reovim_last_status, reovim_set_winbar_win};

pub use frame::reovim_ExpandBufnames;

pub use frame::reovim_free_buf_options;

pub use frame::reovim_buf_valid;

pub use frame::{
    reovim_buf_clear, reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr,
    reovim_buflist_findpat, reovim_buflist_name_nr, reovim_do_buffer_ext, reovim_getaltfname,
};
pub use frame::{
    reovim_close_windows, reovim_tabpage_move, reovim_win_drag_status_line,
    reovim_win_drag_vsep_line, reovim_win_enter_ext, reovim_win_split,
};

pub use frame::reovim_buf_set_changedtick;
pub use frame::{reovim_win_size_restore, reovim_win_size_save};

pub use frame::{
    reovim_buf_contents_changed, reovim_buf_open_scratch, reovim_bufref_valid, reovim_close_buffer,
};
pub use frame::{reovim_win_close, reovim_win_goto, reovim_win_move_after};

pub use frame::{reovim_buflist_findfmark, reovim_buflist_setfpos, reovim_otherfile_buf};

pub use frame::{bt_nofilename, reovim_bt_dontwrite};

pub use frame::reovim_buf_jump_open_win;

pub(crate) use reovim_buf_set_changedtick as buf_set_changedtick_native;
pub(crate) use reovim_buf_valid as buf_valid_native;
pub use reovim_one_window as one_window_native;

pub use frame::reovim_buflist_findname_exp;

pub use frame::reovim_win_config_float;

pub use frame::{reovim_win_float_create_preview, reovim_win_float_find_preview};

pub use frame::reovim_buflist_nr2name;
pub use frame::reovim_goto_tabpage_win;
pub use frame::{reovim_buf_close_terminal, reovim_buflist_new, reovim_read_buffer_into};
pub use frame::{reovim_goto_tabpage_tp, reovim_valid_tabpage, reovim_win_setheight_win};

pub use frame::reovim_win_ui_flush;

pub use frame::reovim_buf_spname;

pub use frame::{reovim_col_print, reovim_get_rel_pos};

pub use frame::reovim_win_new_screensize;

pub use frame::{reovim_buf_hide, reovim_curbuf_reusable, reovim_maketitle};

pub use frame::{reovim_goto_tabpage, reovim_may_trigger_win_scrolled_resized};

pub use frame::reovim_win_check_anchored_floats;

pub use frame::reovim_win_float_update_statusline;

pub use frame::{
    reovim_command_height, reovim_set_winbar, reovim_win_equal, reovim_win_new_screen_rows,
    reovim_win_setwidth_win,
};

pub mod host {
    pub use super::direct::host_fns::*;
    pub use super::eval_retired::host_fns::*;
    use super::*;
    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as check_cursor_col;
    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_win_get_fill as get_window_fill;
    #[inline]
    pub(crate) fn scroll_halfway(win: LiveWindow<'_>) {
        // SAFETY: `win` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_scroll_cursor_halfway(
                win.as_ptr(),
                false,
                false,
            );
        }
    }

    #[inline]
    pub(crate) fn check_cursor_live(win: LiveWindow<'_>) {
        // SAFETY: `win` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(win.as_ptr());
        }
    }

    #[inline]
    pub(crate) fn win_set_inner_size_live(win: &mut LiveWindowMut<'_>, valid_cursor: bool) {
        crate::value::window::frame::win_set_inner_size_ref(win, valid_cursor);
    }

    #[inline]
    pub(crate) fn goto_tabpage_live(tab: LiveTabpage<'_>, enter: bool, leave: bool) {
        crate::value::window::frame::goto_tabpage_tp(Some(tab), enter, leave);
    }

    #[inline]
    pub(crate) fn dirname_buf(buf: &mut [u8]) -> i32 {
        // SAFETY: `buf` provides `buf.len()` writable bytes for `reovim_os_dirname`.
        unsafe { dirname(buf.as_mut_ptr(), buf.len()) }
    }

    #[inline]
    fn write_global<T>(slot: *mut T, value: T) {
        // SAFETY: Editor scalar/pointer globals are valid writable slots on the main thread.
        unsafe {
            *slot = value;
        }
    }

    #[inline]
    pub(crate) fn visual_active_val() -> bool {
        read_global(visual_active())
    }

    #[inline]
    pub(crate) fn set_visual_active(active: bool) {
        write_global(visual_active(), active);
    }

    #[inline]
    pub(crate) fn acd_val() -> bool {
        read_global(acd()) != 0
    }

    #[inline]
    pub(crate) fn set_current_win_and_buf(win: LiveWindow<'_>) {
        write_global(current_win(), win.as_ptr());
        write_global(current_buf(), win.read(win::BUFFER));
    }

    #[inline]
    pub(crate) fn set_first_tab(ptr: *mut c_void) {
        write_global(first_tab(), ptr);
    }

    #[inline]
    pub(crate) fn set_current_tab(ptr: *mut c_void) {
        write_global(current_tab(), ptr);
    }

    #[inline]
    pub(crate) fn set_topframe(ptr: *mut c_void) {
        write_global(topframe(), ptr);
    }

    #[inline]
    pub(crate) fn set_first_win(ptr: *mut c_void) {
        write_global(first_win(), ptr);
    }

    #[inline]
    pub(crate) fn set_last_win(ptr: *mut c_void) {
        write_global(last_win(), ptr);
    }

    #[inline]
    pub(crate) fn set_current_win(ptr: *mut c_void) {
        write_global(current_win(), ptr);
    }

    #[inline]
    pub(crate) fn cmdline_row_val() -> i32 {
        read_global(cmdline_row())
    }

    #[inline]
    pub(crate) fn split_modifiers_val() -> i32 {
        read_global(split_modifiers())
    }

    #[inline]
    pub(crate) fn state_val() -> i32 {
        read_global(super::STATE)
    }

    #[inline]
    pub(crate) fn equal_direction_byte() -> u8 {
        read_global(read_global(super::EQUAL_DIRECTION).cast_const())
    }

    #[inline]
    pub(crate) fn split_keep_byte() -> u8 {
        read_global(read_global(super::SPLIT_KEEP).cast_const())
    }

    #[inline]
    pub(crate) fn msg_scrolled_val() -> i32 {
        read_global(msg_scrolled())
    }

    #[inline]
    pub(crate) fn buffer_free_count_val() -> i32 {
        // SAFETY: Main-thread L2 storage upcall returns the live `buf_free_count` scalar pointer.
        unsafe { *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count() }
    }

    #[inline]
    pub(crate) fn has_event(event: i32) -> bool {
        // SAFETY: Queries main-thread autocmd event table for `event`.
        unsafe { super::eval_retired::reovim_window_has_event(event) }
    }

    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_virtcol as validate_virtual_column;

    #[inline]
    fn live_global<'a, Tag>(
        slot: *const *mut c_void,
    ) -> Option<reovim_base::typed_refs::LiveRef<'a, Tag>> {
        // SAFETY: Editor global pointer slots (`curwin`, `curbuf`, `firstwin`, `firstbuf`,
        // `lastbuf`, `curtab`, `firsttab`) always hold null or a live native struct on the main thread.
        unsafe { reovim_base::typed_refs::LiveRef::from_raw(*slot) }
    }

    #[inline]
    fn live_global_mut<'a, Tag>(
        slot: *const *mut c_void,
    ) -> Option<reovim_base::typed_refs::LiveRefMut<'a, Tag>> {
        // SAFETY: Editor global pointer slots always hold null or a live native struct on the main thread.
        unsafe { reovim_base::typed_refs::LiveRefMut::from_raw(*slot) }
    }

    #[inline]
    fn read_global<T: Copy>(slot: *const T) -> T {
        // SAFETY: Editor scalar globals are always initialized and readable on the main thread.
        unsafe { *slot }
    }

    #[inline]
    pub fn curwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(current_win())
    }

    #[inline]
    pub fn curwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(current_win())
    }

    #[inline]
    pub fn curbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(current_buf())
    }

    #[inline]
    pub fn curbuf_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveBufferMut<'a>> {
        live_global_mut(current_buf())
    }

    #[inline]
    pub fn firstwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(first_win())
    }

    #[inline]
    pub fn firstwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(first_win())
    }

    #[inline]
    pub fn lastwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(last_win())
    }

    #[inline]
    pub fn lastwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(last_win())
    }

    #[inline]
    pub fn prevwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(prev_win())
    }

    #[inline]
    pub fn firstbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(first_buffer())
    }

    #[inline]
    pub fn lastbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(super::LAST_BUFFER)
    }

    #[inline]
    pub fn curtab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(current_tab())
    }

    #[inline]
    pub fn command_win_ptr() -> *mut c_void {
        read_global(command_win())
    }

    #[inline]
    pub fn cmdwin_old_win_ptr() -> *mut c_void {
        read_global(cmdwin_old_win())
    }

    #[inline]
    pub fn lastused_tabpage_ptr() -> *mut c_void {
        read_global(super::LAST_TAB)
    }

    #[inline]
    pub fn curtab_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveTabpageMut<'a>> {
        live_global_mut(current_tab())
    }

    #[inline]
    pub fn firsttab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(first_tab())
    }

    #[inline]
    pub fn firsttab_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveTabpageMut<'a>> {
        live_global_mut(first_tab())
    }

    #[inline]
    pub fn lastused_tab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(lastused_tab())
    }

    #[inline]
    pub fn topframe_live<'a>() -> Option<reovim_base::typed_refs::LiveFrame<'a>> {
        live_global(topframe())
    }

    #[inline]
    pub fn topframe_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveFrameMut<'a>> {
        live_global_mut(topframe())
    }

    #[inline]
    pub fn show_tabline() -> i64 {
        read_global(super::SHOW_TABLINE)
    }

    #[inline]
    pub fn last_status_val() -> i64 {
        read_global(last_status())
    }

    #[inline]
    pub fn rows_val() -> i32 {
        read_global(rows())
    }

    #[inline]
    pub fn columns_val() -> i32 {
        read_global(columns())
    }

    #[inline]
    pub fn command_height_val() -> i64 {
        read_global(command_height())
    }

    #[inline]
    pub fn set_command_height(val: i64) {
        write_global(command_height().cast_mut(), val);
    }

    #[inline]
    pub fn set_cmdline_row(val: i32) {
        write_global(super::CMDLINE_ROW_MUT, val);
    }

    #[inline]
    pub fn set_message_row(val: i32) {
        write_global(message_row(), val);
    }

    #[inline]
    pub fn equal_always_val() -> bool {
        read_global(equal_always()) != 0
    }

    #[inline]
    pub fn tabclose_flags() -> u32 {
        read_global(super::TABCLOSE_FLAGS)
    }

    #[inline]
    pub fn winbar_nonempty() -> bool {
        let ptr = read_global(winbar());
        !ptr.is_null() && read_global(ptr) != 0
    }

    #[inline]
    pub fn min_height_val() -> i64 {
        read_global(min_height())
    }

    #[inline]
    pub fn set_min_height(val: i64) {
        write_global(min_height().cast_mut(), val);
    }

    #[inline]
    pub fn min_width_val() -> i64 {
        read_global(super::MIN_WIDTH)
    }

    #[inline]
    pub fn set_min_width(val: i64) {
        write_global(super::MIN_WIDTH.cast_mut(), val);
    }

    #[inline]
    pub fn tab_max_val() -> i64 {
        read_global(tab_max())
    }

    #[inline]
    pub fn tab_modifier_val() -> i32 {
        read_global(tab_modifier())
    }

    #[inline]
    pub fn set_tab_modifier(val: i32) {
        write_global(tab_modifier(), val);
    }

    #[inline]
    pub fn switchbuf_flags_val() -> u32 {
        read_global(switchbuf_flags())
    }

    #[inline]
    pub fn window_option_val() -> i64 {
        read_global(window_option())
    }

    #[inline]
    pub fn set_window_option(val: i64) {
        write_global(window_option(), val);
    }

    #[inline]
    pub fn wanted_height_val() -> i64 {
        read_global(super::WANTED_HEIGHT)
    }

    #[inline]
    pub fn wanted_width_val() -> i64 {
        read_global(super::WANTED_WIDTH)
    }

    #[inline]
    pub fn frame_lock_val() -> i32 {
        super::retired::reovim_window_frame_lock().load(core::sync::atomic::Ordering::Relaxed)
    }

    #[inline]
    pub fn last_win_id_val() -> i32 {
        super::retired::reovim_window_last_win_id().load(core::sync::atomic::Ordering::Relaxed)
    }

    #[inline]
    pub fn split_below_val() -> bool {
        read_global(split_below()) != 0
    }

    #[inline]
    pub fn split_right_val() -> bool {
        read_global(split_right()) != 0
    }

    #[inline]
    pub fn split_lock_inc(delta: i32) {
        super::retired::reovim_window_split_lock()
            .fetch_add(delta, core::sync::atomic::Ordering::Relaxed);
    }

    #[inline]
    pub fn close_lock_inc(delta: i32) {
        super::retired::reovim_window_close_lock()
            .fetch_add(delta, core::sync::atomic::Ordering::Relaxed);
    }

    #[inline]
    pub fn take_initial_snapshot() -> bool {
        !super::retired::reovim_window_initial_snapshot()
            .swap(true, core::sync::atomic::Ordering::Relaxed)
    }

    #[inline]
    pub fn tabpages_iter() -> impl Iterator<Item = TabpageRef> {
        tabpages_live_iter().map(LiveTabpage::raw)
    }

    #[inline]
    pub fn windows_iter() -> impl Iterator<Item = WindowRef> {
        windows_live_iter().map(LiveWindow::raw)
    }

    #[inline]
    pub fn buffers_iter() -> impl Iterator<Item = reovim_base::typed_refs::BufferRef> {
        buffers_live_iter().map(reovim_base::typed_refs::LiveBuffer::raw)
    }

    #[inline]
    pub fn tabpages_live_iter<'a>() -> impl Iterator<Item = reovim_base::typed_refs::LiveTabpage<'a>>
    {
        core::iter::successors(firsttab_live(), |t| t.next())
    }

    #[inline]
    pub fn windows_live_iter<'a>() -> impl Iterator<Item = reovim_base::typed_refs::LiveWindow<'a>>
    {
        core::iter::successors(firstwin_live(), |w| w.next())
    }

    #[inline]
    pub fn buffers_live_iter<'a>() -> impl Iterator<Item = reovim_base::typed_refs::LiveBuffer<'a>>
    {
        core::iter::successors(firstbuf_live(), |b| b.next())
    }

    #[inline]
    pub fn hidden_option_val() -> bool {
        read_global(super::HIDDEN_OPTION) != 0
    }

    #[inline]
    pub fn command_flags_val() -> i32 {
        read_global(super::COMMAND_FLAGS)
    }

    #[inline]
    pub fn auto_chdir_val() -> bool {
        read_global(super::AUTO_CHDIR_OPTION) != 0
    }

    #[inline]
    pub fn starting_val() -> i32 {
        read_global(super::STARTING)
    }

    #[inline]
    pub fn modeline_lines_val() -> i64 {
        read_global(super::MODELINE_LINES)
    }

    #[inline]
    pub fn start_of_line_val() -> bool {
        read_global(start_of_line()) != 0
    }

    #[inline]
    pub fn jump_options_val() -> u32 {
        read_global(super::JUMP_OPTIONS)
    }

    #[inline]
    pub fn foldlevel_start_val() -> i64 {
        read_global(super::FOLDLEVEL_START)
    }

    #[inline]
    pub fn cmdwin_buffer_ptr() -> *mut c_void {
        read_global(cmdwin_buffer())
    }

    #[inline]
    pub fn is_buffer_changed(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { super::eval_retired::reovim_window_buffer_changed(b.as_ptr()) }
    }

    #[inline]
    pub fn is_buffer_empty(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { buffer_empty(b.as_ptr()) }
    }

    #[inline]
    pub fn is_buffer_help(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { super::eval_retired::reovim_window_help_buffer(b.as_ptr()) }
    }

    #[inline]
    pub fn is_window_aucmd(w: reovim_base::typed_refs::LiveWindow<'_>) -> bool {
        // SAFETY: `w` is a live `win_T` on the editor main thread.
        unsafe { super::eval_retired::reovim_window_aucmd(w.as_ptr()) }
    }

    #[inline]
    pub fn default_fmark_live<'a>() -> reovim_base::typed_refs::LiveFMark<'a> {
        // SAFETY: `default_fmark()` returns a thread-local initialized `Mark` (`fmark_T`) pointer.
        unsafe { reovim_base::typed_refs::LiveFMark::from_raw(default_fmark()) }
            .expect("default fmark is non-null")
    }
}

pub use frame::{reovim_check_colorcolumn, reovim_free_tabpage};

pub(crate) use frame::reovim_win_free_all;

pub use frame::reovim_buf_ensure_loaded;

pub use frame::{
    reovim_can_close_in_cmdwin, reovim_win_close_othertab, reovim_win_new_tabpage,
    reovim_win_set_buf,
};

pub use frame::{
    reovim_check_split_disallowed_err, reovim_clear_float_config, reovim_merge_win_config,
    reovim_win_append, reovim_win_float_find_altwin, reovim_win_new_float, reovim_win_remove,
    reovim_win_set_minimal_style, reovim_win_split_ins, reovim_win_valid_any_tab,
    reovim_window_layout_locked_err, reovim_winframe_find_altwin, reovim_winframe_remove,
    reovim_winframe_restore,
};

pub use frame::reovim_wipe_buffer;

pub use frame::reovim_swbuf_goto_win_with_buf;

pub use frame::reovim_buflist_getfile;

pub use frame::reovim_setfname;

/// Retired `tests/window_layout.c`: the Rust mirrors keep the pinned native layouts
/// (`bufref_T`, `Error`, `win_execute_T`, `switchwin_T`).
#[cfg(test)]
mod window_layout_tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn native_window_layouts() {
        assert_eq!([size_of::<BufferRef>(), align_of::<BufferRef>()], [16, 8]);
        assert_eq!(
            [
                offset_of!(BufferRef, buffer),
                offset_of!(BufferRef, number),
                offset_of!(BufferRef, free_count)
            ],
            [0, 8, 12]
        );
        assert_eq!(
            [
                size_of::<ApiError>(),
                align_of::<ApiError>(),
                offset_of!(ApiError, kind),
                offset_of!(ApiError, message)
            ],
            [16, 8, 0, 8]
        );
        assert_eq!(
            [
                size_of::<SwitchWin>(),
                align_of::<SwitchWin>(),
                offset_of!(SwitchWin, window),
                offset_of!(SwitchWin, tab),
                offset_of!(SwitchWin, same),
                offset_of!(SwitchWin, visual)
            ],
            [24, 8, 0, 8, 16, 17]
        );
    }

    #[test]
    fn execute_context_matches_offset_consts() {
        assert_eq!(align_of::<ExecuteContext>(), 8);
        assert_eq!(
            [
                size_of::<ExecuteContext>(),
                offset_of!(ExecuteContext, window),
                offset_of!(ExecuteContext, position),
                offset_of!(ExecuteContext, cwd),
                offset_of!(ExecuteContext, status),
                offset_of!(ExecuteContext, acd),
                offset_of!(ExecuteContext, short_name),
                offset_of!(ExecuteContext, switch)
            ],
            [
                EXEC_SIZE,
                EXEC_WIN,
                EXEC_POS,
                EXEC_CWD,
                EXEC_STATUS,
                EXEC_ACD,
                EXEC_SFNAME,
                EXEC_SWITCH
            ]
        );
        assert_eq!(
            [
                EXEC_SIZE,
                EXEC_WIN,
                EXEC_POS,
                EXEC_CWD,
                EXEC_STATUS,
                EXEC_ACD,
                EXEC_SFNAME,
                EXEC_SWITCH
            ],
            [4160, 0, 8, 20, 4116, 4120, 4128, 4136]
        );
    }

    #[test]
    fn window_numbering_predicate_respects_current_hidden_and_focusable() {
        assert!(is_window_numbered(true, true, false));
        assert!(is_window_numbered(false, false, true));
        assert!(!is_window_numbered(false, true, true));
        assert!(!is_window_numbered(false, false, false));
    }

    #[test]
    fn parse_winnr_query_handles_specials_counts_and_invalid_inputs() {
        assert_eq!(parse_winnr_query(b"$"), Some(WinNrQuery::Last));
        assert_eq!(parse_winnr_query(b"#"), Some(WinNrQuery::Prev));
        assert_eq!(
            parse_winnr_query(b"j"),
            Some(WinNrQuery::Neighbor {
                vertical: true,
                backward: false,
                count: 1,
            })
        );
        assert_eq!(
            parse_winnr_query(b"3k"),
            Some(WinNrQuery::Neighbor {
                vertical: true,
                backward: true,
                count: 3,
            })
        );
        assert_eq!(
            parse_winnr_query(b"0h"),
            Some(WinNrQuery::Neighbor {
                vertical: false,
                backward: true,
                count: 1,
            })
        );
        assert_eq!(
            parse_winnr_query(b"-5l"),
            Some(WinNrQuery::Neighbor {
                vertical: false,
                backward: false,
                count: 1,
            })
        );
        assert_eq!(
            parse_winnr_query(b"  +4l"),
            Some(WinNrQuery::Neighbor {
                vertical: false,
                backward: false,
                count: 4,
            })
        );
        // No digits consumed -> strtol leaves end == start, so leading whitespace/sign before dir fails.
        assert_eq!(parse_winnr_query(b"  j"), None);
        assert_eq!(parse_winnr_query(b"-j"), None);
        assert_eq!(parse_winnr_query(b"2x"), None);
        assert_eq!(parse_winnr_query(b""), None);
        assert_eq!(parse_winnr_query(b"$$"), None);
    }

    #[test]
    fn classify_window_type_respects_precedence() {
        assert_eq!(
            classify_window_type(WindowTypeFlags::default()),
            Some(c"unknown")
        );
        let base = WindowTypeFlags {
            exists: true,
            ..Default::default()
        };
        assert_eq!(classify_window_type(base), None);
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_autocmd: true,
                is_preview: true,
                ..base
            }),
            Some(c"autocmd")
        );
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_preview: true,
                is_floating: true,
                ..base
            }),
            Some(c"preview")
        );
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_floating: true,
                is_command: true,
                ..base
            }),
            Some(c"popup")
        );
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_command: true,
                is_quickfix_buf: true,
                ..base
            }),
            Some(c"command")
        );
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_quickfix_buf: true,
                has_llist: false,
                ..base
            }),
            Some(c"quickfix")
        );
        assert_eq!(
            classify_window_type(WindowTypeFlags {
                is_quickfix_buf: true,
                has_llist: true,
                ..base
            }),
            Some(c"loclist")
        );
    }

    #[test]
    fn format_winrestcmd_formats_and_doubles_sequence() {
        assert_eq!(format_winrestcmd([]), "");
        assert_eq!(
            format_winrestcmd([(20, 80)]),
            "1resize 20|vert 1resize 80|1resize 20|vert 1resize 80|"
        );
        assert_eq!(
            format_winrestcmd([(10, 40), (15, 60)]),
            "1resize 10|vert 1resize 40|2resize 15|vert 2resize 60|1resize 10|vert 1resize 40|2resize 15|vert 2resize 60|"
        );
    }

    #[test]
    fn compute_window_fraction_guards_small_height_and_rounds() {
        assert_eq!(compute_window_fraction(0, 0), None);
        assert_eq!(compute_window_fraction(0, 1), None);
        assert_eq!(compute_window_fraction(0, 20), Some(FRACTION_MULT / 40));
        assert_eq!(
            compute_window_fraction(10, 20),
            Some((10 * FRACTION_MULT + FRACTION_MULT / 2) / 20)
        );
    }

    #[test]
    fn clamp_topline_and_splitmove_flags_match_vim_semantics() {
        assert_eq!(clamp_topline(0, 10), 1);
        assert_eq!(clamp_topline(-5, 10), 1);
        assert_eq!(clamp_topline(5, 10), 5);
        assert_eq!(clamp_topline(25, 10), 10);
        assert_eq!(clamp_topline(1, 0), 0);

        assert_eq!(encode_splitmove_flags(false, None), 0);
        assert_eq!(encode_splitmove_flags(true, None), 2);
        assert_eq!(encode_splitmove_flags(false, Some(true)), 0x40);
        assert_eq!(encode_splitmove_flags(false, Some(false)), 0x80);
        assert_eq!(encode_splitmove_flags(true, Some(true)), 0x42);
        assert_eq!(encode_splitmove_flags(true, Some(false)), 0x82);
    }

    #[test]
    fn topframe_height_cmdheight_and_switch_win_defaults() {
        assert_eq!(compute_topframe_cmdheight(1, 1, 20, 18), 3);
        assert_eq!(compute_topframe_cmdheight(2, 1, 20, 20), 2);
        assert_eq!(compute_topframe_cmdheight(1, 2, 20, 25), 1);

        assert_eq!(clamp_topframe_height(24, 1, 1, 1, 30), 21);
        assert_eq!(clamp_topframe_height(24, 1, 0, 0, 15), 15);
        assert_eq!(clamp_topframe_height(24, 3, 1, 0, 20), 20);

        let sw = SwitchWin::default();
        assert!(sw.window.is_null());
        assert!(sw.tab.is_null());
        assert!(!sw.same);
        assert!(!sw.visual);
    }

    #[test]
    fn tab_snapshot_slot_offset_validates_bounds_and_stride() {
        assert!(tab_snapshot_slot_offset(-1).is_none());
        assert!(tab_snapshot_slot_offset(SNAPSHOT_COUNT).is_none());
        let ptr_size = core::mem::size_of::<*mut c_void>();
        for idx in 0..SNAPSHOT_COUNT {
            let offset = tab_snapshot_slot_offset(idx).expect("in-range snapshot slot");
            assert_eq!(offset.offset(), TAB_SNAPSHOT + (idx as usize) * ptr_size);
        }
    }
}
