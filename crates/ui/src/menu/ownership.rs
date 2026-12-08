//! Menu string allocation, translations and alias-aware destruction.
use super::{retired, translation};
use crate::allocation::{reovim_xmallocz, reovim_xmemdupz, reovim_xstrdup};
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
unsafe fn cluster_length(p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            0
        } else if *p < 0x80 && *p.add(1) < 0x80 {
            1
        } else {
            retired::utfc_ptr2len(p)
        }
    }
}
unsafe fn shift_left(p: *mut u8) {
    unsafe { ptr::copy(p.add(1), p, bytes(p.add(1)).len() + 1) }
}
/// # Safety
/// Mutable Native name and Unicode cluster service obey menu_name_skip's contract.
pub(crate) unsafe fn reovim_menu_name_skip(name: *mut u8) -> *mut u8 {
    unsafe {
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if matches!(*p, b'\\' | 22) {
                shift_left(p);
                if *p == 0 {
                    break;
                }
            }
            p = p.add(cluster_length(p) as usize);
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
pub(crate) unsafe fn reovim_menu_unescape_name(name: *mut u8) {
    unsafe {
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if *p == b'\\' {
                shift_left(p);
            }
            p = p.add(cluster_length(p) as usize);
        }
    }
}
/// # Safety
/// Input is terminated; optional outputs and Native allocation services are valid.
pub(crate) unsafe fn reovim_menu_text(
    input: *const u8,
    mnemonic: *mut i32,
    accelerator: *mut *mut u8,
) -> *mut u8 {
    unsafe {
        let tab = crate::text_unicode::reovim_text_strchr(input, b'\t' as i32);
        let text = if !tab.is_null() {
            if !accelerator.is_null() {
                *accelerator = reovim_xstrdup(tab.add(1));
            }
            reovim_xmemdupz(input.cast(), tab.offset_from(input) as usize).cast::<u8>()
        } else {
            reovim_xstrdup(input)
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
pub(crate) unsafe fn reovim_popup_mode_name(name: *const u8, index: i32) -> *mut u8 {
    unsafe {
        let length = bytes(name).len();
        debug_assert!(length >= 4);
        let mode = *(&raw const retired::menu_mode_chars)
            .cast::<*const u8>()
            .offset(index as isize);
        let mode_length = bytes(mode).len();
        let output = reovim_xmallocz(length + mode_length).cast::<u8>();
        ptr::copy_nonoverlapping(name, output, length);
        output.add(length).write_bytes(0, mode_length);
        ptr::copy(output.add(5), output.add(5 + mode_length), length - 4);
        ptr::copy_nonoverlapping(mode, output.add(5), mode_length);
        output
    }
}
/// # Safety
/// Name has a writable byte at length; translations stay alive until `:menutranslate clear`.
pub(crate) unsafe fn reovim_menutrans_lookup(name: *mut u8, length: i32) -> *mut u8 {
    // SAFETY: Caller passes a valid `name` buffer readable/writable through `length`.
    unsafe {
        let len = length.max(0) as usize;
        let slice = core::slice::from_raw_parts(name, len);
        if let Some(to) = translation::lookup_translation_from(slice) {
            return to.cast_mut();
        }
        let saved = *name.add(len);
        *name.add(len) = 0;
        let displayed = reovim_menu_text(name, ptr::null_mut(), ptr::null_mut());
        *name.add(len) = saved;
        let found = translation::lookup_translation_without_ampersand(bytes(displayed));
        reovim_base::allocation::ops::free(displayed.cast());
        found.map_or(ptr::null_mut(), |p| p.cast_mut())
    }
}
/// # Safety
/// Menu and index refer to a live Native menu with shared mapping strings.
pub(crate) unsafe fn reovim_free_menu_string(menu: *mut Menu, index: i32) {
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
            reovim_base::allocation::ops::free(target.cast());
        }
        (*menu).strings[index] = ptr::null_mut();
    }
}
/// # Safety
/// Link points to a live owned Native menu; destruction follows original alias rules.
pub(crate) unsafe fn reovim_free_menu(link: *mut *mut Menu) {
    unsafe {
        let menu = *link;
        *link = (*menu).next;
        for text in [
            (*menu).name,
            (*menu).displayed,
            (*menu).english,
            (*menu).english_displayed,
            (*menu).accelerator,
        ] {
            reovim_base::allocation::ops::free(text.cast());
        }
        for i in 0..8 {
            reovim_free_menu_string(menu, i);
        }
        reovim_base::allocation::ops::free(menu.cast());
    }
}
