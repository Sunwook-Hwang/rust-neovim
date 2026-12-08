//! Menu registration owns Native tree links and alias-aware mapping slots.
use super::retired;
use super::{ownership::*, tree::*};
use crate::allocation::{reovim_xcalloc, reovim_xmemdupz, reovim_xstrdup};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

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
        if rest.len() >= 8 && rest[..8].eq_ignore_ascii_case(b"<script>") {
            *remap = -2;
            pos = skip_ascii_ws(bytes, pos + 8);
        } else if rest.len() >= 8 && rest[..8].eq_ignore_ascii_case(b"<silent>") {
            *silent = true;
            pos = skip_ascii_ws(bytes, pos + 8);
        } else if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<special>") {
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
    if bytes.len() > 6
        && bytes[..6].eq_ignore_ascii_case(b"enable")
        && matches!(bytes[6], b' ' | b'\t')
    {
        (1, skip_ascii_ws(bytes, 6))
    } else if bytes.len() > 7
        && bytes[..7].eq_ignore_ascii_case(b"disable")
        && matches!(bytes[7], b' ' | b'\t')
    {
        (0, skip_ascii_ws(bytes, 7))
    } else {
        (-1, 0)
    }
}
pub(super) unsafe fn equal(name: *const u8, menu: *const Menu) -> bool {
    // SAFETY: Caller supplies a valid NUL-terminated `name` and live `Menu` pointer.
    unsafe {
        super::reovim_menu_name_equal(
            name,
            (*menu).name,
            (*menu).displayed,
            (*menu).english,
            (*menu).english_displayed,
        )
    }
}
pub(crate) unsafe fn skipwhite(mut text: *mut u8) -> *mut u8 {
    unsafe {
        while matches!(*text, b' ' | b'\t') {
            text = text.add(1);
        }
        text
    }
}
/// # Safety
/// Path, initialized menuarg modes/remap0/silent0, terminated priority table and
/// Native graph/allocation services follow add_menu_path's original contract.
pub(crate) unsafe fn reovim_add_menu_path(
    path: *const u8,
    argument: *const Menu,
    priorities: *const i32,
    mapping: *const u8,
) -> i32 {
    unsafe {
        let mut modes = (*argument).modes;
        let mut menu = ptr::null_mut::<Menu>();
        let mut parent = ptr::null_mut::<Menu>();
        let mut displayed = ptr::null_mut::<u8>();
        let mut priority = 0;
        let mut old_modes = 0;
        let path_copy = reovim_xstrdup(path);
        let root = crate::startup::globals_retired::root_menu
            .get()
            .cast::<*mut Menu>();
        let mut link = root;
        let mut name = path_copy;
        let mut failed = false;
        while *name != 0 {
            let next_name = reovim_menu_name_skip(name);
            let translation =
                reovim_menutrans_lookup(name, crate::options::bytes(name).len() as i32);
            let english = if !translation.is_null() {
                let original = name;
                name = translation;
                original
            } else {
                ptr::null_mut()
            };
            displayed = reovim_menu_text(name, ptr::null_mut(), ptr::null_mut());
            if *displayed == 0 {
                retired::reovim_menu_native_registry_error(0, ptr::null());
                failed = true;
                break;
            }
            let mut lower = link;
            menu = *link;
            while !menu.is_null() {
                if equal(name, menu) || equal(displayed, menu) {
                    if *next_name == 0 && !(*menu).children.is_null() {
                        if !*(&raw const crate::startup::globals_retired::sys_menu).cast::<bool>() {
                            retired::reovim_menu_native_registry_error(1, ptr::null());
                        }
                        failed = true;
                        break;
                    }
                    if *next_name != 0 && (*menu).children.is_null() {
                        if !*(&raw const crate::startup::globals_retired::sys_menu).cast::<bool>() {
                            retired::reovim_menu_native_registry_error(2, ptr::null());
                        }
                        failed = true;
                        break;
                    }
                    break;
                }
                link = ptr::addr_of_mut!((*menu).next);
                if (!parent.is_null() || super::reovim_menu_is_menubar((*menu).name))
                    && (*menu).priority <= *priorities.add(priority)
                {
                    lower = link;
                }
                menu = (*menu).next;
            }
            if failed {
                break;
            }
            if menu.is_null() {
                if *next_name == 0 && parent.is_null() {
                    retired::reovim_menu_native_registry_error(3, ptr::null());
                    failed = true;
                    break;
                }
                if super::reovim_menu_is_separator(displayed) && *next_name != 0 {
                    retired::reovim_menu_native_registry_error(4, ptr::null());
                    failed = true;
                    break;
                }
                menu = reovim_xcalloc(1, size_of::<Menu>()).cast();
                (*menu).modes = modes;
                (*menu).enabled = 127;
                (*menu).name = reovim_xstrdup(name);
                (*menu).displayed = reovim_menu_text(
                    name,
                    ptr::addr_of_mut!((*menu).mnemonic),
                    ptr::addr_of_mut!((*menu).accelerator),
                );
                if !english.is_null() {
                    (*menu).english = reovim_xstrdup(english);
                    (*menu).english_displayed =
                        reovim_menu_text(english, ptr::null_mut(), ptr::null_mut());
                }
                (*menu).priority = *priorities.add(priority);
                (*menu).parent = parent;
                (*menu).next = *lower;
                *lower = menu;
                old_modes = 0;
            } else {
                old_modes = (*menu).modes;
                (*menu).modes |= modes;
                (*menu).enabled |= modes;
            }
            link = ptr::addr_of_mut!((*menu).children);
            parent = menu;
            name = next_name;
            reovim_base::allocation::ops::free(displayed.cast());
            displayed = ptr::null_mut();
            if *priorities.add(priority + 1) != -1 {
                priority += 1;
            }
        }
        reovim_base::allocation::ops::free(path_copy.cast());
        if failed {
            reovim_base::allocation::ops::free(displayed.cast());
            while !parent.is_null() && (*parent).children.is_null() {
                link = if (*parent).parent.is_null() {
                    root
                } else {
                    ptr::addr_of_mut!((*(*parent).parent).children)
                };
                while !(*link).is_null() && *link != parent {
                    link = ptr::addr_of_mut!((**link).next);
                }
                if (*link).is_null() {
                    break;
                }
                parent = (*parent).parent;
                reovim_free_menu(link);
            }
            return 0;
        }
        let all = modes & 17 == 17;
        if *(&raw const crate::startup::globals_retired::sys_menu).cast::<bool>() {
            modes &= !old_modes;
        }
        if !menu.is_null() && modes != 0 {
            // The command owns a stable RHS while slot strings are replaced.
            // Reuse its length for shared duplication and every amenu prefix.
            let length = if mapping.is_null() {
                0
            } else {
                crate::options::bytes(mapping).len()
            };
            let shared = if mapping.is_null() {
                ptr::null_mut()
            } else {
                reovim_xmemdupz(mapping.cast(), length).cast::<u8>()
            };
            let mapping_bytes = if mapping.is_null() {
                &[][..]
            } else {
                core::slice::from_raw_parts(mapping, length)
            };
            for bit in 0..8 {
                if modes & (1 << bit) != 0 {
                    reovim_free_menu_string(menu, bit as i32);
                    if let Some(wrapped) = build_amenu_mode_mapping(bit, all, mapping_bytes) {
                        (*menu).strings[bit] =
                            reovim_xmemdupz(wrapped.as_ptr().cast(), wrapped.len()).cast();
                    } else {
                        (*menu).strings[bit] = shared;
                    }
                    (*menu).noremap[bit] = ptr::addr_of!((*argument).noremap).cast::<i32>().read();
                    (*menu).silent[bit] = ptr::addr_of!((*argument).silent).cast::<bool>().read();
                }
            }
        }
        1
    }
}
/// # Safety
/// Ex scalars/path and live Native services follow ex_menu's original contract.
pub(crate) unsafe fn reovim_ex_menu(
    command: *const u8,
    mut arg: *mut u8,
    force: bool,
    address_count: i32,
    line2: i32,
) {
    unsafe {
        let mut remap = 0;
        let mut unmenu = false;
        let modes = super::reovim_get_menu_cmd_modes(command, force, &mut remap, &mut unmenu);
        let mut silent = false;
        let flags_consumed =
            parse_menu_flags_prefix(crate::options::bytes(arg), &mut remap, &mut silent);
        arg = arg.add(flags_consumed);
        if super::prefix(arg, b"icon=") {
            arg = arg.add(5);
            let icon_buf_len = crate::options::bytes(arg).len() + 1;
            let icon_buf = core::slice::from_raw_parts_mut(arg, icon_buf_len);
            let next_off = unescape_menu_icon_in_place(icon_buf, |tail| {
                retired::utfc_ptr2len(tail.as_ptr()) as usize
            });
            arg = arg.add(next_off);
        }
        let (priorities, prio_consumed) =
            parse_menu_priorities(crate::options::bytes(arg), address_count, line2);
        arg = arg.add(prio_consumed);
        let (enable, enable_consumed) = parse_menu_enable_flag(crate::options::bytes(arg));
        arg = arg.add(enable_consumed);
        if *arg == 0 {
            super::display::reovim_show_menus(arg, modes);
            return;
        }
        let mut path = arg;
        if *path == b'.' {
            retired::reovim_menu_native_registry_error(5, path);
            return;
        }
        let mut mapping = super::reovim_menu_translate_tab_and_shift(arg);
        if *mapping == 0 && !unmenu && enable == -1 {
            super::display::reovim_show_menus(path, modes);
            return;
        }
        if *mapping != 0 && (unmenu || enable != -1) {
            retired::reovim_menu_native_registry_error(6, mapping);
            return;
        }
        let root = crate::startup::globals_retired::root_menu
            .get()
            .cast::<*mut Menu>();
        if enable != -1 {
            if crate::options::bytes(path) == b"*" {
                path = c"".as_ptr().cast_mut().cast();
            }
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit);
                        reovim_menu_enable_recurse(*root, popup, 127, enable);
                        reovim_base::allocation::ops::free(popup.cast());
                    }
                }
            }
            reovim_menu_enable_recurse(*root, path, modes, enable);
        } else if unmenu {
            if reovim_is_menus_locked() != 0 {
                return;
            }
            if crate::options::bytes(path) == b"*" {
                path = c"".as_ptr().cast_mut().cast();
            }
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit);
                        reovim_remove_menu(root, popup, 127, true);
                        reovim_base::allocation::ops::free(popup.cast());
                    }
                }
            }
            reovim_remove_menu(root, path, modes, false);
        } else {
            if reovim_is_menus_locked() != 0 {
                return;
            }
            let mut buffer = ptr::null_mut();
            if crate::text::case_compare::strcasecmp(mapping, c"<nop>".as_ptr().cast()) == 0 {
                mapping = c"".as_ptr().cast_mut().cast();
            } else if modes & 128 == 0 {
                mapping = crate::keycodes::reovim_replace_termcodes(
                    mapping,
                    crate::options::bytes(mapping).len(),
                    &mut buffer,
                    0,
                    2,
                    ptr::null_mut(),
                    *crate::startup::globals_retired::p_cpo
                        .get()
                        .cast_const()
                        .cast::<*const u8>(),
                );
            }
            let mut argument = MaybeUninit::<Menu>::uninit();
            let menu = argument.as_mut_ptr();
            ptr::addr_of_mut!((*menu).modes).write(modes);
            ptr::addr_of_mut!((*menu).noremap)
                .cast::<i32>()
                .write(remap);
            ptr::addr_of_mut!((*menu).silent)
                .cast::<bool>()
                .write(silent);
            reovim_add_menu_path(path, menu, priorities.as_ptr(), mapping);
            if super::reovim_menu_is_popup(path) {
                for bit in 0..7 {
                    if modes & (1 << bit) != 0 {
                        let popup = reovim_popup_mode_name(path, bit);
                        ptr::addr_of_mut!((*menu).modes).write(modes);
                        reovim_add_menu_path(popup, menu, priorities.as_ptr(), mapping);
                        reovim_base::allocation::ops::free(popup.cast());
                    }
                }
            }
            reovim_base::allocation::ops::free(buffer.cast());
        }
        retired::ui_call_update_menu();
    }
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
            b"<silent>  <SCRIPT>\t<special> File.Save :w",
            &mut remap,
            &mut silent,
        );
        assert_eq!(remap, -2);
        assert!(silent);
        assert_eq!(
            &b"<silent>  <SCRIPT>\t<special> File.Save :w"[rest..],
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
        assert_eq!(parse_menu_enable_flag(b"DISABLE\tFile"), (0, 8));
        assert_eq!(parse_menu_enable_flag(b"enabled File"), (-1, 0));
    }
}
