//! Select the source and target buffers and drive :diffget, :diffput, do and dp.
use super::{
    Buffers, DiffTabs, diff_redraw,
    retired::{diff_command_host, diff_tabs, diff_update_host},
    status::reovim_diff_check_with_linestatus,
    transfer::reovim_diffgetput,
    update::reovim_ex_diffupdate,
};
use crate::{
    autocmd::{context, dispatch},
    fold,
    options::load,
    storage::{buffer, change::notify, undo},
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_long},
    mem::MaybeUninit,
    ptr,
};

pub(super) struct Commands {
    pub(super) get: i32,
    pub(super) put: i32,
    pub(super) operator_beep: u32,
    pub(super) error: fn(i32, &[u8]),
}

fn select_other(e: &Exarg, tabs: &DiffTabs) -> Option<usize> {
    // SAFETY: Main-thread current tabpage and `e.arg` NUL-terminated buffer argument.
    unsafe {
        let buffers = load::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let commands = diff_command_host();
        if *e.arg == 0 {
            let mut result = None;
            let mut readonly = false;
            for (slot, buf) in buffers.into_iter().enumerate() {
                if buf.is_null() || buf == *crate::value::window::host::current_buf() {
                    continue;
                }
                if e.cmdidx == commands.put
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                        .read(reovim_state::typed_refs::buf::MODIFIABLE)
                        == 0
                {
                    readonly = true;
                    continue;
                }
                if result.is_some() {
                    (commands.error)(101, b"");
                    return None;
                }
                result = Some(slot);
            }
            if result.is_none() {
                (commands.error)(if readonly { 793 } else { 100 }, b"");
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
            let nr = window::reovim_buflist_findpat(
                pattern.as_ptr(),
                pattern.as_ptr().add(pattern.len()),
                false,
                true,
                false,
            );
            if nr < 0 {
                return None;
            }
            nr
        };
        let buf = window::reovim_buflist_findnr(number);
        if buf.is_null() {
            (commands.error)(102, bytes);
            return None;
        }
        if buf == *crate::value::window::host::current_buf() {
            return None;
        }
        let other = tabs.current_slot(buf);
        if other.is_none() {
            (commands.error)(103, bytes);
        }
        other
    }
}

fn include_neighbor(e: &mut Exarg, _tabs: &DiffTabs) {
    // SAFETY: Main-thread current buffer and window for range adjustment.
    unsafe {
        let mut status = 0;
        if e.line1
            == reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::LINES)
            && reovim_diff_check_with_linestatus(
                *crate::value::window::host::current_win(),
                e.line1,
                &mut status,
            ) == 0
            && status == 0
            && (e.line1 == 1
                || (reovim_diff_check_with_linestatus(
                    *crate::value::window::host::current_win(),
                    e.line1 - 1,
                    &mut status,
                ) >= 0
                    && status == 0))
        {
            e.line2 += 1;
        } else if e.line1 > 0 {
            e.line1 -= 1;
        }
    }
}

fn finish(tabs: &DiffTabs) {
    // SAFETY: Main-thread diff update and redraw after `:diffget`/`:diffput`.
    unsafe {
        let update = diff_update_host();
        super::retired::set_diff_busy(false);
        if super::retired::diff_pending() {
            reovim_ex_diffupdate(false);
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
            *crate::value::window::host::current_win(),
        );
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();
        if tabs.current_head().is_null() {
            let mut win = *crate::value::window::host::first_win();
            while !win.is_null() {
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::DIFF)
                    != 0
                    && *load::<*const u8>(win, crate::fold::host::method()) == b'd'
                    && load::<i32>(win, crate::fold::host::enabled()) != 0
                {
                    fold::reovim_fold_update_all(win);
                }
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
        }
        if super::retired::diff_pending() {
            super::retired::set_diff_pending(false);
        } else {
            diff_redraw(false);
            dispatch::reovim_autocmd_apply(
                update.updated_event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *crate::value::window::host::current_buf(),
            );
        }
    }
}

pub unsafe extern "C" fn reovim_ex_diffgetput(e: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main editor thread.
    unsafe {
        let tabs = diff_tabs();
        let commands = diff_command_host();
        let Some(current) = tabs.current_slot(*crate::value::window::host::current_buf()) else {
            (commands.error)(99, b"");
            return;
        };
        let Some(other) = select_other(&*e, tabs) else {
            return;
        };
        super::retired::set_diff_busy(true);
        if (*e).addr_count == 0 {
            include_neighbor(&mut *e, tabs);
        }
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        if (*e).cmdidx != commands.get {
            let target =
                load::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers)[other];
            context::reovim_autocmd_prepare(save.as_mut_ptr(), target);
        }
        let (from, to) = if (*e).cmdidx == commands.get {
            (other, current)
        } else {
            (current, other)
        };
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::CHANGED)
            == 0
        {
            notify::reovim_change_warning(*crate::value::window::host::current_buf(), 0);
            if tabs.current_slot(*crate::value::window::host::current_buf()) != Some(to) {
                (commands.error)(787, b"");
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
            if *crate::startup::globals_retired::KeyTyped
                .get()
                .cast_const()
                .cast::<bool>()
            {
                undo::reovim_undo_sync(false);
            }
            context::reovim_autocmd_restore(save.as_mut_ptr());
        }
        finish(tabs);
    }
}

pub unsafe extern "C" fn reovim_nv_diffgetput(put: bool, count: usize) {
    // SAFETY: Main-thread Normal-mode `do`/`dp` handler on `curbuf`/`curwin`.
    unsafe {
        let h = diff_command_host();
        if buffer::reovim_buffer_type(*crate::value::window::host::current_buf(), 4) {
            crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(h.operator_beep);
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
        e.line1 = load(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        );
        e.line2 = e.line1;
        reovim_ex_diffgetput(&mut e);
    }
}
