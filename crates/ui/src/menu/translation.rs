//! Translation registration composes owned Safe Rust storage with menu string kernels.
use super::{
    ownership::{menu_unescape_name, parse_menu_text_bytes},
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

#[derive(Debug, PartialEq, Eq)]
enum MenuTranslateCommand<'a> {
    Clear,
    MissingTarget {
        from_end: usize,
    },
    Register {
        from_end: usize,
        from: &'a [u8],
        to: &'a [u8],
    },
}

fn parse_menutranslate_args(arg: &[u8]) -> MenuTranslateCommand<'_> {
    if let Some(rest) = arg.strip_prefix(b"clear") {
        let next = rest
            .iter()
            .copied()
            .find(|&b| !matches!(b, b' ' | b'\t'))
            .unwrap_or(0);
        if reovim_base::text::ends_excmd_byte(i32::from(next)) {
            return MenuTranslateCommand::Clear;
        }
    }
    let from_end = super::menu_skip_part_bytes(arg);
    let to_start = from_end
        + arg[from_end..]
            .iter()
            .take_while(|&&b| matches!(b, b' ' | b'\t'))
            .count();
    let to_len = super::menu_skip_part_bytes(&arg[to_start..]);
    if to_len == 0 {
        MenuTranslateCommand::MissingTarget { from_end }
    } else {
        MenuTranslateCommand::Register {
            from_end,
            from: &arg[..from_end],
            to: &arg[to_start..to_start + to_len],
        }
    }
}

fn register_menutranslate_pair(from: &[u8], to: &[u8]) {
    let mut from_buf = Vec::with_capacity(from.len() + 1);
    from_buf.extend_from_slice(from);
    from_buf.push(0);

    let (without_ampersand, _, _) = parse_menu_text_bytes(from);

    let mut to_buf = Vec::with_capacity(to.len() + 1);
    to_buf.extend_from_slice(to);
    to_buf.push(0);

    super::menu_translate_tab_and_shift_bytes(&mut from_buf);
    super::menu_translate_tab_and_shift_bytes(&mut to_buf);
    let from_buf = menu_unescape_name(&from_buf);
    let to_buf = menu_unescape_name(&to_buf);

    MENU_TRANSLATIONS.with_borrow_mut(|table| {
        table.push(from_buf, without_ampersand, to_buf);
    });
}

/// # Safety
/// Mutable Ex argument obeys the original Native `:menutranslate` registration contract.
pub unsafe fn ex_menutranslate_impl(arg: *mut u8, error: fn()) {
    // SAFETY: Caller passes a valid mutable NUL-terminated Ex argument string.
    unsafe {
        match parse_menutranslate_args(bytes(arg)) {
            MenuTranslateCommand::Clear => {
                MENU_TRANSLATIONS.with_borrow_mut(MenuTranslationTable::clear);
                retired::del_menutrans_vars();
            }
            MenuTranslateCommand::MissingTarget { from_end } => {
                *arg.add(from_end) = 0;
                error();
            }
            MenuTranslateCommand::Register { from_end, from, to } => {
                register_menutranslate_pair(from, to);
                *arg.add(from_end) = 0;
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
    fn parse_menutranslate_args_handles_clear_missing_and_pairs() {
        assert_eq!(
            parse_menutranslate_args(b"clear"),
            MenuTranslateCommand::Clear
        );
        assert_eq!(
            parse_menutranslate_args(b"clear   |echo 1"),
            MenuTranslateCommand::Clear
        );
        assert_eq!(
            parse_menutranslate_args(b"&File"),
            MenuTranslateCommand::MissingTarget { from_end: 5 }
        );
        assert_eq!(
            parse_menutranslate_args(b"&File  \t &Fichier"),
            MenuTranslateCommand::Register {
                from_end: 5,
                from: b"&File",
                to: b"&Fichier",
            }
        );
    }
}
