//! Menu string allocation, translations and alias-aware destruction.
use crate::allocation::{AllocationHost, reovim_xmallocz, reovim_xmemdupz, reovim_xstrdup};
use crate::garray::GArray;
use crate::options::bytes;
use core::ptr;
#[repr(C)]
pub struct Menu {
    pub modes: i32,
    pub enabled: i32,
    pub name: *mut u8,
    pub displayed: *mut u8,
    pub english: *mut u8,
    pub english_displayed: *mut u8,
    pub mnemonic: i32,
    pub accelerator: *mut u8,
    pub priority: i32,
    pub strings: [*mut u8; 8],
    pub noremap: [i32; 8],
    pub silent: [bool; 8],
    pub children: *mut Menu,
    pub parent: *mut Menu,
    pub next: *mut Menu,
}
#[repr(C)]
pub struct Translation {
    pub from: *mut u8,
    pub without_ampersand: *mut u8,
    pub to: *mut u8,
}
#[repr(C)]
pub struct StringHost {
    pub allocation: *const AllocationHost,
    pub mode_chars: *const *const u8,
    pub translations: *const GArray,
    pub cluster: unsafe extern "C" fn(*const u8) -> i32,
}
unsafe extern "C" {
    fn strncasecmp(left: *const u8, right: *const u8, length: usize) -> i32;
    fn strcasecmp(left: *const u8, right: *const u8) -> i32;
}
unsafe fn cluster_length(h: &StringHost, p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            0
        } else if *p < 0x80 && *p.add(1) < 0x80 {
            1
        } else {
            (h.cluster)(p)
        }
    }
}
unsafe fn shift_left(p: *mut u8) {
    unsafe { ptr::copy(p.add(1), p, bytes(p.add(1)).len() + 1) }
}
/// # Safety
/// Mutable Native name and Unicode cluster service obey menu_name_skip's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_name_skip(name: *mut u8, host: *const StringHost) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if matches!(*p, b'\\' | 22) {
                shift_left(p);
                if *p == 0 {
                    break;
                }
            }
            p = p.add(cluster_length(h, p) as usize);
        }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }
        p
    }
}
/// # Safety
/// Mutable Native translation name and cluster service obey the original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_unescape_name(name: *mut u8, host: *const StringHost) {
    unsafe {
        let h = &*host;
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if *p == b'\\' {
                shift_left(p);
            }
            p = p.add(cluster_length(h, p) as usize);
        }
    }
}
/// # Safety
/// Input is terminated; optional outputs and Native allocation services are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_text(
    input: *const u8,
    mnemonic: *mut i32,
    accelerator: *mut *mut u8,
    host: *const StringHost,
) -> *mut u8 {
    unsafe {
        let allocation = (*host).allocation;
        let tab = crate::text_unicode::reovim_text_strchr(input, b'\t' as i32);
        let text = if !tab.is_null() {
            if !accelerator.is_null() {
                *accelerator = reovim_xstrdup(tab.add(1), allocation);
            }
            reovim_xmemdupz(input.cast(), tab.offset_from(input) as usize, allocation).cast::<u8>()
        } else {
            reovim_xstrdup(input, allocation)
        };
        let mut p = text;
        loop {
            p = crate::text_unicode::reovim_text_strchr(p, b'&' as i32);
            if p.is_null() || *p.add(1) == 0 {
                break;
            }
            if !mnemonic.is_null() && *p.add(1) != b'&' {
                *mnemonic = i32::from(*p.add(1));
            }
            shift_left(p);
            p = p.add(1);
        }
        text
    }
}
/// # Safety
/// Popup name has the original PopUp prefix; index addresses one of eight modes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_popup_mode_name(
    name: *const u8,
    index: i32,
    host: *const StringHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let length = bytes(name).len();
        debug_assert!(length >= 4);
        let mode = *h.mode_chars.offset(index as isize);
        let mode_length = bytes(mode).len();
        let output = reovim_xmallocz(length + mode_length, h.allocation).cast::<u8>();
        ptr::copy_nonoverlapping(name, output, length);
        output.add(length).write_bytes(0, mode_length);
        ptr::copy(output.add(5), output.add(5 + mode_length), length - 4);
        ptr::copy_nonoverlapping(mode, output.add(5), mode_length);
        output
    }
}
/// # Safety
/// Name has a writable byte at length; translations retain original Native ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menutrans_lookup(
    name: *mut u8,
    length: i32,
    host: *const StringHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let array = &*h.translations;
        let entries = array.data.cast::<Translation>();
        for i in 0..array.len {
            let item = entries.offset(i as isize);
            if strncasecmp(name, (*item).from, length as usize) == 0
                && *(*item).from.offset(length as isize) == 0
            {
                return (*item).to;
            }
        }
        let saved = *name.offset(length as isize);
        *name.offset(length as isize) = 0;
        let displayed = reovim_menu_text(name, ptr::null_mut(), ptr::null_mut(), host);
        *name.offset(length as isize) = saved;
        for i in 0..array.len {
            let item = entries.offset(i as isize);
            if strcasecmp(displayed, (*item).without_ampersand) == 0 {
                ((*h.allocation).free)(displayed.cast());
                return (*item).to;
            }
        }
        ((*h.allocation).free)(displayed.cast());
        ptr::null_mut()
    }
}
/// # Safety
/// Menu and index refer to a live Native menu with shared mapping strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_free_menu_string(
    menu: *mut Menu,
    index: i32,
    host: *const StringHost,
) {
    unsafe {
        let index = index as usize;
        let target = (*menu).strings[index];
        let mut count = 0;
        for i in 0..8 {
            if (*menu).strings[i] == target {
                count += 1;
            }
        }
        if count == 1 {
            ((*(*host).allocation).free)(target.cast());
        }
        (*menu).strings[index] = ptr::null_mut();
    }
}
/// # Safety
/// Link points to a live owned Native menu; destruction follows original alias rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_free_menu(link: *mut *mut Menu, host: *const StringHost) {
    unsafe {
        let menu = *link;
        *link = (*menu).next;
        let allocation = (*host).allocation;
        for text in [
            (*menu).name,
            (*menu).displayed,
            (*menu).english,
            (*menu).english_displayed,
            (*menu).accelerator,
        ] {
            ((*allocation).free)(text.cast());
        }
        for i in 0..8 {
            reovim_free_menu_string(menu, i, host);
        }
        ((*allocation).free)(menu.cast());
    }
}
crate::foundations::layout!(
    reovim_menu_string_host_layout,
    StringHost {
        allocation,
        mode_chars,
        translations,
        cluster
    }
);
crate::foundations::layout!(
    reovim_menu_layout,
    Menu {
        modes,
        enabled,
        name,
        displayed,
        english,
        english_displayed,
        mnemonic,
        accelerator,
        priority,
        strings,
        noremap,
        silent,
        children,
        parent,
        next
    }
);
crate::foundations::layout!(
    reovim_menu_translation_layout,
    Translation {
        from,
        without_ampersand,
        to
    }
);
