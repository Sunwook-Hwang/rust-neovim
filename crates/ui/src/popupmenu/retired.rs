//! Retired `popupmenu.c` (REOVIM_RUST_CORE): its C entry points and its file-scope popup
//! state (`static ReovimPumState reovim_pum_state`) now live here.
#![allow(non_upper_case_globals)]
use super::State as PumState;
use crate::{input::complete::PopupItem, menu::ownership::Menu};
use core::{ffi::c_void, mem};
use reovim_base::SyncCell;

/// `static ReovimPumState reovim_pum_state;` (zero-initialized).
// SAFETY: `PumState` is a C-layout POD struct valid when all-zero initialized.
pub(super) static PUM_STATE: SyncCell<PumState> = SyncCell::new(unsafe { mem::zeroed() });

/// `sizeof(exarg_T)`: the `exarg_T ea;` scratch of the entry points and `exarg_size`.
const EXARG_SIZE: usize = 192;
/// `sizeof(save_state_T)`: the `save_state_T saved;` scratch.
const SAVE_STATE_SIZE: usize = 224;
/// `sizeof(WinConfig)`: the `WinConfig config;` scratch.
const WIN_CONFIG_SIZE: usize = 480;

/// Uninitialized stack storage with the size and alignment (8) of a C local.
#[repr(C, align(8))]
struct Scratch<const N: usize>(mem::MaybeUninit<[u8; N]>);
impl<const N: usize> Scratch<N> {
    fn new() -> Self {
        Self(mem::MaybeUninit::uninit())
    }
    fn as_ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
}

pub(crate) unsafe fn redraw_with_host() {
    unsafe { super::reovim_pum_redraw(Scratch::<WIN_CONFIG_SIZE>::new().as_ptr()) }
}

// C entry points of the retired `popupmenu.c`, calling the Rust controllers directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `popupmenu.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("pum_display",pum_display,(array:*mut PopupItem,size:i32,selected:i32,array_changed:bool,cmd_startcol:i32),
    super::reovim_pum_display(array,size,selected,array_changed,cmd_startcol,Scratch::<WIN_CONFIG_SIZE>::new().as_ptr()));
entry!(
    "pum_redraw",
    pum_redraw,
    (),
    super::reovim_pum_redraw(Scratch::<WIN_CONFIG_SIZE>::new().as_ptr())
);
entry!("pum_set_info",pum_set_info,(selected:i32,info:*mut u8)->*mut c_void,
    super::reovim_pum_set_info(selected,info,Scratch::<WIN_CONFIG_SIZE>::new().as_ptr()));
entry!("pum_undisplay",pum_undisplay,(immediate:bool),super::reovim_pum_undisplay(immediate));
entry!(
    "pum_check_clear",
    pum_check_clear,
    (),
    super::reovim_pum_check_clear()
);
entry!("pum_clear", pum_clear, (), super::reovim_pum_clear());
entry!("pum_visible",pum_visible,()->bool,super::reovim_pum_visible());
entry!("pum_drawn",pum_drawn,()->bool,super::reovim_pum_drawn());
entry!(
    "pum_invalidate",
    pum_invalidate,
    (),
    super::reovim_pum_invalidate()
);
entry!(
    "pum_recompose",
    pum_recompose,
    (),
    super::reovim_pum_recompose()
);
entry!("pum_ext_select_item",pum_ext_select_item,(item:i32,insert:bool,finish:bool),
    super::reovim_pum_ext_select_item(item,insert,finish));
entry!("pum_get_height",pum_get_height,()->i32,super::reovim_pum_get_height());
entry!("pum_set_event_info",pum_set_event_info,(dict:*mut crate::value::Dict),super::reovim_pum_set_event_info(dict));
entry!("pum_show_popupmenu",pum_show_popupmenu,(menu:*mut Menu),
    super::reovim_pum_show_popupmenu(menu,Scratch::<EXARG_SIZE>::new().as_ptr(),Scratch::<SAVE_STATE_SIZE>::new().as_ptr(),
        Scratch::<WIN_CONFIG_SIZE>::new().as_ptr()));
entry!("pum_make_popup",pum_make_popup,(path_name:*const u8,use_mouse_pos:i32),
    super::reovim_pum_make_popup(path_name,use_mouse_pos,Scratch::<EXARG_SIZE>::new().as_ptr(),
        Scratch::<SAVE_STATE_SIZE>::new().as_ptr(),Scratch::<WIN_CONFIG_SIZE>::new().as_ptr()));
entry!(
    "pum_ui_flush",
    pum_ui_flush,
    (),
    super::reovim_pum_ui_flush()
);
