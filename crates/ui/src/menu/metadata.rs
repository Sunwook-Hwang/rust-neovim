//! Menu metadata traversal composes the existing Rust Vimscript containers.
use super::ownership::{Menu, Siblings, named};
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
fn put_bytes(d: &mut Dict, key: &[u8], text: &[u8]) {
    d.add_allocated_string(key, value::duplicate_bytes(text));
}
fn first_mode(modes: i32) -> usize {
    (modes as u32 & 255).trailing_zeros() as usize
}

pub(crate) fn reovim_menu_get_recursive(
    menu: Option<&Menu>,
    modes: i32,
) -> Option<&'static mut Dict> {
    let menu = menu?;
    if menu.modes & modes == 0 {
        return None;
    }
    let dict = Dict::alloc_new(0)?;
    let displayed = menu.displayed_cstr().map_or(&[][..], CStr::to_bytes);
    put_bytes(dict, b"name", displayed);
    dict.add_number(b"priority", i64::from(menu.priority));
    dict.add_number(b"hidden", i64::from(super::menu_is_hidden_bytes(displayed)));
    if menu.mnemonic != 0 {
        let mut buffer = [0u8; 7];
        let len = crate::unicode::char2bytes_slice(menu.mnemonic, &mut buffer);
        put_bytes(dict, b"shortcut", &buffer[..len]);
    }
    if let Some(accel) = menu.accelerator_bytes() {
        put_bytes(dict, b"actext", accel);
    }
    if menu.modes & 128 != 0 && !menu.strings[7].is_null() {
        put_bytes(dict, b"tooltip", menu.string_bytes(7));
    }
    if !menu.has_children() {
        if let Some(commands) = Dict::alloc_new(0) {
            dict.add_dict_ptr(b"mappings", commands);
            for bit in 0..8 {
                if menu.modes & modes & (1 << bit) != 0
                    && let Some(implementation) = Dict::alloc_new(0)
                {
                    let rhs = crate::message::with_str2special(
                        menu.string_bytes(bit),
                        false,
                        false,
                        value::duplicate_bytes,
                    );
                    implementation.add_allocated_string(b"rhs", rhs);
                    implementation.add_number(b"silent", i64::from(menu.silent[bit]));
                    implementation
                        .add_number(b"enabled", i64::from(menu.enabled & (1 << bit) != 0));
                    implementation.add_number(b"noremap", i64::from(menu.noremap[bit] == -1));
                    implementation.add_number(b"sid", i64::from(menu.noremap[bit] == -2));
                    commands.add_dict_ptr(&retired::MENU_MODE_NAMES[bit][..1], implementation);
                }
            }
        }
    } else if let Some(children) = List::alloc_new(-3) {
        for child in menu.children() {
            if let Some(item) = reovim_menu_get_recursive(Some(child), modes)
                && item.table.used != 0
            {
                children.append_dict(item);
            }
        }
        dict.add_list(b"submenus", children);
    }
    Some(dict)
}

pub(crate) fn reovim_menu_get(path: &CStr, modes: i32, list: &mut List) -> bool {
    let mut append = |menu: &Menu| {
        if let Some(item) = reovim_menu_get_recursive(Some(menu), modes)
            && item.table.used != 0
        {
            list.append_dict(item);
        }
    };
    if path.to_bytes().is_empty() {
        super::ownership::with_root_menus(|menus| menus.for_each(&mut append));
        return true;
    }
    super::ownership::with_root_menus(|mut menus| {
        reovim_find_menu(menus.next(), path, modes).map(append)
    })
    .is_some()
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
            for top in super::ownership::Siblings::from_first(menu) {
                if !super::reovim_menu_is_hidden(top.displayed) {
                    value::reovim_tv_list_append_string(list, top.displayed, -1);
                }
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
                        crate::message::with_str2special(
                            core::ffi::CStr::from_ptr(menu.strings[bit].cast()).to_bytes(),
                            false,
                            false,
                            value::duplicate_bytes,
                        )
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
            for child in menu.children() {
                value::reovim_tv_list_append_string(list, child.displayed, -1);
            }
        }
    }
}

pub fn reovim_f_menu_info(arguments: &[Value], result: &mut Value) {
    // SAFETY: `arguments` is a valid `Value` slice and `result` is a writable return `Value` on the main thread.
    unsafe {
        value::reovim_tv_dict_alloc_ret(result);
        let dict = &mut *result.dict_ptr();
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
        let name = CStr::from_ptr(name.cast());
        let parts = super::ownership::menu_path_parts(name.to_bytes());
        super::ownership::with_root_menus(|mut roots| {
            let mut menu = roots.next();
            for (index, part) in parts.iter().enumerate() {
                menu = Siblings::from_first(menu).find(named(part));
                match menu {
                    Some(found) if index + 1 < parts.len() => menu = found.first_child(),
                    _ => break,
                }
            }
            if let Some(menu) = menu
                && menu.modes & modes != 0
            {
                reovim_menuitem_getinfo(name, Some(menu), modes, dict);
            }
        });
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
