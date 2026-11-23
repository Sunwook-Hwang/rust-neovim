//! Menu state selection and execution preserve Native reentry/state restoration.
use super::ownership::{Menu, StringHost};
use super::tree::{TreeHost, reovim_menu_getbyname};
use core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub line: i32,
    pub column: i32,
    pub added: i32,
}
#[repr(C)]
pub struct ExecutionHost {
    pub cursor_owner: *const crate::cursor::CursorHost,
    pub tree: *const TreeHost,
    pub state: *const i32,
    pub restart: *const i32,
    pub script: *const i32,
    pub visual_mode: *mut i32,
    pub visual_active: *mut bool,
    pub visual_reselect: *mut i32,
    pub visual: *mut Position,
    pub busy: *mut i32,
    pub selection: *const *const u8,
    pub buffer: *const *mut c_void,
    pub window: *const *mut c_void,
    pub offsets: [usize; 7],
    pub real_state: unsafe extern "C-unwind" fn() -> i32,

    pub save: unsafe extern "C-unwind" fn(*mut c_void) -> bool,
    pub restore: unsafe extern "C-unwind" fn(*mut c_void),
    pub normal: unsafe extern "C-unwind" fn(*mut u8, i32, bool),
    pub insert: unsafe extern "C-unwind" fn(*mut u8, i32, i32, bool, bool) -> i32,
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
}
#[repr(C)]
pub struct PopupHost {
    pub strings: *const StringHost,
    pub root: *const *mut Menu,
    pub autocmd: unsafe extern "C-unwind" fn(*mut u8),
    pub show: unsafe extern "C-unwind" fn(*mut Menu),
}
unsafe fn load<T: Copy>(object: *const c_void, offset: usize) -> T {
    unsafe { object.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn store<T>(object: *mut c_void, offset: usize, value: T) {
    unsafe { object.cast::<u8>().add(offset).cast::<T>().write(value) }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_get_menu_mode(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    if state & 128 != 0 {
        6
    } else if active {
        if select { 2 } else { 1 }
    } else if state & 16 != 0 {
        4
    } else if state & 8 != 0 || matches!(state, 0x3000 | 0x2001) {
        5
    } else if finish {
        3
    } else if state & 1 != 0 {
        0
    } else if state & 32 != 0 {
        4
    } else {
        -1
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_get_menu_mode_flag(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    let mode = reovim_get_menu_mode(state, active, select, finish);
    if mode == -1 { 0 } else { 1 << mode }
}
/// # Safety
/// State snapshot and live Native menu/event services follow show_popupmenu.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_show_popupmenu(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
    host: *const PopupHost,
) {
    unsafe {
        let mode = reovim_get_menu_mode(state, active, select, finish);
        if mode == -1 {
            return;
        }
        let h = &*host;
        let name = *(*h.strings).mode_chars.add(mode as usize);
        let mode_length = crate::options::bytes(name).len();
        (h.autocmd)(name.cast_mut());
        let mut menu = *h.root;
        while !menu.is_null() {
            if super::reovim_menu_is_popup((*menu).name)
                && super::prefix(
                    (*menu).name.add(5),
                    core::slice::from_raw_parts(name, mode_length),
                )
            {
                break;
            }
            menu = (*menu).next;
        }
        if !menu.is_null() && !(*menu).children.is_null() {
            (h.show)(menu);
        }
    }
}
/// # Safety
/// Eap is optional Native exarg storage, menu is live, offsets and mutable globals
/// match the Native ABI. Saved storage is a caller-owned save_state_T, and host
/// services follow the original save/restore and callback lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_execute_menu(
    eap: *const c_void,
    menu: *mut Menu,
    mut index: i32,
    saved: *mut c_void,
    host: *const ExecutionHost,
) {
    unsafe {
        let h = &*host;
        if index < 0 {
            if *h.state & 128 != 0 {
                index = 6;
            } else if *h.state & 8 != 0 {
                index = 5;
            } else if (h.real_state)() & 2 != 0 {
                index = 1;
            } else if (*h.state & 16 != 0 || *h.restart != 0) && *h.script == 0 {
                index = 4;
            } else if !eap.is_null() && load::<i32>(eap, h.offsets[0]) != 0 {
                index = 1;
                let line1 = load::<i32>(eap, h.offsets[1]);
                let line2 = load::<i32>(eap, h.offsets[2]);
                let visual = (*h.buffer).cast::<u8>().add(h.offsets[3]);
                let end;
                if load::<i32>(visual.cast(), 0) == line1 && load::<i32>(visual.cast(), 12) == line2
                {
                    *h.visual_mode = load(visual.cast(), 24);
                    end = load::<Position>(visual.cast(), 12);
                    store(*h.window, h.offsets[4], load::<Position>(visual.cast(), 0));
                    store(*h.window, h.offsets[5], load::<i32>(visual.cast(), 28));
                } else {
                    *h.visual_mode = i32::from(b'V');
                    store(*h.window, h.offsets[4], line1);
                    store(*h.window, h.offsets[4] + 4, 1i32);
                    end = Position {
                        line: line2,
                        column: i32::MAX,
                        added: 0,
                    };
                }
                *h.visual_active = true;
                *h.visual_reselect = 1;
                h.check_cursor(*h.window);
                *h.visual = load(*h.window, h.offsets[4]);
                store(*h.window, h.offsets[4], end);
                h.check_cursor(*h.window);
                if **h.selection == b'e' && h.cursor_character() != 0 {
                    let column = load::<i32>(*h.window, h.offsets[4] + 4);
                    store(*h.window, h.offsets[4] + 4, column + 1);
                }
            }
        }
        if index == -1 || eap.is_null() {
            index = 0;
        }
        let bit = index as usize;
        if !(*menu).strings[bit].is_null() && (*menu).modes & (1 << bit) != 0 {
            if eap.is_null() || *h.script != 0 {
                *h.busy += 1;
                if (h.save)(saved) {
                    (h.normal)(
                        (*menu).strings[bit],
                        (*menu).noremap[bit],
                        (*menu).silent[bit],
                    );
                }
                (h.restore)(saved);
                *h.busy -= 1;
            } else {
                (h.insert)(
                    (*menu).strings[bit],
                    (*menu).noremap[bit],
                    0,
                    true,
                    (*menu).silent[bit],
                );
            }
        } else if !eap.is_null() {
            let mode = match index {
                1 => c"Visual",
                2 => c"Select",
                3 => c"Op-pending",
                4 => c"Insert",
                5 => c"Cmdline",
                6 => c"Terminal",
                _ => c"Normal",
            };
            (h.error)(0, mode.as_ptr().cast());
        }
    }
}
/// # Safety
/// Eap/argument/tree/save storage obey ex_emenu and execute_menu contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_emenu(
    eap: *const c_void,
    saved: *mut c_void,
    host: *const ExecutionHost,
) {
    unsafe {
        let h = &*host;
        let mut arg = load::<*mut u8>(eap, h.offsets[6]);
        let mut index = -1;
        if *arg != 0 && matches!(*arg.add(1), b' ' | b'\t') {
            index = match *arg {
                b'n' => 0,
                b'v' => 1,
                b's' => 2,
                b'o' => 3,
                b'i' => 4,
                b'c' => 5,
                b't' => 6,
                _ => {
                    (h.error)(1, arg);
                    return;
                }
            };
            arg = arg.add(2);
            while matches!(*arg, b' ' | b'\t') {
                arg = arg.add(1);
            }
        }
        let menu = reovim_menu_getbyname(arg, h.tree);
        if !menu.is_null() {
            reovim_execute_menu(eap, menu, index, saved, host);
        }
    }
}
crate::foundations::layout!(
    reovim_menu_execution_host_layout,
    ExecutionHost {
        cursor_owner,
        tree,
        state,
        restart,
        script,
        visual_mode,
        visual_active,
        visual_reselect,
        visual,
        busy,
        selection,
        buffer,
        window,
        offsets,
        real_state,
        save,
        restore,
        normal,
        insert,
        error
    }
);
crate::foundations::layout!(
    reovim_menu_popup_host_layout,
    PopupHost {
        strings,
        root,
        autocmd,
        show
    }
);
crate::foundations::layout!(
    reovim_menu_position_layout,
    Position {
        line,
        column,
        added
    }
);

impl ExecutionHost {
    #[inline]
    pub(crate) unsafe fn cursor_character(&self) -> i32 {
        unsafe { crate::cursor::reovim_gchar_cursor(self.cursor_owner) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor(&self, a0: *mut c_void) {
        unsafe { crate::cursor::reovim_check_cursor(a0, self.cursor_owner) }
    }
}
