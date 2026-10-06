//! Translation registration composes existing Rust array and menu string kernels.
use super::ownership::{StringHost, Translation, reovim_menu_text, reovim_menu_unescape_name};
use crate::allocation::reovim_xmemdupz;
use crate::garray::{ArrayHost, GArray, reovim_ga_append_via_ptr, reovim_ga_clear, reovim_ga_init};
use core::ptr;
#[repr(C)]
pub struct TranslationHost {
    pub strings: *const StringHost,
    pub array: *const ArrayHost,
    pub delete_variables: unsafe extern "C-unwind" fn(),
    pub error: unsafe extern "C-unwind" fn(),
}
unsafe fn skipwhite(mut p: *mut u8) -> *mut u8 {
    unsafe {
        while matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
    }
    p
}
/// # Safety
/// Mutable Ex argument and translation array obey the original Native registration contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_menutranslate(
    mut arg: *mut u8,
    translations: *mut GArray,
    host: *const TranslationHost,
) {
    unsafe {
        let h = &*host;
        let strings = &*h.strings;
        let allocation = strings.allocation;
        if (*translations).itemsize == 0 {
            reovim_ga_init(
                h.array,
                translations,
                core::mem::size_of::<Translation>() as i32,
                5,
            );
        }
        if super::prefix(arg, b"clear")
            && crate::completion::user::reovim_ends_excmd(*skipwhite(arg.add(5)) as i32) != 0
        {
            if !(*translations).data.is_null() {
                let mut i = 0;
                while i < (*translations).len {
                    let entry = (*translations)
                        .data
                        .cast::<Translation>()
                        .offset(i as isize);
                    ((*allocation).free)((*entry).from.cast());
                    ((*allocation).free)((*entry).without_ampersand.cast());
                    ((*allocation).free)((*entry).to.cast());
                    i += 1;
                }
            }
            reovim_ga_clear(h.array, translations);
            (h.delete_variables)();
        } else {
            let mut from = arg;
            arg = super::reovim_menu_skip_part(arg);
            let from_length = arg.offset_from(from) as usize;
            let to = skipwhite(arg);
            *arg = 0;
            arg = super::reovim_menu_skip_part(to);
            if arg == to {
                (h.error)();
            } else {
                from = reovim_xmemdupz(from.cast(), from_length, allocation).cast();
                let without_ampersand =
                    reovim_menu_text(from, ptr::null_mut(), ptr::null_mut(), h.strings);
                let to = reovim_xmemdupz(to.cast(), arg.offset_from(to) as usize, allocation)
                    .cast::<u8>();
                super::reovim_menu_translate_tab_and_shift(from);
                super::reovim_menu_translate_tab_and_shift(to);
                reovim_menu_unescape_name(from, h.strings);
                reovim_menu_unescape_name(to, h.strings);
                let entry = reovim_ga_append_via_ptr(
                    h.array,
                    translations,
                    core::mem::size_of::<Translation>(),
                )
                .cast::<Translation>();
                (*entry).from = from;
                (*entry).without_ampersand = without_ampersand;
                (*entry).to = to;
            }
        }
    }
}
crate::foundations::layout!(
    reovim_menu_translation_host_layout,
    TranslationHost {
        strings,
        array,
        delete_variables,
        error
    }
);
