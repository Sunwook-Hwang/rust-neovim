//! Whole win-line controller. Native entry supplies only ABI and size-context storage.
use super::*;
use crate::screen::{FoldInfo, SharedByLines};
use core::{cell::RefCell, mem};
use reovim_state::typed_refs::LiveWindow;

static ZERO_TERMINAL_ATTRS: [i32; 1024] = [0; 1024];

std::thread_local! {
    static WINLINE_TERMINAL_ATTRS: RefCell<Option<Box<[i32; 1024]>>> = const { RefCell::new(None) };
    static WINLINE_SPELL_NEXTLINE: RefCell<Option<Box<[u8; 300]>>> = const { RefCell::new(None) };
}

struct WinlineTerminalScratch(Option<Box<[i32; 1024]>>);

impl WinlineTerminalScratch {
    fn acquire() -> Self {
        let mut buf = WINLINE_TERMINAL_ATTRS
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| Box::new([0; 1024]));
        buf.fill(0);
        Self(Some(buf))
    }

    fn as_slice(&self) -> &[i32] {
        self.0.as_ref().expect("active scratch").as_slice()
    }

    fn cells(&mut self) -> &mut [i32; 1024] {
        self.0.as_mut().expect("active scratch")
    }
}

impl Drop for WinlineTerminalScratch {
    fn drop(&mut self) {
        let Some(buf) = self.0.take() else {
            return;
        };
        let _ = WINLINE_TERMINAL_ATTRS.try_with(|slot| {
            let mut guard = slot.borrow_mut();
            if guard.is_none() {
                *guard = Some(buf);
            }
        });
    }
}

struct WinlineByteScratch(Option<Box<[u8; 300]>>);

impl WinlineByteScratch {
    fn acquire() -> Self {
        let mut buf = WINLINE_SPELL_NEXTLINE
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| Box::new([0; 300]));
        buf.fill(0);
        Self(Some(buf))
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        self.0.as_mut().expect("active scratch").as_mut_slice()
    }

    fn as_slice(&self) -> &[u8] {
        self.0.as_ref().expect("active scratch").as_slice()
    }
}

impl Drop for WinlineByteScratch {
    fn drop(&mut self) {
        let Some(buf) = self.0.take() else {
            return;
        };
        let _ = WINLINE_SPELL_NEXTLINE.try_with(|slot| {
            let mut guard = slot.borrow_mut();
            if guard.is_none() {
                *guard = Some(buf);
            }
        });
    }
}

fn completion(w: LiveWindow<'_>, n: i32, current: bool) -> bool {
    reovim_base::live_state::mode_state() & 0x10 != 0
        && crate::input::complete::tail::reovim_ins_compl_win_active(w)
        && (current || crate::input::complete::reovim_ins_compl_lnum_in_range(n))
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_win_line<'w>(
    w: LiveWindow<'w>,
    n: i32,
    start_row: i32,
    end_row: i32,
    column_rows: i32,
    concealed: bool,
    shared: &mut SharedByLines,
    info: FoldInfo,
    changes: &mut Option<DiffLine>,
    break_context: &mut Option<(crate::decoration::CharacterSizeContext<'w>, bool)>,
) -> i32 {
    let width = w.read(reovim_state::typed_refs::win::VIEW_WIDTH);
    let height = w.read(reovim_state::typed_refs::win::VIEW_HEIGHT);
    let current = w.as_ptr() == reovim_base::live_state::current_window_ptr()
        && n == w.read(reovim_state::typed_refs::win::CURSOR).line;
    let folded = info.level != 0 && info.lines > 0;
    let foldtext = folded && w.first_byte(reovim_state::typed_refs::win::FOLDTEXT) != 0;
    let wrapped = w.read(reovim_state::typed_refs::win::WRAP) != 0 && !folded;
    debug_assert!(start_row < end_row);
    let mut vars = LineVars::for_line(n, info, start_row);
    let line = &mut vars;
    let buf_ref = w.buffer().expect("live w_buffer");
    let draw_text = !concealed && n != buf_ref.line_count() + 1;
    let mut preparation = prepare::State {
        extra: false,
        syntax: false,
        providers: false,
    };
    let mut visual = Visual {
        no_invert: false,
        in_visual: false,
        area: false,
        attr: 0,
    };
    let line_drawn = column_rows == 0 && draw_text;
    if line_drawn {
        prepare::reovim_winline_prepare(w, &mut *line, foldtext, &mut preparation);
        reovim_winline_visual(w, &mut *line, current, foldtext, &mut visual);
    }
    let background = crate::highlight::core::abi::reovim_hlcore_win_bg_attr(w);
    let mut diff = DiffState {
        index: -1,
        start: i32::MAX,
        end: -1,
        area: visual.area,
    };
    reovim_winline_diff_prepare(w, &mut *line, changes, &mut diff);
    visual.area = diff.area;
    let mut virtual_lines = Vec::new();
    let mut status = crate::statusline::StatusColumn::default();
    let mut highlights = Highlights {
        area: visual.area,
        cursorline_screen: false,
        left: 0,
        right: 0,
    };
    reovim_winline_highlights(
        w,
        &mut *line,
        wrapped,
        &mut virtual_lines,
        &mut status,
        &mut highlights,
    );
    visual.area = highlights.area;
    let saved_line = line.line_attribute;
    let saved_low = line.low_priority_attribute;
    let mut spell_preparation = SpellPreparation {
        checked: 0,
        next_column: 0,
        next_index: 0,
    };
    let spell_nextline_guard = if shared.spell.has_spell && column_rows == 0 && draw_text {
        let mut buf = WinlineByteScratch::acquire();
        preparation.extra = true;
        reovim_winline_spell(
            w,
            n,
            &mut shared.spell,
            buf.as_mut_slice(),
            &mut spell_preparation,
        );
        Some(buf)
    } else {
        None
    };
    let next_line = spell_nextline_guard
        .as_ref()
        .map_or(&[][..], WinlineByteScratch::as_slice);
    let eol = w.read(reovim_state::typed_refs::win::LIST_EOL);
    let mut precedes = w.read(reovim_state::typed_refs::win::LIST_PRECEDES);
    // `extra` without the shares of 'listchars' and of the decorations: the ASCII run below may
    // still apply between the blanks that are shown otherwise, and where no decoration covers it.
    // Syntax has its own condition for the run, too.
    let mut plain_extra = preparation.extra
        && (!preparation.syntax || w.read(reovim_state::typed_refs::win::LINEBREAK) != 0);
    let mut whitespace = Whitespace {
        trailing: i32::MAX,
        leading: 0,
        extra: preparation.extra,
    };
    reovim_winline_whitespace(w, buf_ref, n, foldtext, draw_text, &mut whitespace);
    preparation.extra = whitespace.extra;
    let mut blanks = plain_blanks(w, &whitespace);
    let has_outer_blanks = whitespace.leading != 0 || whitespace.trailing != i32::MAX;
    // Whether the last character that 'list' showed is a space beside another one.
    let mut in_run = false;
    let mut viewport = Viewport {
        position: 0,
        multispace_position: 0,
        word_end: 0,
        spell_attribute: 0,
    };
    let start_column = reovim_winline_viewport(
        w,
        &mut *line,
        draw_text.then_some(buf_ref),
        start_row,
        column_rows,
        foldtext,
        folded,
        preparation.syntax,
        shared.spell.has_spell,
        whitespace.leading,
        &mut viewport,
    );
    let mut position = viewport.position;
    let mut text = if draw_text {
        LineText::of_line(buf_ref, n, position)
    } else {
        LineText::empty()
    };
    if shared.spell.has_spell || w.read(reovim_state::typed_refs::win::LINEBREAK) != 0 {
        // Words are looked at as a whole.
        text.hold_all();
    }
    let mut provider_end = i32::MAX;
    // 'statuscolumn' runs code at each row, which can move the cursor or set a provider: such a line
    // is walked in the pieces of the providers even when there is none, as each of these settles the
    // cursor's column.
    let in_pieces = preparation.providers
        || line_drawn && w.first_byte(reovim_state::typed_refs::win::STATUSCOLUMN) != 0;
    if in_pieces {
        provider_end = crate::drawline::reovim_decor_providers_setup(
            end_row - start_row,
            start_column == 0,
            n,
            position,
            w,
        );
    } else if line_drawn {
        // Without a provider to call, the cursor's column must still be settled here, as
        // `decor_providers_setup` does: once the line is drawn the closed fold decides it.
        crate::cursor::viewport::validate_vcol(w);
    }
    crate::decoration::decor_redraw_line(w, n - 1);
    let mut has_decor = crate::decoration::decor_has_more_decorations(n - 1);
    if has_decor {
        preparation.extra = true;
    }
    let mut previous_start = -2;
    reovim_winline_inversion(w, &mut *line, visual.no_invert, &mut previous_start);
    let mut area = AreaState::default();
    let mut has_search = false;
    if column_rows == 0 && draw_text && !foldtext {
        has_search = crate::matches::prepare_search_hl_line(
            w,
            n,
            position,
            &mut shared.search,
            &mut shared.matches,
            &mut area.search,
            &mut area.search_from_match,
        );
    }
    let completing = completion(w, n, current);
    // What the whole line has or has not for its ASCII text to be drawn in runs. Matches are not
    // in it: between two of them the text is drawn as if there were none.
    let in_runs = !visual.area
        && !completing
        && !visual.in_visual
        && !preparation.providers
        && !shared.spell.has_spell
        && !folded
        && !foldtext
        && !highlights.cursorline_screen;
    visual.area |= has_search || completing;
    crate::drawline::reovim_win_line_start(w, &mut *line);
    let mut draw_columns = true;
    let mut left_width = 0;
    let mut column_offset = 0;
    let terminal = w
        .buffer()
        .expect("live w_buffer")
        .read(reovim_state::typed_refs::buf::TERMINAL);
    let terminal_attrs_guard = if let Some(terminal) = terminal {
        let mut buf = WinlineTerminalScratch::acquire();
        retired::terminal_get_line_attributes(terminal, n, buf.cells());
        preparation.extra = true;
        plain_extra = true;
        Some(buf)
    } else {
        None
    };
    let terminal_attrs_slice = terminal_attrs_guard
        .as_ref()
        .map_or(&ZERO_TERMINAL_ATTRS[..], WinlineTerminalScratch::as_slice);
    let inline = !foldtext
        && Some(w)
            .and_then(LiveWindow::buffer)
            .is_some_and(|buffer| buffer.extmark_meta()[INLINE_META] > 0);
    let mut virtual_index = -1;
    let mut virtual_flags = 0;
    let mut previous_column = -1;
    // The attribute of the last character of the text, in its own column. The one of the cell that was
    // drawn last can be of filler or of text shown for a special character, and what is put back
    // behind that is from before the decorations of the character.
    let mut text_attribute = line.character_attribute;
    // On a decorated line, the last text column that `text_attribute` holds for: the decorations
    // of the columns up to there have been looked up and combined into it. The decoration state
    // itself can be further on, it is also moved over the text left of the first shown column.
    let mut decor_run_end = -1;
    // On a line with syntax, the text column behind the character that `text_attribute` is of, and the
    // look at the syntax that found it.
    let mut syntax_drawn = None;
    let mut saved_second = 0;
    let mut saved_third = 0;
    let mut third_count = 0;
    let mut primary = 0;
    let mut base = 0;
    let mut folded_attribute = 0;
    let mut eol_offset = 0;
    let mut multi_attribute = 0;
    let mut low_combine_cache = paint::LowCombineCache::default();
    let mut length = 1;
    let mut code = 0;
    let mut cell = 0;
    let mut next_count = 0;
    let mut next_attribute = -1;
    let mut decoration_saved = 0;
    let mut syntax_flags = 0;
    let mut syntax_sequence = 0;
    let mut previous_syntax = 0;
    let conceal_attribute = attribute(w, CONCEAL_ATTRIBUTE);
    let mut concealing = false;
    // Only a concealed cursor line moves the cursor on the screen: its column is found below.
    let mut cursor_done = !(current && crate::screen::conceal_cursor_line(w));
    let mut match_character = 0;
    let mut last_column = false;
    let mut eol_pending = true;
    let mut fold_virtual = Vec::new();
    let mut spell_checker = shared
        .spell
        .has_spell
        .then(|| crate::spell::lookup::LineChecker::new(w));
    loop {
        text.hold(position);
        let mut match_conceal = 0;
        let mut decoration_conceal = 0;
        let mut decremented = false;
        if in_pieces && position >= provider_end {
            // Release any `Rc<Slang>` snapshot before invoking Lua decoration providers.
            spell_checker = None;
            provider_end = crate::drawline::reovim_invoke_range_next(w, n, position, 100);
            if shared.spell.has_spell {
                spell_checker = Some(crate::spell::lookup::LineChecker::new(w));
            }
            if !has_decor && crate::decoration::decor_has_more_decorations(n - 1) {
                has_decor = true;
                preparation.extra = true;
            }
        }
        let mut end_check = false;
        if draw_columns {
            let mut margins = Margins {
                virtual_index,
                virtual_flags,
                column_offset,
                left_width,
                draw_columns,
            };
            // 'statuscolumn' runs code that can change the languages and options of the spell checker.
            let runs_code = status.draw && spell_checker.is_some();
            if runs_code {
                spell_checker = None;
            }
            let action = reovim_winline_margins(
                w,
                &mut *line,
                start_row,
                end_row,
                width,
                column_rows,
                background,
                draw_text,
                highlights.cursorline_screen,
                saved_line,
                saved_low,
                decoration_saved,
                has_decor,
                if has_decor { provider_end } else { 0 },
                &virtual_lines,
                &mut status,
                position,
                &mut margins,
            );
            if runs_code {
                spell_checker = Some(crate::spell::lookup::LineChecker::new(w));
            }
            virtual_index = margins.virtual_index;
            virtual_flags = margins.virtual_flags;
            column_offset = margins.column_offset;
            left_width = margins.left_width;
            draw_columns = margins.draw_columns;
            match action {
                1 => break,
                2 => continue,
                3 => end_check = true,
                _ => {}
            }
        }
        // On a decorated line, only while the attribute of the last drawn text column holds
        // (`decor_redraw_col` would return it unchanged): the run then repeats it. No other inline
        // text starts in these columns.
        let decor_idle =
            !has_decor || (!line.draws_inline_text() && !area.recheck && position <= decor_run_end);
        if !end_check
            && !draw_columns
            && !plain_extra
            && (b' '..=b'~').contains(&text.byte(position))
            && in_runs
            && decor_idle
            && (!preparation.syntax || syntax_drawn.is_some_and(|(behind, _)| behind == position))
            && area.search == 0
            && reovim_base::editor_globals::dollar_vcol() < 0
            && !concealing
            && syntax_flags == 0
            && line.extra_count == 0
            && line.filler_todo <= 0
            && line.skip_cells <= 0
            && line.skipped_cells == 0
            && line.low_priority_attribute == 0
            && line.attribute_count == 0
            && line.color_columns.is_empty()
            && w.read(reovim_state::typed_refs::win::CURSORCOLUMN) == 0
            && multi_attribute == 0
            && next_count == 0
            && third_count == 0
            && (precedes == 0 || !paint::shows_precedes(w, &*line))
            && line.column < width - 1
        {
            // Every byte of the run takes one column.
            let mut room = (width - 1 - line.column).min(text::RUN);
            if has_decor {
                room = room.min(decor_run_end - position + 1);
            }
            if preparation.syntax
                && let Some((_, visit)) = syntax_drawn
            {
                let same = crate::syntax::unchanged_until(n, position, visit);
                room = room.min(same - position);
            }
            if has_search {
                room = room.min(crate::matches::columns_to_next_match(
                    w,
                    &shared.search,
                    &mut shared.matches,
                    position,
                ));
            }
            if !cursor_done {
                // The character of the cursor is drawn by itself, its column is kept.
                let cursor_column = w.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
                room = room
                    .min(cursor_column - line.virtual_column - line.skip_cells)
                    .max(0);
            }
            if in_pieces {
                // The code that ran in this line can have changed 'list' or 'listchars'.
                blanks = plain_blanks(w, &whitespace);
            }
            let run = crate::grid::controller::AsciiRun {
                line: text.held(),
                from: position as usize,
                blanks: blanks.clone(),
            };
            let mut count = 0;
            crate::grid::controller::with_line_cells(|row| {
                count = row.draw_ascii(
                    line.offset as usize,
                    room as usize,
                    &run,
                    text_attribute,
                    line.virtual_column,
                );
            });
            if count != 0 {
                let columns = count as i32;
                position += columns;
                if preparation.syntax {
                    crate::syntax::pass_unchanged(position);
                    syntax_drawn = syntax_drawn.map(|(_, visit)| (position, visit));
                }
                viewport.multispace_position = 0;
                previous_column = line.virtual_column + columns - 1;
                line.column += columns;
                line.offset += columns;
                line.virtual_column += columns;
                continue;
            }
        }
        if !end_check {
            if highlights.cursorline_screen
                && line.filler_todo <= 0
                && line.virtual_column >= highlights.left
                && line.virtual_column < highlights.right
            {
                crate::drawline::reovim_apply_cursorline_highlight(w, &mut *line);
            }
            if reovim_base::editor_globals::dollar_vcol() >= 0
                && current
                && line.virtual_column >= w.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
            {
                crate::drawline::reovim_draw_virt_text(
                    w,
                    buf_ref,
                    column_offset,
                    &mut line.column,
                    line.row,
                );
                crate::drawline::reovim_wlv_put_linebuf(
                    w,
                    &*line,
                    line.column,
                    false,
                    background,
                    0,
                );
                line.row = if w.read(reovim_state::typed_refs::win::CURSORCOLUMN) != 0 {
                    w.read(reovim_state::typed_refs::win::CLINE_ROW)
                        + w.read(reovim_state::typed_refs::win::CLINE_HEIGHT)
                } else {
                    height
                };
                break;
            }
            let draw_folded = folded && line.row == start_row + line.filler_lines;
            if draw_folded && line.extra_count == 0 {
                folded_attribute = attribute(w, FOLDED_ATTRIBUTE);
                line.character_attribute = folded_attribute;
                area.decoration = 0;
            }
            area.extmark = 0;
            if line.filler_todo <= 0 && (visual.area || shared.spell.has_spell || preparation.extra)
            {
                kernel_area(
                    w,
                    &mut *line,
                    &text,
                    position,
                    previous_column,
                    previous_start,
                    visual.no_invert,
                    visual.area,
                    visual.attr,
                    has_decor,
                    inline,
                    if has_decor { provider_end } else { 0 },
                    &mut area,
                );
                if !foldtext && line.extra_count == 0 {
                    if has_search {
                        area.search = crate::matches::update_search_hl(
                            w,
                            n,
                            position,
                            &mut shared.search,
                            &mut shared.matches,
                            &mut match_conceal,
                            &mut match_character,
                            eol_pending,
                            &mut last_column,
                            &mut area.search_from_match,
                        );
                        if text.byte(position) == 0 {
                            match_conceal = 0;
                        }
                    } else {
                        area.search = 0;
                        area.search_from_match = false;
                    }
                    if completing {
                        let attr =
                            crate::input::complete::reovim_ins_compl_col_range_attr(n, position);
                        if attr > 0 {
                            area.search = combine(area.search, attr);
                        }
                    }
                }
                let mut priority = Priority { primary, base };
                kernel_priority(
                    w,
                    &mut *line,
                    position as isize,
                    changes.as_ref(),
                    &mut diff,
                    previous_column,
                    previous_start,
                    area.area,
                    area.search,
                    folded_attribute,
                    area.decoration,
                    &mut priority,
                );
                primary = priority.primary;
                base = priority.base;
            }
            let mut fold = fold::State {
                search: area.search,
            };
            fold::reovim_winline_fold(
                w,
                &mut *line,
                draw_folded,
                foldtext,
                column_offset,
                width,
                info,
                &mut fold_virtual,
                text.byte(position) == 0,
                eol_pending,
                eol,
                &mut fold,
            );
            area.search = fold.search;
            if line.extra_count > 0 {
                let mut extra = ExtraCharacter {
                    code,
                    length,
                    cell,
                    multi_attribute,
                    next_count,
                    next_attribute,
                    search_attribute: area.search,
                    saved_search: area.saved_search,
                    area_attribute: area.area,
                    saved_area: area.saved_area,
                    decoration_attribute: area.decoration,
                    saved_decoration: area.saved_decoration,
                };
                kernel_extra(w, &mut *line, width, text.byte(position) == 0, &mut extra);
                code = extra.code;
                length = extra.length;
                cell = extra.cell;
                multi_attribute = extra.multi_attribute;
                next_count = extra.next_count;
                next_attribute = extra.next_attribute;
                area.search = extra.search_attribute;
                area.saved_search = extra.saved_search;
                area.area = extra.area_attribute;
                area.saved_area = extra.saved_area;
                area.decoration = extra.decoration_attribute;
                area.saved_decoration = extra.saved_decoration;
            } else if line.filler_todo > 0 {
                code = b' ' as i32;
                cell = super::super::ascii_cell(b' ');
            } else if foldtext || (folded && line.column >= width) {
                cell = 0;
            } else {
                let previous = position;
                let mut character = BufferCharacter {
                    position,
                    code,
                    length,
                    cell,
                    first_byte: 0,
                    multi_attribute,
                    saved_attribute: saved_second,
                    decremented,
                };
                kernel_character(
                    w,
                    &mut *line,
                    &mut text,
                    width,
                    area.area,
                    area.search,
                    &mut character,
                );
                position = character.position;
                code = character.code;
                length = character.length;
                cell = character.cell;
                multi_attribute = character.multi_attribute;
                saved_second = character.saved_attribute;
                decremented = character.decremented;
                area.decoration = 0;
                if preparation.extra {
                    let mut check = check::State {
                        position,
                        previous,
                        code,
                        length,
                        cell,
                        first_byte: character.first_byte,
                        has_syntax: preparation.syntax,
                        syntax_flags,
                        syntax_sequence,
                        syntax_visit: None,
                        decoration: area.decoration,
                        conceal: decoration_conceal,
                        base,
                        primary,
                        folded: folded_attribute,
                        word_end: viewport.word_end,
                        spell_attribute: viewport.spell_attribute,
                        checked_column: spell_preparation.checked,
                        search: area.search,
                        area: area.area,
                        last_column,
                        saved_attribute: saved_second,
                        saved_decoration: decoration_saved,
                    };
                    check::kernel_check(
                        w,
                        &mut *line,
                        &text,
                        &mut shared.spell,
                        spell_checker.as_ref(),
                        has_decor,
                        area.extmark,
                        next_line,
                        spell_preparation.next_column,
                        spell_preparation.next_index,
                        width,
                        terminal_attrs_slice,
                        break_context,
                        &mut check,
                    );
                    position = check.position;
                    code = check.code;
                    length = check.length;
                    cell = check.cell;
                    preparation.syntax = check.has_syntax;
                    syntax_drawn = check.syntax_visit.map(|visit| (position, visit));
                    syntax_flags = check.syntax_flags;
                    syntax_sequence = check.syntax_sequence;
                    area.decoration = check.decoration;
                    decoration_conceal = check.conceal;
                    base = check.base;
                    viewport.word_end = check.word_end;
                    viewport.spell_attribute = check.spell_attribute;
                    area.search = check.search;
                    area.area = check.area;
                    saved_second = check.saved_attribute;
                    decoration_saved = check.saved_decoration;
                    let list = w.read(reovim_state::typed_refs::win::LIST) != 0;
                    if list {
                        in_run = code == 32
                            && (text.byte(position) == b' '
                                || (previous > 0 && text.byte(previous - 1) == b' '));
                        if !in_run {
                            // Any other character ends a run of spaces.
                            viewport.multispace_position = 0;
                        }
                    }
                    // Code that ran in this line can have switched 'list' off. The blanks around
                    // the text, which were found before, are shown to its end.
                    let is_blank = code == 32 || list && (code == 160 || code == 0x202f);
                    if is_blank && (list || has_outer_blanks) {
                        let blank = check::Blank {
                            is_nbsp: code != 32,
                            in_run,
                            is_leading: position < whitespace.leading,
                            is_trailing: position > whitespace.trailing,
                            has_indent: whitespace.leading != 0,
                        };
                        let is_single = match code {
                            32 => length == 1,
                            160 => length == 2,
                            _ => length == 3,
                        };
                        if is_single
                            && (list || blank.is_leading || blank.is_trailing)
                            && let Some(shown) = check::list_blank(
                                w,
                                &blank,
                                cell,
                                &mut viewport.multispace_position,
                            )
                        {
                            cell = shown;
                            code = crate::grid::controller::schar_get_first_codepoint(cell);
                            saved_second = line.character_attribute;
                            line.attribute_count = 1;
                            line.extra_attribute = attribute(w, WHITESPACE_ATTRIBUTE);
                        }
                    }
                }
                text_attribute = line.character_attribute;
                if has_decor {
                    decor_run_end = crate::decoration::with_decor_state(|decor| {
                        if decor.conceal == 0 {
                            decor.col_last
                        } else {
                            -1
                        }
                    });
                }
                let mut special = special::State {
                    position,
                    code,
                    cell,
                    search: area.search,
                    eol_pending,
                    saved_attribute: saved_second,
                };
                special::kernel_special(
                    w,
                    &mut *line,
                    whitespace.leading,
                    width,
                    previous_start,
                    visual.no_invert,
                    visual.area,
                    eol,
                    &mut special,
                );
                position = special.position;
                code = special.code;
                cell = special.cell;
                area.search = special.search;
                eol_pending = special.eol_pending;
                saved_second = special.saved_attribute;
                let mut conceal = Conceal {
                    code,
                    cell,
                    previous_syntax,
                    concealing,
                    position,
                };
                kernel_conceal(
                    w,
                    &mut *line,
                    syntax_flags,
                    syntax_sequence,
                    match_conceal,
                    match_character,
                    decoration_conceal,
                    visual.in_visual,
                    conceal_attribute,
                    wrapped,
                    decremented,
                    &mut conceal,
                );
                code = conceal.code;
                cell = conceal.cell;
                previous_syntax = conceal.previous_syntax;
                concealing = conceal.concealing;
                position = conceal.position;
            }
            let mut prefix = paint::Prefix {
                cursor_done,
                search_from_match: area.search_from_match,
                saved_search_from_match: area.saved_search_from_match,
                next_attribute,
                next_count,
                code,
                cell,
                precedes,
                third_count,
                saved_third,
            };
            paint::kernel_prefix(w, &mut *line, &mut prefix);
            cursor_done = prefix.cursor_done;
            area.search_from_match = prefix.search_from_match;
            area.saved_search_from_match = prefix.saved_search_from_match;
            next_attribute = prefix.next_attribute;
            next_count = prefix.next_count;
            code = prefix.code;
            cell = prefix.cell;
            precedes = prefix.precedes;
            third_count = prefix.third_count;
            saved_third = prefix.saved_third;
            if cell == 0 && eol_offset == 0 {
                eol::reovim_winline_eol_highlight(
                    w,
                    &mut *line,
                    position,
                    width,
                    area.area,
                    folded,
                    eol_pending,
                    &mut eol_offset,
                    &shared.search,
                    &mut shared.matches,
                );
            }
            if cell == 0 {
                eol::reovim_winline_eol_finish(
                    w,
                    &mut *line,
                    buf_ref,
                    start_row,
                    start_column,
                    width,
                    column_offset,
                    background,
                    has_decor,
                    eol_pending,
                    eol_offset,
                    terminal_attrs_slice,
                    &fold_virtual,
                    current,
                    folded,
                );
                break;
            }
            let mut paint = paint::State {
                code,
                cell,
                saved_column_attribute: 0,
                previous_column,
                multi_attribute,
                third_count,
                saved_third,
                saved_second,
                decoration_recheck: area.recheck,
            };
            paint::kernel_paint(
                w,
                &mut *line,
                text.byte(position) == 0,
                position,
                width,
                background,
                wrapped,
                foldtext,
                visual.in_visual,
                area.search,
                area.area,
                has_decor,
                eol,
                eol_pending,
                inline,
                concealing,
                provider_end,
                &mut paint,
                &mut low_combine_cache,
            );
            code = paint.code;
            cell = paint.cell;
            previous_column = paint.previous_column;
            multi_attribute = paint.multi_attribute;
            third_count = paint.third_count;
            saved_third = paint.saved_third;
            saved_second = paint.saved_second;
            area.recheck = paint.decoration_recheck;
        }
        if line.column >= width
            && (!foldtext || line.filler_todo > 0)
            && (line.column <= left_width
                || text.byte(position) != 0
                || line.filler_todo > 0
                || (w.read(reovim_state::typed_refs::win::LIST) != 0
                    && w.read(reovim_state::typed_refs::win::LIST_EOL) != 0
                    && eol_pending)
                || (line.extra_count != 0 && (line.extra_cell != 0 || !line.extra.is_done()))
                || (inline
                    && crate::drawline::reovim_has_more_inline_virt(&*line, position as isize)))
        {
            let mut row = RowState {
                draw_columns,
                precedes,
                virtual_index,
                virtual_flags,
            };
            let done = reovim_winline_finish_row(
                w,
                &mut *line,
                end_row,
                start_row,
                left_width,
                width,
                wrapped,
                eol_pending,
                draw_text,
                column_offset,
                background,
                &virtual_lines,
                &mut status,
                &mut row,
            );
            draw_columns = row.draw_columns;
            precedes = row.precedes;
            virtual_index = row.virtual_index;
            virtual_flags = row.virtual_flags;
            if done {
                break;
            }
        }
    }
    line.row
}
