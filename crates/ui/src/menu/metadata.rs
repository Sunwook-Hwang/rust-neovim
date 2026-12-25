//! Menu metadata traversal composes the existing Rust Vimscript containers.
use super::ownership::{Menu, Siblings, named};
use super::retired;
use super::tree::reovim_find_menu;
use crate::value::{self, Dict, List, Value};
use core::ffi::CStr;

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
    if name.to_bytes().is_empty() {
        if let Some(list) = List::alloc_new(-3) {
            dict.add_list(b"submenus", list);
            for top in Siblings::from_first(menu) {
                let displayed = top.displayed_cstr().map_or(&[][..], CStr::to_bytes);
                if !super::menu_is_hidden_bytes(displayed) {
                    list.append_bytes(displayed);
                }
            }
        }
        return;
    }
    let Some(menu) = menu else {
        return;
    };
    put_bytes(dict, b"name", menu.name_bytes());
    let displayed = menu.displayed_cstr().map_or(&[][..], CStr::to_bytes);
    put_bytes(dict, b"display", displayed);
    if let Some(accel) = menu.accelerator_bytes() {
        put_bytes(dict, b"accel", accel);
    }
    dict.add_number(b"priority", i64::from(menu.priority));
    put_bytes(dict, b"modes", super::menu_mode_bytes(menu.modes));
    let mut buffer = [0u8; 7];
    let shortcut = if menu.mnemonic == 0 {
        &[][..]
    } else {
        let len = crate::unicode::char2bytes_slice(menu.mnemonic, &mut buffer);
        &buffer[..len]
    };
    put_bytes(dict, b"shortcut", shortcut);
    if !menu.has_children() {
        let bit = first_mode(modes);
        if bit < 8 {
            if !menu.strings[bit].is_null() {
                let raw_str = menu.string_bytes(bit);
                let rhs = if raw_str.is_empty() {
                    value::duplicate_bytes(b"<Nop>")
                } else {
                    crate::message::with_str2special(raw_str, false, false, value::duplicate_bytes)
                };
                dict.add_allocated_string(b"rhs", rhs);
            }
            dict.add_bool(b"noremenu", i32::from(menu.noremap[bit] == -1));
            dict.add_bool(b"script", i32::from(menu.noremap[bit] == -2));
            dict.add_bool(b"silent", i32::from(menu.silent[bit]));
            dict.add_bool(b"enabled", i32::from(menu.enabled & (1 << bit) != 0));
        }
    } else if let Some(list) = List::alloc_new(-3) {
        dict.add_list(b"submenus", list);
        for child in menu.children() {
            let child_displayed = child.displayed_cstr().map_or(&[][..], CStr::to_bytes);
            list.append_bytes(child_displayed);
        }
    }
}

pub fn reovim_f_menu_info(arguments: &[Value], result: &mut Value) {
    // SAFETY: `arguments` is a valid `Value` slice and `result` is a writable return `Value` on the main thread.
    let (dict, name, which) = unsafe {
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
        (
            dict,
            CStr::from_ptr(name.cast()),
            CStr::from_ptr(which.cast()).to_bytes(),
        )
    };
    let (modes, _, _) = super::parse_menu_cmd_modes_bytes(which, which.first() == Some(&b'!'));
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
