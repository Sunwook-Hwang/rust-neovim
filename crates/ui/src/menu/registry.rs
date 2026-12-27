//! `:menu` and its relatives change the menu tree.
use super::ownership::{
    Level, Mapping, Menu, MenuPart, build_popup_mode_name, character_len, menu_path_parts,
    parse_menu_text_bytes, translated_name, with_root_menus,
};
use super::retired::{self, MenuTreeError};
use super::tree::{enable_menus, refused_while_locked, remove_menus};
use std::{borrow::Cow, rc::Rc};

/// What a `:menu` command gives to the entry it defines.
struct NewEntry<'a> {
    modes: i32,
    keys: &'a [u8],
    noremap: i32,
    silent: bool,
}

/// Pure Safe Rust builder for `:amenu` mode-specific prefix/suffix wrapping (`\x03...\x1c\x07` for
/// visual/select/op-pending/cmdline modes and `\x1c\x0f...` for insert mode).
/// Returns `None` when the mode shares the unwrapped mapping string.
fn build_amenu_mode_mapping(bit: usize, all: bool, mapping: &[u8]) -> Option<Vec<u8>> {
    if !all || mapping.is_empty() {
        return None;
    }
    let (first, second): (u8, u8) = match bit {
        1 | 2 | 3 | 5 => (3, 0),
        4 => (28, 15),
        _ => return None,
    };
    let mut out = Vec::with_capacity(mapping.len() + 4);
    out.push(first);
    if second != 0 {
        out.push(second);
    }
    out.extend_from_slice(mapping);
    if first == 3 {
        out.push(28);
        out.push(7);
    }
    Some(out)
}

fn skip_ascii_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    pos
}

/// Pure Safe Rust parser for `<script>`, `<silent>`, and `<special>` prefixes in `:menu`.
/// Returns the byte offset immediately following the consumed flags and trailing whitespace.
fn parse_menu_flags_prefix(bytes: &[u8], remap: &mut i32, silent: &mut bool) -> usize {
    let mut pos = 0;
    loop {
        let rest = &bytes[pos..];
        if rest.starts_with(b"<script>") {
            *remap = -2;
            pos = skip_ascii_ws(bytes, pos + 8);
        } else if rest.starts_with(b"<silent>") {
            *silent = true;
            pos = skip_ascii_ws(bytes, pos + 8);
        } else if rest.starts_with(b"<special>") {
            pos = skip_ascii_ws(bytes, pos + 9);
        } else {
            break;
        }
    }
    pos
}

/// Pure Safe Rust in-place unescaper for the `icon=<filename>` argument in `:menu`.
/// `buf` must be NUL-terminated and start right after `icon=`.
/// Returns the byte offset of the next argument after the NUL-terminated icon filename.
fn unescape_menu_icon_in_place(buf: &mut [u8], char_len: impl Fn(&[u8]) -> usize) -> usize {
    let mut read = 0usize;
    let mut write = 0usize;
    let mut literal = 0usize;
    while read < buf.len() && buf[read] != 0 && buf[read] != b' ' {
        if buf[read] == b'\\' {
            let count = read - literal;
            if write != literal {
                buf.copy_within(literal..read, write);
            }
            write += count;
            read += 1;
            literal = read;
            if read >= buf.len() || buf[read] == 0 {
                break;
            }
        }
        let step = char_len(&buf[read..]).max(1);
        read = (read + step).min(buf.len().saturating_sub(1));
    }
    let mut end_pos = read;
    if write != literal {
        let count = read - literal;
        let tail_len = buf[read..]
            .iter()
            .position(|&b| b == 0)
            .map_or(buf.len() - read, |n| n + 1);
        buf.copy_within(literal..read + tail_len, write);
        end_pos = write + count;
    }
    if end_pos < buf.len() && buf[end_pos] != 0 {
        buf[end_pos] = 0;
        end_pos = skip_ascii_ws(buf, end_pos + 1);
    }
    end_pos
}

/// Pure Safe Rust parser for dotted numeric priority lists (e.g. `10.20.30 `) in `:menu`.
/// Returns `(priorities, consumed_bytes)`.
fn parse_menu_priorities(bytes: &[u8], address_count: i32, line2: i32) -> ([i32; 11], usize) {
    let mut scan = 0usize;
    while scan < bytes.len() && (bytes[scan].is_ascii_digit() || bytes[scan] == b'.') {
        scan += 1;
    }
    let mut priorities = [500; 11];
    let mut consumed = 0usize;
    if scan < bytes.len() && matches!(bytes[scan], b' ' | b'\t') {
        let mut index = 0usize;
        let mut pos = 0usize;
        while index < 10 && pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t') {
            let (val, digits) = reovim_base::text::getdigits_i32_bytes(&bytes[pos..], false, 0);
            pos += digits;
            priorities[index] = if val == 0 { 500 } else { val };
            if pos < bytes.len() && bytes[pos] == b'.' {
                pos += 1;
            }
            index += 1;
        }
        consumed = skip_ascii_ws(bytes, pos);
    } else if address_count != 0 && line2 != 0 {
        priorities[0] = line2;
    }
    priorities[10] = -1;
    (priorities, consumed)
}

/// Pure Safe Rust parser for `enable ` / `disable ` subcommands in `:menu`.
/// Returns `(enable_flag, consumed_bytes)` where `enable_flag` is `1`, `0`, or `-1`.
fn parse_menu_enable_flag(bytes: &[u8]) -> (i32, usize) {
    if bytes.starts_with(b"enable ") || bytes.starts_with(b"enable\t") {
        (1, skip_ascii_ws(bytes, 6))
    } else if bytes.starts_with(b"disable ") || bytes.starts_with(b"disable\t") {
        (0, skip_ascii_ws(bytes, 7))
    } else {
        (-1, 0)
    }
}
/// Defines the entry that `parts` lead to and the submenus on the way to it. After an error, which is reported, no
/// submenu stays that was made for it.
fn add_menu(parts: &[Vec<u8>], entry: &NewEntry<'_>, priorities: &[i32; 11]) {
    let mut way: Vec<Rc<Menu>> = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let last = index + 1 == parts.len();
        let priority = priorities[index.min(9)];
        let step = match way.last() {
            None => with_root_menus(|roots| step_into(roots, true, part, last, entry, priority)),
            Some(menu) => step_into(&menu.children, false, part, last, entry, priority),
        };
        match step {
            Ok(menu) => way.push(menu),
            Err(error) => {
                error.report();
                remove_empty_way(way);
                return;
            }
        }
    }
    let Some(menu) = way.last() else {
        return;
    };
    let all = entry.modes & 17 == 17;
    let shared: Rc<[u8]> = Rc::from(entry.keys);
    for bit in 0..8 {
        if entry.modes & (1 << bit) != 0 {
            let wrapped = build_amenu_mode_mapping(bit, all, entry.keys);
            menu.set_mapping(
                bit,
                Some(Mapping {
                    keys: wrapped.map_or_else(|| Rc::clone(&shared), Rc::from),
                    noremap: entry.noremap,
                    silent: entry.silent,
                }),
            );
        }
    }
}
/// The menu that `part` names in `level`, with the modes of `entry` added, or a new one there.
fn step_into(
    level: &Level,
    top: bool,
    part: &[u8],
    last: bool,
    entry: &NewEntry<'_>,
    priority: i32,
) -> Result<Rc<Menu>, MenuTreeError<'static>> {
    let translation = translated_name(part);
    let name = translation.as_deref().unwrap_or(part);
    let displayed = parse_menu_text_bytes(name).0;
    if displayed.is_empty() {
        return Err(MenuTreeError::EmptyName);
    }
    let wanted = [name, &displayed].map(MenuPart::new);
    let wanted = &wanted[usize::from(displayed == name)..];
    // Menus that are not in the menu bar (PopUp and ToolBar) do not count for the place of a new one.
    let counts = |menu: &Menu| !top || super::menu_is_menubar_bytes(menu.name_bytes());
    match level.find_or_place(wanted, priority, counts) {
        Ok(menu) => {
            if last && menu.has_children() {
                return Err(MenuTreeError::IsSubmenu);
            }
            if !last && !menu.has_children() {
                return Err(MenuTreeError::NotSubmenu);
            }
            menu.modes.set(menu.modes.get() | entry.modes);
            menu.enabled.set(menu.enabled.get() | entry.modes);
            Ok(menu)
        }
        Err(_) if last && top => Err(MenuTreeError::ItemInMenuBar),
        Err(_) if !last && super::menu_is_separator_bytes(&displayed) => {
            Err(MenuTreeError::SeparatorInPath)
        }
        Err(place) => {
            let english = translation.is_some().then_some(part);
            let menu = Rc::new(Menu::new(name, english, entry.modes, priority));
            level.insert(place, Rc::clone(&menu));
            Ok(menu)
        }
    }
}
/// Takes the submenus at the end of `way` that have no entry out of the tree.
fn remove_empty_way(mut way: Vec<Rc<Menu>>) {
    while let Some(menu) = way.pop().filter(|menu| !menu.has_children()) {
        let removed = match way.last() {
            None => with_root_menus(|roots| roots.remove(&menu)),
            Some(parent) => parent.children.remove(&menu),
        };
        if !removed {
            break;
        }
    }
}
/// `path` and, for the PopUp menu, its form for each of the `modes`.
fn popup_paths(path: &[u8], modes: i32) -> impl Iterator<Item = Vec<Vec<u8>>> + '_ {
    let bits = if path.starts_with(b"PopUp") {
        0..7
    } else {
        0..0
    };
    bits.filter(move |bit| modes & (1 << bit) != 0)
        .map(move |bit: usize| {
            let mode = super::MENU_MODE_NAMES[bit].to_bytes();
            menu_path_parts(&build_popup_mode_name(path, mode))
        })
}
/// `text` up to its NUL.
fn until_nul(text: &[u8]) -> &[u8] {
    text.split(|&byte| byte == 0).next().unwrap_or_default()
}
/// `:menu`, `:unmenu` and their forms for modes.
pub fn ex_menu(command: &crate::value::abi_types::Exarg) {
    // The parsing cuts the text into parts, each ends in a NUL.
    let mut text = command.argument().to_bytes_with_nul().to_vec();
    let (modes, mut remap, unmenu) =
        super::parse_menu_cmd_modes_bytes(command.command_text().to_bytes(), command.forceit != 0);
    let mut silent = false;
    let mut at = parse_menu_flags_prefix(until_nul(&text), &mut remap, &mut silent);
    if text[at..].starts_with(b"icon=") {
        at += 5;
        let arabic = crate::value::mbyte::arabic_shaping();
        at += unescape_menu_icon_in_place(&mut text[at..], |tail| character_len(tail, arabic));
    }
    let (priorities, consumed) =
        parse_menu_priorities(until_nul(&text[at..]), command.addr_count, command.line2);
    at += consumed;
    let (enable, consumed) = parse_menu_enable_flag(until_nul(&text[at..]));
    at += consumed;
    if text[at] == 0 {
        super::display::show_menus(b"", modes);
        return;
    }
    if text[at] == b'.' {
        MenuTreeError::InvalidPath(&text[at..]).report();
        return;
    }
    let mapping_at = at + super::menu_translate_tab_and_shift_bytes(&mut text[at..]);
    let path = until_nul(&text[at..]);
    let keys = until_nul(&text[mapping_at..]);
    if keys.is_empty() && !unmenu && enable == -1 {
        super::display::show_menus(path, modes);
        return;
    }
    if !keys.is_empty() && (unmenu || enable != -1) {
        MenuTreeError::Trailing(keys).report();
        return;
    }
    // For these two "*" means all menus.
    let every = if path == b"*" { &[][..] } else { path };
    let report = |result: Result<(), MenuTreeError<'_>>| {
        if let Err(error) = result {
            error.report();
        }
    };
    if enable != -1 {
        for popup in popup_paths(every, modes) {
            report(with_root_menus(|roots| {
                enable_menus(roots, &popup, 127, enable != 0)
            }));
        }
        let parts = menu_path_parts(every);
        report(with_root_menus(|roots| {
            enable_menus(roots, &parts, modes, enable != 0)
        }));
    } else if refused_while_locked() {
        return;
    } else if unmenu {
        for popup in popup_paths(every, modes) {
            // A mode without this entry is no error.
            let _ = with_root_menus(|roots| remove_menus(roots, &popup, 127));
        }
        let parts = menu_path_parts(every);
        report(with_root_menus(|roots| remove_menus(roots, &parts, modes)));
    } else {
        let keys = if keys.eq_ignore_ascii_case(b"<nop>") {
            Cow::Borrowed(&b""[..])
        } else if modes & 128 != 0 {
            Cow::Borrowed(keys)
        } else {
            let options = reovim_base::option_values::CPOPTIONS.read();
            let keys = crate::keycodes::replace_termcodes(keys, 0, 2, None, options.to_bytes());
            Cow::Owned(keys)
        };
        let entry = NewEntry {
            modes,
            keys: &keys,
            noremap: remap,
            silent,
        };
        add_menu(&menu_path_parts(path), &entry, &priorities);
        // With all modes, to make ":amenu" work.
        for popup in popup_paths(path, modes) {
            add_menu(&popup, &entry, &priorities);
        }
    }
    retired::ui_call_update_menu();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amenu_mode_mapping_and_ex_menu_parsers_are_pure_safe_rust() {
        assert_eq!(build_amenu_mode_mapping(0, true, b"foo"), None);
        assert_eq!(build_amenu_mode_mapping(1, false, b"foo"), None);
        assert_eq!(build_amenu_mode_mapping(1, true, b""), None);
        assert_eq!(
            build_amenu_mode_mapping(1, true, b":w<CR>"),
            Some(b"\x03:w<CR>\x1c\x07".to_vec())
        );
        assert_eq!(
            build_amenu_mode_mapping(4, true, b":w<CR>"),
            Some(b"\x1c\x0f:w<CR>".to_vec())
        );

        let mut remap = 0;
        let mut silent = false;
        let rest = parse_menu_flags_prefix(
            b"<silent>  <script>\t<special> File.Save :w",
            &mut remap,
            &mut silent,
        );
        assert_eq!(remap, -2);
        assert!(silent);
        assert_eq!(
            &b"<silent>  <script>\t<special> File.Save :w"[rest..],
            b"File.Save :w"
        );

        let mut icon = *b"my\\ icon.png   File.Open\0";
        let next = unescape_menu_icon_in_place(&mut icon, |_| 1);
        assert_eq!(&icon[..11], b"my icon.png");
        assert_eq!(icon[11], 0);
        assert_eq!(&icon[next..next + 9], b"File.Open");

        let (prios, p_off) = parse_menu_priorities(b"10.0.30  File.Open", 0, 0);
        assert_eq!(prios[0..4], [10, 500, 30, 500]);
        assert_eq!(prios[10], -1);
        assert_eq!(&b"10.0.30  File.Open"[p_off..], b"File.Open");

        let (addr_prios, a_off) = parse_menu_priorities(b"File.Open", 1, 77);
        assert_eq!(addr_prios[0], 77);
        assert_eq!(a_off, 0);

        assert_eq!(parse_menu_enable_flag(b"enable  File"), (1, 8));
        assert_eq!(parse_menu_enable_flag(b"disable\tFile"), (0, 8));
        assert_eq!(parse_menu_enable_flag(b"DISABLE\tFile"), (-1, 0));
        assert_eq!(parse_menu_enable_flag(b"enabled File"), (-1, 0));
    }
}
