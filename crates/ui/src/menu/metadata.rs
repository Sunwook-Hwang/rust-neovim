//! Menu metadata traversal composes the existing Rust Vimscript containers.
use super::ownership::{Level, Menu, menu_path_parts, with_root_menus};
use super::tree::find_menu;
use crate::value::owned::{OwnedDict, OwnedList};
use crate::value::{self, Dict, List, Value};
use core::ffi::CStr;
use reovim_base::c_memory::ValueText;

fn put_bytes(d: &mut Dict, key: &[u8], text: &[u8]) {
    d.add_bytes(key, text);
}
fn first_mode(modes: i32) -> usize {
    (modes as u32 & 255).trailing_zeros() as usize
}

/// The description of `menu` and its submenus. `None` when it has none of the `modes`.
fn describe(menu: &Menu, modes: i32) -> Option<OwnedDict> {
    if menu.modes.get() & modes == 0 {
        return None;
    }
    let mut dict = OwnedDict::new();
    let displayed = menu.displayed().to_bytes();
    put_bytes(&mut dict, b"name", displayed);
    dict.add_number(b"priority", i64::from(menu.priority));
    dict.add_number(b"hidden", i64::from(super::menu_is_hidden_bytes(displayed)));
    if menu.mnemonic != 0 {
        let mut buffer = [0u8; 7];
        let len = crate::unicode::char2bytes_slice(menu.mnemonic, &mut buffer);
        put_bytes(&mut dict, b"shortcut", &buffer[..len]);
    }
    if let Some(accel) = menu.accelerator_bytes() {
        put_bytes(&mut dict, b"actext", accel);
    }
    if menu.modes.get() & 128 != 0
        && let Some(tip) = menu.mapping(7)
    {
        put_bytes(&mut dict, b"tooltip", &tip.keys);
    }
    if !menu.has_children() {
        let mut commands = OwnedDict::new();
        for bit in 0..8 {
            if menu.modes.get() & modes & (1 << bit) != 0 {
                let mut implementation = OwnedDict::new();
                let mapping = menu.mapping(bit);
                let mapping = mapping.as_ref();
                let noremap = mapping.map_or(0, |mapping| mapping.noremap);
                let silent = mapping.is_some_and(|mapping| mapping.silent);
                let rhs = crate::message::with_str2special(
                    mapping.map_or(&[][..], |mapping| &mapping.keys),
                    false,
                    false,
                    ValueText::copy_of,
                );
                implementation.add_owned_text(b"rhs", Some(rhs));
                implementation.add_number(b"silent", i64::from(silent));
                implementation
                    .add_number(b"enabled", i64::from(menu.enabled.get() & (1 << bit) != 0));
                implementation.add_number(b"noremap", i64::from(noremap == -1));
                implementation.add_number(b"sid", i64::from(noremap == -2));
                commands.add_dict(&super::MENU_MODE_NAMES[bit].to_bytes()[..1], implementation);
            }
        }
        dict.add_dict(b"mappings", commands);
    } else {
        let mut children = OwnedList::with_capacity(-3);
        for child in menu.children.menus() {
            if let Some(item) = describe(&child, modes)
                && !item.is_empty()
            {
                children.append_dict(item);
            }
        }
        dict.add_list(b"submenus", children);
    }
    Some(dict)
}

pub(crate) fn menu_get(path: &CStr, modes: i32, list: &mut List) -> bool {
    let mut append = |menu: &Menu| {
        if let Some(item) = describe(menu, modes)
            && !item.is_empty()
        {
            list.append_dict(item);
        }
    };
    if path.to_bytes().is_empty() {
        for menu in with_root_menus(Level::menus) {
            append(&menu);
        }
        return true;
    }
    let menu = find_menu(path.to_bytes(), modes);
    menu.as_deref().map(append).is_some()
}

/// Puts what `menu_info()` tells of `menu` into `dict`.
fn put_info(menu: &Menu, modes: i32, dict: &mut Dict) {
    put_bytes(dict, b"name", menu.name_bytes());
    let displayed = menu.displayed().to_bytes();
    put_bytes(dict, b"display", displayed);
    if let Some(accel) = menu.accelerator_bytes() {
        put_bytes(dict, b"accel", accel);
    }
    dict.add_number(b"priority", i64::from(menu.priority));
    put_bytes(dict, b"modes", super::menu_mode_bytes(menu.modes.get()));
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
            let mapping = menu.mapping(bit);
            let mapping = mapping.as_ref();
            if let Some(mapping) = mapping {
                let rhs = if mapping.keys.is_empty() {
                    ValueText::copy_of(b"<Nop>")
                } else {
                    crate::message::with_str2special(
                        &mapping.keys,
                        false,
                        false,
                        ValueText::copy_of,
                    )
                };
                dict.add_owned_text(b"rhs", Some(rhs));
            }
            let noremap = mapping.map_or(0, |mapping| mapping.noremap);
            dict.add_bool(b"noremenu", noremap == -1);
            dict.add_bool(b"script", noremap == -2);
            dict.add_bool(b"silent", mapping.is_some_and(|mapping| mapping.silent));
            dict.add_bool(b"enabled", menu.enabled.get() & (1 << bit) != 0);
        }
    } else {
        let mut list = OwnedList::with_capacity(-3);
        for child in menu.children.menus() {
            list.append_bytes(child.displayed().to_bytes());
        }
        dict.add_list(b"submenus", list);
    }
}

pub fn reovim_f_menu_info(arguments: &[Value], result: &mut Value) {
    let Some(mut dict) = result.alloc_dict() else {
        return;
    };
    let Some(first) = arguments.first() else {
        return;
    };
    let mut buffers = [[0; 65]; 2];
    let [name_buffer, which_buffer] = &mut buffers;
    let Some(mut name) = first.text(name_buffer) else {
        return;
    };
    let mut which = c"";
    if let Some(second) = arguments
        .get(1)
        .filter(|value| value.kind != value::UNKNOWN)
    {
        let Some(text) = second.text(which_buffer) else {
            return;
        };
        which = text;
        // C writes both numbers into one buffer.
        let in_buffer = |value: &Value| matches!(value.kind, value::NUMBER | value::FLOAT);
        if in_buffer(first) && in_buffer(second) {
            name = which;
        }
    }
    let which = which.to_bytes();
    let (modes, _, _) = super::parse_menu_cmd_modes_bytes(which, which.first() == Some(&b'!'));
    let parts = menu_path_parts(name.to_bytes());
    let mut menu = with_root_menus(|roots| match parts.first() {
        None => roots.first(),
        Some(part) => roots.find(part),
    });
    for part in parts.iter().skip(1) {
        menu = menu.and_then(|menu| menu.children.find(part));
    }
    let Some(menu) = menu.filter(|menu| menu.modes.get() & modes != 0) else {
        return;
    };
    let dict: &mut Dict = &mut dict;
    if !name.to_bytes().is_empty() {
        put_info(&menu, modes, dict);
        return;
    }
    let mut list = OwnedList::with_capacity(-3);
    for top in with_root_menus(Level::menus) {
        let displayed = top.displayed().to_bytes();
        if !super::menu_is_hidden_bytes(displayed) {
            list.append_bytes(displayed);
        }
    }
    dict.add_list(b"submenus", list);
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
