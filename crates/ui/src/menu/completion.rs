//! Menu completion preserves the two independent Native iteration cursors.
use super::ownership::{Menu, reovim_menu_name_skip};
use super::retired;
use crate::options::bytes;
use core::{cell::RefCell, ptr};

struct MenuExpandState {
    menu: *mut Menu,
    modes: i32,
    emenu: bool,
}

impl MenuExpandState {
    const fn new() -> Self {
        Self {
            menu: ptr::null_mut(),
            modes: 0,
            emenu: false,
        }
    }
}

struct MenuCompletionCursors {
    name: CompletionCursor,
    names: CompletionCursor,
}

impl MenuCompletionCursors {
    const fn new() -> Self {
        Self {
            name: CompletionCursor::new(),
            names: CompletionCursor::new(),
        }
    }
}

std::thread_local! {
    static MENU_EXPAND_STATE: RefCell<MenuExpandState> =
        const { RefCell::new(MenuExpandState::new()) };
    static MENU_COMPLETION_CURSORS: RefCell<MenuCompletionCursors> =
        const { RefCell::new(MenuCompletionCursors::new()) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MenuCmdContext {
    arg_start: usize,
    after_dot: usize,
    names_only: bool,
    is_emenu: bool,
    stopped_at_white: bool,
    at_end: bool,
}

/// Pure Safe Rust parser for `:menu`/`:emenu`/`:popup`/`:tearoff` completion context.
fn parse_menu_cmd_context(command: &[u8], arg: &[u8]) -> MenuCmdContext {
    let mut i = 0usize;
    while i < arg.len() && (arg[i].is_ascii_digit() || arg[i] == b'.') {
        i += 1;
    }
    if !arg.get(i).copied().is_some_and(white) {
        if arg.starts_with(b"enable") && arg.get(6).copied().is_none_or(white) {
            i = 6;
        } else if arg.starts_with(b"disable") && arg.get(7).copied().is_none_or(white) {
            i = 7;
        } else {
            i = 0;
        }
    }
    while i < arg.len() && white(arg[i]) {
        i += 1;
    }
    let arg_start = i;
    let mut after_dot = i;
    while i < arg.len() && !white(arg[i]) {
        if matches!(arg[i], b'\\' | 22) && i + 1 < arg.len() {
            i += 1;
        } else if arg[i] == b'.' {
            after_dot = i + 1;
        }
        i += 1;
    }
    let c0 = command.first().copied().unwrap_or(0);
    let c1 = command.get(1).copied().unwrap_or(0);
    let names_only = !((c0 == b't' && c1 == b'e') || c0 == b'p');
    let is_emenu = c0 == b'e';
    let stopped_at_white = arg.get(i).copied().is_some_and(white);
    let at_end = i >= arg.len();
    MenuCmdContext {
        arg_start,
        after_dot,
        names_only,
        is_emenu,
        stopped_at_white,
        at_end,
    }
}
#[repr(C)]
pub struct CompletionCursor {
    pub menu: *mut Menu,
    pub advance: bool,
    pub buffer: [u8; 257],
}

impl CompletionCursor {
    const fn new() -> Self {
        Self {
            menu: ptr::null_mut(),
            advance: false,
            buffer: [0; 257],
        }
    }
}
fn white(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Pure Safe Rust formatter for submenu completion labels: copies up to `out.len() - 2` bytes
/// and appends the `\x01\0` submenu marker.
fn format_submenu_label(out: &mut [u8], text: &[u8]) -> usize {
    let max_copy = out.len().saturating_sub(2);
    let end = text.len().min(max_copy);
    out[..end].copy_from_slice(&text[..end]);
    if out.len() >= end + 2 {
        out[end] = 1;
        out[end + 1] = 0;
    }
    end
}
/// # Safety
/// Arguments, context/pattern fields and completion state follow Native contracts.
pub(crate) unsafe fn reovim_set_context_in_menu_cmd(
    context: *mut i32,
    pattern: *mut *mut u8,
    command: *const u8,
    argument: *mut u8,
    force: bool,
) -> *mut u8 {
    // SAFETY: Caller passes valid out-pointers and NUL-terminated `command`/`argument` strings.
    unsafe {
        *context = -2;
        let cmd_bytes = bytes(command);
        let arg_bytes = bytes(argument);
        let parsed = parse_menu_cmd_context(cmd_bytes, arg_bytes);
        MENU_EXPAND_STATE.with_borrow_mut(|st| st.emenu = parsed.is_emenu);
        if parsed.names_only && parsed.stopped_at_white {
            return ptr::null_mut();
        }
        if parsed.at_end {
            let mut unmenu = false;
            let mut modes =
                super::reovim_get_menu_cmd_modes(command, force, ptr::null_mut(), &mut unmenu);
            if !unmenu {
                modes = 127;
            }
            MENU_EXPAND_STATE.with_borrow_mut(|st| st.modes = modes);
            let mut menu = *crate::startup::globals_retired::root_menu
                .get()
                .cast_const()
                .cast::<*mut Menu>();
            let mut path_buf = if parsed.after_dot > parsed.arg_start {
                let mut v = Vec::with_capacity(parsed.after_dot - parsed.arg_start);
                v.extend_from_slice(&arg_bytes[parsed.arg_start..parsed.after_dot - 1]);
                v.push(0);
                Some(v)
            } else {
                None
            };
            let mut name = path_buf.as_mut().map_or(ptr::null_mut(), Vec::as_mut_ptr);
            while !name.is_null() && *name != 0 {
                let next_name = reovim_menu_name_skip(name);
                while !menu.is_null() {
                    if super::reovim_menu_name_equal(
                        name,
                        (*menu).name,
                        (*menu).displayed,
                        (*menu).english,
                        (*menu).english_displayed,
                    ) {
                        if (*next_name != 0 && (*menu).children.is_null())
                            || (*menu).modes & modes == 0
                        {
                            return ptr::null_mut();
                        }
                        break;
                    }
                    menu = (*menu).next;
                }
                if menu.is_null() {
                    return ptr::null_mut();
                }
                name = next_name;
                menu = (*menu).children;
            }
            *context = if parsed.names_only {
                retired::EXPAND_MENUNAMES
            } else {
                retired::EXPAND_MENUS
            };
            *pattern = argument.add(parsed.after_dot);
            MENU_EXPAND_STATE.with_borrow_mut(|st| st.menu = menu);
        } else {
            *context = 0;
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Cursor is the corresponding independent Native static; returned pointers are
/// borrowed. The extra byte holds the terminator after a truncated name and
/// its magic separator; the original 256-byte copy limit remains unchanged.
pub(crate) unsafe fn reovim_get_menu_completion(index: i32, names_only: bool) -> *mut u8 {
    MENU_COMPLETION_CURSORS.with_borrow_mut(|cursors| {
        let cursor = if names_only {
            &mut cursors.name
        } else {
            &mut cursors.names
        };
        let (expand_menu, expand_modes, expand_emenu) =
            MENU_EXPAND_STATE.with_borrow(|st| (st.menu, st.modes, st.emenu));
        if index == 0 {
            cursor.menu = expand_menu;
            cursor.advance = false;
        }
        let mut menu = cursor.menu;
        // SAFETY: Caller invokes on the editor thread where the menu tree is live.
        unsafe {
            while !menu.is_null() {
                let displayed = (*menu).displayed;
                let skip = if names_only {
                    super::reovim_menu_is_hidden(displayed)
                        || super::reovim_menu_is_separator(displayed)
                        || (*menu).children.is_null()
                } else {
                    super::reovim_menu_is_hidden(displayed)
                        || (expand_emenu && super::reovim_menu_is_separator(displayed))
                        || bytes(displayed).ends_with(b".")
                };
                if !skip {
                    break;
                }
                menu = (*menu).next;
            }
            cursor.menu = menu;
            if menu.is_null() {
                return ptr::null_mut();
            }
            let mut text = c"".as_ptr().cast_mut().cast::<u8>();
            if (*menu).modes & expand_modes != 0 {
                text = if cursor.advance {
                    (*menu).english_displayed
                } else {
                    if (*menu).english_displayed.is_null() {
                        cursor.advance = true;
                    }
                    (*menu).displayed
                };
                if !names_only && !(*menu).children.is_null() {
                    let src = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                    format_submenu_label(&mut cursor.buffer, src);
                    text = cursor.buffer.as_mut_ptr();
                }
            }
            if cursor.advance {
                cursor.menu = (*menu).next;
            }
            cursor.advance = !cursor.advance;
            text
        }
    })
}

#[cfg(test)]
mod completion_safe_tests {
    use super::format_submenu_label;

    #[test]
    fn format_submenu_label_appends_marker_and_truncates_safely() {
        let mut buf = [0xAAu8; 257];
        let n = format_submenu_label(&mut buf, b"File");
        assert_eq!(n, 4);
        assert_eq!(&buf[..6], b"File\x01\0");

        let long = [b'x'; 300];
        let n2 = format_submenu_label(&mut buf, &long);
        assert_eq!(n2, 255);
        assert_eq!(&buf[..255], &long[..255]);
        assert_eq!(buf[255], 1);
        assert_eq!(buf[256], 0);
    }

    #[test]
    fn parse_menu_cmd_context_handles_priorities_keywords_escapes_and_commands() {
        let ctx = super::parse_menu_cmd_context(b"menu", b"10.20 File.Open");
        assert_eq!(ctx.arg_start, 6);
        assert_eq!(ctx.after_dot, 11);
        assert!(ctx.names_only);
        assert!(!ctx.is_emenu);
        assert!(!ctx.stopped_at_white);
        assert!(ctx.at_end);

        let en = super::parse_menu_cmd_context(b"emenu", b"enable File\\.Name.Sub");
        assert_eq!(en.arg_start, 7);
        assert_eq!(en.after_dot, 18);
        assert!(en.names_only);
        assert!(en.is_emenu);
        assert!(en.at_end);

        let dis = super::parse_menu_cmd_context(b"popup", b"disable Top.Item extra");
        assert_eq!(dis.arg_start, 8);
        assert_eq!(dis.after_dot, 12);
        assert!(!dis.names_only);
        assert!(dis.stopped_at_white);
        assert!(!dis.at_end);

        let te = super::parse_menu_cmd_context(b"tearoff", b"File");
        assert!(!te.names_only);
        assert_eq!(te.arg_start, 0);
        assert_eq!(te.after_dot, 0);
        assert!(te.at_end);
    }
}
