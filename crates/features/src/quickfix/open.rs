//! Quickfix window creation and file-window selection preserve live editor state.
use super::{Stack, buffer, command, lifecycle, properties, retired, window_state};
use crate::{
    options::{
        self, OptionData, OptionString, OptionValue,
        ids::{K_OPT_BUFHIDDEN, K_OPT_BUFTYPE, K_OPT_FOLDMETHOD, K_OPT_SWAPFILE},
    },
    storage::buffer::{BufferTypeKind, buffer_type_live},
    upcalls_l4_eval::reovim_upcall_l4e_do_ecmd as reovim_do_ecmd,
    value::{
        abi_types::Exarg,
        window::{self, host},
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_state::typed_refs::{LiveBuffer, LiveTabpage, LiveWindow, win};

const USE_LAST: u32 = 32;

/// Typed Neovim buffer-type discriminator matching `BufferTypeKind` (`Help`, `Normal`, `Quickfix`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BufType {
    Help = 0,
    Normal = 1,
    Quickfix = 2,
}

impl BufType {
    /// Converts this quickfix-facing discriminator to the core [`BufferTypeKind`].
    #[inline]
    pub(super) const fn into_kind(self) -> BufferTypeKind {
        match self {
            Self::Help => BufferTypeKind::Help,
            Self::Normal => BufferTypeKind::Normal,
            Self::Quickfix => BufferTypeKind::Quickfix,
        }
    }
}

/// Pure Safe Rust split-flag builder for opening a new quickfix/location window.
#[inline]
pub(crate) const fn qf_split_flags(has_split_modifiers: bool, is_quickfix: bool) -> i32 {
    let mut flags = if has_split_modifiers {
        0
    } else if is_quickfix {
        0x10
    } else {
        0x40
    };
    flags |= 0x100;
    if is_quickfix {
        flags |= 0x400;
    }
    flags
}

/// Pure Safe Rust `do_ecmd` flag builder for quickfix buffer attachment.
#[inline]
pub(crate) const fn qf_ecmd_flags(has_existing_buf: bool) -> i32 {
    0x01 + 0x40 + if has_existing_buf { 0x04 } else { 0 }
}

/// Pure Safe Rust check for whether a horizontal quickfix window should be resized.
#[inline]
pub(crate) const fn qf_should_resize_height(
    target: i32,
    height: i32,
    hsep: i32,
    status_height: i32,
    tabline_height: i32,
    cmdline_row: i32,
) -> bool {
    target != height && height + hsep + status_height + tabline_height < cmdline_row
}

pub(super) fn is_type(b: LiveBuffer<'_>, t: BufType) -> bool {
    buffer_type_live(b, t.into_kind())
}

fn reset() {
    if let Some(mut curwin) = host::curwin_live_mut() {
        curwin.write(win::SCROLLBIND, 0);
        curwin.write(win::CURSORBIND, 0);
    }
}

/// Finds the first visible, focusable help window in the current tabpage.
pub fn reovim_qf_open_find_help() -> *mut c_void {
    host::windows_live_iter()
        .find(|w| {
            w.buffer().is_some_and(|b| is_type(b, BufType::Help))
                && !w.is_hidden()
                && w.is_focusable()
        })
        .map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

/// Finds the first normal-buffer window in the current tabpage.
pub fn reovim_qf_open_find_normal() -> *mut c_void {
    host::windows_live_iter()
        .find(|w| w.buffer().is_some_and(|b| is_type(b, BufType::Normal)))
        .map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

fn find_qf_window<'a>(s: &Stack) -> Option<LiveWindow<'a>> {
    properties::find_window_live(s)
}

fn goto_quickfix(s: &Stack, resize: bool, size: i32, vertical: bool) -> i32 {
    let Some(win) = find_qf_window(s) else {
        return 0;
    };
    let tabline_height = window::reovim_tabline_height();
    // SAFETY: `win` is a live `win_T*`, and `current_win` is live on the editor main thread.
    unsafe {
        window::reovim_win_goto(win.as_ptr());
        if resize && let Some(cur) = host::curwin_live() {
            if vertical {
                if size != win.width() {
                    window::reovim_win_setwidth_win(size, cur.as_ptr());
                }
            } else if qf_should_resize_height(
                size,
                win.height(),
                win.hsep(),
                win.status_height(),
                tabline_height,
                reovim_base::editor_globals::cmdline_row(),
            ) {
                window::reovim_win_setheight_win(size, cur.as_ptr());
            }
        }
    }
    1
}

fn find_tab_window_for_buf<'a>(number: i32) -> Option<(LiveTabpage<'a>, LiveWindow<'a>)> {
    let curtab_ptr = host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    for tp in host::tabpages_live_iter() {
        let first = if tp.as_ptr() == curtab_ptr {
            host::firstwin_live()
        } else {
            tp.first_win()
        };
        if let Some(win) = core::iter::successors(first, |w| w.next())
            .find(|w| w.buffer().is_some_and(|b| b.number() == number))
        {
            return Some((tp, win));
        }
    }
    None
}

/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub fn reovim_qf_open_tab_file(number: i32) -> bool {
    let Some((tp, win)) = find_tab_window_for_buf(number) else {
        return false;
    };
    // SAFETY: `tp` and `win` are live `tabpage_T*` and `win_T*` on the editor main thread.
    unsafe {
        window::reovim_goto_tabpage_win(tp.as_ptr(), win.as_ptr());
    }
    true
}

fn find_location_target_win<'a>(number: i32) -> Option<LiveWindow<'a>> {
    if let Some(win) =
        host::windows_live_iter().find(|w| w.buffer().is_some_and(|b| b.number() == number))
    {
        return Some(win);
    }
    let start = host::curwin_live()?;
    let mut cur = start;
    loop {
        if cur.buffer().is_some_and(|b| is_type(b, BufType::Normal)) {
            return Some(cur);
        }
        cur = cur.prev().or_else(host::lastwin_live)?;
        if cur.as_ptr() == start.as_ptr() {
            return Some(cur);
        }
    }
}

/// Jumps to a window suitable for opening a location-list target buffer.
pub(crate) fn reovim_qf_open_location_file(
    p: Option<LiveWindow<'_>>,
    number: i32,
    reference: *mut Stack,
) {
    let target = p.or_else(|| find_location_target_win(number));
    let p = target.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: `p` is a live `win_T*` on the editor main thread.
    unsafe {
        window::reovim_win_goto(p);
    }
    if target.is_none_or(|w| retired::win_ll(w).is_null()) && !reference.is_null() {
        lifecycle::reovim_qf_set_location(p, reference);
    }
}

fn find_quick_file_target<'a>(number: i32) -> Option<LiveWindow<'a>> {
    let curwin = host::curwin_live()?;
    let mut w = curwin;
    let mut alternate: Option<LiveWindow<'a>> = None;
    loop {
        if w.buffer().is_some_and(|b| b.number() == number) {
            return Some(w);
        }
        w = w.prev().or_else(host::lastwin_live)?;
        if w.buffer().is_some_and(|b| is_type(b, BufType::Quickfix))
            && w.read(win::LLIST_REF).is_null()
        {
            if host::switchbuf_flags_val() & USE_LAST != 0
                && let Some(prev) = host::prevwin_live()
                && host::windows_live_iter().any(|cand| cand.as_ptr() == prev.as_ptr())
                && prev.read(win::FIXBUF) == 0
            {
                return Some(prev);
            }
            if let Some(alt) = alternate {
                return Some(alt);
            }
            return curwin.prev().or_else(|| curwin.next());
        }
        if alternate.is_none()
            && w.read(win::PREVIEW) == 0
            && w.read(win::FIXBUF) == 0
            && w.buffer().is_some_and(|b| is_type(b, BufType::Normal))
        {
            alternate = Some(w);
        }
    }
}

/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub fn reovim_qf_open_quick_file(number: i32) {
    let target = find_quick_file_target(number).map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: `target` is null or a live `win_T*` on the editor main thread.
    unsafe {
        window::reovim_win_goto(target);
    }
}

/// Opens a split window for jumping to a quickfix/location-list entry.
/// Returns the emptied 'switchbuf', or `None` when no window could be opened.
pub(crate) fn reovim_qf_open_file(
    reference: *mut Stack,
) -> Option<reovim_base::option_text::OverriddenOption> {
    let flags = 0x80 | if reference.is_null() { 0 } else { 0x100 };
    // SAFETY: `win_split` runs on the main thread.
    if unsafe { window::reovim_win_split(0, flags) } == 0 {
        return None;
    }
    let blanked = reovim_base::option_values::SWITCHBUF.blank();
    reovim_base::editor_globals::SWB_FLAGS.set(0);
    reset();
    if !reference.is_null()
        && let Some(curwin) = host::curwin_live()
    {
        lifecycle::reovim_qf_set_location(curwin.as_ptr(), reference);
    }
    Some(blanked)
}

fn build_local_option_value(text: Option<&'static CStr>) -> OptionValue {
    match text {
        Some(s) => OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: s.as_ptr().cast_mut().cast(),
                    size: s.to_bytes().len(),
                },
            },
        },
        None => OptionValue {
            kind: 0,
            data: OptionData { boolean: 0 },
        },
    }
}

fn set_local_option(opt_id: i32, text: Option<&'static CStr>) {
    let value = build_local_option_value(text);
    // SAFETY: Main-thread local option update for the current quickfix window/buffer.
    unsafe {
        options::reovim_set_option_value_give_err(opt_id, value, retired::OPT_LOCAL);
    }
}

fn set_options() {
    set_local_option(K_OPT_SWAPFILE, None);
    set_local_option(K_OPT_BUFTYPE, Some(c"quickfix"));
    set_local_option(K_OPT_BUFHIDDEN, Some(c"hide"));
    reset();
    if let Some(mut curwin) = host::curwin_live_mut() {
        curwin.write(win::DIFF, 0);
    }
    set_local_option(K_OPT_FOLDMETHOD, Some(c"manual"));
}

fn open_new(s: *mut Stack, height: i32) -> i32 {
    let old = host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let tab = host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let previous = old;
    // SAFETY: Caller supplies a live `Stack*` and editor window/buffer/option globals are live on the main thread.
    unsafe {
        let b = window_state::reovim_qf_find_buffer(s);
        let flags = qf_split_flags(*host::split_modifiers() != 0, (*s).kind == 0);
        if window::reovim_win_split(height, flags) == 0 {
            return 0;
        }
        reset();
        if (*s).kind == 1
            && let Some(mut curwin) = host::curwin_live_mut()
        {
            curwin.write(win::LLIST_REF, s.cast());
            (*s).refs += 1;
        }
        let ecmd_win = if old == host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr) {
            old
        } else {
            ptr::null_mut()
        };
        let number = LiveBuffer::from_raw(b).map_or(0, LiveBuffer::number);
        let ecmd_flags = qf_ecmd_flags(!b.is_null());
        if reovim_do_ecmd(
            number,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            ecmd_flags,
            ecmd_win,
        ) == 0
        {
            return 0;
        }
        if b.is_null()
            && let Some(curbuf) = host::curbuf_live()
        {
            (*s).buffer = curbuf.number();
        }
        if !host::curbuf_live().is_some_and(|cur| is_type(cur, BufType::Quickfix)) {
            set_options();
        }
        if let Some(curwin) = host::curwin_live()
            && host::curtab_live().is_some_and(|t| t.as_ptr() == tab)
            && curwin.width() == host::columns_val()
        {
            window::reovim_win_setheight_win(height, curwin.as_ptr());
        }
        if let Some(mut curwin) = host::curwin_live_mut() {
            curwin.write(win::FIXHEIGHT, 1);
        }
        if host::windows_live_iter().any(|w| w.as_ptr() == previous) {
            *host::prev_win() = previous;
        }
        1
    }
}

/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
pub(crate) fn reovim_qf_open(e: *mut Exarg) {
    let s = command::reovim_qf_command_stack(e, true);
    if s.is_null() {
        return;
    }
    super::reovim_qf_increment_busy();
    // SAFETY: `e` is a live `exarg_T*` and `s` is a live `Stack*` on the editor main thread.
    unsafe {
        let has_addr = (*e).addr_count != 0;
        let height = if has_addr { (*e).line2 } else { 10 };
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        let mut status = 0;
        if host::tab_modifier_val() == 0 {
            status = goto_quickfix(&*s, has_addr, height, *host::split_modifiers() & 2 != 0);
        }
        if status == 0 && open_new(s, height) == 0 {
            super::reovim_qf_decrement_busy();
            return;
        }
        let l = (*s).current_list_ptr();
        buffer::reovim_qf_buffer_title(l);
        let line = (*l).index;
        let buf_ptr = host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
        let win_handle = host::curwin_live().map_or(0, LiveWindow::handle);
        buffer::reovim_qf_buffer_fill(l, buf_ptr, ptr::null_mut(), win_handle);
        super::reovim_qf_decrement_busy();
        if let Some(mut curwin) = host::curwin_live_mut() {
            let mut pos = curwin.as_ref().read(win::CURSOR);
            pos.line = line;
            pos.col = 0;
            curwin.write(win::CURSOR, pos);
        }
        if let Some(curwin) = host::curwin_live() {
            let win_ptr = curwin.as_ptr();
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(win_ptr);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(win_ptr);
        }
    }
}

/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
pub(super) use reovim_qf_open as reovim_qf_open_native;

#[cfg(test)]
mod tests {
    use super::{
        BufType, build_local_option_value, qf_ecmd_flags, qf_should_resize_height, qf_split_flags,
    };
    use crate::storage::buffer::BufferTypeKind;

    #[test]
    fn qf_open_flag_and_resize_helpers_match_vim_rules() {
        assert_eq!(qf_split_flags(false, true), 0x10 | 0x100 | 0x400);
        assert_eq!(qf_split_flags(false, false), 0x40 | 0x100);
        assert_eq!(qf_split_flags(true, true), 0x100 | 0x400);
        assert_eq!(qf_split_flags(true, false), 0x100);
        assert_eq!(qf_ecmd_flags(false), 0x41);
        assert_eq!(qf_ecmd_flags(true), 0x45);
        assert!(qf_should_resize_height(10, 5, 1, 1, 1, 20));
        assert!(!qf_should_resize_height(5, 5, 1, 1, 1, 20));
        assert!(!qf_should_resize_height(10, 17, 1, 1, 1, 20));
    }

    #[test]
    fn buftype_and_local_option_helpers_map_safely() {
        assert_eq!(BufType::Help.into_kind(), BufferTypeKind::Help);
        assert_eq!(BufType::Normal.into_kind(), BufferTypeKind::Normal);
        assert_eq!(BufType::Quickfix.into_kind(), BufferTypeKind::Quickfix);
        assert_eq!(build_local_option_value(None).kind, 0);
        assert_eq!(build_local_option_value(Some(c"quickfix")).kind, 2);
    }
}
