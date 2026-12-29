//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::Stack;
use crate::{
    autocmd::{context, dispatch},
    options,
    storage::memline::with_buffer_file,
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::ffi::CStr;
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::live_state;
use reovim_base::typed_refs::{LiveBuffer, buf, win};
pub(super) const FLAGS: [i32; 6] = [128, 16, 5, 17, 4, 2];
pub(super) const IDS: [i32; 2] = [61, 225];

/// Pure Safe Rust check: swap files not ending in `wp` (e.g. `.swo`, `.swn`) indicate
/// an existing swap file collision and require unloading the dummy buffer.
#[inline]
fn swap_name_needs_unload(name: &[u8]) -> bool {
    !name.ends_with(b"wp")
}

/// Writes the current directory to `buf`, or why there is none: `:cd` then reports that text.
pub(super) fn current_directory(buf: &mut [u8]) {
    if let Err(why) = crate::runtime_rs::uv::os::current_dir(buf) {
        reovim_base::text::strlcpy_bytes(buf, why.text().to_bytes());
    }
}

/// Goes back to the directory `start`, when a load has left it.
fn restore(start: &CStr) {
    let mut now = vec![0u8; 4096];
    current_directory(&mut now);
    if Ok(start) != CStr::from_bytes_until_nul(&now) {
        let of_window = live_state::current_window().is_some_and(|w| w.has_text(win::LOCALDIR));
        change_directory(start, of_window);
    }
}

/// `:cd {directory}`, or `:lcd` when it is for the window alone.
pub(super) fn change_directory(directory: &CStr, of_window: bool) {
    let mut e = Exarg::new();
    e.cmdidx = IDS[usize::from(of_window)];
    let path = directory.to_bytes_with_nul().to_vec();
    if let Some(mut command) = crate::ex_command::ExCommand::with_line(&mut e, path, 0) {
        crate::upcalls_l4_eval::reovim_upcall_l4e_ex_cd(&mut command);
    }
}

/// The buffer `b` counts no longer as a dummy.
pub(super) fn keep(b: BufferNumber) {
    if let Some(mut b) = b.get_mut() {
        b.update(buf::FLAGS, |flags| *flags &= !FLAGS[0]);
    }
}

/// Wipes out the dummy buffer `b` and goes back to the directory `start`. A buffer that cannot go
/// stays as an ordinary one.
pub(super) fn wipe(b: BufferNumber, start: Option<&CStr>) {
    while let Some(buffer) = b.get().filter(|b| b.read(buf::WINDOWS) > 0) {
        let shown = live_state::windows()
            .nth(1)
            .and_then(|_| live_state::windows().find(|w| w.buffer() == Some(buffer)));
        if !shown.is_some_and(|w| window::win_close(Some(w), false, false) == 1) {
            keep(b);
            return;
        }
    }
    if b.names(live_state::current_buffer()) {
        keep(b);
        return;
    }
    crate::ex_eval::cleanup::with_cleanup(|| window::wipe_buffer(b.get_mut(), true));
    if let Some(start) = start {
        restore(start);
    }
}
pub(super) fn unload(b: BufferNumber, start: &CStr) {
    if b.names(window::host::curbuf_live()) {
        return;
    }
    window::close_buffer(None, b.get_mut(), FLAGS[5], false, true);
    restore(start);
}

/// Loads the file `name` into a buffer of its own, which no list shows, and goes back to the
/// directory `start` when an autocommand has left it. `now` gets the directory it went to.
pub(crate) fn load(name: &CStr, start: &CStr, now: &mut [u8]) -> Option<BufferNumber> {
    let mut new = window::buflist_new(None, None, 1, crate::value::window::DUMMY_CREATION_FLAGS)?;
    let original = BufferNumber::of(new.as_ref());
    let mut loaded = None;
    options::reovim_buf_copy_options(&mut new, FLAGS[2]);
    let opened = original
        .get_mut()
        .is_some_and(|mut new| window::eval_retired::reovim_buffer_open_memline(&mut new));
    if opened && let Some(new) = original.get() {
        let lock = |change: fn(&mut i32)| {
            if let Some(mut new) = original.get_mut() {
                new.update(buf::LOCKED, change);
            }
        };
        lock(|locks| *locks += 1);
        let mut saved = AutoCommandSave::default();
        context::reovim_autocmd_prepare(&mut saved, new);
        window::setfname(window::host::curbuf_live_mut(), Some(name), None, false);
        crate::storage::memline::native::check_need_swap(true);
        keep(BufferNumber::of_opt(window::host::curbuf_live()));
        let read = window::host::read_comparison_file(Some(name), None, None);
        lock(|locks| *locks -= 1);
        // An autocommand can have gone to another buffer, that has the file then.
        let current = window::host::curbuf_live();
        if read == 1 && !reovim_base::editor_globals::got_int() {
            loaded = current
                .filter(|current| current.read(buf::FLAGS) & FLAGS[1] == 0)
                .map(BufferNumber::of);
        }
        context::reovim_autocmd_restore(&mut saved);
        if loaded.is_some_and(|loaded| loaded != original) && original.is_live() {
            dispatch::reovim_autocmd_block();
            wipe(original, None);
            dispatch::reovim_autocmd_unblock();
        }
        if let Some(mut b) = loaded.unwrap_or(original).get_mut() {
            b.update(buf::FLAGS, |flags| *flags |= FLAGS[0]);
        }
    }
    current_directory(now);
    restore(start);
    if !original.is_live() {
        return None;
    }
    if loaded.is_none() {
        wipe(original, Some(start));
    }
    loaded
}
pub(super) fn swap(b: BufferNumber) -> bool {
    let needs_unload = |file: &mut crate::storage::memfile::MemFile| {
        file.name()
            .is_some_and(|name| swap_name_needs_unload(name.to_bytes()))
    };
    b.get()
        .and_then(|buffer| with_buffer_file(buffer, needs_unload))
        .unwrap_or(false)
}
/// Wipes out the buffer that shows the stack, unless a window has it.
pub(super) fn wipe_stack(s: &Stack) {
    let Some(b) = BufferNumber::from(s.buffer.get()).get_mut() else {
        return;
    };
    if b.read(reovim_state::typed_refs::buf::WINDOWS) != 0 {
        return;
    }
    let bare = window::host::curwin_live_mut().filter(|win| win.as_ref().buffer().is_none());
    let null = bare.is_some();
    // `close_buffer()` needs a buffer in the current window.
    if let Some(mut win) = bare {
        win.set_buffer(window::host::curbuf_live().map(LiveBuffer::raw));
    }
    window::close_buffer(None, Some(b), FLAGS[4], false, false);
    s.buffer.set(0);
    if null && let Some(mut win) = window::host::curwin_live_mut() {
        win.set_buffer(None);
    }
}
/// # Safety
/// Editor shutdown runs on the main thread with live tabpage/window/quickfix globals.
pub unsafe extern "C-unwind" fn reovim_qf_dummy_free_all() {
    super::reovim_qf_free_global();
    for w in super::retired::all_tab_windows() {
        if let Some(mut w) = w.id().and_then(WindowId::live_mut) {
            super::free_window(&mut w);
        }
    }
    super::render::scratch_release();
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_name_needs_unload_handles_short_and_standard_swap_names() {
        assert!(!swap_name_needs_unload(b".foo.swp"));
        assert!(!swap_name_needs_unload(b"wp"));
        assert!(swap_name_needs_unload(b".foo.swo"));
        assert!(swap_name_needs_unload(b".foo.swn"));
        assert!(swap_name_needs_unload(b""));
        assert!(swap_name_needs_unload(b"p"));
    }
}
