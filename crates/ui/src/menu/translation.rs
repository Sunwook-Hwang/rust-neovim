//! Translation registration composes owned Safe Rust storage with menu string kernels.
use super::{
    ownership::{reovim_menu_text, reovim_menu_unescape_name},
    registry::skipwhite,
    retired,
};
use crate::options::bytes;
use core::{cell::RefCell, ptr};

struct MenuTranslation {
    from: Vec<u8>,
    without_ampersand: Vec<u8>,
    /// NUL-terminated translated string with a stable heap address for FFI callers.
    to: Box<[u8]>,
}

/// Owned menu translation table replacing the raw `menutrans_ga` `GArray` and manual
/// `xmemdupz`/`free` lifetime management.
struct MenuTranslationTable {
    entries: Vec<MenuTranslation>,
}

impl MenuTranslationTable {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    fn push(&mut self, from: Vec<u8>, without_ampersand: Vec<u8>, mut to: Vec<u8>) {
        to.push(0);
        self.entries.push(MenuTranslation {
            from,
            without_ampersand,
            to: to.into_boxed_slice(),
        });
    }

    fn lookup_from(&self, name: &[u8]) -> Option<*const u8> {
        self.entries
            .iter()
            .find(|entry| entry.from.eq_ignore_ascii_case(name))
            .map(|entry| entry.to.as_ptr())
    }

    fn lookup_without_ampersand(&self, displayed: &[u8]) -> Option<*const u8> {
        self.entries
            .iter()
            .find(|entry| entry.without_ampersand.eq_ignore_ascii_case(displayed))
            .map(|entry| entry.to.as_ptr())
    }
}

std::thread_local! {
    static MENU_TRANSLATIONS: RefCell<MenuTranslationTable> =
        const { RefCell::new(MenuTranslationTable::new()) };
}

pub(super) fn lookup_translation_from(name: &[u8]) -> Option<*const u8> {
    MENU_TRANSLATIONS.with_borrow(|table| table.lookup_from(name))
}

pub(super) fn lookup_translation_without_ampersand(displayed: &[u8]) -> Option<*const u8> {
    MENU_TRANSLATIONS.with_borrow(|table| table.lookup_without_ampersand(displayed))
}

fn truncate_at_nul(buf: &mut Vec<u8>) {
    if let Some(pos) = buf.iter().position(|&b| b == 0) {
        buf.truncate(pos);
    }
}

/// # Safety
/// Mutable Ex argument obeys the original Native `:menutranslate` registration contract.
pub unsafe fn ex_menutranslate_impl(mut arg: *mut u8, error: unsafe extern "C-unwind" fn()) {
    // SAFETY: Caller passes a valid mutable NUL-terminated Ex argument string.
    unsafe {
        if super::prefix(arg, b"clear")
            && crate::completion::user::reovim_ends_excmd(*skipwhite(arg.add(5)) as i32) != 0
        {
            MENU_TRANSLATIONS.with_borrow_mut(MenuTranslationTable::clear);
            retired::del_menutrans_vars();
        } else {
            let from = arg;
            arg = super::reovim_menu_skip_part(arg);
            let from_length = arg.offset_from(from) as usize;
            let to = skipwhite(arg);
            *arg = 0;
            arg = super::reovim_menu_skip_part(to);
            if arg == to {
                error();
            } else {
                let to_length = arg.offset_from(to) as usize;
                let mut from_buf = Vec::with_capacity(from_length + 1);
                from_buf.extend_from_slice(core::slice::from_raw_parts(from, from_length));
                from_buf.push(0);

                let without_ptr =
                    reovim_menu_text(from_buf.as_ptr(), ptr::null_mut(), ptr::null_mut());
                let without_ampersand = bytes(without_ptr).to_vec();
                reovim_base::allocation::ops::free(without_ptr.cast());

                let mut to_buf = Vec::with_capacity(to_length + 1);
                to_buf.extend_from_slice(core::slice::from_raw_parts(to, to_length));
                to_buf.push(0);

                super::reovim_menu_translate_tab_and_shift(from_buf.as_mut_ptr());
                super::reovim_menu_translate_tab_and_shift(to_buf.as_mut_ptr());
                reovim_menu_unescape_name(from_buf.as_mut_ptr());
                reovim_menu_unescape_name(to_buf.as_mut_ptr());
                truncate_at_nul(&mut from_buf);
                truncate_at_nul(&mut to_buf);

                MENU_TRANSLATIONS.with_borrow_mut(|table| {
                    table.push(from_buf, without_ampersand, to_buf);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_translation_table_lookup_case_insensitive_and_clear() {
        let mut table = MenuTranslationTable::new();
        table.push(b"&File".to_vec(), b"File".to_vec(), b"&Fichier".to_vec());
        table.push(b"&Edit".to_vec(), b"Edit".to_vec(), b"&Editer".to_vec());

        assert!(table.lookup_from(b"&file").is_some());
        assert!(table.lookup_from(b"&EDIT").is_some());
        assert!(table.lookup_from(b"&Help").is_none());

        assert!(table.lookup_without_ampersand(b"FILE").is_some());
        assert!(table.lookup_without_ampersand(b"edit").is_some());
        assert!(table.lookup_without_ampersand(b"other").is_none());

        // Returned pointer stays NUL-terminated.
        assert_eq!(table.entries[0].to.as_ref(), b"&Fichier\0");

        table.clear();
        assert!(table.lookup_from(b"&File").is_none());
        assert!(table.lookup_without_ampersand(b"File").is_none());
    }

    #[test]
    fn truncate_at_nul_stops_at_first_zero() {
        let mut buf = b"abc\0def\0".to_vec();
        truncate_at_nul(&mut buf);
        assert_eq!(buf, b"abc");
        let mut no_nul = b"xyz".to_vec();
        truncate_at_nul(&mut no_nul);
        assert_eq!(no_nul, b"xyz");
    }
}
