//! Menu completion preserves the two independent Native iteration cursors.
use super::ownership::{Level, Menu, menu_path_parts, with_root_menus};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
};
use reovim_base::expand::{self, Expand, TakeName};
use std::rc::Rc;

/// What the last menu command on the command line completes to.
struct MenuExpandState {
    /// The menus of the level that is completed.
    menus: Vec<Rc<Menu>>,
    modes: i32,
    emenu: bool,
}

std::thread_local! {
    static MENU_EXPAND_STATE: RefCell<MenuExpandState> = const {
        RefCell::new(MenuExpandState {
            menus: Vec::new(),
            modes: 0,
            emenu: false,
        })
    };
    /// For the names of submenus and for those of all entries.
    static MENU_COMPLETION_CURSORS: [Cell<CompletionCursor>; 2] = Default::default();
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
#[derive(Clone, Copy, Default)]
struct CompletionCursor {
    /// The place of the next menu in the completed level.
    place: usize,
    /// The menu gave its displayed text; the English one comes next, if it has one.
    advance: bool,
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
/// The entries of the submenu the dotted `path` before the completed name leads to, or `None` when a
/// part is missing, is not a submenu or does not exist in `modes`.
fn completion_level(path: &[u8], modes: i32) -> Option<Vec<Rc<Menu>>> {
    let parts = menu_path_parts(path);
    let mut level: Option<Rc<Menu>> = None;
    for (index, part) in parts.iter().enumerate() {
        let found = match &level {
            None => with_root_menus(|roots| roots.find(part)),
            Some(menu) => menu.children.find(part),
        }?;
        if (index + 1 < parts.len() && !found.has_children()) || found.modes.get() & modes == 0 {
            return None;
        }
        level = Some(found);
    }
    Some(level.map_or_else(
        || with_root_menus(Level::menus),
        |menu| menu.children.menus(),
    ))
}
/// Sets what the argument of the menu command `command` completes to.
pub(crate) fn set_context_in_menu_cmd(xp: &Expand, command: &CStr, argument: &CStr, force: bool) {
    xp.context.set(expand::UNSUCCESSFUL);
    let text = argument.to_bytes();
    let parsed = parse_menu_cmd_context(command.to_bytes(), text);
    MENU_EXPAND_STATE.with_borrow_mut(|st| st.emenu = parsed.is_emenu);
    if parsed.names_only && parsed.stopped_at_white {
        return;
    }
    if !parsed.at_end {
        xp.context.set(expand::NOTHING);
        return;
    }
    let (modes, _, unmenu) = super::parse_menu_cmd_modes_bytes(command.to_bytes(), force);
    let modes = if unmenu { modes } else { 127 };
    MENU_EXPAND_STATE.with_borrow_mut(|st| st.modes = modes);
    let path = if parsed.after_dot > parsed.arg_start {
        &text[parsed.arg_start..parsed.after_dot - 1]
    } else {
        &[][..]
    };
    let Some(menus) = completion_level(path, modes) else {
        return;
    };
    let context = if parsed.names_only {
        expand::MENUNAMES
    } else {
        expand::MENUS
    };
    xp.complete(context, argument, parsed.after_dot);
    MENU_EXPAND_STATE.with_borrow_mut(|st| st.menus = menus);
}
/// Gives the name of entry `index` for the completion to `take`; false behind the last one. The extra
/// byte of the buffer holds the terminator after a truncated name and its magic separator; the original
/// 256-byte copy limit remains unchanged.
pub(crate) fn reovim_get_menu_completion(
    index: i32,
    names_only: bool,
    take: &mut TakeName<'_>,
) -> bool {
    let kind = usize::from(names_only);
    let mut cursor = if index == 0 {
        CompletionCursor::default()
    } else {
        MENU_COMPLETION_CURSORS.with(|cursors| cursors[kind].get())
    };
    let found = MENU_EXPAND_STATE.with_borrow(|state| {
        let menu = next_shown(state, &mut cursor, names_only)?;
        let in_mode = menu.modes.get() & state.modes != 0;
        Some((menu, in_mode))
    });
    let mut text = c"";
    if let Some((menu, true)) = &found {
        if cursor.advance {
            text = menu.english_displayed().unwrap_or_default();
        } else {
            text = menu.displayed();
            cursor.advance = menu.english_displayed().is_none();
        }
    }
    if found.is_some() {
        cursor.place += usize::from(cursor.advance);
        cursor.advance = !cursor.advance;
    }
    MENU_COMPLETION_CURSORS.with(|cursors| cursors[kind].set(cursor));
    let Some((menu, in_mode)) = &found else {
        return false;
    };
    if !names_only && *in_mode && menu.has_children() {
        let mut label = [0; 257];
        format_submenu_label(&mut label, text.to_bytes());
        take(CStr::from_bytes_until_nul(&label).unwrap_or_default());
    } else {
        take(text);
    }
    true
}
/// The next entry from `cursor` on that the completion shows; the cursor goes to it, or to the end.
fn next_shown(
    state: &MenuExpandState,
    cursor: &mut CompletionCursor,
    names_only: bool,
) -> Option<Rc<Menu>> {
    let left = state.menus.get(cursor.place..).unwrap_or_default();
    let shown = left.iter().position(|menu| {
        let displayed = menu.displayed().to_bytes();
        if names_only {
            !super::menu_is_hidden_bytes(displayed)
                && !super::menu_is_separator_bytes(displayed)
                && menu.has_children()
        } else {
            !super::menu_is_hidden_bytes(displayed)
                && !(state.emenu && super::menu_is_separator_bytes(displayed))
                && !displayed.ends_with(b".")
        }
    });
    cursor.place = shown.map_or(state.menus.len(), |skipped| cursor.place + skipped);
    left.get(shown?).cloned()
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
    fn set_context_in_menu_cmd_completes_the_part_after_the_last_dot() {
        use reovim_base::expand::{Expand, MENUNAMES, NOTHING, UNSUCCESSFUL};
        let xp = Expand::empty();
        let argument = c"10.20 Fi";
        super::set_context_in_menu_cmd(&xp, c"menu", argument, false);
        assert_eq!(xp.context.get(), MENUNAMES);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &argument.to_bytes()[6..]);

        super::set_context_in_menu_cmd(&xp, c"menu", c"File.Open rhs", false);
        assert_eq!(xp.context.get(), UNSUCCESSFUL);
        super::set_context_in_menu_cmd(&xp, c"popup", c"File rhs", false);
        assert_eq!(xp.context.get(), NOTHING);
        // No menu is defined, so there is no level to complete in.
        super::set_context_in_menu_cmd(&xp, c"emenu", c"Missing.It", false);
        assert_eq!(xp.context.get(), UNSUCCESSFUL);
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
