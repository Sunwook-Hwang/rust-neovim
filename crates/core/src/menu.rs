//! Menu names and command modes retain Native byte-string contracts.
use crate::options::bytes;
use core::ptr;

const NORMAL: i32 = 1;
const VISUAL: i32 = 2;
const SELECT: i32 = 4;
const OPERATOR: i32 = 8;
const INSERT: i32 = 16;
const COMMAND: i32 = 32;
const TERMINAL: i32 = 64;
const TIP: i32 = 128;

unsafe fn prefix(name: *const u8, expected: &[u8]) -> bool {
    unsafe {
        for (i, &byte) in expected.iter().enumerate() {
            if *name.add(i) != byte {
                return false;
            }
        }
    }
    true
}
macro_rules! predicate {
    ($symbol:ident, $prefix:literal) => {
        /// # Safety
        /// Name must be a Native NUL-terminated menu name.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol(name: *const u8) -> bool {
            unsafe { prefix(name, $prefix) }
        }
    };
}
predicate!(reovim_menu_is_winbar, b"WinBar");
predicate!(reovim_menu_is_popup, b"PopUp");
predicate!(reovim_menu_is_toolbar, b"ToolBar");
/// # Safety
/// Name must be a Native NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_is_menubar(name: *const u8) -> bool {
    unsafe {
        !reovim_menu_is_popup(name)
            && !reovim_menu_is_toolbar(name)
            && !reovim_menu_is_winbar(name)
            && *name != b']'
    }
}
/// # Safety
/// Name must be a Native NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_is_separator(name: *const u8) -> bool {
    unsafe { *name == b'-' && *name.add(bytes(name).len() - 1) == b'-' }
}
/// # Safety
/// Name must be a Native NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_is_hidden(name: *const u8) -> bool {
    unsafe { *name == b']' || (reovim_menu_is_popup(name) && *name.add(5) != 0) }
}
/// # Safety
/// Both names must be NUL-terminated menu names.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_namecmp(name: *const u8, other: *const u8) -> bool {
    unsafe {
        let mut i = 0;
        while *name.add(i) != 0 && *name.add(i) != b'\t' {
            if *name.add(i) != *other.add(i) {
                break;
            }
            i += 1;
        }
        matches!(*name.add(i), 0 | b'\t') && matches!(*other.add(i), 0 | b'\t')
    }
}
/// # Safety
/// Native menu name fields obey the original nullable translation contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_name_equal(
    name: *const u8,
    translated: *const u8,
    displayed: *const u8,
    english: *const u8,
    english_displayed: *const u8,
) -> bool {
    unsafe {
        if !english.is_null()
            && (reovim_menu_namecmp(name, english) || reovim_menu_namecmp(name, english_displayed))
        {
            return true;
        }
        reovim_menu_namecmp(name, translated) || reovim_menu_namecmp(name, displayed)
    }
}
/// # Safety
/// Cmd is the Native command spelling; optional output pointers are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_menu_cmd_modes(
    cmd: *const u8,
    force: bool,
    noremap: *mut i32,
    unmenu: *mut bool,
) -> i32 {
    unsafe {
        let mut tail = cmd.add(1);
        let modes = match *cmd {
            b'v' => VISUAL | SELECT,
            b'x' => VISUAL,
            b's' => SELECT,
            b'o' => OPERATOR,
            b'i' => INSERT,
            b't' if *tail == b'l' => {
                tail = tail.add(1);
                TERMINAL
            }
            b't' => TIP,
            b'c' => COMMAND,
            b'a' => INSERT | COMMAND | NORMAL | VISUAL | SELECT | OPERATOR,
            b'n' if *tail != b'o' => NORMAL,
            _ => {
                tail = cmd;
                if force {
                    INSERT | COMMAND
                } else {
                    NORMAL | VISUAL | SELECT | OPERATOR
                }
            }
        };
        if !noremap.is_null() {
            *noremap = if *tail == b'n' { -1 } else { 0 };
        }
        if !unmenu.is_null() {
            *unmenu = *tail == b'u';
        }
        modes
    }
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
#[unsafe(no_mangle)]
pub extern "C" fn reovim_get_menu_mode_str(modes: i32) -> *const u8 {
    MODE_TEXTS[MODE_INDEX[modes as u8 as usize] as usize]
        .as_ptr()
        .cast()
}
/// # Safety
/// Path must be a Native mutable NUL-terminated menu argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_skip_part(mut path: *mut u8) -> *mut u8 {
    unsafe {
        while !matches!(*path, 0 | b'.' | b' ' | b'\t') {
            if matches!(*path, b'\\' | 22) && *path.add(1) != 0 {
                path = path.add(1);
            }
            path = path.add(1);
        }
    }
    path
}
/// # Safety
/// Argument must be a Native mutable NUL-terminated menu argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_menu_translate_tab_and_shift(start: *mut u8) -> *mut u8 {
    unsafe {
        let mut arg = start;
        let mut literal = start;
        let mut write = start;
        while !matches!(*arg, 0 | b' ' | b'\t') {
            if matches!(*arg, b'\\' | 22) && *arg.add(1) != 0 {
                arg = arg.add(1);
            } else if *arg == b'<'
                && matches!(*arg.add(1), b't' | b'T')
                && matches!(*arg.add(2), b'a' | b'A')
                && matches!(*arg.add(3), b'b' | b'B')
                && *arg.add(4) == b'>'
            {
                let count = arg.offset_from(literal) as usize;
                if literal != write {
                    ptr::copy(literal, write, count);
                }
                write = write.add(count);
                *write = b'\t';
                write = write.add(1);
                arg = arg.add(5);
                literal = arg;
                continue;
            }
            arg = arg.add(1);
        }
        if literal != write {
            let count = arg.offset_from(literal) as usize;
            ptr::copy(literal, write, count + bytes(arg).len() + 1);
            arg = write.add(count);
        }
        if *arg != 0 {
            *arg = 0;
            arg = arg.add(1);
        }
        while matches!(*arg, b' ' | b'\t') {
            arg = arg.add(1);
        }
        arg
    }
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
