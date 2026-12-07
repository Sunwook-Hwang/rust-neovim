//! Clipboard provider conversion and deferred batch ownership compose Rust register/value kernels.
use super::register::{self, YankRegister};
use crate::value::expression::evaluator::retired::eval_call_provider as dn_eval_call_provider;
use crate::value::expression::evaluator::retired::eval_has_provider as dn_eval_has_provider;
use crate::{
    allocation::{self},
    decoration::ApiString,
    value::{self, List, Value},
};
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use core::{ffi::CStr, ptr};
// passb-adapter:eval_call_provider
#[inline]
unsafe fn eval_call_provider(
    name: *const u8,
    method: *const u8,
    args: *mut core::ffi::c_void,
    discard: bool,
) -> Value {
    unsafe { dn_eval_call_provider(name as _, method as _, args as _, discard as _) as _ }
}
static BATCH_CHANGE_COUNT: AtomicI32 = AtomicI32::new(0);
static CLIPBOARD_DELAY_UPDATE: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_NEEDS_UPDATE: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_DIDWARN: AtomicBool = AtomicBool::new(false);

const UNNAMED: u32 = 1;
const UNNAMED_PLUS: u32 = 2;
const MOTION_UNKNOWN: i32 = -1;
const MOTION_CHAR: i32 = 0;
const MOTION_LINE: i32 = 1;
const MOTION_BLOCK: i32 = 2;

use crate::message::reovim_msg as msg;
use crate::message::reovim_redirecting as redirecting;

unsafe fn clipboard_message(kind: i32) {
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
unsafe fn clipboard_provider(setting: bool, args: *mut List) -> Value {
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

#[allow(non_upper_case_globals)]
pub static reovim_clipboard_host: u8 = 0;

#[inline]
unsafe fn cb_flags() -> u32 {
    unsafe {
        *crate::startup::globals_retired::cb_flags
            .get()
            .cast_const()
            .cast::<u32>()
    }
}

pub(crate) unsafe fn unnamed_clipboard_active() -> bool {
    unsafe { cb_flags() & (UNNAMED | UNNAMED_PLUS) != 0 }
}

/// # Safety
/// Native register globals and provider callbacks are live; provider reentry may update batch flags.
pub unsafe fn reovim_clipboard_adjust(
    name: *mut i32,
    quiet: bool,
    writing: bool,
) -> *mut YankRegister {
    unsafe {
        let explicit = matches!(*name, 42 | 43);
        let implicit = *name == 0 && cb_flags() & (UNNAMED | UNNAMED_PLUS) != 0;
        if !explicit && !implicit {
            return ptr::null_mut();
        }
        if !dn_eval_has_provider(c"clipboard".as_ptr().cast(), false) {
            if BATCH_CHANGE_COUNT.load(Ordering::Relaxed) <= 1
                && !quiet
                && (!CLIPBOARD_DIDWARN.load(Ordering::Relaxed) || (explicit && redirecting() == 0))
            {
                CLIPBOARD_DIDWARN.store(true, Ordering::Relaxed);
                clipboard_message(0);
            }
            return ptr::null_mut();
        }
        if explicit {
            let star = *name == 42;
            let target = register::reovim_get_y_register(if star { 37 } else { 38 });
            if writing && cb_flags() & (if star { UNNAMED } else { UNNAMED_PLUS }) != 0 {
                CLIPBOARD_NEEDS_UPDATE.store(false, Ordering::Relaxed);
            }
            return target;
        }
        if writing && CLIPBOARD_DELAY_UPDATE.load(Ordering::Relaxed) {
            CLIPBOARD_NEEDS_UPDATE.store(true, Ordering::Relaxed);
            return ptr::null_mut();
        }
        if !writing && CLIPBOARD_NEEDS_UPDATE.load(Ordering::Relaxed) {
            return ptr::null_mut();
        }
        if cb_flags() & UNNAMED_PLUS != 0 {
            *name = if cb_flags() & UNNAMED != 0 && writing {
                34
            } else {
                43
            };
            register::reovim_get_y_register(38)
        } else {
            *name = 42;
            register::reovim_get_y_register(37)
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
) -> bool {
    unsafe {
        let reg = reovim_clipboard_adjust(&mut name, quiet, false);
        if reg.is_null() {
            return false;
        }
        register::reovim_free_register(reg);
        let args = value::reovim_tv_list_alloc(1);
        let byte = name as u8;
        value::reovim_tv_list_append_string(args, &byte, 1);
        let result = clipboard_provider(false, args);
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
                    0 => MOTION_UNKNOWN,
                    b'v' | b'c' => MOTION_CHAR,
                    b'V' | b'l' => MOTION_LINE,
                    b'b' | 22 => MOTION_BLOCK,
                    _ => break 'convert false,
                };
            } else {
                lines = list;
                (*reg).motion = MOTION_UNKNOWN;
            }
            let count = length(lines) as usize;
            (*reg).lines =
                allocation::reovim_xcalloc(count, core::mem::size_of::<ApiString>()).cast();
            (*reg).count = count;
            (*reg).width = 0;
            (*reg).additional = ptr::null_mut();
            (*reg).timestamp = 0;
            // A list only this call holds (not the provider's cache) gives its
            // strings to the register instead of being copied line by line.
            let owned = !lines.is_null() && (*list).refs == 1 && (*lines).refs == 1;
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
                let data = if owned && !(*item).value.data.string.is_null() {
                    core::mem::replace(&mut (*item).value.data.string, ptr::null_mut())
                } else {
                    crate::input::save_string(text, len)
                };
                *(*reg).lines.add(index) = ApiString { data, size: len };
                index += 1;
                item = (*item).next;
            }
            if (*reg).count > 0 && (*(*reg).lines.add((*reg).count - 1)).size == 0 {
                if (*reg).motion != MOTION_CHAR {
                    crate::input::free((*(*reg).lines.add((*reg).count - 1)).data.cast());
                    (*reg).count -= 1;
                    if (*reg).motion == MOTION_UNKNOWN {
                        (*reg).motion = MOTION_LINE;
                    }
                }
            } else if (*reg).motion == MOTION_UNKNOWN {
                (*reg).motion = MOTION_CHAR;
            }
            register::reovim_update_yankreg_width(reg);
            true
        };
        if !success {
            if !(*reg).lines.is_null() {
                for index in 0..(*reg).count {
                    crate::input::free((*(*reg).lines.add(index)).data.cast());
                }
                crate::input::free((*reg).lines.cast());
            }
            (*reg).lines = ptr::null_mut();
            (*reg).count = 0;
            (*reg).additional = ptr::null_mut();
            (*reg).timestamp = 0;
            if show_error {
                clipboard_message(1);
            }
        }
        *target = reg;
        success
    }
}
/// # Safety
/// Register contents remain valid through list construction; provider owns its original argument lifecycle.
pub unsafe fn reovim_clipboard_set(mut name: i32, reg: *mut YankRegister) {
    unsafe {
        if reovim_clipboard_adjust(&mut name, false, true).is_null() {
            return;
        }
        let lines = value::reovim_tv_list_alloc(
            (*reg).count as isize + isize::from((*reg).motion != MOTION_CHAR),
        );
        for index in 0..(*reg).count {
            let line = &*(*reg).lines.add(index);
            value::reovim_tv_list_append_string(lines, line.data, line.size as i32 as isize);
        }
        let kind = if (*reg).motion == MOTION_LINE {
            value::reovim_tv_list_append_string(lines, ptr::null(), 0);
            b'V'
        } else if (*reg).motion == MOTION_CHAR {
            b'v'
        } else if (*reg).motion == MOTION_BLOCK {
            value::reovim_tv_list_append_string(lines, ptr::null(), 0);
            b'b'
        } else {
            std::process::abort()
        };
        let args = value::reovim_tv_list_alloc(3);
        value::reovim_tv_list_append_list(args, lines);
        value::reovim_tv_list_append_string(args, &kind, 1);
        let byte = name as u8;
        value::reovim_tv_list_append_string(args, &byte, 1);
        clipboard_provider(true, args);
    }
}
/// Nested batches defer provider writes until the outermost batch ends.
pub fn reovim_clipboard_start() {
    let count = BATCH_CHANGE_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if count <= 1 {
        CLIPBOARD_DELAY_UPDATE.store(true, Ordering::Relaxed);
    }
}
/// # Safety
/// Globals preserve Native nesting; needs_update is cleared before provider reentry.
pub unsafe fn reovim_clipboard_end() {
    let count = BATCH_CHANGE_COUNT.fetch_sub(1, Ordering::Relaxed) - 1;
    if count > 0 {
        return;
    }
    CLIPBOARD_DELAY_UPDATE.store(false, Ordering::Relaxed);
    if CLIPBOARD_NEEDS_UPDATE.swap(false, Ordering::Relaxed) {
        // SAFETY: Caller guarantees main-thread clipboard provider and register invariants.
        unsafe { reovim_clipboard_set(0, register::reovim_get_y_previous()) };
    }
}
/// # Safety
/// Temporarily resets batch state and may call a reentrant clipboard provider.
pub unsafe fn reovim_clipboard_save() -> i32 {
    let saved = BATCH_CHANGE_COUNT.swap(0, Ordering::Relaxed);
    CLIPBOARD_DELAY_UPDATE.store(false, Ordering::Relaxed);
    if CLIPBOARD_NEEDS_UPDATE.swap(false, Ordering::Relaxed) {
        // SAFETY: Caller guarantees main-thread clipboard provider and register invariants.
        unsafe { reovim_clipboard_set(0, register::reovim_get_y_previous()) };
    }
    saved
}
/// Restores batch count outside a batch.
pub fn reovim_clipboard_restore(saved: i32) {
    assert_eq!(BATCH_CHANGE_COUNT.load(Ordering::Relaxed), 0);
    BATCH_CHANGE_COUNT.store(saved, Ordering::Relaxed);
    if saved > 0 {
        CLIPBOARD_DELAY_UPDATE.store(true, Ordering::Relaxed);
    }
}

/// # Safety
/// Direct C entry point for `adjust_clipboard_name`.
pub use reovim_clipboard_adjust as adjust_clipboard_name;

/// # Safety
/// Direct C entry point for `get_clipboard`.
pub unsafe extern "C-unwind" fn get_clipboard(
    name: i32,
    target: *mut *mut YankRegister,
    quiet: bool,
) -> bool {
    unsafe { reovim_clipboard_get(name, target, quiet) }
}

/// # Safety
/// Direct C entry point for `set_clipboard`.
pub use reovim_clipboard_set as set_clipboard;

/// # Safety
/// Direct C entry point for `start_batch_changes`.
pub use reovim_clipboard_start as start_batch_changes;

/// # Safety
/// Direct C entry point for `end_batch_changes`.
pub use reovim_clipboard_end as end_batch_changes;

/// # Safety
/// Direct C entry point for `save_batch_count`.
pub use reovim_clipboard_save as save_batch_count;

/// # Safety
/// Direct C entry point for `restore_batch_count`.
pub use reovim_clipboard_restore as restore_batch_count;
