//! Translation registration composes existing Rust array and menu string kernels.
use super::{
    ownership::{Translation, reovim_menu_text, reovim_menu_unescape_name},
    retired,
};
use crate::allocation::reovim_xmemdupz;
use crate::garray::{GArray, reovim_ga_append_via_ptr, reovim_ga_clear, reovim_ga_init};
use core::ptr;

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
pub unsafe fn ex_menutranslate_impl(
    mut arg: *mut u8,
    translations: *mut GArray,
    error: unsafe extern "C-unwind" fn(),
) {
    unsafe {
        let strings_ptr = &raw const retired::reovim_menu_string_host;
        let array = &raw const retired::reovim_array_host;
        let allocation = (*strings_ptr).allocation;
        if (*translations).itemsize == 0 {
            reovim_ga_init(
                array,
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
            reovim_ga_clear(array, translations);
            retired::del_menutrans_vars();
        } else {
            let mut from = arg;
            arg = super::reovim_menu_skip_part(arg);
            let from_length = arg.offset_from(from) as usize;
            let to = skipwhite(arg);
            *arg = 0;
            arg = super::reovim_menu_skip_part(to);
            if arg == to {
                error();
            } else {
                from = reovim_xmemdupz(from.cast(), from_length, allocation).cast();
                let without_ampersand =
                    reovim_menu_text(from, ptr::null_mut(), ptr::null_mut(), strings_ptr);
                let to = reovim_xmemdupz(to.cast(), arg.offset_from(to) as usize, allocation)
                    .cast::<u8>();
                super::reovim_menu_translate_tab_and_shift(from);
                super::reovim_menu_translate_tab_and_shift(to);
                reovim_menu_unescape_name(from, strings_ptr);
                reovim_menu_unescape_name(to, strings_ptr);
                let entry = reovim_ga_append_via_ptr(
                    array,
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
