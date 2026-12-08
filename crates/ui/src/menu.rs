//! Menu names and command modes retain Native byte-string contracts.
use crate::options::bytes;

const NORMAL: i32 = 1;
const VISUAL: i32 = 2;
const SELECT: i32 = 4;
const OPERATOR: i32 = 8;
const INSERT: i32 = 16;
const COMMAND: i32 = 32;
const TERMINAL: i32 = 64;
const TIP: i32 = 128;

unsafe fn prefix(name: *const u8, expected: &[u8]) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated byte string.
    unsafe { bytes(name) }.starts_with(expected)
}

pub(crate) fn menu_is_menubar_bytes(name: &[u8]) -> bool {
    !name.starts_with(b"PopUp")
        && !name.starts_with(b"ToolBar")
        && !name.starts_with(b"WinBar")
        && !name.starts_with(b"]")
}

pub(crate) use reovim_base::text::menu_is_separator_bytes;

pub(crate) fn menu_is_hidden_bytes(name: &[u8]) -> bool {
    name.starts_with(b"]") || (name.starts_with(b"PopUp") && name.len() > 5)
}

pub(crate) fn menu_namecmp_bytes(name: &[u8], other: &[u8]) -> bool {
    let name_part = name.split(|&b| b == b'\t').next().unwrap_or(name);
    let other_part = other.split(|&b| b == b'\t').next().unwrap_or(other);
    name_part == other_part
}

pub(crate) fn menu_name_equal_bytes(
    name: &[u8],
    translated: &[u8],
    displayed: &[u8],
    english: Option<(&[u8], &[u8])>,
) -> bool {
    let matches_english = english.is_some_and(|(en, en_disp)| {
        menu_namecmp_bytes(name, en) || menu_namecmp_bytes(name, en_disp)
    });
    matches_english
        || menu_namecmp_bytes(name, translated)
        || menu_namecmp_bytes(name, displayed)
}

pub(crate) fn parse_menu_cmd_modes_bytes(cmd: &[u8], force: bool) -> (i32, i32, bool) {
    let first = cmd.first().copied().unwrap_or(0);
    let second = cmd.get(1).copied().unwrap_or(0);
    let (modes, tail_idx) = match first {
        b'v' => (VISUAL | SELECT, 1),
        b'x' => (VISUAL, 1),
        b's' => (SELECT, 1),
        b'o' => (OPERATOR, 1),
        b'i' => (INSERT, 1),
        b't' if second == b'l' => (TERMINAL, 2),
        b't' => (TIP, 1),
        b'c' => (COMMAND, 1),
        b'a' => (INSERT | COMMAND | NORMAL | VISUAL | SELECT | OPERATOR, 1),
        b'n' if second != b'o' => (NORMAL, 1),
        _ => (
            if force {
                INSERT | COMMAND
            } else {
                NORMAL | VISUAL | SELECT | OPERATOR
            },
            0,
        ),
    };
    let tail_byte = cmd.get(tail_idx).copied().unwrap_or(0);
    let noremap = if tail_byte == b'n' { -1 } else { 0 };
    let unmenu = tail_byte == b'u';
    (modes, noremap, unmenu)
}

pub(crate) fn menu_skip_part_bytes(path: &[u8]) -> usize {
    let mut idx = 0;
    while idx < path.len() && !matches!(path[idx], b'.' | b' ' | b'\t') {
        if matches!(path[idx], b'\\' | 22) && idx + 1 < path.len() {
            idx += 1;
        }
        idx += 1;
    }
    idx
}

/// Translates `<Tab>` (case-insensitive) inside the first menu-name token of a
/// NUL-terminated buffer `buf` into `\t`, NUL-terminates the menu name, skips
/// following spaces/tabs, and returns the byte offset of the next token.
pub(crate) fn menu_translate_tab_and_shift_bytes(buf: &mut [u8]) -> usize {
    let mut arg = 0usize;
    let mut literal = 0usize;
    let mut write = 0usize;
    while arg < buf.len() && !matches!(buf[arg], 0 | b' ' | b'\t') {
        if matches!(buf[arg], b'\\' | 22) && arg + 1 < buf.len() && buf[arg + 1] != 0 {
            arg += 1;
        } else if buf[arg..]
            .get(..5)
            .is_some_and(|tag| tag.eq_ignore_ascii_case(b"<tab>"))
        {
            let count = arg - literal;
            if literal != write {
                buf.copy_within(literal..arg, write);
            }
            write += count;
            buf[write] = b'\t';
            write += 1;
            arg += 5;
            literal = arg;
            continue;
        }
        arg += 1;
    }
    if literal != write {
        let count = arg - literal;
        let tail_len = buf[arg..]
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(buf.len() - arg);
        let copy_end = (arg + tail_len + 1).min(buf.len());
        buf.copy_within(literal..copy_end, write);
        arg = write + count;
    }
    if arg < buf.len() && buf[arg] != 0 {
        buf[arg] = 0;
        arg += 1;
    }
    while arg < buf.len() && matches!(buf[arg], b' ' | b'\t') {
        arg += 1;
    }
    arg
}

macro_rules! predicate {
    ($symbol:ident, $prefix:literal) => {
        /// # Safety
        /// Name must be a Native NUL-terminated menu name.
        pub unsafe extern "C" fn $symbol(name: *const u8) -> bool {
            // SAFETY: Caller passes a valid NUL-terminated menu name.
            unsafe { bytes(name) }.starts_with($prefix)
        }
    };
}
predicate!(reovim_menu_is_winbar, b"WinBar");
predicate!(reovim_menu_is_popup, b"PopUp");
predicate!(reovim_menu_is_toolbar, b"ToolBar");
/// # Safety
/// Name must be a Native NUL-terminated menu name.
pub unsafe extern "C" fn reovim_menu_is_menubar(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated menu name.
    menu_is_menubar_bytes(unsafe { bytes(name) })
}
/// # Safety
/// Name must be a Native NUL-terminated menu name.
pub unsafe extern "C" fn reovim_menu_is_separator(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated menu name.
    menu_is_separator_bytes(unsafe { bytes(name) })
}
/// # Safety
/// Name must be a Native NUL-terminated menu name.
pub unsafe extern "C" fn reovim_menu_is_hidden(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated menu name.
    menu_is_hidden_bytes(unsafe { bytes(name) })
}
/// # Safety
/// Both names must be NUL-terminated menu names.
pub unsafe extern "C" fn reovim_menu_namecmp(name: *const u8, other: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated menu names.
    let (a, b) = unsafe { (bytes(name), bytes(other)) };
    menu_namecmp_bytes(a, b)
}
/// # Safety
/// Native menu name fields obey the original nullable translation contract.
pub unsafe extern "C" fn reovim_menu_name_equal(
    name: *const u8,
    translated: *const u8,
    displayed: *const u8,
    english: *const u8,
    english_displayed: *const u8,
) -> bool {
    // SAFETY: Caller passes valid NUL-terminated menu name pointers; `english_displayed` is valid when `english` is non-null.
    let (name, translated, displayed, english) = unsafe {
        (
            bytes(name),
            bytes(translated),
            bytes(displayed),
            (!english.is_null()).then(|| (bytes(english), bytes(english_displayed))),
        )
    };
    menu_name_equal_bytes(name, translated, displayed, english)
}
/// # Safety
/// Cmd is the Native command spelling; optional output pointers are writable.
pub unsafe extern "C" fn reovim_get_menu_cmd_modes(
    cmd: *const u8,
    force: bool,
    noremap: *mut i32,
    unmenu: *mut bool,
) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated command string and optional writable out pointers.
    let (modes, nr, um) = parse_menu_cmd_modes_bytes(unsafe { bytes(cmd) }, force);
    if !noremap.is_null() {
        // SAFETY: Caller guarantees `noremap` is writable when non-null.
        unsafe { *noremap = nr };
    }
    if !unmenu.is_null() {
        // SAFETY: Caller guarantees `unmenu` is writable when non-null.
        unsafe { *unmenu = um };
    }
    modes
}
const MODE_TEXTS: [&core::ffi::CStr; 13] = [
    c"a", c" ", c"!", c"v", c"x", c"s", c"o", c"i", c"tl", c"c", c"n", c"t", c"",
];
const MODE_INDEX: [u8; 256] = {
    let masks = [
        INSERT | COMMAND | NORMAL | VISUAL | SELECT | OPERATOR,
        NORMAL | VISUAL | SELECT | OPERATOR,
        INSERT | COMMAND,
        VISUAL | SELECT,
        VISUAL,
        SELECT,
        OPERATOR,
        INSERT,
        TERMINAL,
        COMMAND,
        NORMAL,
        TIP,
    ];
    let mut table = [12; 256];
    let mut modes = 0;
    while modes < table.len() {
        let mut index = 0;
        while index < masks.len() {
            if modes as i32 & masks[index] == masks[index] {
                table[modes] = index as u8;
                break;
            }
            index += 1;
        }
        modes += 1;
    }
    table
};
pub extern "C" fn reovim_get_menu_mode_str(modes: i32) -> *const u8 {
    MODE_TEXTS[MODE_INDEX[modes as u8 as usize] as usize]
        .as_ptr()
        .cast()
}
/// # Safety
/// Path must be a Native mutable NUL-terminated menu argument.
pub unsafe extern "C" fn reovim_menu_skip_part(path: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid mutable NUL-terminated menu argument.
    let offset = menu_skip_part_bytes(unsafe { bytes(path) });
    // SAFETY: `offset <= bytes(path).len()`, so `path.add(offset)` is in-bounds.
    unsafe { path.add(offset) }
}
/// # Safety
/// Argument must be a Native mutable NUL-terminated menu argument.
pub unsafe extern "C" fn reovim_menu_translate_tab_and_shift(start: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid mutable NUL-terminated buffer.
    let total_len = unsafe { bytes(start) }.len() + 1;
    // SAFETY: `start` is valid for `total_len` writable bytes (including NUL).
    let buf = unsafe { core::slice::from_raw_parts_mut(start, total_len) };
    let next_offset = menu_translate_tab_and_shift_bytes(buf);
    // SAFETY: `next_offset <= total_len`, so `start.add(next_offset)` is in-bounds.
    unsafe { start.add(next_offset) }
}

pub mod ownership;

pub mod tree;

pub mod translation;

pub mod metadata;

pub mod completion;

pub mod display;

pub mod execution;

pub mod registry;

pub mod retired;

#[cfg(test)]
mod pure_tests {
    use super::*;

    #[test]
    fn menu_predicates_classify_names() {
        assert!(menu_is_menubar_bytes(b"File"));
        assert!(menu_is_menubar_bytes(b""));
        assert!(!menu_is_menubar_bytes(b"]hidden"));
        assert!(!menu_is_menubar_bytes(b"PopUp"));
        assert!(!menu_is_menubar_bytes(b"PopUp.Edit"));
        assert!(!menu_is_menubar_bytes(b"ToolBar.Open"));
        assert!(!menu_is_menubar_bytes(b"WinBar.File"));

        assert!(menu_is_separator_bytes(b"-sep-"));
        assert!(menu_is_separator_bytes(b"-"));
        assert!(!menu_is_separator_bytes(b"-sep"));
        assert!(!menu_is_separator_bytes(b"sep-"));
        assert!(!menu_is_separator_bytes(b""));

        assert!(menu_is_hidden_bytes(b"]hidden"));
        assert!(menu_is_hidden_bytes(b"PopUp.Edit"));
        assert!(!menu_is_hidden_bytes(b"PopUp"));
        assert!(!menu_is_hidden_bytes(b"File"));
        assert!(!menu_is_hidden_bytes(b""));
    }

    #[test]
    fn menu_namecmp_ignores_tab_shortcut_suffix() {
        assert!(menu_namecmp_bytes(b"File", b"File"));
        assert!(menu_namecmp_bytes(b"File\tCtrl+F", b"File"));
        assert!(menu_namecmp_bytes(b"File\tA", b"File\tB"));
        assert!(!menu_namecmp_bytes(b"File", b"Edit"));
        assert!(!menu_namecmp_bytes(b"File", b"File2"));
        assert!(menu_namecmp_bytes(b"", b"\tshortcut"));
    }

    #[test]
    fn menu_name_equal_checks_translated_displayed_and_optional_english() {
        assert!(menu_name_equal_bytes(
            b"Datei\tCtrl+D",
            b"Other",
            b"Datei\tD",
            None
        ));
        assert!(menu_name_equal_bytes(
            b"Datei",
            b"Datei",
            b"&Datei",
            None
        ));
        assert!(!menu_name_equal_bytes(
            b"File",
            b"Datei",
            b"&Datei",
            None
        ));
        assert!(menu_name_equal_bytes(
            b"File",
            b"Datei",
            b"&Datei",
            Some((b"File", b"&File")),
        ));
        assert!(menu_name_equal_bytes(
            b"&File\tCtrl+F",
            b"Datei",
            b"&Datei",
            Some((b"File", b"&File")),
        ));
        assert!(!menu_name_equal_bytes(
            b"Edit",
            b"Datei",
            b"&Datei",
            Some((b"File", b"&File")),
        ));
    }

    #[test]
    fn parse_menu_cmd_modes_handles_all_prefixes_and_flags() {
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"nnoremenu", false),
            (NORMAL, -1, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"nunmenu", false),
            (NORMAL, 0, true)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"noremenu", false),
            (NORMAL | VISUAL | SELECT | OPERATOR, -1, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"noremenu", true),
            (INSERT | COMMAND, -1, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"vmenu", false),
            (VISUAL | SELECT, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"xmenu", false),
            (VISUAL, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"smenu", false),
            (SELECT, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"omenu", false),
            (OPERATOR, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"imenu", false),
            (INSERT, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"cmenu", false),
            (COMMAND, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"tlmenu", false),
            (TERMINAL, 0, false)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"tlnoremenu", false),
            (TERMINAL, -1, false)
        );
        assert_eq!(parse_menu_cmd_modes_bytes(b"tmenu", false), (TIP, 0, false));
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"amenu", false),
            (
                INSERT | COMMAND | NORMAL | VISUAL | SELECT | OPERATOR,
                0,
                false
            )
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"unmenu", false),
            (NORMAL | VISUAL | SELECT | OPERATOR, 0, true)
        );
        assert_eq!(
            parse_menu_cmd_modes_bytes(b"", true),
            (INSERT | COMMAND, 0, false)
        );
    }

    #[test]
    fn menu_skip_part_respects_escapes_and_delimiters() {
        assert_eq!(menu_skip_part_bytes(b"a\\.b.c"), 4);
        assert_eq!(menu_skip_part_bytes(b"File.Open"), 4);
        assert_eq!(menu_skip_part_bytes(b"File Open"), 4);
        assert_eq!(menu_skip_part_bytes(b"File\tOpen"), 4);
        assert_eq!(menu_skip_part_bytes(b"a\x16.b.c"), 4);
        assert_eq!(menu_skip_part_bytes(b"trailing\\"), 9);
        assert_eq!(menu_skip_part_bytes(b""), 0);
    }

    #[test]
    fn menu_translate_tab_and_shift_rewrites_case_insensitively() {
        let mut buf = *b"a<TAB>b next\0";
        let after = menu_translate_tab_and_shift_bytes(&mut buf);
        assert_eq!(&buf[..3], b"a\tb");
        assert_eq!(buf[3], 0);
        assert_eq!(&buf[after..after + 4], b"next");

        let mut multi = *b"x<tAb>y<Tab>z   rest\0";
        let after2 = menu_translate_tab_and_shift_bytes(&mut multi);
        assert_eq!(&multi[..5], b"x\ty\tz");
        assert_eq!(multi[5], 0);
        assert_eq!(&multi[after2..after2 + 4], b"rest");

        let mut escaped = *b"a\\<TAB>b next\0";
        let after3 = menu_translate_tab_and_shift_bytes(&mut escaped);
        assert_eq!(&escaped[..8], b"a\\<TAB>b");
        assert_eq!(escaped[8], 0);
        assert_eq!(&escaped[after3..after3 + 4], b"next");

        let mut plain = *b"OnlyName\0";
        let after4 = menu_translate_tab_and_shift_bytes(&mut plain);
        assert_eq!(after4, 8);
        assert_eq!(plain[8], 0);
    }
}
