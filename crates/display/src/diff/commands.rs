//! Select the source and target buffers and drive :diffget, :diffput, do and dp.
use super::{
    current_diff, current_slot, diff_redraw,
    retired::{diff_command_host, diff_update_host},
    status::{LineState, line_state},
    transfer::reovim_diffgetput,
    update::reovim_ex_diffupdate,
};
use crate::value::ex_command::ExCommand;
use crate::{
    autocmd::context,
    fold,
    storage::{change::notify, undo},
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::ffi::c_long;
use reovim_base::typed_refs::{BufferRef, buf, win};

pub(super) struct Commands {
    pub(super) get: i32,
    pub(super) put: i32,
    pub(super) operator_beep: u32,
    pub(super) error: fn(i32, &[u8]),
}

fn select_other(e: &Exarg) -> Option<usize> {
    let buffers = current_diff(|diff| diff.buffers);
    let commands = diff_command_host();
    let bytes = e.argument().to_bytes();
    if bytes.is_empty() {
        let mut result = None;
        let mut readonly = false;
        for (slot, buf) in buffers.into_iter().enumerate() {
            let Some(buf) = buf else {
                continue;
            };
            if buf.as_ptr() == reovim_base::live_state::current_buffer_ptr() {
                continue;
            }
            if e.cmdidx == commands.put && buf.read(reovim_state::typed_refs::buf::MODIFIABLE) == 0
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
        let nr = window::buflist_findpat(bytes, pattern.len(), false, true, false);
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
    if buf == reovim_base::live_state::current_buffer_ptr() {
        return None;
    }
    let other = BufferRef::from_raw(buf.cast()).and_then(current_slot);
    if other.is_none() {
        (commands.error)(103, bytes);
    }
    other
}

fn include_neighbor(e: &mut ExCommand<'_>) {
    let check = |line| {
        reovim_base::live_state::current_window()
            .map_or_else(LineState::default, |win| line_state(win, line, true))
    };
    let at_end =
        reovim_base::live_state::current_buffer().is_some_and(|buf| e.line1 == buf.line_count());
    if at_end {
        let cur = check(e.line1);
        if cur.fill == 0
            && cur.status == 0
            && (e.line1 == 1 || {
                let prev = check(e.line1 - 1);
                prev.fill >= 0 && prev.status == 0
            })
        {
            e.set_line2(e.line2 + 1);
            return;
        }
    }
    if e.line1 > 0 {
        e.set_line1(e.line1 - 1);
    }
}

fn current_buffer_slot() -> Option<usize> {
    crate::value::window::host::curbuf_live().and_then(|buffer| current_slot(buffer.raw()))
}

fn finish() {
    let update = diff_update_host();
    reovim_base::diff_state::set_diff_busy(false);
    if reovim_base::diff_state::diff_pending() {
        reovim_ex_diffupdate(false);
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(crate::value::window::host::curwin());
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();
    if current_diff(|diff| diff.blocks.is_empty()) {
        for window in reovim_base::live_state::windows() {
            let is_diff_fold = window.read_cstr_bytes(win::FOLDMETHOD).first() == Some(&b'd');
            if window.read(win::DIFF) != 0 && is_diff_fold && window.read(win::FOLDENABLE) != 0 {
                fold::update_all(&mut window.to_mut());
            }
        }
    }
    if reovim_base::diff_state::diff_pending() {
        reovim_base::diff_state::set_diff_pending(false);
    } else {
        diff_redraw(false);
        crate::autocmd::fire(crate::autocmd::AutoEvent::current(update.updated_event));
    }
}

/// `:diffget` and `:diffput`.
pub fn reovim_ex_diffgetput(e: &mut ExCommand<'_>) {
    let commands = diff_command_host();
    let Some(current) = current_buffer_slot() else {
        (commands.error)(99, b"");
        return;
    };
    let Some(other) = select_other(e) else {
        return;
    };
    reovim_base::diff_state::set_diff_busy(true);
    if e.addr_count == 0 {
        include_neighbor(e);
    }
    let mut save = AutoCommandSave::default();
    if e.cmdidx != commands.get {
        let target = current_diff(|diff| diff.buffers[other]).expect("the buffer is in the diff");
        context::reovim_autocmd_prepare(&mut save, target.as_live());
    }
    let (from, to) = if e.cmdidx == commands.get {
        (other, current)
    } else {
        (current, other)
    };
    if reovim_base::live_state::current_buffer().is_some_and(|b| b.read(buf::CHANGED) == 0) {
        notify::reovim_change_warning(reovim_base::live_state::current_buffer_ptr(), 0);
        if current_buffer_slot() != Some(to) {
            (commands.error)(787, b"");
            finish();
            return;
        }
    }
    reovim_diffgetput(e.addr_count, current, from, to, e.line1, e.line2);
    if e.cmdidx != commands.get {
        if reovim_base::editor_globals::key_typed() {
            undo::reovim_undo_sync(false);
        }
        context::reovim_autocmd_restore(&mut save);
    }
    finish();
}

pub extern "C" fn reovim_nv_diffgetput(put: bool, count: usize) {
    let h = diff_command_host();
    if crate::value::window::host::curbuf_live()
        .is_some_and(|b| b.has_type(reovim_base::typed_refs::BufferTypeKind::Prompt))
    {
        crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(h.operator_beep);
        return;
    }
    let mut arg = if count == 0 {
        Vec::new()
    } else {
        count.to_string().into_bytes()
    };
    arg.push(0);
    let mut e = Exarg::new();
    e.cmdidx = if put { h.put } else { h.get };
    e.line1 = reovim_base::live_state::current_window().map_or(0, |win| win.read(win::CURSOR).line);
    e.line2 = e.line1;
    let mut command = ExCommand::with_line(&mut e, arg, 0).expect("the count ends in a NUL");
    reovim_ex_diffgetput(&mut command);
}
