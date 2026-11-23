//! Ex UI connection, Lua command dispatch and tab-list controllers.
use super::{
    buffer_commands::BufferCommandHost,
    filename::FilenameHost,
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost, read},
};
use crate::decoration::ApiError;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct UiCommandHost {
    pub range: *const RangeHost,
    pub navigation: *const NavigationHost,
    pub buffers: *const BufferCommandHost,
    pub filename: *const FilenameHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub current_ui: *const u64,
    pub exiting: *mut bool,
    pub modifiers: *mut c_void,
    pub modifier_tab: *const i32,
    pub modifier_split: *const i32,
    pub runtimepath: *const *mut u8,
    pub last_tab: *const *mut c_void,
    pub interrupted: *const bool,
    pub scroll: *mut i32,
    pub message_col: *const i32,
    pub windows: bool,
    pub active: unsafe extern "C" fn() -> usize,
    pub connect: unsafe extern "C-unwind" fn(u64, *mut u8, *mut ApiError),
    pub find_channel: unsafe extern "C" fn(u64) -> *mut c_void,
    pub detach: unsafe extern "C" fn(u64, bool, *mut ApiError),
    pub disconnect: unsafe extern "C-unwind" fn(u64, *mut ApiError, bool),
    pub close: unsafe extern "C-unwind" fn(u64, i32, *mut *const u8) -> bool,
    pub clear_error: unsafe extern "C" fn(*mut ApiError),
    pub hidden_console: unsafe extern "C" fn(),
    pub log_detach: unsafe extern "C" fn(u64),
    pub exit: unsafe extern "C-unwind" fn(i32) -> !,
    pub error_exit: unsafe extern "C" fn(i64),
    pub lua: unsafe extern "C-unwind" fn(i32, *const u8, usize, *const u8, *mut ApiError),
    pub add_modifiers: unsafe extern "C" fn(*mut u8, *mut c_void, *mut bool) -> usize,
    pub environment: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
    pub start: unsafe extern "C" fn(),
    pub kind: unsafe extern "C" fn(*const u8),
    pub putchar: unsafe extern "C" fn(i32),
    pub tab_title: unsafe extern "C" fn(*mut u8, usize, i32),
    pub outtrans: unsafe extern "C" fn(*const u8, i32, bool) -> i32,
    pub breakcheck: unsafe extern "C" fn(),
    pub home_replace: unsafe extern "C" fn(*const c_void, *const u8, *mut u8, usize, bool) -> usize,
}
unsafe fn id(h: &UiCommandHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &UiCommandHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
fn empty_error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}
/// # Safety
/// Native UI/channel services own references; channel ID is reread after each detach callback as in C.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_detach(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        if !e.is_null() && (*e).forceit != 0 {
            (h.error)(0, c"bang (!) not supported yet".as_ptr().cast());
            return;
        }
        if *h.current_ui == 0 {
            (h.error)(0, c"UI not attached".as_ptr().cast());
            return;
        }
        let channel = (h.find_channel)(*h.current_ui);
        if channel.is_null() {
            (h.error)(1, ptr::null());
            return;
        }
        let mut error = empty_error();
        (h.detach)(*slot::<u64>(channel, 0, h), true, &mut error);
        (h.clear_error)(&mut error);
        let mut error = empty_error();
        (h.disconnect)(*slot::<u64>(channel, 0, h), &mut error, true);
        if error.kind != -1 {
            (h.error)(0, error.message);
            (h.clear_error)(&mut error);
            return;
        }
        let mut message = ptr::null();
        let closed = (h.close)(*slot::<u64>(channel, 0, h), id(h, 0), &mut message);
        if !closed && !message.is_null() {
            (h.error)(0, message);
            return;
        }
        if h.windows {
            (h.hidden_console)();
        }
        (h.log_detach)(*slot::<u64>(channel, 0, h));
    }
}
/// # Safety
/// Connect borrows the command address; error cleanup and optional process exit follow Native UI count semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_connect(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let stop = (*e).forceit != 0 && (h.active)() == 1;
        let mut error = empty_error();
        (h.connect)(*h.current_ui, (*e).arg, &mut error);
        if error.kind != -1 {
            (h.error)(0, error.message);
            (h.clear_error)(&mut error);
            return;
        }
        reovim_ex_detach(ptr::null_mut(), host);
        if stop {
            *h.exiting = true;
            (h.exit)(0);
        }
    }
}
/// # Safety
/// Command argument and temporary modifier buffer are borrowed only during synchronous Lua execution.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_checkhealth(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let mut error = empty_error();
        let mut mods = [0u8; 1024];
        let mut len = 0;
        if *h.modifier_tab > 0 || *h.modifier_split != 0 {
            let mut multi = false;
            len = (h.add_modifiers)(mods.as_mut_ptr(), h.modifiers, &mut multi);
            assert!(len < mods.len());
        }
        (h.lua)(0, mods.as_ptr(), len, (*e).arg, &mut error);
        if error.kind == -1 {
            return;
        }
        let runtime = (h.environment)(c"VIMRUNTIME".as_ptr().cast());
        if runtime.is_null() {
            (h.error)(2, ptr::null());
        } else {
            unsafe extern "C" {
                fn strstr(s: *const u8, needle: *const u8) -> *mut u8;
            }
            (h.error)(
                if !strstr(*h.runtimepath, runtime).is_null() {
                    3
                } else {
                    4
                },
                runtime,
            );
        }
        (h.error)(5, error.message);
        (h.clear_error)(&mut error);
    }
}
/// # Safety
/// Lua error objects remain owned until message emission and exactly one clear.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_lsp(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let mut error = empty_error();
        (h.lua)(1, ptr::null(), 0, (*e).arg, &mut error);
        if error.kind != -1 {
            (h.error)(6, error.message);
        }
        (h.clear_error)(&mut error);
    }
}
/// # Safety
/// Native error text is static; Exarg retains its borrowed pointer until command error processing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_nogui(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        (*e).errmsg = ((*(*host).filename).error_text)(16).cast_mut();
    }
}
/// # Safety
/// Host exit callback is the nonreturning Native getout service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_cquit(e: *mut Exarg, host: *const UiCommandHost) -> ! {
    unsafe {
        let h = &*host;
        let status = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            id(h, 1)
        };
        (h.error_exit)(i64::from(status));
        (h.exit)(status)
    }
}
/// # Safety
/// Tab/window traversal re-reads live Native next pointers and message globals across callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tabs(host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let file = &*h.filename;
        let mut count = 1;
        (h.kind)(c"list_cmd".as_ptr().cast());
        (h.start)();
        *h.scroll = 1;
        let last = if ((*h.navigation).valid_tab)(*h.last_tab) {
            *slot::<*mut c_void>(*h.last_tab, 1, h)
        } else {
            ptr::null_mut()
        };
        let mut tab = *(*h.range).first_tab;
        while !tab.is_null() {
            if *h.interrupted {
                break;
            }
            if *h.message_col > 0 {
                (h.putchar)(10);
            }
            (h.tab_title)(file.io, file.io_size, count);
            count += 1;
            (h.outtrans)(file.io, id(h, 2), false);
            (h.breakcheck)();
            let mut w = if tab == *(*h.range).tab {
                *(*h.range).first_window
            } else {
                *slot::<*mut c_void>(tab, 2, h)
            };
            while !w.is_null() {
                if *h.interrupted {
                    break;
                }
                if !*slot::<bool>(w, 3, h) || *slot::<bool>(w, 4, h) {
                    w = read(w, 5, &*h.range);
                    continue;
                }
                (h.putchar)(10);
                (h.putchar)(i32::from(if w == *(*h.range).window {
                    b'>'
                } else if w == last {
                    b'#'
                } else {
                    b' '
                }));
                (h.putchar)(32);
                let b = *slot::<*mut c_void>(w, 5, h);
                (h.putchar)(i32::from(if ((*h.buffers).changed)(b) {
                    b'+'
                } else {
                    b' '
                }));
                (h.putchar)(32);
                let special = ((*h.buffers).special_name)(b);
                if !special.is_null() {
                    let special = ((*h.buffers).special_name)(b);
                    crate::text::reovim_text_strlcpy(file.io, special, file.io_size);
                } else {
                    (h.home_replace)(b, *slot::<*mut u8>(b, 6, h), file.io, file.io_size, true);
                }
                (h.outtrans)(file.io, 0, false);
                (h.breakcheck)();
                w = read(w, 5, &*h.range);
            }
            tab = read(tab, 10, &*h.range);
        }
    }
}

crate::foundations::layout!(
    reovim_ex_ui_uicommandhost_layout,
    UiCommandHost {
        range,
        navigation,
        buffers,
        filename,
        offsets,
        ids,
        current_ui,
        exiting,
        modifiers,
        modifier_tab,
        modifier_split,
        runtimepath,
        last_tab,
        interrupted,
        scroll,
        message_col,
        windows,
        active,
        connect,
        find_channel,
        detach,
        disconnect,
        close,
        clear_error,
        hidden_console,
        log_detach,
        exit,
        error_exit,
        lua,
        add_modifiers,
        environment,
        error,
        start,
        kind,
        putchar,
        tab_title,
        outtrans,
        breakcheck,
        home_replace
    }
);
