//! Menu metadata traversal composes the existing Rust Vimscript containers.
use super::ownership::{Menu, reovim_menu_name_skip};
use super::tree::{TreeHost, reovim_find_menu};
use crate::allocation::reovim_xstrdup;
use crate::value::{self, Dict, List, Value, ValueHost};
use core::{ffi::CStr, ptr};
#[repr(C)]
pub struct MetadataHost {
    pub tree: *const TreeHost,
    pub values: *const ValueHost,
    pub special: unsafe extern "C-unwind" fn(*const u8, bool, bool) -> *mut u8,
    pub checked_string: unsafe extern "C-unwind" fn(*const Value) -> *const u8,
}
unsafe fn string(h: &MetadataHost, d: *mut Dict, key: &CStr, text: *const u8) {
    unsafe {
        value::reovim_tv_dict_add_str_len(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            text,
            -1,
        );
    }
}
unsafe fn number(h: &MetadataHost, d: *mut Dict, key: &CStr, number: i64) {
    unsafe {
        value::reovim_tv_dict_add_nr(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            number,
        );
    }
}
unsafe fn boolean(h: &MetadataHost, d: *mut Dict, key: &CStr, yes: bool) {
    unsafe {
        value::reovim_tv_dict_add_bool(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            i32::from(yes),
        );
    }
}
unsafe fn owned(h: &MetadataHost, d: *mut Dict, key: &CStr, text: *mut u8) {
    unsafe {
        value::reovim_tv_dict_add_allocated_str(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            text,
        );
    }
}
unsafe fn add_list(h: &MetadataHost, d: *mut Dict, key: &CStr, list: *mut List) {
    unsafe {
        value::reovim_tv_dict_add_list(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            list,
        );
    }
}
fn first_mode(modes: i32) -> usize {
    (modes as u32 & 255).trailing_zeros() as usize
}
unsafe fn nonempty(d: *const Dict) -> bool {
    unsafe { !d.is_null() && (*d).table.used != 0 }
}
/// # Safety
/// Menu is a live Native tree with valid mode mapping strings and host services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menu_get_recursive(
    menu: *const Menu,
    modes: i32,
    host: *const MetadataHost,
) -> *mut Dict {
    unsafe {
        if menu.is_null() || (*menu).modes & modes == 0 {
            return ptr::null_mut();
        }
        let h = &*host;
        let dict = value::reovim_tv_dict_alloc(h.values);
        string(h, dict, c"name", (*menu).displayed);
        number(h, dict, c"priority", i64::from((*menu).priority));
        number(
            h,
            dict,
            c"hidden",
            i64::from(super::reovim_menu_is_hidden((*menu).displayed)),
        );
        if (*menu).mnemonic != 0 {
            let mut buffer = [0u8; 7];
            crate::unicode::reovim_utf_char2bytes((*menu).mnemonic, buffer.as_mut_ptr());
            string(h, dict, c"shortcut", buffer.as_ptr());
        }
        if !(*menu).accelerator.is_null() {
            string(h, dict, c"actext", (*menu).accelerator);
        }
        if (*menu).modes & 128 != 0 && !(*menu).strings[7].is_null() {
            string(h, dict, c"tooltip", (*menu).strings[7]);
        }
        if (*menu).children.is_null() {
            let commands = value::reovim_tv_dict_alloc(h.values);
            value::reovim_tv_dict_add_dict(
                h.values,
                dict,
                c"mappings".as_ptr().cast(),
                8,
                commands,
            );
            for bit in 0..8 {
                if (*menu).modes & modes & (1 << bit) != 0 {
                    let implementation = value::reovim_tv_dict_alloc(h.values);
                    let rhs = (h.special)((*menu).strings[bit], false, false);
                    owned(h, implementation, c"rhs", rhs);
                    number(h, implementation, c"silent", i64::from((*menu).silent[bit]));
                    number(
                        h,
                        implementation,
                        c"enabled",
                        i64::from((*menu).enabled & (1 << bit) != 0),
                    );
                    number(
                        h,
                        implementation,
                        c"noremap",
                        i64::from((*menu).noremap[bit] != 0),
                    );
                    number(
                        h,
                        implementation,
                        c"sid",
                        i64::from((*menu).noremap[bit] & -2 != 0),
                    );
                    let key = *(*(*h.tree).strings).mode_chars.add(bit);
                    value::reovim_tv_dict_add_dict(h.values, commands, key, 1, implementation);
                }
            }
        } else {
            let children = value::reovim_tv_list_alloc(h.values, -3);
            let mut child = (*menu).children;
            while !child.is_null() {
                let item = reovim_menu_get_recursive(child, modes, host);
                if nonempty(item) {
                    value::reovim_tv_list_append_dict(h.values, children, item);
                }
                child = (*child).next;
            }
            add_list(h, dict, c"submenus", children);
        }
        dict
    }
}
/// # Safety
/// Path, result list and menu tree obey the original menu_get contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menu_get(
    path: *mut u8,
    modes: i32,
    list: *mut List,
    host: *const MetadataHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut menu = *(*h.tree).root;
        if *path != 0 {
            menu = reovim_find_menu(menu, path, modes, h.tree);
            if menu.is_null() {
                return false;
            }
        }
        while !menu.is_null() {
            let item = reovim_menu_get_recursive(menu, modes, host);
            if nonempty(item) {
                value::reovim_tv_list_append_dict(h.values, list, item);
            }
            if *path != 0 {
                break;
            }
            menu = (*menu).next;
        }
        true
    }
}
/// # Safety
/// Menu and result dictionary obey the Native menuitem_getinfo contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menuitem_getinfo(
    name: *const u8,
    menu: *const Menu,
    modes: i32,
    dict: *mut Dict,
    host: *const MetadataHost,
) {
    unsafe {
        let h = &*host;
        if *name == 0 {
            let list = value::reovim_tv_list_alloc(h.values, -3);
            add_list(h, dict, c"submenus", list);
            let mut top = menu;
            while !top.is_null() {
                if !super::reovim_menu_is_hidden((*top).displayed) {
                    value::reovim_tv_list_append_string(h.values, list, (*top).displayed, -1);
                }
                top = (*top).next;
            }
            return;
        }
        string(h, dict, c"name", (*menu).name);
        string(h, dict, c"display", (*menu).displayed);
        if !(*menu).accelerator.is_null() {
            string(h, dict, c"accel", (*menu).accelerator);
        }
        number(h, dict, c"priority", i64::from((*menu).priority));
        string(
            h,
            dict,
            c"modes",
            super::reovim_get_menu_mode_str((*menu).modes),
        );
        let mut buffer = [0u8; 50];
        let length =
            crate::unicode::reovim_utf_char2bytes((*menu).mnemonic, buffer.as_mut_ptr()) as usize;
        buffer[length] = 0;
        string(h, dict, c"shortcut", buffer.as_ptr());
        if (*menu).children.is_null() {
            let bit = first_mode(modes);
            if bit < 8 {
                if !(*menu).strings[bit].is_null() {
                    let rhs = if *(*menu).strings[bit] == 0 {
                        reovim_xstrdup(c"<Nop>".as_ptr().cast(), (*(*h.tree).strings).allocation)
                    } else {
                        (h.special)((*menu).strings[bit], false, false)
                    };
                    owned(h, dict, c"rhs", rhs);
                }
                boolean(h, dict, c"noremenu", (*menu).noremap[bit] == -1);
                boolean(h, dict, c"script", (*menu).noremap[bit] == -2);
                boolean(h, dict, c"silent", (*menu).silent[bit]);
                boolean(h, dict, c"enabled", (*menu).enabled & (1 << bit) != 0);
            }
        } else {
            let list = value::reovim_tv_list_alloc(h.values, -3);
            add_list(h, dict, c"submenus", list);
            let mut child = (*menu).children;
            while !child.is_null() {
                value::reovim_tv_list_append_string(h.values, list, (*child).displayed, -1);
                child = (*child).next;
            }
        }
    }
}
/// # Safety
/// Arguments and return value follow f_menu_info's Native typval contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_f_menu_info(
    arguments: *const Value,
    result: *mut Value,
    host: *const MetadataHost,
) {
    unsafe {
        let h = &*host;
        value::reovim_tv_dict_alloc_ret(h.values, result);
        let dict = (*result).data.dict;
        let name = (h.checked_string)(arguments);
        if name.is_null() {
            return;
        }
        let which = if (*arguments.add(1)).kind != 0 {
            (h.checked_string)(arguments.add(1))
        } else {
            c"".as_ptr().cast()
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
        let mut menu = *(*h.tree).root;
        let allocation = (*(*h.tree).strings).allocation;
        let saved = reovim_xstrdup(name, allocation);
        let mut component = saved;
        while *component != 0 {
            let next = reovim_menu_name_skip(component, (*h.tree).strings);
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
        ((*allocation).free)(saved.cast());
        if !menu.is_null() && (*menu).modes & modes != 0 {
            reovim_menuitem_getinfo(name, menu, modes, dict, host);
        }
    }
}
crate::foundations::layout!(
    reovim_menu_metadata_host_layout,
    MetadataHost {
        tree,
        values,
        special,
        checked_string
    }
);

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
