//! Menu metadata traversal composes the existing Rust Vimscript containers.
use super::ownership::{Menu, reovim_menu_name_skip};
use super::retired;
use super::tree::reovim_find_menu;
use crate::allocation::reovim_xstrdup;
use crate::signs::put_text as string;
use crate::value::{self, Dict, List, Value};
use core::{ffi::CStr, ptr};
fn number(d: &mut Dict, key: &CStr, number: i64) {
    // SAFETY: `d` is a live mutable `Dict` and `key` is a valid NUL-terminated `&CStr`.
    unsafe {
        value::reovim_tv_dict_add_nr(d, key.as_ptr().cast(), key.to_bytes().len(), number);
    }
}
fn boolean(d: &mut Dict, key: &CStr, yes: bool) {
    // SAFETY: `d` is a live mutable `Dict` and `key` is a valid NUL-terminated `&CStr`.
    unsafe {
        value::reovim_tv_dict_add_bool(
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            i32::from(yes),
        );
    }
}
unsafe fn owned(d: &mut Dict, key: &CStr, text: *mut u8) {
    // SAFETY: `d` is a live mutable `Dict`, `key` is a valid `&CStr`, and caller transfers ownership of `text`.
    unsafe {
        value::reovim_tv_dict_add_allocated_str(d, key.as_ptr().cast(), key.to_bytes().len(), text);
    }
}
fn add_list(d: &mut Dict, key: &CStr, list: &mut List) {
    // SAFETY: `d` and `list` are live Vimscript containers on the main editor thread.
    unsafe {
        value::reovim_tv_dict_add_list(d, key.as_ptr().cast(), key.to_bytes().len(), list);
    }
}
fn first_mode(modes: i32) -> usize {
    (modes as u32 & 255).trailing_zeros() as usize
}
fn nonempty(d: Option<&Dict>) -> bool {
    d.is_some_and(|dict| dict.table.used != 0)
}

pub(crate) fn reovim_menu_get_recursive(menu: Option<&Menu>, modes: i32) -> *mut Dict {
    let Some(menu) = menu else {
        return ptr::null_mut();
    };
    if menu.modes & modes == 0 {
        return ptr::null_mut();
    }
    // SAFETY: `menu` is a live main-thread `Menu` tree node; Vimscript containers are allocated on the main thread.
    unsafe {
        let dict_ptr = value::reovim_tv_dict_alloc();
        let dict = &mut *dict_ptr;
        string(dict, c"name", menu.displayed);
        number(dict, c"priority", i64::from(menu.priority));
        number(
            dict,
            c"hidden",
            i64::from(super::reovim_menu_is_hidden(menu.displayed)),
        );
        if menu.mnemonic != 0 {
            let mut buffer = [0u8; 7];
            crate::unicode::reovim_utf_char2bytes(menu.mnemonic, buffer.as_mut_ptr());
            string(dict, c"shortcut", buffer.as_ptr());
        }
        if !menu.accelerator.is_null() {
            string(dict, c"actext", menu.accelerator);
        }
        if menu.modes & 128 != 0 && !menu.strings[7].is_null() {
            string(dict, c"tooltip", menu.strings[7]);
        }
        if menu.children.is_null() {
            let commands = value::reovim_tv_dict_alloc();
            value::reovim_tv_dict_add_dict(dict, c"mappings".as_ptr().cast(), 8, commands);
            for bit in 0..8 {
                if menu.modes & modes & (1 << bit) != 0 {
                    let implementation_ptr = value::reovim_tv_dict_alloc();
                    let implementation = &mut *implementation_ptr;
                    let rhs = retired::str2special_save(menu.strings[bit], false, false);
                    owned(implementation, c"rhs", rhs);
                    number(implementation, c"silent", i64::from(menu.silent[bit]));
                    number(
                        implementation,
                        c"enabled",
                        i64::from(menu.enabled & (1 << bit) != 0),
                    );
                    number(
                        implementation,
                        c"noremap",
                        i64::from(menu.noremap[bit] == -1),
                    );
                    number(implementation, c"sid", i64::from(menu.noremap[bit] == -2));
                    let key = *(&raw const retired::menu_mode_chars)
                        .cast::<*const u8>()
                        .add(bit);
                    value::reovim_tv_dict_add_dict(commands, key, 1, implementation_ptr);
                }
            }
        } else {
            let children = value::reovim_tv_list_alloc(-3);
            let mut child = menu.children;
            while !child.is_null() {
                let item = reovim_menu_get_recursive(child.as_ref(), modes);
                if nonempty(item.as_ref()) {
                    value::reovim_tv_list_append_dict(children, item);
                }
                child = (*child).next;
            }
            add_list(dict, c"submenus", &mut *children);
        }
        dict_ptr
    }
}

pub(crate) fn reovim_menu_get(path: &CStr, modes: i32, list: &mut List) -> bool {
    // SAFETY: `root_menu` is the live main-thread menu tree; `list` is a live mutable `List`.
    unsafe {
        let mut menu = *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>();
        let has_path = !path.to_bytes().is_empty();
        if has_path {
            menu = reovim_find_menu(menu.as_mut(), path, modes);
            if menu.is_null() {
                return false;
            }
        }
        while !menu.is_null() {
            let item = reovim_menu_get_recursive(menu.as_ref(), modes);
            if nonempty(item.as_ref()) {
                value::reovim_tv_list_append_dict(list, item);
            }
            if has_path {
                break;
            }
            menu = (*menu).next;
        }
        true
    }
}

pub(crate) fn reovim_menuitem_getinfo(
    name: &CStr,
    menu: Option<&Menu>,
    modes: i32,
    dict: &mut Dict,
) {
    // SAFETY: `menu` is a live main-thread `Menu` node (when `Some`); `dict` is a live mutable `Dict`.
    unsafe {
        if name.to_bytes().is_empty() {
            let list = value::reovim_tv_list_alloc(-3);
            add_list(dict, c"submenus", &mut *list);
            let mut top: *const Menu = menu.map_or(ptr::null(), core::ptr::from_ref);
            while !top.is_null() {
                if !super::reovim_menu_is_hidden((*top).displayed) {
                    value::reovim_tv_list_append_string(list, (*top).displayed, -1);
                }
                top = (*top).next;
            }
            return;
        }
        let Some(menu) = menu else {
            return;
        };
        string(dict, c"name", menu.name);
        string(dict, c"display", menu.displayed);
        if !menu.accelerator.is_null() {
            string(dict, c"accel", menu.accelerator);
        }
        number(dict, c"priority", i64::from(menu.priority));
        string(dict, c"modes", super::reovim_get_menu_mode_str(menu.modes));
        let mut buffer = [0u8; 50];
        let length =
            crate::unicode::reovim_utf_char2bytes(menu.mnemonic, buffer.as_mut_ptr()) as usize;
        buffer[length] = 0;
        string(dict, c"shortcut", buffer.as_ptr());
        if menu.children.is_null() {
            let bit = first_mode(modes);
            if bit < 8 {
                if !menu.strings[bit].is_null() {
                    let rhs = if *menu.strings[bit] == 0 {
                        reovim_xstrdup(c"<Nop>".as_ptr().cast())
                    } else {
                        retired::str2special_save(menu.strings[bit], false, false)
                    };
                    owned(dict, c"rhs", rhs);
                }
                boolean(dict, c"noremenu", menu.noremap[bit] == -1);
                boolean(dict, c"script", menu.noremap[bit] == -2);
                boolean(dict, c"silent", menu.silent[bit]);
                boolean(dict, c"enabled", menu.enabled & (1 << bit) != 0);
            }
        } else {
            let list = value::reovim_tv_list_alloc(-3);
            add_list(dict, c"submenus", &mut *list);
            let mut child = menu.children;
            while !child.is_null() {
                value::reovim_tv_list_append_string(list, (*child).displayed, -1);
                child = (*child).next;
            }
        }
    }
}

pub(crate) fn reovim_f_menu_info(arguments: &[Value], result: &mut Value) {
    // SAFETY: `arguments` is a valid `Value` slice and `result` is a writable return `Value` on the main thread.
    unsafe {
        value::reovim_tv_dict_alloc_ret(result);
        let dict = &mut *result.data.dict;
        let Some(first) = arguments.first() else {
            return;
        };
        let name = retired::tv_get_string_chk(first);
        if name.is_null() {
            return;
        }
        let which = match arguments.get(1) {
            Some(arg) if arg.kind != 0 => retired::tv_get_string_chk(arg),
            _ => c"".as_ptr().cast(),
        };
        if which.is_null() {
            return;
        }
        let modes = super::reovim_get_menu_cmd_modes(
            which,
            *which == b'!',
            ptr::null_mut(),
            ptr::null_mut(),
        );
        let mut menu = *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>();
        let name_cstr = CStr::from_ptr(name.cast());
        let mut saved = name_cstr.to_bytes_with_nul().to_vec();
        let mut component = saved.as_mut_ptr();
        while *component != 0 {
            let next = reovim_menu_name_skip(component);
            while !menu.is_null() {
                if super::reovim_menu_name_equal(
                    component,
                    (*menu).name,
                    (*menu).displayed,
                    (*menu).english,
                    (*menu).english_displayed,
                ) {
                    break;
                }
                menu = (*menu).next;
            }
            if menu.is_null() || *next == 0 {
                break;
            }
            menu = (*menu).children;
            component = next;
        }
        if let Some(menu_ref) = menu.as_ref()
            && menu_ref.modes & modes != 0
        {
            reovim_menuitem_getinfo(name_cstr, Some(menu_ref), modes, dict);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn first_requested_mode_matches_native_scan() {
        for low in 0..256 {
            for high in [0, 256, 65536, i32::MIN, -256] {
                let modes = high | low;
                let original = (0..8).find(|bit| modes & (1 << bit) != 0);
                let selected = super::first_mode(modes);
                assert_eq!((selected < 8).then_some(selected), original);
            }
        }
    }
}
