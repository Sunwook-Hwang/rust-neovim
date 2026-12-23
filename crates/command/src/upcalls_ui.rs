//! Screen and UI services this crate calls in `reovim-ui`, which sits above it.
//!
//! `reovim-ui` defines each of them as a safe `extern "C-unwind" fn` (`upcall_export!(safe ..)`):
//! the arguments are plain scalars and there is nothing for a caller to uphold.

macro_rules! ui_services {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $declared:ident;)*) => {
        // SAFETY: The crate above exports these names with these signatures, as safe functions.
        unsafe extern "C-unwind" {
            $(pub safe fn $name($($arg: $ty),*) $(-> $ret)?;)*
        }
        // The signature is the one `reovim-core` checks against the definition.
        $(const _: unsafe extern "C-unwind" fn($($ty),*) $(-> $ret)? = crate::$declared::$name;)*
    };
}

ui_services! {
    reovim_upcall_l6s_clearmode(), upcalls_l6_screen;
    reovim_upcall_l6s_redraw_all_later(kind: i32), upcalls_l6_screen;
    reovim_upcall_l6s_redraw_curbuf_later(kind: i32), upcalls_l6_screen;
    reovim_upcall_l6s_redraw_statuslines(), upcalls_l6_screen;
    reovim_upcall_l6s_screen_resize(width: i32, height: i32), upcalls_l6_screen;
    reovim_upcall_l6s_showmode() -> i32, upcalls_l6_screen;
    reovim_upcall_l6s_status_redraw_all(), upcalls_l6_screen;
    reovim_upcall_l6s_status_redraw_curbuf(), upcalls_l6_screen;
    reovim_upcall_l6s_update_screen() -> i32, upcalls_l6_screen;
    reovim_upcall_l6u_active() -> usize, upcalls_l6_ui;
    reovim_upcall_l6u_busy_start(), upcalls_l6_ui;
    reovim_upcall_l6u_busy_stop(), upcalls_l6_ui;
    reovim_upcall_l6u_c_error_exit(status: i64), upcalls_l6_ui;
    reovim_upcall_l6u_c_suspend(), upcalls_l6_ui;
    reovim_upcall_l6u_cursor_goto(row: i32, col: i32), upcalls_l6_ui;
    reovim_upcall_l6u_cursor_shape(), upcalls_l6_ui;
    reovim_upcall_l6u_flush(), upcalls_l6_ui;
    reovim_upcall_l6u_has(ext: i32) -> bool, upcalls_l6_ui;
}
