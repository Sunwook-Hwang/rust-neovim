//! Cursor style parsing and mode publication share the Native shape table.
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct Entry {
    pub full_name: *mut u8,
    pub shape: i32,
    pub mouse_shape: i32,
    pub percentage: i32,
    pub blinkwait: i32,
    pub blinkon: i32,
    pub blinkoff: i32,
    pub id: i32,
    pub language_id: i32,
    pub name: *mut u8,
    pub used_for: u8,
}
#[inline]
fn table_ptr() -> *mut Entry {
    super::shape_retired::shape_table.get().cast()
}
#[inline]
fn option_ptr() -> *const *mut u8 {
    crate::startup::globals_retired::p_guicursor
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn state_ptr() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn finish_operator_ptr() -> *const bool {
    crate::startup::globals_retired::finish_op
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn visual_ptr() -> *const bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn selection_ptr() -> *const *mut u8 {
    crate::startup::globals_retired::p_sel
        .get()
        .cast_const()
        .cast()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParseError {
    MissingColon,
    IllegalMode,
    DigitExpected,
    IllegalPercentage,
}

impl ParseError {
    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::MissingColon => c"E545: Missing colon",
            Self::IllegalMode => c"E546: Illegal mode",
            Self::DigitExpected => c"E548: Digit expected",
            Self::IllegalPercentage => c"E549: Illegal percentage",
        }
    }
}

fn clear_table(table: &mut [Entry; 18]) {
    for entry in table.iter_mut() {
        entry.shape = 0;
        entry.blinkwait = 0;
        entry.blinkon = 0;
        entry.blinkoff = 0;
        entry.id = 0;
        entry.language_id = 0;
    }
}

fn starts_with_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

fn parse_digits_i32(input: &[u8]) -> (i32, &[u8]) {
    let mut n: i32 = 0;
    let mut i = 0usize;
    while i < input.len() && input[i].is_ascii_digit() {
        n = n.wrapping_mul(10).wrapping_add(i32::from(input[i] - b'0'));
        i += 1;
    }
    (n, &input[i..])
}

fn apply_attrs(
    attrs: &[u8],
    round: u8,
    entry: &mut Entry,
    lookup_hl: &mut impl FnMut(&[u8]) -> i32,
) -> Result<(), ParseError> {
    let mut ap = attrs;
    while !ap.is_empty() {
        let initial = ap[0];
        let length = if starts_with_ignore_ascii_case(ap, b"ver")
            || starts_with_ignore_ascii_case(ap, b"hor")
        {
            3
        } else if starts_with_ignore_ascii_case(ap, b"blinkwait") {
            9
        } else if starts_with_ignore_ascii_case(ap, b"blinkon") {
            7
        } else if starts_with_ignore_ascii_case(ap, b"blinkoff") {
            8
        } else {
            0
        };
        if length != 0 {
            ap = &ap[length..];
            if !ap.first().is_some_and(u8::is_ascii_digit) {
                return Err(ParseError::DigitExpected);
            }
            let (n, rest) = parse_digits_i32(ap);
            ap = rest;
            if length == 3 {
                if n == 0 {
                    return Err(ParseError::IllegalPercentage);
                }
                if round == 2 {
                    entry.shape = if initial.eq_ignore_ascii_case(&b'v') {
                        2
                    } else {
                        1
                    };
                    entry.percentage = n;
                }
            } else if round == 2 {
                match length {
                    9 => entry.blinkwait = n,
                    7 => entry.blinkon = n,
                    _ => entry.blinkoff = n,
                }
            }
        } else if starts_with_ignore_ascii_case(ap, b"block") {
            if round == 2 {
                entry.shape = 0;
            }
            ap = &ap[5..];
        } else {
            let end = ap.iter().position(|&b| b == b'-').unwrap_or(ap.len());
            let token = &ap[..end];
            if round == 2 {
                if let Some(slash) = token.iter().position(|&b| b == b'/') {
                    entry.id = lookup_hl(&token[..slash]);
                    entry.language_id = lookup_hl(&token[slash + 1..]);
                } else {
                    let id = lookup_hl(token);
                    entry.id = id;
                    entry.language_id = id;
                }
            }
            ap = &ap[end..];
        }
        if ap.first() == Some(&b'-') {
            ap = &ap[1..];
        }
    }
    Ok(())
}

fn parse_guicursor_into(
    input: &[u8],
    what: i32,
    names: &[&[u8]; 18],
    table: &mut [Entry; 18],
    mut lookup_hl: impl FnMut(&[u8]) -> i32,
) -> Result<(), ParseError> {
    if input.is_empty() {
        clear_table(table);
        return Ok(());
    }
    let mut found_visual_exclusive = false;
    for round in 1..=2u8 {
        if round == 2 {
            clear_table(table);
        }
        let mut rest = input;
        while !rest.is_empty() {
            let colon = rest
                .iter()
                .position(|&b| b == b':')
                .ok_or(ParseError::MissingColon)?;
            let comma = rest.iter().position(|&b| b == b',');
            if comma.is_some_and(|c| c < colon) {
                return Err(ParseError::MissingColon);
            }
            if colon == 0 {
                return Err(ParseError::IllegalMode);
            }
            let mode_part = &rest[..colon];
            let after_colon = &rest[colon + 1..];
            let attrs_end = after_colon
                .iter()
                .position(|&b| b == b',')
                .unwrap_or(after_colon.len());
            let attrs_part = &after_colon[..attrs_end];

            let mut m_pos = 0usize;
            while m_pos < mode_part.len() {
                let len = if m_pos + 1 >= mode_part.len() || mode_part[m_pos + 1] == b'-' {
                    1
                } else {
                    2
                };
                if len == 1 && mode_part[m_pos].eq_ignore_ascii_case(&b'a') {
                    for idx in (0..18).rev() {
                        apply_attrs(attrs_part, round, &mut table[idx], &mut lookup_hl)?;
                    }
                } else {
                    let mode_tok = &mode_part[m_pos..m_pos + len];
                    let found = names
                        .iter()
                        .position(|name| starts_with_ignore_ascii_case(name, mode_tok))
                        .ok_or(ParseError::IllegalMode)?;
                    if i32::from(table[found].used_for) & what == 0 {
                        return Err(ParseError::IllegalMode);
                    }
                    if mode_tok == b"ve" {
                        found_visual_exclusive = true;
                    }
                    apply_attrs(attrs_part, round, &mut table[found], &mut lookup_hl)?;
                }
                m_pos = m_pos.saturating_add(len + 1);
            }

            rest = &after_colon[attrs_end..];
            if rest.first() == Some(&b',') {
                rest = &rest[1..];
            }
        }
    }
    if !found_visual_exclusive {
        let source_shape = table[1].shape;
        let source_percentage = table[1].percentage;
        let source_blinkwait = table[1].blinkwait;
        let source_blinkon = table[1].blinkon;
        let source_blinkoff = table[1].blinkoff;
        let source_id = table[1].id;
        let source_language_id = table[1].language_id;
        let dest = &mut table[8];
        dest.shape = source_shape;
        dest.percentage = source_percentage;
        dest.blinkwait = source_blinkwait;
        dest.blinkon = source_blinkon;
        dest.blinkoff = source_blinkoff;
        dest.id = source_id;
        dest.language_id = source_language_id;
    }
    Ok(())
}

pub fn reovim_parse_shape_opt(what: i32) -> *const u8 {
    // SAFETY: `p_guicursor` and `shape_table` are initialized NUL-terminated/fixed-size globals.
    unsafe {
        let opt = *option_ptr();
        let input = if opt.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(opt.cast()).to_bytes()
        };
        let table = &mut *table_ptr().cast::<[Entry; 18]>();
        let names: [&[u8]; 18] = core::array::from_fn(|i| {
            let p = table[i].name;
            if p.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(p.cast()).to_bytes()
            }
        });
        let res = parse_guicursor_into(input, what, &names, table, |group| {
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                group.as_ptr(),
                group.len(),
            )
        });
        match res {
            Ok(()) => {
                crate::upcalls_l6_ui::reovim_upcall_l6u_mode_info_set();
                ptr::null()
            }
            Err(err) => err.as_cstr().as_ptr().cast(),
        }
    }
}
fn number(n: i32) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData {
            integer: i64::from(n),
        },
    }
}
unsafe fn string(p: *mut u8) -> ApiObject {
    // SAFETY: Caller supplies a valid NUL-terminated UTF-8 string pointer `p`.
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: p,
                    size: CStr::from_ptr(p.cast()).to_bytes().len(),
                },
            },
        }
    }
}
unsafe fn put(dict: &mut ApiDict, key: &CStr, value: ApiObject) {
    // SAFETY: Caller pre-allocated `dict.items` with capacity strictly greater than `dict.size`.
    unsafe {
        dict.items.add(dict.size).write(ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        dict.size += 1;
    }
}
/// # Safety
/// `arena` must be a valid Neovim `Arena *` for the duration of the call.
pub unsafe fn reovim_mode_style_array(arena: *mut c_void) -> ApiArray {
    // SAFETY: Caller supplies a valid `arena` pointer; `shape_table` is a live 18-entry static.
    unsafe {
        let mut all = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
            arena.cast(),
            18,
        );
        for i in 0..18 {
            let p = table_ptr().add(i);
            let mut d = crate::options::host::arena_dict(
                arena,
                3 + if (*p).used_for & 2 != 0 { 9 } else { 0 },
            );
            put(&mut d, c"name", string((*p).full_name));
            put(&mut d, c"short_name", string((*p).name));
            if (*p).used_for & 1 != 0 {
                put(&mut d, c"mouse_shape", number((*p).mouse_shape));
            }
            if (*p).used_for & 2 != 0 {
                let name = match (*p).shape {
                    0 => c"block",
                    2 => c"vertical",
                    1 => c"horizontal",
                    _ => c"unknown",
                };
                put(
                    &mut d,
                    c"cursor_shape",
                    string(name.as_ptr().cast_mut().cast()),
                );
                for (key, n) in [
                    (c"cell_percentage", (*p).percentage),
                    (c"blinkwait", (*p).blinkwait),
                    (c"blinkon", (*p).blinkon),
                    (c"blinkoff", (*p).blinkoff),
                    (c"hl_id", (*p).id),
                    (c"id_lm", (*p).language_id),
                ] {
                    put(&mut d, key, number(n));
                }
                for (key, id) in [(c"attr_id", (*p).id), (c"attr_id_lm", (*p).language_id)] {
                    let attr = if id == 0 {
                        0
                    } else {
                        crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(id)
                    };
                    put(&mut d, key, number(attr));
                }
            }
            all.items.add(all.size).write(ApiObject {
                kind: 6,
                data: ApiData { dict: d },
            });
            all.size += 1;
        }
        all
    }
}
pub fn reovim_cursor_is_block_during_visual(exclusive: bool) -> bool {
    // SAFETY: `shape_table` is a live 18-entry static; indices 1 and 8 are in bounds.
    unsafe {
        let p = table_ptr().add(if exclusive { 8 } else { 1 });
        (*p).shape == 0 && (*p).blinkon == 0
    }
}
pub fn reovim_cursor_mode_str2int(mode: &CStr) -> i32 {
    // SAFETY: `shape_table` is a live 18-entry static whose `full_name` entries are NUL-terminated.
    unsafe {
        for i in 0..18 {
            if CStr::from_ptr((*table_ptr().add(i)).full_name.cast()) == mode {
                return i as i32;
            }
        }
    }
    super::shape_retired::unknown_mode(mode);
    -1
}
pub fn reovim_cursor_mode_uses_syn_id(id: i32) -> bool {
    // SAFETY: `p_guicursor` and `shape_table` are live globals.
    unsafe {
        if **option_ptr() == 0 {
            return false;
        }
        for i in 0..18 {
            let p = table_ptr().add(i);
            if (*p).id == id || (*p).language_id == id {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Single-threaded editor runtime globals (`State`, `finish_op`, `VIsual_active`, `p_sel`) must be initialized.
pub unsafe fn reovim_cursor_get_mode_idx() -> i32 {
    // SAFETY: Single-threaded editor runtime; `State`, `finish_op`, `VIsual_active`, `p_sel` are live.
    unsafe {
        let state = *state_ptr();
        if state == 0x6010 {
            16
        } else if state == 0x80 {
            17
        } else if state & (0x200 | 0x100) != 0 {
            3
        } else if state & 0x10 != 0 {
            2
        } else if state & 8 != 0 {
            if crate::completion::boundary::reovim_cmdline_at_end() {
                4
            } else if crate::completion::boundary::reovim_cmdline_overstrike() {
                6
            } else {
                5
            }
        } else if *finish_operator_ptr() {
            7
        } else if *visual_ptr() {
            if **selection_ptr() == b'e' { 8 } else { 1 }
        } else {
            0
        }
    }
}

pub use reovim_parse_shape_opt as parse_shape_opt;

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_NAMES: [&[u8]; 18] = [
        b"n", b"v", b"i", b"r", b"c", b"ci", b"cr", b"o", b"ve", b"sm", b"e", b"s", b"m", b"me",
        b"mr", b"d", b"t", b"l",
    ];

    fn make_table() -> [Entry; 18] {
        core::array::from_fn(|_| Entry {
            full_name: ptr::null_mut(),
            shape: 99,
            mouse_shape: 0,
            percentage: 99,
            blinkwait: 99,
            blinkon: 99,
            blinkoff: 99,
            id: 99,
            language_id: 99,
            name: ptr::null_mut(),
            used_for: 1,
        })
    }

    fn fake_hl(group: &[u8]) -> i32 {
        match group {
            b"Cursor" => 10,
            b"lCursor" => 20,
            b"TermCursor" => 30,
            _ => 1,
        }
    }

    #[test]
    fn empty_input_clears_table() {
        let mut table = make_table();
        assert_eq!(
            parse_guicursor_into(b"", 1, &TEST_NAMES, &mut table, fake_hl),
            Ok(())
        );
        assert!(
            table
                .iter()
                .all(|e| e.shape == 0 && e.blinkon == 0 && e.id == 0)
        );
    }

    #[test]
    fn parses_default_guicursor_and_copies_v_to_ve() {
        let mut table = make_table();
        let spec =
            b"n-v-c:block-Cursor/lCursor,i-ci:ver25-blinkwait700-blinkoff400-blinkon250,r-cr:hor20";
        assert_eq!(
            parse_guicursor_into(spec, 1, &TEST_NAMES, &mut table, fake_hl),
            Ok(())
        );
        // n (0), v (1), c (4)
        for idx in [0, 1, 4] {
            assert_eq!(table[idx].shape, 0);
            assert_eq!(table[idx].id, 10);
            assert_eq!(table[idx].language_id, 20);
        }
        // ve (8) inherits from v (1) when not explicitly listed
        assert_eq!(table[8].shape, 0);
        assert_eq!(table[8].id, 10);
        assert_eq!(table[8].language_id, 20);
        // i (2), ci (5)
        for idx in [2, 5] {
            assert_eq!(table[idx].shape, 2);
            assert_eq!(table[idx].percentage, 25);
            assert_eq!(table[idx].blinkwait, 700);
            assert_eq!(table[idx].blinkoff, 400);
            assert_eq!(table[idx].blinkon, 250);
        }
        // r (3), cr (6)
        for idx in [3, 6] {
            assert_eq!(table[idx].shape, 1);
            assert_eq!(table[idx].percentage, 20);
        }
    }

    #[test]
    fn explicit_ve_is_not_overwritten_by_v() {
        let mut table = make_table();
        assert_eq!(
            parse_guicursor_into(
                b"v:block,ve:ver35-TermCursor",
                1,
                &TEST_NAMES,
                &mut table,
                fake_hl
            ),
            Ok(())
        );
        assert_eq!(table[1].shape, 0);
        assert_eq!(table[8].shape, 2);
        assert_eq!(table[8].percentage, 35);
        assert_eq!(table[8].id, 30);
        assert_eq!(table[8].language_id, 30);
    }

    #[test]
    fn all_mode_sets_every_entry_case_insensitively() {
        let mut table = make_table();
        assert_eq!(
            parse_guicursor_into(b"A:HOR15-BlinkOn100", 1, &TEST_NAMES, &mut table, fake_hl),
            Ok(())
        );
        for entry in &table {
            assert_eq!(entry.shape, 1);
            assert_eq!(entry.percentage, 15);
            assert_eq!(entry.blinkon, 100);
        }
    }

    #[test]
    fn rejects_invalid_specs_without_mutating_table() {
        let mut table = make_table();
        assert_eq!(
            parse_guicursor_into(b"n-v", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::MissingColon)
        );
        assert_eq!(
            parse_guicursor_into(b"n,v:block", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::MissingColon)
        );
        assert_eq!(
            parse_guicursor_into(b":block", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::IllegalMode)
        );
        assert_eq!(
            parse_guicursor_into(b"zz:block", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::IllegalMode)
        );
        assert_eq!(
            parse_guicursor_into(b"n:ver", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::DigitExpected)
        );
        assert_eq!(
            parse_guicursor_into(b"n:ver0", 1, &TEST_NAMES, &mut table, fake_hl),
            Err(ParseError::IllegalPercentage)
        );
        // Round-1 validation failure must leave table untouched.
        assert_eq!(table[0].shape, 99);
    }
}
