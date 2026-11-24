//! Select the source and target buffers and drive :diffget, :diffput, do and dp.
use super::{
    Buffers, DiffTabs, diff_redraw,
    retired::{diff_command_host, diff_tabs, diff_update_host},
    status::{reovim_diff_check_with_linestatus, reovim_fold_host, reovim_fold_mutation_host},
    transfer::reovim_diffgetput,
    update::{reovim_autocmd_dispatch_host, reovim_ex_diffupdate},
};
use crate::{
    autocmd::{context, dispatch},
    command::ranges::Exarg,
    cursor::{self, viewport},
    fold,
    options::load,
    storage::{buffer, change::notify, undo},
    ui,
    value::{expression::evaluator::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_long},
    mem::MaybeUninit,
    ptr,
};

#[repr(C)]
pub(super) struct Commands {
    pub(super) get: i32,
    pub(super) put: i32,
    pub(super) operator_beep: u32,
    pub(super) error: unsafe extern "C" fn(i32, *const u8),
}

unsafe fn select_other(e: &Exarg, tabs: &DiffTabs) -> Option<usize> {
    unsafe {
        let w = tabs.windows();
        let buffers = load::<Buffers>(*w.current_tab(), tabs.buffers);
        let commands = diff_command_host();
        if *e.arg == 0 {
            let mut result = None;
            let mut readonly = false;
            for (slot, buf) in buffers.into_iter().enumerate() {
                if buf.is_null() || buf == *w.current_buf() {
                    continue;
                }
                if e.cmdidx == commands.put
                    && load::<i32>(buf, crate::value::window::BUFFER_MODIFIABLE) == 0
                {
                    readonly = true;
                    continue;
                }
                if result.is_some() {
                    (commands.error)(101, e.arg);
                    return None;
                }
                result = Some(slot);
            }
            if result.is_none() {
                (commands.error)(if readonly { 793 } else { 100 }, e.arg);
            }
            return result;
        }
        let bytes = CStr::from_ptr(e.arg.cast()).to_bytes();
        let len = bytes
            .iter()
            .rposition(|b| !matches!(*b, b' ' | b'\t'))
            .map_or(0, |i| i + 1);
        let pattern = &bytes[..len];
        let number = if pattern.iter().all(u8::is_ascii_digit) {
            pattern.iter().fold(0 as c_long, |n, b| {
                n.saturating_mul(10).saturating_add(c_long::from(*b - b'0'))
            }) as i32
        } else {
            let nr = window::reovim_buflist_findpat(e.arg, e.arg.add(len), false, true, false, w);
            if nr < 0 {
                return None;
            }
            nr
        };
        let buf = window::reovim_buflist_findnr(number, w);
        if buf.is_null() {
            (commands.error)(102, e.arg);
            return None;
        }
        if buf == *w.current_buf() {
            return None;
        }
        let other = tabs.slot(*w.current_tab(), buf);
        if other.is_none() {
            (commands.error)(103, e.arg);
        }
        other
    }
}

unsafe fn include_neighbor(e: &mut Exarg, tabs: &DiffTabs) {
    unsafe {
        let w = tabs.windows();
        let mut status = 0;
        if e.line1 == load::<i32>(*w.current_buf(), crate::value::window::BUF_LINES)
            && reovim_diff_check_with_linestatus(*w.current_win(), e.line1, &mut status) == 0
            && status == 0
            && (e.line1 == 1
                || (reovim_diff_check_with_linestatus(*w.current_win(), e.line1 - 1, &mut status)
                    >= 0
                    && status == 0))
        {
            e.line2 += 1;
        } else if e.line1 > 0 {
            e.line1 -= 1;
        }
    }
}

unsafe fn finish(tabs: &DiffTabs) {
    unsafe {
        let update = diff_update_host();
        let w = tabs.windows();
        *update.busy = false;
        if *update.pending {
            reovim_ex_diffupdate(false);
        }
        cursor::reovim_check_cursor(*w.current_win(), crate::host_tables::cursor());
        viewport::reovim_changed_line_abv_curs(tabs.view);
        if tabs.current_head().is_null() {
            let mut win = *w.first_win();
            while !win.is_null() {
                if load::<i32>(win, crate::value::window::WIN_DIFF) != 0
                    && *load::<*const u8>(win, reovim_fold_host.method()) == b'd'
                    && load::<i32>(win, reovim_fold_host.enabled()) != 0
                {
                    fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host);
                }
                win = load(win, crate::value::window::WIN_NEXT);
            }
        }
        if *update.pending {
            *update.pending = false;
        } else {
            diff_redraw(false);
            dispatch::reovim_autocmd_apply(
                update.updated_event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *w.current_buf(),
                &raw const reovim_autocmd_dispatch_host,
            );
        }
    }
}

pub(super) unsafe fn reovim_ex_diffgetput(e: *mut Exarg) {
    unsafe {
        let tabs = diff_tabs();
        let w = tabs.windows();
        let commands = diff_command_host();
        let Some(current) = tabs.slot(*w.current_tab(), *w.current_buf()) else {
            (commands.error)(99, ptr::null());
            return;
        };
        let Some(other) = select_other(&*e, tabs) else {
            return;
        };
        *diff_update_host().busy = true;
        if (*e).addr_count == 0 {
            include_neighbor(&mut *e, tabs);
        }
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        if (*e).cmdidx != commands.get {
            let target = load::<Buffers>(*w.current_tab(), tabs.buffers)[other];
            context::reovim_autocmd_prepare(
                save.as_mut_ptr(),
                target,
                &raw const crate::autocmd::retired::reovim_autocmd_context_host,
            );
        }
        let (from, to) = if (*e).cmdidx == commands.get {
            (other, current)
        } else {
            (current, other)
        };
        if load::<i32>(*w.current_buf(), crate::value::window::BUFFER_CHANGED_FLAG) == 0 {
            notify::reovim_change_warning(
                *w.current_buf(),
                0,
                &raw const crate::storage::change::retired::reovim_storage_notify_host,
            );
            if tabs.slot(*w.current_tab(), *w.current_buf()) != Some(to) {
                (commands.error)(787, ptr::null());
                finish(tabs);
                return;
            }
        }
        reovim_diffgetput(
            (*e).addr_count,
            current as i32,
            from as i32,
            to as i32,
            (*e).line1,
            (*e).line2,
        );
        if (*e).cmdidx != commands.get {
            if *(&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>() {
                undo::reovim_undo_sync(
                    false,
                    &raw const crate::storage::undo::retired::reovim_storage_undo_host,
                );
            }
            context::reovim_autocmd_restore(
                save.as_mut_ptr(),
                &raw const crate::autocmd::retired::reovim_autocmd_context_host,
            );
        }
        finish(tabs);
    }
}

pub(super) unsafe fn reovim_nv_diffgetput(put: bool, count: usize) {
    unsafe {
        let w = diff_tabs().windows();
        let h = diff_command_host();
        if buffer::reovim_buffer_type(
            *w.current_buf(),
            4,
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast(),
        ) {
            ui::reovim_vim_beep(
                h.operator_beep,
                &raw const crate::ui::retired::reovim_ui_host,
            );
            return;
        }
        let mut arg = if count == 0 {
            Vec::new()
        } else {
            count.to_string().into_bytes()
        };
        arg.push(0);
        let mut e: Exarg = core::mem::zeroed();
        e.arg = arg.as_mut_ptr();
        e.cmdidx = if put { h.put } else { h.get };
        e.line1 = load(*w.current_win(), w.win_cursor());
        e.line2 = e.line1;
        reovim_ex_diffgetput(&mut e);
    }
}
