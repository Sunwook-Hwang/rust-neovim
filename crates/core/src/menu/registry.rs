//! Menu registration owns Native tree links and alias-aware mapping slots.
use super::{display::DisplayHost, ownership::*, tree::*};
use crate::allocation::{reovim_xcalloc, reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup};
use crate::value::expression::text::{TextHost, reovim_getdigits_int};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};
#[repr(C)]
pub struct RegistryHost {
    pub tree: *const TreeHost,
    pub display: *const DisplayHost,
    pub text: *const TextHost,
    pub keys: *const crate::keycodes::KeyHost,
    pub system: *const bool,
    pub cpoptions: *const *const u8,
    pub update: unsafe extern "C-unwind" fn(),
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
}
unsafe fn equal(name: *const u8, menu: *const Menu) -> bool {
    unsafe {
        super::reovim_menu_name_equal(
            name,
            (*menu).name,
            (*menu).displayed,
            (*menu).english,
            (*menu).english_displayed,
        )
    }
}
unsafe fn skipwhite(mut text: *mut u8) -> *mut u8 {
    unsafe {
        while matches!(*text, b' ' | b'\t') {
            text = text.add(1);
        }
        text
    }
}
/// # Safety
/// Path, initialized menuarg modes/remap0/silent0, terminated priority table and
/// Native graph/allocation services follow add_menu_path's original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_add_menu_path(
    path: *const u8,
    argument: *const Menu,
    priorities: *const i32,
    mapping: *const u8,
    host: *const RegistryHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let strings = (*h.tree).strings;
        let allocation = (*strings).allocation;
        let mut modes = (*argument).modes;
        let mut menu = ptr::null_mut::<Menu>();
        let mut parent = ptr::null_mut::<Menu>();
        let mut displayed = ptr::null_mut::<u8>();
        let mut priority = 0;
        let mut old_modes = 0;
        let path_copy = reovim_xstrdup(path, allocation);
        let root = (*h.tree).root;
        let mut link = root;
        let mut name = path_copy;
        let mut failed = false;
        while *name != 0 {
            let next_name = reovim_menu_name_skip(name, strings);
            let translation =
                reovim_menutrans_lookup(name, crate::options::bytes(name).len() as i32, strings);
            let english = if !translation.is_null() {
                let original = name;
                name = translation;
                original
            } else {
                ptr::null_mut()
            };
            displayed = reovim_menu_text(name, ptr::null_mut(), ptr::null_mut(), strings);
            if *displayed == 0 {
                (h.error)(0, ptr::null());
                failed = true;
                break;
            }
            let mut lower = link;
            menu = *link;
            while !menu.is_null() {
                if equal(name, menu) || equal(displayed, menu) {
                    if *next_name == 0 && !(*menu).children.is_null() {
                        if !*h.system {
                            (h.error)(1, ptr::null());
                        }
                        failed = true;
                        break;
                    }
                    if *next_name != 0 && (*menu).children.is_null() {
                        if !*h.system {
                            (h.error)(2, ptr::null());
                        }
                        failed = true;
                        break;
                    }
                    break;
                }
                link = ptr::addr_of_mut!((*menu).next);
                if (!parent.is_null() || super::reovim_menu_is_menubar((*menu).name))
                    && (*menu).priority <= *priorities.add(priority)
                {
                    lower = link;
                }
                menu = (*menu).next;
            }
            if failed {
                break;
            }
            if menu.is_null() {
                if *next_name == 0 && parent.is_null() {
                    (h.error)(3, ptr::null());
                    failed = true;
                    break;
                }
                if super::reovim_menu_is_separator(displayed) && *next_name != 0 {
                    (h.error)(4, ptr::null());
                    failed = true;
                    break;
                }
                menu = reovim_xcalloc(1, size_of::<Menu>(), allocation).cast();
                (*menu).modes = modes;
                (*menu).enabled = 127;
                (*menu).name = reovim_xstrdup(name, allocation);
                (*menu).displayed = reovim_menu_text(
                    name,
                    ptr::addr_of_mut!((*menu).mnemonic),
                    ptr::addr_of_mut!((*menu).accelerator),
                    strings,
                );
                if !english.is_null() {
                    (*menu).english = reovim_xstrdup(english, allocation);
                    (*menu).english_displayed =
                        reovim_menu_text(english, ptr::null_mut(), ptr::null_mut(), strings);
                }
                (*menu).priority = *priorities.add(priority);
                (*menu).parent = parent;
                (*menu).next = *lower;
                *lower = menu;
                old_modes = 0;
            } else {
                old_modes = (*menu).modes;
                (*menu).modes |= modes;
                (*menu).enabled |= modes;
            }
            link = ptr::addr_of_mut!((*menu).children);
            parent = menu;
            name = next_name;
            ((*allocation).free)(displayed.cast());
            displayed = ptr::null_mut();
            if *priorities.add(priority + 1) != -1 {
                priority += 1;
            }
        }
        ((*allocation).free)(path_copy.cast());
        if failed {
            ((*allocation).free)(displayed.cast());
            while !parent.is_null() && (*parent).children.is_null() {
                link = if (*parent).parent.is_null() {
                    root
                } else {
                    ptr::addr_of_mut!((*(*parent).parent).children)
                };
                while !(*link).is_null() && *link != parent {
                    link = ptr::addr_of_mut!((**link).next);
                }
                if (*link).is_null() {
                    break;
                }
                parent = (*parent).parent;
                reovim_free_menu(link, strings);
            }
            return 0;
        }
        let all = modes & 17 == 17;
        if *h.system {
            modes &= !old_modes;
        }
        if !menu.is_null() && modes != 0 {
            // The command owns a stable RHS while slot strings are replaced.
            // Reuse its length for shared duplication and every amenu prefix.
            let length = if mapping.is_null() {
                0
            } else {
                crate::options::bytes(mapping).len()
            };
            let shared = if mapping.is_null() {
                ptr::null_mut()
            } else {
                reovim_xmemdupz(mapping.cast(), length, allocation).cast::<u8>()
            };
            for bit in 0..8 {
                if modes & (1 << bit) != 0 {
                    reovim_free_menu_string(menu, bit as i32, strings);
                    let (first, second) = if all && !mapping.is_null() && *mapping != 0 {
                        match bit {
                            1 | 2 | 3 | 5 => (3, 0),
                            4 => (28, 15),
                            _ => (0, 0),
                        }
                    } else {
                        (0, 0)
                    };
                    if first != 0 {
                        let output = reovim_xmalloc(length + 5, allocation).cast::<u8>();
                        (*menu).strings[bit] = output;
                        *output = first;
                        let prefix = if second == 0 {
                            1
                        } else {
                            *output.add(1) = second;
                            2
                        };
                        ptr::copy_nonoverlapping(mapping, output.add(prefix), length + 1);
                        if first == 3 {
                            let end = length + prefix;
                            *output.add(end) = 28;
                            *output.add(end + 1) = 7;
                            *output.add(end + 2) = 0;
                        }
                    } else {
                        (*menu).strings[bit] = shared;
                    }
                    (*menu).noremap[bit] = ptr::addr_of!((*argument).noremap).cast::<i32>().read();
                    (*menu).silent[bit] = ptr::addr_of!((*argument).silent).cast::<bool>().read();
                }
            }
        }
        1
    }
}
/// # Safety
/// Ex scalars/path and live Native services follow ex_menu's original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_menu(
    command: *const u8,
    mut arg: *mut u8,
    force: bool,
    address_count: i32,
    line2: i32,
    host: *const RegistryHost,
) {
    unsafe {
        let h = &*host;
        let strings = (*h.tree).strings;
        let allocation = (*strings).allocation;
        let mut remap = 0;
        let mut unmenu = false;
        let modes = super::reovim_get_menu_cmd_modes(command, force, &mut remap, &mut unmenu);
        let mut silent = false;
        loop {
            if super::prefix(arg, b"<script>") {
                remap = -2;
                arg = skipwhite(arg.add(8));
            } else if super::prefix(arg, b"<silent>") {
                silent = true;
                arg = skipwhite(arg.add(8));
            } else if super::prefix(arg, b"<special>") {
                arg = skipwhite(arg.add(9));
            } else {
                break;
            }
        }
        if super::prefix(arg, b"icon=") {
            arg = arg.add(5);
            let mut literal = arg;
            let mut write = arg;
            while *arg != 0 && *arg != b' ' {
                if *arg == b'\\' {
                    let count = arg.offset_from(literal) as usize;
                    if write != literal {
                        ptr::copy(literal, write, count);
                    }
                    write = write.add(count);
                    arg = arg.add(1);
                    literal = arg;
                    if *arg == 0 {
                        break;
                    }
                }
                arg = arg.add(((*strings).cluster)(arg) as usize);
            }
            if write != literal {
                let count = arg.offset_from(literal) as usize;
                ptr::copy(literal, write, count + crate::options::bytes(arg).len() + 1);
                arg = write.add(count);
            }
            if *arg != 0 {
                *arg = 0;
                arg = skipwhite(arg.add(1));
            }
        }
        let mut scan = arg;
        while *scan != 0 && ((*scan).is_ascii_digit() || *scan == b'.') {
            scan = scan.add(1);
        }
        let mut priorities = [500; 11];
        let mut index = 0;
        if matches!(*scan, b' ' | b'\t') {
            while index < 10 && !matches!(*arg, b' ' | b'\t') {
                priorities[index] = reovim_getdigits_int(h.text, &mut arg, false, 0);
                if priorities[index] == 0 {
                    priorities[index] = 500;
                }
                if *arg == b'.' {
                    arg = arg.add(1);
                }
                index += 1;
            }
            arg = skipwhite(arg);
        } else if address_count != 0 && line2 != 0 {
            priorities[0] = line2;
        }
        priorities[10] = -1;
        let mut enable = -1;
        if super::prefix(arg, b"enable") && matches!(*arg.add(6), b' ' | b'\t') {
            enable = 1;
            arg = skipwhite(arg.add(6));
        } else if super::prefix(arg, b"disable") && matches!(*arg.add(7), b' ' | b'\t') {
            enable = 0;
            arg = skipwhite(arg.add(7));
        }
        if *arg == 0 {
            super::display::reovim_show_menus(arg, modes, h.display);
            return;
        }
        let mut path = arg;
        if *path == b'.' {
            (h.error)(5, path);
            return;
        }
        let mut mapping = super::reovim_menu_translate_tab_and_shift(arg);
        if *mapping == 0 && !unmenu && enable == -1 {
            super::display::reovim_show_menus(path, modes, h.display);
            return;
        }
        if *mapping != 0 && (unmenu || enable != -1) {
            (h.error)(6, mapping);
            return;
        }
        let root = (*h.tree).root;
        if enable != -1 {
            if crate::options::bytes(path) == b"*" {
                path = c"".as_ptr().cast_mut().cast();
            }
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit, strings);
                        reovim_menu_enable_recurse(*root, popup, 127, enable, h.tree);
                        ((*allocation).free)(popup.cast());
                    }
                }
            }
            reovim_menu_enable_recurse(*root, path, modes, enable, h.tree);
        } else if unmenu {
            if reovim_is_menus_locked(h.tree) != 0 {
                return;
            }
            if crate::options::bytes(path) == b"*" {
                path = c"".as_ptr().cast_mut().cast();
            }
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit, strings);
                        reovim_remove_menu(root, popup, 127, true, h.tree);
                        ((*allocation).free)(popup.cast());
                    }
                }
            }
            reovim_remove_menu(root, path, modes, false, h.tree);
        } else {
            if reovim_is_menus_locked(h.tree) != 0 {
                return;
            }
            let mut buffer = ptr::null_mut();
            unsafe extern "C" {
                fn strcasecmp(left: *const u8, right: *const u8) -> i32;
            }
            if strcasecmp(mapping, c"<nop>".as_ptr().cast()) == 0 {
                mapping = c"".as_ptr().cast_mut().cast();
            } else if modes & 128 == 0 {
                mapping = crate::keycodes::reovim_replace_termcodes(
                    mapping,
                    crate::options::bytes(mapping).len(),
                    &mut buffer,
                    0,
                    2,
                    ptr::null_mut(),
                    *h.cpoptions,
                    h.keys,
                );
            }
            let mut argument = MaybeUninit::<Menu>::uninit();
            let menu = argument.as_mut_ptr();
            ptr::addr_of_mut!((*menu).modes).write(modes);
            ptr::addr_of_mut!((*menu).noremap)
                .cast::<i32>()
                .write(remap);
            ptr::addr_of_mut!((*menu).silent)
                .cast::<bool>()
                .write(silent);
            reovim_add_menu_path(path, menu, priorities.as_ptr(), mapping, host);
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit, strings);
                        ptr::addr_of_mut!((*menu).modes).write(modes);
                        reovim_add_menu_path(popup, menu, priorities.as_ptr(), mapping, host);
                        ((*allocation).free)(popup.cast());
                    }
                }
            }
            ((*allocation).free)(buffer.cast());
        }
        (h.update)();
    }
}
crate::foundations::layout!(
    reovim_menu_registry_host_layout,
    RegistryHost {
        tree,
        display,
        text,
        keys,
        system,
        cpoptions,
        update,
        error
    }
);
