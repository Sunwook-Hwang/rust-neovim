//! Clipboard provider conversion and deferred batch ownership compose Rust register/value kernels.
use super::register::{self, RegisterHost, YankRegister};
use crate::{
    allocation::{self, AllocationHost},
    decoration::ApiString,
    value::{self, List, Value},
};
use core::{ffi::CStr, ptr};
#[repr(C)]
pub struct ClipboardHost {
    pub registers: *const RegisterHost,
    pub allocation: *const AllocationHost,
    pub batch: *mut i32,
    pub delayed: *mut bool,
    pub needs_update: *mut bool,
    pub warned: *mut bool,
    pub flags: *const u32,
    pub unnamed: u32,
    pub unnamed_plus: u32,
    pub motion_unknown: i32,
    pub motion_char: i32,
    pub motion_line: i32,
    pub motion_block: i32,
    pub provider_exists: unsafe extern "C-unwind" fn() -> bool,
    pub redirecting: unsafe extern "C" fn() -> i32,
    pub message: unsafe extern "C-unwind" fn(i32),
    pub provider: unsafe extern "C-unwind" fn(bool, *mut List) -> Value,
}
unsafe impl Sync for ClipboardHost {}

static mut BATCH_CHANGE_COUNT: i32 = 0;
static mut CLIPBOARD_DELAY_UPDATE: bool = false;
static mut CLIPBOARD_NEEDS_UPDATE: bool = false;
static mut CLIPBOARD_DIDWARN: bool = false;

unsafe extern "C" {
    static reovim_register_host: RegisterHost;
    static reovim_allocation_host: AllocationHost;
    static mut cb_flags: u32;
    fn redirecting() -> i32;
    fn eval_has_provider(name: *const core::ffi::c_char, fast: bool) -> bool;
    fn eval_call_provider(
        name: *const u8,
        method: *const u8,
        args: *mut core::ffi::c_void,
        discard: bool,
    ) -> Value;
    #[allow(clashing_extern_declarations)]
    fn msg(s: *const u8, hl_id: i32) -> bool;
}

unsafe extern "C-unwind" fn clipboard_available() -> bool {
    unsafe { eval_has_provider(c"clipboard".as_ptr(), false) }
}
unsafe extern "C-unwind" fn clipboard_message(kind: i32) {
    unsafe {
        if kind == 0 {
            msg(
                c"clipboard: No provider. Try \":checkhealth\" or \":h clipboard\"."
                    .as_ptr()
                    .cast(),
                0,
            );
        } else {
            crate::message::emsg(c"clipboard: provider returned invalid data".as_ptr().cast());
        }
    }
}
unsafe extern "C-unwind" fn clipboard_provider(setting: bool, args: *mut List) -> Value {
    let method = if setting { c"set" } else { c"get" };
    unsafe {
        eval_call_provider(
            c"clipboard".as_ptr().cast(),
            method.as_ptr().cast(),
            args.cast(),
            setting,
        )
    }
}

#[unsafe(no_mangle)]
pub static reovim_clipboard_host: ClipboardHost = ClipboardHost {
    registers: &raw const reovim_register_host,
    allocation: &raw const reovim_allocation_host,
    batch: &raw mut BATCH_CHANGE_COUNT,
    delayed: &raw mut CLIPBOARD_DELAY_UPDATE,
    needs_update: &raw mut CLIPBOARD_NEEDS_UPDATE,
    warned: &raw mut CLIPBOARD_DIDWARN,
    flags: &raw const cb_flags,
    unnamed: 1,
    unnamed_plus: 2,
    motion_unknown: -1,
    motion_char: 0,
    motion_line: 1,
    motion_block: 2,
    provider_exists: clipboard_available,
    redirecting,
    message: clipboard_message,
    provider: clipboard_provider,
};

/// # Safety
/// Native register globals and provider callbacks are live; provider reentry may update batch flags.
pub(crate) unsafe fn reovim_clipboard_adjust(
    name: *mut i32,
    quiet: bool,
    writing: bool,
    host: *const ClipboardHost,
) -> *mut YankRegister {
    unsafe {
        let h = &*host;
        let explicit = matches!(*name, 42 | 43);
        let implicit = *name == 0 && *h.flags & (h.unnamed | h.unnamed_plus) != 0;
        if !explicit && !implicit {
            return ptr::null_mut();
        }
        if !(h.provider_exists)() {
            if *h.batch <= 1 && !quiet && (!*h.warned || (explicit && (h.redirecting)() == 0)) {
                *h.warned = true;
                (h.message)(0);
            }
            return ptr::null_mut();
        }
        if explicit {
            let star = *name == 42;
            let target = register::reovim_get_y_register(if star { 37 } else { 38 }, h.registers);
            if writing && *h.flags & (if star { h.unnamed } else { h.unnamed_plus }) != 0 {
                *h.needs_update = false;
            }
            return target;
        }
        if writing && *h.delayed {
            *h.needs_update = true;
            return ptr::null_mut();
        }
        if !writing && *h.needs_update {
            return ptr::null_mut();
        }
        if *h.flags & h.unnamed_plus != 0 {
            *name = if *h.flags & h.unnamed != 0 && writing {
                34
            } else {
                43
            };
            register::reovim_get_y_register(38, h.registers)
        } else {
            *name = 42;
            register::reovim_get_y_register(37, h.registers)
        }
    }
}
unsafe fn length(list: *mut List) -> i32 {
    unsafe { if list.is_null() { 0 } else { (*list).len } }
}
/// # Safety
/// Provider values retain their Native lifetime; target receives Native-owned strings and storage.
pub(crate) unsafe fn reovim_clipboard_get(
    mut name: i32,
    target: *mut *mut YankRegister,
    quiet: bool,
    host: *const ClipboardHost,
) -> bool {
    unsafe {
        let h = &*host;
        let r = &*h.registers;
        let v = r.values;
        let reg = reovim_clipboard_adjust(&mut name, quiet, false, host);
        if reg.is_null() {
            return false;
        }
        register::reovim_free_register(reg, h.registers);
        let args = value::reovim_tv_list_alloc(v, 1);
        let byte = name as u8;
        value::reovim_tv_list_append_string(v, args, &byte, 1);
        let result = (h.provider)(false, args);
        let mut show_error = true;
        let success = 'convert: {
            if result.kind != 4 {
                if result.kind == 1 && result.data.number == 0 {
                    show_error = false;
                }
                break 'convert false;
            }
            let list = result.data.list;
            let lines;
            if length(list) == 2 && (*(*list).first).value.kind == 4 {
                lines = (*(*list).first).value.data.list;
                let kind = &(*(*list).last).value;
                if kind.kind != 2 {
                    break 'convert false;
                }
                let text = kind.data.string;
                if text.is_null() || CStr::from_ptr(text.cast()).to_bytes().len() > 1 {
                    break 'convert false;
                }
                (*reg).motion = match *text {
                    0 => h.motion_unknown,
                    b'v' | b'c' => h.motion_char,
                    b'V' | b'l' => h.motion_line,
                    b'b' | 22 => h.motion_block,
                    _ => break 'convert false,
                };
            } else {
                lines = list;
                (*reg).motion = h.motion_unknown;
            }
            let count = length(lines) as usize;
            (*reg).lines =
                allocation::reovim_xcalloc(count, core::mem::size_of::<ApiString>(), h.allocation)
                    .cast();
            (*reg).count = count;
            (*reg).width = 0;
            (*reg).additional = ptr::null_mut();
            (*reg).timestamp = 0;
            let mut item = if lines.is_null() {
                ptr::null_mut()
            } else {
                (*lines).first
            };
            let mut index = 0;
            while !item.is_null() {
                if (*item).value.kind != 2 {
                    break 'convert false;
                }
                let text = (*item).value.data.string;
                let text = if text.is_null() {
                    c"".as_ptr().cast()
                } else {
                    text
                };
                let len = CStr::from_ptr(text.cast()).to_bytes().len();
                *(*reg).lines.add(index) = ApiString {
                    data: (*r.input).save_string(text, len),
                    size: len,
                };
                index += 1;
                item = (*item).next;
            }
            if (*reg).count > 0 && (*(*reg).lines.add((*reg).count - 1)).size == 0 {
                if (*reg).motion != h.motion_char {
                    (*r.input).free((*(*reg).lines.add((*reg).count - 1)).data.cast());
                    (*reg).count -= 1;
                    if (*reg).motion == h.motion_unknown {
                        (*reg).motion = h.motion_line;
                    }
                }
            } else if (*reg).motion == h.motion_unknown {
                (*reg).motion = h.motion_char;
            }
            register::reovim_update_yankreg_width(reg, h.registers);
            true
        };
        if !success {
            if !(*reg).lines.is_null() {
                for index in 0..(*reg).count {
                    (*r.input).free((*(*reg).lines.add(index)).data.cast());
                }
                (*r.input).free((*reg).lines.cast());
            }
            (*reg).lines = ptr::null_mut();
            (*reg).count = 0;
            (*reg).additional = ptr::null_mut();
            (*reg).timestamp = 0;
            if show_error {
                (h.message)(1);
            }
        }
        *target = reg;
        success
    }
}
/// # Safety
/// Register contents remain valid through list construction; provider owns its original argument lifecycle.
pub(crate) unsafe fn reovim_clipboard_set(
    mut name: i32,
    reg: *mut YankRegister,
    host: *const ClipboardHost,
) {
    unsafe {
        let h = &*host;
        if reovim_clipboard_adjust(&mut name, false, true, host).is_null() {
            return;
        }
        let v = (*h.registers).values;
        let lines = value::reovim_tv_list_alloc(
            v,
            (*reg).count as isize + isize::from((*reg).motion != h.motion_char),
        );
        for index in 0..(*reg).count {
            let line = &*(*reg).lines.add(index);
            value::reovim_tv_list_append_string(v, lines, line.data, line.size as i32 as isize);
        }
        let kind = if (*reg).motion == h.motion_line {
            value::reovim_tv_list_append_string(v, lines, ptr::null(), 0);
            b'V'
        } else if (*reg).motion == h.motion_char {
            b'v'
        } else if (*reg).motion == h.motion_block {
            value::reovim_tv_list_append_string(v, lines, ptr::null(), 0);
            b'b'
        } else {
            std::process::abort()
        };
        let args = value::reovim_tv_list_alloc(v, 3);
        value::reovim_tv_list_append_list(v, args, lines);
        value::reovim_tv_list_append_string(v, args, &kind, 1);
        let byte = name as u8;
        value::reovim_tv_list_append_string(v, args, &byte, 1);
        (h.provider)(true, args);
    }
}
/// # Safety
/// Shared batch globals are writable; nested batches defer provider writes.
unsafe fn reovim_clipboard_start(host: *const ClipboardHost) {
    unsafe {
        let h = &*host;
        *h.batch += 1;
        if *h.batch <= 1 {
            *h.delayed = true;
        }
    }
}
/// # Safety
/// Globals preserve Native nesting; needs_update is cleared before provider reentry.
unsafe fn reovim_clipboard_end(host: *const ClipboardHost) {
    unsafe {
        let h = &*host;
        *h.batch -= 1;
        if *h.batch > 0 {
            return;
        }
        *h.delayed = false;
        if *h.needs_update {
            *h.needs_update = false;
            reovim_clipboard_set(0, register::reovim_get_y_previous(h.registers), host);
        }
    }
}
/// # Safety
/// Temporarily resets batch state and may call a reentrant clipboard provider.
pub(crate) unsafe fn reovim_clipboard_save(host: *const ClipboardHost) -> i32 {
    unsafe {
        let h = &*host;
        let saved = *h.batch;
        *h.batch = 0;
        *h.delayed = false;
        if *h.needs_update {
            *h.needs_update = false;
            reovim_clipboard_set(0, register::reovim_get_y_previous(h.registers), host);
        }
        saved
    }
}
/// # Safety
/// Native callers restore only outside a batch.
pub(crate) unsafe fn reovim_clipboard_restore(saved: i32, host: *const ClipboardHost) {
    unsafe {
        let h = &*host;
        assert!(*h.batch == 0);
        *h.batch = saved;
        if *h.batch > 0 {
            *h.delayed = true;
        }
    }
}

/// # Safety
/// Direct C entry point for `adjust_clipboard_name`.
#[unsafe(export_name = "adjust_clipboard_name")]
pub unsafe extern "C-unwind" fn adjust_clipboard_name(
    name: *mut i32,
    quiet: bool,
    writing: bool,
) -> *mut YankRegister {
    unsafe { reovim_clipboard_adjust(name, quiet, writing, &raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `get_clipboard`.
#[unsafe(export_name = "get_clipboard")]
pub unsafe extern "C-unwind" fn get_clipboard(
    name: i32,
    target: *mut *mut YankRegister,
    quiet: bool,
) -> bool {
    unsafe { reovim_clipboard_get(name, target, quiet, &raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `set_clipboard`.
#[unsafe(export_name = "set_clipboard")]
pub unsafe extern "C-unwind" fn set_clipboard(name: i32, reg: *mut YankRegister) {
    unsafe { reovim_clipboard_set(name, reg, &raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `start_batch_changes`.
#[unsafe(export_name = "start_batch_changes")]
pub unsafe extern "C" fn start_batch_changes() {
    unsafe { reovim_clipboard_start(&raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `end_batch_changes`.
#[unsafe(export_name = "end_batch_changes")]
pub unsafe extern "C-unwind" fn end_batch_changes() {
    unsafe { reovim_clipboard_end(&raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `save_batch_count`.
#[unsafe(export_name = "save_batch_count")]
pub unsafe extern "C-unwind" fn save_batch_count() -> i32 {
    unsafe { reovim_clipboard_save(&raw const reovim_clipboard_host) }
}

/// # Safety
/// Direct C entry point for `restore_batch_count`.
#[unsafe(export_name = "restore_batch_count")]
pub unsafe extern "C" fn restore_batch_count(saved: i32) {
    unsafe { reovim_clipboard_restore(saved, &raw const reovim_clipboard_host) }
}
