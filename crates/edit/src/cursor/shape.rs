//! The look of the cursor in each mode: 'guicursor' parsed into one table, and who reads it.
use crate::allocation::Arena;
use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::script::{
    api_build::{arena_array_of, arena_dict_of, pair},
    api_object::dictionary,
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
/// `SHAPE_IDX_COUNT`.
const MODE_COUNT: usize = 18;

/// The look of the cursor and the mouse pointer in one mode.
#[derive(Clone, Copy)]
pub struct Entry {
    pub full_name: &'static CStr,
    pub shape: i32,
    pub mouse_shape: i32,
    pub percentage: i32,
    pub blinkwait: i32,
    pub blinkon: i32,
    pub blinkoff: i32,
    pub id: i32,
    pub language_id: i32,
    pub name: &'static CStr,
    pub used_for: u8,
}

// SHAPE_MOUSE, SHAPE_CURSOR
const M: u8 = 1;
const C: u8 = 2;

/// A mode without a 'guicursor' part.
const fn row(
    full_name: &'static CStr,
    [blinkwait, blinkon, blinkoff]: [i32; 3],
    name: &'static CStr,
    used_for: u8,
) -> Cell<Entry> {
    Cell::new(Entry {
        full_name,
        shape: 0,
        mouse_shape: 0,
        percentage: 0,
        blinkwait,
        blinkon,
        blinkoff,
        id: 0,
        language_id: 0,
        name,
        used_for,
    })
}

thread_local! {
    /// nvim's `shape_table`. A row is read and replaced as a value.
    static TABLE: [Cell<Entry>; MODE_COUNT] = const {
        [
            row(c"normal", [700, 400, 250], c"n", C + M),
            row(c"visual", [700, 400, 250], c"v", C + M),
            row(c"insert", [700, 400, 250], c"i", C + M),
            row(c"replace", [700, 400, 250], c"r", C + M),
            row(c"cmdline_normal", [700, 400, 250], c"c", C + M),
            row(c"cmdline_insert", [700, 400, 250], c"ci", C + M),
            row(c"cmdline_replace", [700, 400, 250], c"cr", C + M),
            row(c"operator", [700, 400, 250], c"o", C + M),
            row(c"visual_select", [700, 400, 250], c"ve", C + M),
            row(c"cmdline_hover", [0; 3], c"e", M),
            row(c"statusline_hover", [0; 3], c"s", M),
            row(c"statusline_drag", [0; 3], c"sd", M),
            row(c"vsep_hover", [0; 3], c"vs", M),
            row(c"vsep_drag", [0; 3], c"vd", M),
            row(c"more", [0; 3], c"m", M),
            row(c"more_lastline", [0; 3], c"ml", M),
            row(c"showmatch", [100; 3], c"sm", C),
            row(c"terminal", [0; 3], c"t", C),
        ]
    };
}

/// The row of a mode, `None` when there is no such mode.
pub fn mode_shape(mode: usize) -> Option<Entry> {
    TABLE.with(|rows| rows.get(mode).map(Cell::get))
}

/// Replaces the row of a mode by what `change` makes of it, and returns what `change` returns.
pub fn change_mode_shape<R>(mode: usize, change: impl FnOnce(&mut Entry) -> R) -> Option<R> {
    let mut entry = mode_shape(mode)?;
    let result = change(&mut entry);
    TABLE.with(|rows| rows[mode].set(entry));
    Some(result)
}

fn table() -> [Entry; MODE_COUNT] {
    TABLE.with(|rows| rows.each_ref().map(Cell::get))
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
            let (n, digits) = reovim_base::text::getdigits_i32_bytes(ap, false, 0);
            ap = &ap[digits..];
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
            let mut token = &ap[..end];
            // The group before a slash is made, and refused, in the first round already.
            let mut first = None;
            if let Some(slash) = token.iter().position(|&b| b == b'/') {
                first = Some(lookup_hl(&token[..slash]));
                token = &token[slash + 1..];
            }
            if round == 2 {
                entry.language_id = lookup_hl(token);
                entry.id = first.unwrap_or(entry.language_id);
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
                    let found = table
                        .iter()
                        .position(|row| {
                            starts_with_ignore_ascii_case(row.name.to_bytes(), mode_tok)
                        })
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

/// Puts 'guicursor' into the table. `what`: the uses (mouse, cursor) that a mode of it may have.
///
/// # Errors
/// The message for a value that is refused; the table stays as it was.
pub fn parse_shape_opt(what: i32) -> Result<(), &'static CStr> {
    let mut shapes = table();
    parse_guicursor_into(
        reovim_base::option_values::GUICURSOR.read().to_bytes(),
        what,
        &mut shapes,
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_check_group,
    )
    .map_err(ParseError::as_cstr)?;
    TABLE.with(|rows| {
        for (row, shape) in rows.iter().zip(shapes) {
            row.set(shape);
        }
    });
    crate::upcalls_l6_ui::reovim_upcall_l6u_mode_info_set();
    Ok(())
}
fn number(n: i32) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData {
            integer: i64::from(n),
        },
    }
}
fn string(p: &CStr) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: p.as_ptr().cast_mut().cast(),
                size: p.to_bytes().len(),
            },
        },
    }
}
/// The 'guicursor' table as an API value: one dict per mode.
pub fn mode_style_array(mut arena: Option<&mut Arena>) -> ApiArray {
    let styles = table().map(|row| {
        let mut pairs = vec![
            pair(c"name", string(row.full_name)),
            pair(c"short_name", string(row.name)),
        ];
        if row.used_for & 1 != 0 {
            pairs.push(pair(c"mouse_shape", number(row.mouse_shape)));
        }
        if row.used_for & 2 != 0 {
            let shape = match row.shape {
                0 => c"block",
                2 => c"vertical",
                1 => c"horizontal",
                _ => c"unknown",
            };
            let attr = |id| match id {
                0 => 0,
                id => crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(id),
            };
            pairs.extend([
                pair(c"cursor_shape", string(shape)),
                pair(c"cell_percentage", number(row.percentage)),
                pair(c"blinkwait", number(row.blinkwait)),
                pair(c"blinkon", number(row.blinkon)),
                pair(c"blinkoff", number(row.blinkoff)),
                pair(c"hl_id", number(row.id)),
                pair(c"id_lm", number(row.language_id)),
                pair(c"attr_id", number(attr(row.id))),
                pair(c"attr_id_lm", number(attr(row.language_id))),
            ]);
        }
        pairs
    });
    let styles =
        styles.map(|pairs| dictionary(arena_dict_of(arena.as_deref_mut(), pairs.len(), &pairs)));
    arena_array_of(arena, &styles)
}
pub fn reovim_cursor_is_block_during_visual(exclusive: bool) -> bool {
    mode_shape(if exclusive { 8 } else { 1 }).is_some_and(|row| row.shape == 0 && row.blinkon == 0)
}
pub fn reovim_cursor_mode_str2int(mode: &CStr) -> i32 {
    match table().iter().position(|row| row.full_name == mode) {
        Some(idx) => idx as i32,
        None => {
            super::shape_retired::unknown_mode(mode);
            -1
        }
    }
}
pub fn reovim_cursor_mode_uses_syn_id(id: i32) -> bool {
    if reovim_base::option_values::GUICURSOR.first_byte() == 0 {
        return false;
    }
    // Nearly always no row has it: without a stop at the first one the rows are compared together.
    TABLE.with(|rows| {
        rows.iter().map(Cell::get).fold(false, |used, row| {
            used | (row.id == id) | (row.language_id == id)
        })
    })
}
fn resolve_mode_idx(
    state: i32,
    cmdline_at_end: impl FnOnce() -> bool,
    cmdline_overstrike: impl FnOnce() -> bool,
    finish_op: impl FnOnce() -> bool,
    visual_active: impl FnOnce() -> bool,
    selection_exclusive: impl FnOnce() -> bool,
) -> i32 {
    if state == 0x6010 {
        16
    } else if state == 0x80 {
        17
    } else if state & (0x200 | 0x100) != 0 {
        3
    } else if state & 0x10 != 0 {
        2
    } else if state & 8 != 0 {
        if cmdline_at_end() {
            4
        } else if cmdline_overstrike() {
            6
        } else {
            5
        }
    } else if finish_op() {
        7
    } else if visual_active() {
        if selection_exclusive() { 8 } else { 1 }
    } else {
        0
    }
}
/// `cursor_get_mode_idx()`: the table row for the current mode.
pub fn reovim_cursor_get_mode_idx() -> i32 {
    resolve_mode_idx(
        reovim_base::live_state::mode_state(),
        || crate::completion::boundary::reovim_cmdline_at_end(),
        || crate::completion::boundary::reovim_cmdline_overstrike(),
        reovim_base::editor_globals::finish_op,
        reovim_base::editor_globals::visual_active,
        || reovim_base::option_values::SELECTION.first_byte() == b'e',
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_table() -> [Entry; 18] {
        table().map(|row| Entry {
            shape: 99,
            percentage: 99,
            blinkwait: 99,
            blinkon: 99,
            blinkoff: 99,
            id: 99,
            language_id: 99,
            used_for: 1,
            ..row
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
        assert_eq!(parse_guicursor_into(b"", 1, &mut table, fake_hl), Ok(()));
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
        assert_eq!(parse_guicursor_into(spec, 1, &mut table, fake_hl), Ok(()));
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
            parse_guicursor_into(b"v:block,ve:ver35-TermCursor", 1, &mut table, fake_hl),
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
            parse_guicursor_into(b"A:HOR15-BlinkOn100", 1, &mut table, fake_hl),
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
            parse_guicursor_into(b"n-v", 1, &mut table, fake_hl),
            Err(ParseError::MissingColon)
        );
        assert_eq!(
            parse_guicursor_into(b"n,v:block", 1, &mut table, fake_hl),
            Err(ParseError::MissingColon)
        );
        assert_eq!(
            parse_guicursor_into(b":block", 1, &mut table, fake_hl),
            Err(ParseError::IllegalMode)
        );
        assert_eq!(
            parse_guicursor_into(b"zz:block", 1, &mut table, fake_hl),
            Err(ParseError::IllegalMode)
        );
        assert_eq!(
            parse_guicursor_into(b"n:ver", 1, &mut table, fake_hl),
            Err(ParseError::DigitExpected)
        );
        assert_eq!(
            parse_guicursor_into(b"n:ver0", 1, &mut table, fake_hl),
            Err(ParseError::IllegalPercentage)
        );
        // Round-1 validation failure must leave table untouched.
        assert_eq!(table[0].shape, 99);
    }

    #[test]
    fn resolve_mode_idx_maps_editor_states() {
        assert_eq!(
            resolve_mode_idx(0x6010, || false, || false, || false, || false, || false),
            16
        );
        assert_eq!(
            resolve_mode_idx(0x80, || false, || false, || false, || false, || false),
            17
        );
        assert_eq!(
            resolve_mode_idx(0x100, || false, || false, || false, || false, || false),
            3
        );
        assert_eq!(
            resolve_mode_idx(0x10, || false, || false, || false, || false, || false),
            2
        );
        assert_eq!(
            resolve_mode_idx(8, || true, || false, || false, || false, || false),
            4
        );
        assert_eq!(
            resolve_mode_idx(8, || false, || true, || false, || false, || false),
            6
        );
        assert_eq!(
            resolve_mode_idx(8, || false, || false, || false, || false, || false),
            5
        );
        assert_eq!(
            resolve_mode_idx(0, || false, || false, || true, || false, || false),
            7
        );
        assert_eq!(
            resolve_mode_idx(0, || false, || false, || false, || true, || true),
            8
        );
        assert_eq!(
            resolve_mode_idx(0, || false, || false, || false, || true, || false),
            1
        );
        assert_eq!(
            resolve_mode_idx(0, || false, || false, || false, || false, || false),
            0
        );
    }
}
