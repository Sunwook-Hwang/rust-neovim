//! Load, patch and activate the terminal's capabilities before starting input.
use super::{
    Tui,
    output::{self, reovim_tui_terminfo_out as ti},
    profile, read, reovim_tui_query_bg_color_noflush, reovim_tui_query_extended_underline,
    reovim_tui_query_kitty_keyboard, reovim_tui_request_term_mode, reovim_tui_set_term_mode, write,
};
use crate::{
    allocation::{Arena, reovim_arena_strdup, xfree},
    environment::{reovim_os_env_exists as os_env_exists, reovim_os_getenv},
    event::runtime,
    input::os::{OsHost, reovim_os_isatty},
    terminfo::entries::{self, Entry},
};
use core::{
    ffi::{CStr, c_long},
    ptr,
};
#[repr(C)]
pub(super) struct Startup {
    pub(super) bufpos: usize,
    pub(super) default_attr: usize,
    pub(super) can_clear_attr: usize,
    pub(super) is_invisible: usize,
    pub(super) want_invisible: usize,
    pub(super) busy: usize,
    pub(super) set_cursor_color_as_str: usize,
    pub(super) cursor_has_color: usize,
    pub(super) resize_events_enabled: usize,
    pub(super) grapheme_clusters: usize,
    pub(super) resize_events: usize,
    pub(super) theme_updates: usize,
    pub(super) showing_mode: usize,
    pub(super) enable_focus_reporting: usize,
    pub(super) disable_focus_reporting: usize,
    pub(super) out_fd: usize,
    pub(super) out_isatty: usize,
    pub(super) tui_data: usize,
    pub(super) ti_arena: usize,
    pub(super) term: usize,
    pub(super) ti: usize,
    pub(super) terminfo_found_in_db: usize,
    pub(super) screen_or_tmux: usize,
    pub(super) rgb: usize,
    pub(super) can_change_scroll_region: usize,
    pub(super) can_set_lr_margin: usize,
    pub(super) can_scroll: usize,
    pub(super) can_erase_chars: usize,
    pub(super) immediate_wrap_after_last_column: usize,
    pub(super) bce: usize,
    pub(super) has_left_and_right_margin_mode: usize,
    pub(super) has_sync_mode: usize,
    pub(super) output_handle: usize,
    pub(super) write_loop: usize,
    pub(super) change_scroll_region: i32,
    pub(super) set_lr_margin: i32,
    pub(super) delete_line: i32,
    pub(super) parm_delete_line: i32,
    pub(super) insert_line: i32,
    pub(super) parm_insert_line: i32,
    pub(super) erase_chars: i32,
    pub(super) enter_ca_mode: i32,
    pub(super) keypad_xmit: i32,
    pub(super) clear_screen: i32,
    pub(super) set_underline_style: i32,
    pub(super) stdout_fd: i32,
    pub(super) intr: i32,
}
unsafe extern "C" {
    static reovim_os_input_host: OsHost;
    static mut t_colors: i32;
    fn strtol(text: *const u8, end: *mut *mut u8, base: i32) -> c_long;
    fn uv_tty_init(loop_: Tui, tty: Tui, fd: i32, readable: i32) -> i32;
    #[cfg(not(windows))]
    fn uv_tty_set_mode(tty: Tui, mode: i32) -> i32;
    fn uv_pipe_init(loop_: Tui, pipe: Tui, ipc: i32) -> i32;
    fn uv_pipe_open(pipe: Tui, fd: i32) -> i32;
    fn uv_strerror(code: i32) -> *const u8;
}
struct Env(*mut u8);
impl Env {
    fn get(name: &CStr) -> Self {
        Self(unsafe { reovim_os_getenv(name.as_ptr().cast()) })
    }
    fn bytes(&self) -> &[u8] {
        if self.0.is_null() {
            &[]
        } else {
            unsafe { CStr::from_ptr(self.0.cast()).to_bytes() }
        }
    }
    fn num(&self, fallback: i32) -> i32 {
        if self.0.is_null() {
            fallback
        } else {
            unsafe { strtol(self.0, ptr::null_mut(), 10) as i32 }
        }
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        unsafe {
            xfree(self.0.cast());
        }
    }
}
unsafe fn check(operation: &CStr, code: i32) {
    if code != 0 {
        unsafe {
            crate::logging::log_fmt(
                4,
                ptr::null(),
                c"terminfo_start",
                line!(),
                true,
                format_args!(
                    "{} failed: {}",
                    operation.to_string_lossy(),
                    crate::logging::cstr_lossy(uv_strerror(code)),
                ),
            );
        }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_terminfo_start(tui: Tui) {
    unsafe {
        let h = super::retired::startup_host();
        write(tui, h.bufpos, 0usize);
        for offset in [
            h.default_attr,
            h.can_clear_attr,
            h.want_invisible,
            h.busy,
            h.set_cursor_color_as_str,
            h.cursor_has_color,
            h.resize_events_enabled,
            h.grapheme_clusters,
            h.resize_events,
            h.theme_updates,
        ] {
            write(tui, offset, false);
        }
        write(tui, h.is_invisible, true);
        write(tui, h.showing_mode, 0i32);
        for o in [h.enable_focus_reporting, h.disable_focus_reporting] {
            write(tui, o, ptr::null::<u8>());
        }
        write(tui, h.out_fd, h.stdout_fd);
        let tty = reovim_os_isatty(h.stdout_fd, &raw const reovim_os_input_host);
        write(tui, h.out_isatty, tty);
        write(tui, h.tui_data, tui);
        let arena = tui.byte_add(h.ti_arena).cast::<Arena>();
        arena.write(Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        });
        debug_assert!(read::<*const u8>(tui, h.term).is_null());
        let term = Env::get(c"TERM");
        #[cfg(windows)]
        let term = {
            let mut term = term;
            let mut guessed = ptr::null();
            // UV_TTY_SUPPORTED == 0 in libuv's uv_tty_vtermstate_t.
            crate::os_win_console::reovim_os_tty_guess_term(&mut guessed, h.stdout_fd, 0);
            if term.0.is_null() && !guessed.is_null() {
                term.0 = crate::allocation::xstrdup(guessed);
                crate::environment::reovim_os_setenv(c"TERM".as_ptr().cast(), guessed, 1);
            }
            term
        };
        let ent = tui.byte_add(h.ti).cast::<Entry>();
        let found = !term.0.is_null() && entries::terminfo_from_database(ent, term.0.cast(), arena);
        write(tui, h.terminfo_found_in_db, found);
        if found {
            write(
                tui,
                h.term,
                reovim_arena_strdup(arena, term.0, crate::allocation::host()),
            );
        } else {
            let mut name = ptr::null();
            let builtin = entries::terminfo_from_builtin(term.0.cast(), &mut name);
            ptr::copy_nonoverlapping(builtin, ent, 1);
            write(tui, h.term, name);
        }
        let color = Env::get(c"COLORTERM");
        let prog = Env::get(c"TERM_PROGRAM");
        let vte = Env::get(c"VTE_VERSION");
        let konsole = Env::get(c"KONSOLE_VERSION");
        let version = Env::get(c"TERM_PROGRAM_VERSION");
        let family = |name: &[u8]| entries::family(term.bytes(), name);
        let app = prog.bytes();
        let iterm = app.windows(9).any(|s| s == b"iTerm.app");
        let nsterm = app.windows(14).any(|s| s == b"Apple_Terminal") || family(b"nsterm");
        let k = family(b"konsole")
            || os_env_exists(c"KONSOLE_PROFILE_NAME".as_ptr().cast(), true)
            || os_env_exists(c"KONSOLE_DBUS_SESSION".as_ptr().cast(), true);
        let kv = konsole.num(i32::from(k));
        let vv = vte.num(0);
        let screen = family(b"screen");
        let tmux = family(b"tmux") || os_env_exists(c"TMUX".as_ptr().cast(), true);
        let wez = if app == b"WezTerm" {
            version.0
        } else {
            ptr::null_mut()
        };
        write(tui, h.screen_or_tmux, screen || tmux);
        // Detect native truecolor before adding fallback RGB capabilities.
        write(
            tui,
            h.rgb,
            output::reovim_tui_term_has_truecolor(tui, color.0),
        );
        profile::reovim_tui_patch_terminfo_bugs(tui, term.0, color.0, vv, kv, iterm, nsterm);
        profile::reovim_tui_augment_terminfo(tui, term.0, vv, kv, wez, iterm, nsterm);
        let has = |id: i32| !(*output::cap(tui, id)).is_null();
        write(tui, h.can_change_scroll_region, has(h.change_scroll_region));
        write(tui, h.can_set_lr_margin, has(h.set_lr_margin));
        write(
            tui,
            h.can_scroll,
            [
                h.delete_line,
                h.parm_delete_line,
                h.insert_line,
                h.parm_insert_line,
            ]
            .into_iter()
            .all(has),
        );
        write(tui, h.can_erase_chars, has(h.erase_chars));
        write(
            tui,
            h.immediate_wrap_after_last_column,
            family(b"conemu") || family(b"cygwin") || family(b"win32con") || family(b"interix"),
        );
        write(tui, h.bce, (*ent).bce);
        t_colors = (*ent).max_colors;
        for id in [h.enter_ca_mode, h.keypad_xmit, h.clear_screen] {
            ti(tui, id);
        }
        reovim_tui_set_term_mode(tui, 2004, true);
        write(tui, h.has_left_and_right_margin_mode, false);
        write(tui, h.has_sync_mode, false);
        if !nsterm {
            for m in [69, 2026, 2027, 2031, 2048] {
                reovim_tui_request_term_mode(tui, m);
            }
        }
        // Screen, tmux and Terminal.app cannot reliably answer DECRQSS.
        if !(has(h.set_underline_style) || screen || tmux || nsterm) {
            reovim_tui_query_extended_underline(tui);
        }
        reovim_tui_query_kitty_keyboard(tui);
        reovim_tui_query_bg_color_noflush(tui);
        let loop_ = tui.byte_add(h.write_loop);
        let handle = tui.byte_add(h.output_handle);
        runtime::uv_loop_init(loop_);
        if tty {
            check(c"uv_tty_init", uv_tty_init(loop_, handle, h.stdout_fd, 0));
            #[cfg(not(windows))]
            {
                let mut remaining = 10;
                let code = loop {
                    let code = uv_tty_set_mode(handle, 2);
                    if code != h.intr || remaining == 0 {
                        break code;
                    }
                    remaining -= 1;
                };
                check(c"uv_tty_set_mode", code);
            }
        } else {
            check(c"uv_pipe_init", uv_pipe_init(loop_, handle, 0));
            check(c"uv_pipe_open", uv_pipe_open(handle, h.stdout_fd));
        }
        output::reovim_tui_flush_buf(tui);
    }
}
