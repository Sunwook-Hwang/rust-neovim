//! Per-character syntax/spelling application and linebreak/listchar transforms.
use super::{LINE_DECO_MASK, NO_PLAIN_SPELL, SPELL_COUNT, attribute, combine, text::LineText};
use crate::drawline::LineVars;
use crate::startup::globals_retired as globals;
use reovim_state::typed_refs::{LiveWindow, synblock, win};

#[repr(C)]
pub struct State {
    pub position: i32,
    pub previous: i32,
    pub code: i32,
    pub length: i32,
    pub cell: u32,
    pub first_byte: i32,
    pub has_syntax: bool,
    pub syntax_flags: i32,
    pub syntax_sequence: i32,
    /// The look at the syntax that `decoration` is from.
    pub syntax_visit: Option<u64>,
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

use reovim_base::editor_globals::is_breakat;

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

/// Cells of the character at byte `at` of line `n`, the drawn one, after which 'linebreak' may wrap,
/// at screen column `column`. The context is built at the first such character of the line. Out of
/// line: most drawn characters do not come here.
#[inline(never)]
fn break_cells<'w>(
    context: &mut Option<(crate::decoration::CharacterSizeContext<'w>, bool)>,
    win: reovim_state::typed_refs::LiveWindow<'w>,
    text: &LineText<'_>,
    at: i32,
    column: i32,
) -> i32 {
    let text = text.held();
    let character = crate::render::LineChar::decode(text, usize::try_from(at).unwrap_or(0));
    let (context, fast) = context.get_or_insert_with(|| {
        let mut context = crate::input::empty_character_size_context(win);
        let fast = crate::cursor::plines::init(&mut context, 0);
        (context, fast)
    });
    crate::cursor::plines::size_decoded(context, *fast, text, character, column).width
}
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) fn kernel_check<'w>(
    w: LiveWindow<'w>,
    line: &mut LineVars,
    text: &LineText<'_>,
    spell: &mut crate::screen::SpellVars,
    spell_checker: Option<&crate::spell::lookup::LineChecker<'w>>,
    has_decor: bool,
    extmark: i32,
    next_line: &[u8],
    next_column: i32,
    next_index: i32,
    width: i32,
    terminal_attrs: &[i32],
    size_context: &mut Option<(crate::decoration::CharacterSizeContext<'w>, bool)>,
    state: &mut State,
) {
    let mut can_spell = spell.has_spell
        && w.read_linked(win::SYNTAX)
            .is_none_or(|block| block.read(synblock::SPELL_OPTIONS) & NO_PLAIN_SPELL == 0);
    let column = state.position;
    if state.has_syntax && column > 0 {
        let saved_error = reovim_base::editor_globals::did_emsg();
        reovim_base::editor_globals::set_did_emsg(0);
        state.decoration = crate::syntax::get_syntax_attr(
            column - 1,
            spell.has_spell.then_some(&mut can_spell),
            false,
        );
        state.syntax_visit = crate::syntax::last_visit();
        if reovim_base::editor_globals::did_emsg() != 0 {
            crate::syntax::stop_after_error(w);
            state.has_syntax = false;
        } else {
            reovim_base::editor_globals::set_did_emsg(saved_error);
        }
        if crate::syntax::is_too_slow(w) {
            state.has_syntax = false;
        }
        state.syntax_flags = if state.cell == 0 {
            0
        } else {
            crate::syntax::get_syntax_info(&mut state.syntax_sequence)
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
    let mut v = state.position;
    if spell.has_spell && v >= state.word_end && v > state.checked_column {
        state.spell_attribute = 0;
        let mut white = state.previous;
        if state.cell != 0 {
            while matches!(text.byte(white), b' ' | b'\t') {
                white += 1;
            }
        }
        if state.cell != 0 && text.byte(white) != 0 && can_spell {
            v -= state.length - 1;
            // Where the word is in the joined end of this line and start of the next one.
            let previous_column = state.previous;
            let joined = usize::try_from(previous_column.wrapping_sub(next_column))
                .ok()
                .filter(|_| previous_column >= next_column);
            let word = match joined {
                Some(at) => next_line
                    .get(at..)
                    .filter(|rest| !rest.is_empty())
                    .unwrap_or(&[0]),
                None => text.tail(previous_column),
            };
            spell.capital_column -= previous_column;
            let checked = match spell_checker {
                Some(checker) => {
                    checker.check(word, Some(&mut spell.capital_column), spell.unchanged)
                }
                None => crate::spell::lookup::check(
                    w,
                    word,
                    Some(&mut spell.capital_column),
                    spell.unchanged,
                ),
            };
            let (length, mut kind) = (checked.len, checked.bad.unwrap_or(SPELL_COUNT));
            debug_assert!(length <= i32::MAX as usize);
            let length = length as i32;
            state.word_end = v + length;
            let cursor = w.read(win::CURSOR);
            if kind != SPELL_COUNT
                && reovim_base::live_state::mode_state() & 0x10 != 0
                && cursor.line == line.line
                && cursor.col >= previous_column
                && cursor.col < state.word_end
            {
                kind = SPELL_COUNT;
                reovim_base::editor_globals::set_spell_redraw_lnum(line.line);
            }
            if kind == SPELL_COUNT
                && let Some(at) = joined
                && at as i32 + length > next_index
            {
                spell.checked_line = line.line + 1;
                spell.checked_column = at as i32 + length - next_index;
            }
            if kind != SPELL_COUNT {
                state.spell_attribute = reovim_base::group_attributes::GLOBAL.get(kind);
            }
            if spell.capital_column > 0 {
                if let Some(at) = joined
                    && at as i32 + spell.capital_column >= next_index
                {
                    spell.capital_line = line.line + 1;
                    spell.capital_column = at as i32 + spell.capital_column - next_index;
                } else {
                    spell.capital_column += previous_column;
                }
            }
        }
    }
    if state.spell_attribute != 0 {
        state.base = combine(state.base, state.spell_attribute);
        line.character_attribute = combine(state.base, state.primary);
    }
    if w.buffer().is_some_and(|buffer| {
        buffer
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_some()
    }) {
        let attr = usize::try_from(line.virtual_column)
            .ok()
            .and_then(|column| terminal_attrs.get(column))
            .copied()
            .unwrap_or(0);
        line.character_attribute = combine(attr, line.character_attribute);
    }
    state.saved_decoration = state.decoration;
    if w.read(reovim_state::typed_refs::win::LINEBREAK) != 0
        && !line.need_linebreak
        && state.cell != 0
        && !is_breakat(text.byte(state.position))
    {
        line.need_linebreak = true;
    }
    if w.read(reovim_state::typed_refs::win::LINEBREAK) != 0
        && state.first_byte == state.code
        && state.code < 128
        && line.need_linebreak
        && is_breakat(state.code as u8)
        && !is_breakat(text.byte(state.position))
    {
        let last = state.position - 1;
        let offset = reovim_base::mbyte::head_off(text.held(), last as usize) as i32;
        line.extra_count =
            break_cells(size_context, w, text, last - offset, line.virtual_column) - 1;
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
            let buffer = w.buffer().expect("live w_buffer");
            line.extra_count = buffer.tab_cells(line.virtual_column) - 1;
        }
        line.extra_cell = super::super::ascii_cell(if offset > 0 { b'<' } else { b' ' });
        line.final_cell = 0;
        if state.code < 128 && (state.code == 32 || state.code == 9) {
            if state.code == 9 {
                super::super::reovim_fix_for_boguscols(line);
            }
            if w.read(reovim_state::typed_refs::win::LIST) == 0 {
                state.code = 32;
                state.cell = super::super::ascii_cell(b' ');
            }
        }
    }
}
