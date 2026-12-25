//! Retired `popupmenu.c` (REOVIM_RUST_CORE): its C entry points live here.
#![allow(non_upper_case_globals)]
use crate::{input::complete::PopupItem, menu::ownership::Menu};
use core::ffi::c_void;

// C entry points of the retired `popupmenu.c`, calling the Rust controllers directly.
macro_rules! entry {
    (safe $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $body:expr) => {
        /// Retains the C entry point of the retired `popupmenu.c`.
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `popupmenu.c`; Native editor state is live.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
}
entry!(
    "pum_display",
    pum_display,
    (array: *mut PopupItem, size: i32, selected: i32, array_changed: bool, cmd_startcol: i32),
    // SAFETY: C caller guarantees `array` holds `size` valid `PopupItem`s on the main thread.
    unsafe { super::reovim_pum_display(array, size, selected, array_changed, cmd_startcol) }
);
entry!(safe "pum_redraw", pum_redraw, (), super::reovim_pum_redraw());
entry!(
    "pum_set_info",
    pum_set_info,
    (selected: i32, info: *mut u8) -> *mut c_void,
    {
        // SAFETY: C caller guarantees `info` is null or a valid NUL-terminated string.
        let info = unsafe { (!info.is_null()).then(|| core::ffi::CStr::from_ptr(info.cast())) };
        super::reovim_pum_set_info(selected, info)
    }
);
entry!(
    safe "pum_undisplay",
    pum_undisplay,
    (immediate: bool),
    super::reovim_pum_undisplay(immediate)
);
entry!(
    safe "pum_check_clear",
    pum_check_clear,
    (),
    super::reovim_pum_check_clear()
);
entry!(safe "pum_clear", pum_clear, (), super::reovim_pum_clear());
entry!(
    safe "pum_visible",
    pum_visible,
    () -> bool,
    super::reovim_pum_visible()
);
entry!(
    safe "pum_drawn",
    pum_drawn,
    () -> bool,
    super::reovim_pum_drawn()
);
entry!(
    safe "pum_invalidate",
    pum_invalidate,
    (),
    super::reovim_pum_invalidate()
);
entry!(
    safe "pum_recompose",
    pum_recompose,
    (),
    super::reovim_pum_recompose()
);
entry!(
    safe "pum_ext_select_item",
    pum_ext_select_item,
    (item: i32, insert: bool, finish: bool),
    super::reovim_pum_ext_select_item(item, insert, finish)
);
entry!(
    safe "pum_get_height",
    pum_get_height,
    () -> i32,
    super::reovim_pum_get_height()
);
entry!(
    "pum_set_event_info",
    pum_set_event_info,
    (dict: *mut crate::value::Dict),
    {
        // SAFETY: C caller guarantees `dict` is null or a valid mutable `Dict`.
        let dict = unsafe { dict.as_mut() };
        super::reovim_pum_set_event_info(dict)
    }
);
entry!(
    "pum_show_popupmenu",
    pum_show_popupmenu,
    (menu: *mut Menu),
    {
        // SAFETY: C caller guarantees `menu` points to a valid `Menu` tree.
        if let Some(menu) = unsafe { menu.as_mut() } {
            super::reovim_pum_show_popupmenu(menu)
        }
    }
);
entry!(
    "pum_make_popup",
    pum_make_popup,
    (path_name: *const u8, use_mouse_pos: i32),
    {
        // SAFETY: C caller guarantees `path_name` is a valid NUL-terminated menu path.
        let path = unsafe { core::ffi::CStr::from_ptr(path_name.cast()) };
        super::reovim_pum_make_popup(path, use_mouse_pos)
    }
);
entry!(
    safe "pum_ui_flush",
    pum_ui_flush,
    (),
    super::reovim_pum_ui_flush()
);
