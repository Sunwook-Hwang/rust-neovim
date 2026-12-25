//! Per-character syntax/spelling application and linebreak/listchar transforms.
use super::{
    LINE_DECO_MASK, NO_PLAIN_SPELL, SPELL_COUNT, SYNTAX_ERROR, SYNTAX_OPTIONS, SYNTAX_SLOW,
    WHITESPACE_ATTRIBUTE, attribute, combine, field, spell_attributes,
};
use crate::drawline::{BUFFER_VARIABLE_TABSTOPS, LineVars, grid_host};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{LiveWindow, win};

#[repr(C)]
pub struct State {
    pub text: *mut u8,
    pub position: *mut u8,
    pub previous: *const u8,
    pub code: i32,
    pub length: i32,
    pub cell: u32,
    pub first_byte: i32,
    pub has_syntax: bool,
    pub syntax_flags: i32,
    pub syntax_sequence: i32,
    pub decoration: i32,
    pub conceal: i32,
    pub base: i32,
    pub primary: i32,
    pub folded: i32,
    pub word_end: i32,
    pub spell_attribute: i32,
    pub checked_column: i32,
    pub search: i32,
    pub area: i32,
    pub last_column: bool,
    pub saved_attribute: i32,
    pub saved_decoration: i32,
}

fn break_at(byte: i32) -> bool {
    // SAFETY: `breakat_flags()` is a 256-byte table indexed by `byte as u8`.
    unsafe { *crate::options::host::breakat_flags().add(byte as u8 as usize) != 0 }
}

/// A blank character and where it stands in the line.
pub(super) struct Blank {
    /// A no-break space; otherwise a space.
    pub is_nbsp: bool,
    /// Whether a space is next to it.
    pub in_run: bool,
    pub is_leading: bool,
    pub is_trailing: bool,
    /// Whether the line has an indent that 'listchars' shows.
    pub has_indent: bool,
}

/// The cell 'listchars' shows for `blank`, which is `cell` without it. `None` when the blank is not
/// highlighted either. `run_position` is the position in the "multispace" characters.
#[inline(always)]
pub(super) fn list_blank(
    window: LiveWindow<'_>,
    blank: &Blank,
    cell: u32,
    run_position: &mut usize,
) -> Option<u32> {
    let is_outer = !blank.is_nbsp && (blank.is_leading || blank.is_trailing);
    if blank.in_run && (blank.is_leading || !blank.is_trailing) {
        let run = window.read(if blank.is_leading {
            win::LIST_LEADMULTISPACE
        } else {
            win::LIST_MULTISPACE
        });
        if let Some(run) = run {
            return Some(run.next_glyph(run_position));
        }
    }
    if !is_outer {
        let shown = window.read(if blank.is_nbsp {
            win::LIST_NBSP
        } else {
            win::LIST_SPACE
        });
        return (shown != 0).then_some(shown);
    }
    let own = [
        (blank.is_trailing, win::LIST_TRAIL),
        (blank.is_leading, win::LIST_LEAD),
        // Like in nvim, only when the line has an indent that is drawn.
        (blank.has_indent, win::LIST_SPACE),
    ];
    let shown = own
        .into_iter()
        .filter(|&(applies, _)| applies)
        .map(|(_, field)| window.read(field))
        .find(|&shown| shown != 0);
    Some(shown.unwrap_or(cell))
}

/// Cells of `character`, after which 'linebreak' may wrap, at screen column `column` of the drawn
/// line. The context is built at the first such character of the line. Out of line: most drawn
/// characters do not come here.
#[inline(never)]
fn break_cells<'w>(
    context: &mut Option<(crate::decoration::CharacterSizeContext<'w>, bool)>,
    win: reovim_state::typed_refs::LiveWindow<'w>,
    text: *mut u8,
    character: crate::render::StrCharInfo,
    column: i32,
) -> i32 {
    let (context, fast) = context.get_or_insert_with(|| {
        let mut context = crate::input::empty_character_size_context(win);
        let fast = crate::cursor::plines::init(&mut context, 0, text);
        (context, fast)
    });
    // The text moves when a spelling callback reads another line.
    context.line = text;
    crate::cursor::plines::size_decoded(context, *fast, character, column).width
}
/// # Safety
/// State follows the Native per-character contract. Syntax may invalidate line pointers;
/// the exact original byte offsets are reacquired before subsequent uses. The next-line
/// spelling buffer is only read when spelling preparation initialized its active region.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_check(
    w: *mut c_void,
    line: &mut LineVars,
    spell: *mut crate::screen::SpellVars,
    has_decor: bool,
    extmark: i32,
    next_line: *mut u8,
    next_column: i32,
    next_index: i32,
    width: i32,
    terminal_attrs: *const i32,
    size_context: &mut Option<(crate::decoration::CharacterSizeContext<'_>, bool)>,
    state: &mut State,
) {
    unsafe {
        let block = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::SYNTAX);
        let mut can_spell = *field::<u32>(block, SYNTAX_OPTIONS) & NO_PLAIN_SPELL == 0;
        let column = state.position.offset_from(state.text) as i32;
        let previous_column = state.previous.offset_from(state.text);
        if state.has_syntax && column > 0 {
            let saved_error = reovim_base::editor_globals::did_emsg();
            reovim_base::editor_globals::set_did_emsg(0);
            state.decoration = crate::syntax::reovim_get_syntax_attr(
                column - 1,
                if (*spell).has_spell {
                    &mut can_spell
                } else {
                    ptr::null_mut()
                },
                false,
            );
            if reovim_base::editor_globals::did_emsg() != 0 {
                *field::<bool>(
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::SYNTAX),
                    SYNTAX_ERROR,
                ) = true;
                state.has_syntax = false;
            } else {
                reovim_base::editor_globals::set_did_emsg(saved_error);
            }
            if *field::<bool>(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SYNTAX),
                SYNTAX_SLOW,
            ) {
                state.has_syntax = false;
            }
            state.text = crate::storage::memline::reovim_ml_get_impl(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER),
                line.line,
                false,
            );
            state.position = state.text.offset(column as isize);
            state.previous = state.text.offset(previous_column);
            state.syntax_flags = if state.cell == 0 {
                0
            } else {
                crate::syntax::reovim_get_syntax_info(&mut state.syntax_sequence)
            };
        }
        if has_decor && column > 0 {
            state.decoration = combine(state.decoration, extmark);
            let (conceal, spell) =
                crate::decoration::with_decor_state(|decor| (decor.conceal, decor.spell));
            state.conceal = conceal;
            can_spell = match spell {
                1 => true,
                0 => false,
                _ => can_spell,
            };
        }
        state.base = combine(state.folded, state.decoration);
        line.character_attribute = combine(state.base, state.primary);
        let mut v = state.position.offset_from(state.text) as i32;
        if (*spell).has_spell && v >= state.word_end && v > state.checked_column {
            state.spell_attribute = 0;
            let mut white = state.previous;
            if state.cell != 0 {
                while *white == b' ' || *white == b'\t' {
                    white = white.add(1);
                }
            }
            if state.cell != 0 && *white != 0 && can_spell {
                let mut kind = SPELL_COUNT;
                v -= state.length - 1;
                let previous_column = state.previous.offset_from(state.text);
                let word = if previous_column - next_column as isize >= 0 {
                    next_line.offset(previous_column - next_column as isize)
                } else {
                    state.previous.cast_mut()
                };
                (*spell).capital_column -= previous_column as i32;
                let length = crate::spell::incoming::reovim_spell_lookup_check_direct(
                    w,
                    word,
                    &mut kind,
                    &mut (*spell).capital_column,
                    (*spell).unchanged,
                );
                debug_assert!(length <= i32::MAX as usize);
                let length = length as i32;
                state.word_end = v + length;
                let position = field::<crate::value::mbyte::Position>(
                    w,
                    crate::value::window::host::win_cursor(),
                );
                if kind != SPELL_COUNT
                    && *crate::startup::globals_retired::State
                        .get()
                        .cast_const()
                        .cast::<i32>()
                        & 0x10
                        != 0
                    && (*position).line == line.line
                    && (*position).col >= state.previous.offset_from(state.text) as i32
                    && (*position).col < state.word_end
                {
                    kind = SPELL_COUNT;
                    reovim_base::editor_globals::set_spell_redraw_lnum(line.line);
                }
                if kind == SPELL_COUNT
                    && word.cast_const() != state.previous
                    && word.offset_from(next_line) + length as isize > next_index as isize
                {
                    (*spell).checked_line = line.line + 1;
                    (*spell).checked_column = (word.offset_from(next_line) + length as isize
                        - next_index as isize) as i32;
                }
                if kind != SPELL_COUNT {
                    state.spell_attribute = *spell_attributes().offset(kind as isize);
                }
                if (*spell).capital_column > 0 {
                    if word.cast_const() != state.previous
                        && word.offset_from(next_line) + (*spell).capital_column as isize
                            >= next_index as isize
                    {
                        (*spell).capital_line = line.line + 1;
                        (*spell).capital_column =
                            (word.offset_from(next_line) + (*spell).capital_column as isize
                                - next_index as isize) as i32;
                    } else {
                        (*spell).capital_column += state.previous.offset_from(state.text) as i32;
                    }
                }
            }
        }
        if state.spell_attribute != 0 {
            state.base = combine(state.base, state.spell_attribute);
            line.character_attribute = combine(state.base, state.primary);
        }
        if !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
            w,
            crate::value::window::WIN_BUFFER,
        ))
        .field(reovim_state::typed_refs::buf::TERMINAL))
        .is_null()
        {
            let attr = if line.virtual_column < 1024 {
                *terminal_attrs.offset(line.virtual_column as isize)
            } else {
                0
            };
            line.character_attribute = combine(attr, line.character_attribute);
        }
        state.saved_decoration = state.decoration;
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LINEBREAK)
            != 0
            && !line.need_linebreak
            && state.cell != 0
            && !break_at(*state.position as i32)
        {
            line.need_linebreak = true;
        }
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LINEBREAK)
            != 0
            && state.first_byte == state.code
            && state.code < 128
            && line.need_linebreak
            && break_at(state.code)
            && !break_at(*state.position as i32)
        {
            let offset =
                crate::value::mbyte::reovim_utf_head_off(state.text, state.position.sub(1));
            let character = state.position.sub(offset as usize + 1);
            let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).as_live();
            line.extra_count = break_cells(
                size_context,
                win,
                state.text,
                crate::render::char_info(character),
                line.virtual_column,
            ) - 1;
            if state.code != 9 {
                if state.last_column
                    || super::super::reovim_attr_has_line_deco(state.search, LINE_DECO_MASK)
                {
                    state.search = 0;
                }
                if super::super::reovim_attr_has_line_deco(state.decoration, LINE_DECO_MASK) {
                    state.decoration = 0;
                }
                if super::super::reovim_attr_has_line_deco(state.area, LINE_DECO_MASK) {
                    state.area = 0;
                }
            }
            if state.code == 9 && line.extra_count + line.column > width {
                let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER);
                line.extra_count = crate::render::reovim_tabstop_padding(
                    line.virtual_column,
                    *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .field(reovim_state::typed_refs::buf::TABSTOP_VALUE),
                    *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .field(reovim_state::typed_refs::buf::TABSTOPS)
                        .cast::<*const i32>(),
                ) - 1;
            }
            line.extra_cell = super::super::ascii_cell(if offset > 0 { b'<' } else { b' ' });
            line.final_cell = 0;
            if state.code < 128 && (state.code == 32 || state.code == 9) {
                if state.code == 9 {
                    super::super::reovim_fix_for_boguscols(line);
                }
                if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LIST)
                    == 0
                {
                    state.code = 32;
                    state.cell = super::super::ascii_cell(b' ');
                }
            }
        }
    }
}
