//! Tab insertion composes Rust input/indent/memline ownership without a Native controller hop.
use super::{cursor, set_cursor_col};
use crate::cursor::plines::LineCells;
use reovim_state::typed_refs::LiveWindow;
pub(super) fn shift() -> i32 {
    let curbuf = crate::cursor::curbuf();
    crate::value::indent_options::get_sw_value(curbuf)
}
pub(super) fn soft() -> i32 {
    crate::value::indent_options::get_sts_value()
}
/// The blanks before the cursor after tabs took their place.
#[derive(Default)]
struct TabRun {
    /// The first byte that became a tab, `None` when all of them were tabs.
    changed_from: Option<usize>,
    /// The end of the tabs and of the spaces that stay behind them.
    end: usize,
    /// The spaces behind the tabs; -1 when the last tab is one too many.
    spaces: i32,
}

/// Puts tabs over the blanks of `text`, a line with its NUL, from the byte `at` in the cell `vcol` as
/// far as they fit before the cell `wanted`.
fn put_tabs(
    window: LiveWindow<'_>,
    text: &mut [u8],
    mut at: usize,
    mut vcol: i32,
    wanted: i32,
) -> TabRun {
    let mut changed_from = None;
    let mut tab = LineCells::new(window, 0, b"\t\0", 0);
    while let Some(b' ' | b'\t') = text.get(at) {
        let width = tab.width(vcol);
        if vcol + width > wanted {
            break;
        }
        if text[at] != b'\t' {
            text[at] = b'\t';
            changed_from.get_or_insert(at);
        }
        at += 1;
        vcol += width;
    }
    let mut spaces = 0;
    if changed_from.is_some() {
        // nvim measures the rest as a line of its own: the wrap indent is that of these blanks.
        let mut blanks = LineCells::new(window, 0, &text[at..], 0);
        while vcol < wanted && blanks.byte() == b' ' {
            vcol += blanks.width(vcol);
            blanks.advance_byte();
            spaces += 1;
        }
        if vcol > wanted {
            spaces -= 1;
        }
    }
    TabRun {
        changed_from,
        end: at.wrapping_add_signed(spaces as isize),
        spaces,
    }
}

/// Handle `<Tab>` insertion in Insert/Replace mode.
pub fn reovim_ins_tab() -> bool {
    let curbuf = crate::cursor::curbuf();
    if super::with_edit_state(|s| s.insstart_blank_vcol) == crate::input::edit::movement::MAX_COLUMN
        && cursor().line == reovim_base::editor_globals::INSSTART.get().line
    {
        let vcol = super::ui::reovim_get_nolist_virtcol();
        super::with_edit_state(|s| s.insstart_blank_vcol = vcol);
    }
    if super::arrow::reovim_echeck_abbr(265) {
        return false;
    }
    let in_indent = crate::value::indent::reovim_inindent(0);
    if in_indent {
        super::with_edit_state(|s| s.can_cindent = false);
    }
    if curbuf.read(reovim_state::typed_refs::buf::EXPANDTAB) == 0
        && !(reovim_base::option_values::SMARTTAB.get()
            && in_indent
            && match &*curbuf.tabstops() {
                [] => {
                    curbuf.read(reovim_state::typed_refs::buf::TABSTOP_VALUE) != i64::from(shift())
                }
                [first] => *first != shift(),
                _ => true,
            })
        && curbuf.soft_tabstops().is_empty()
        && soft() == 0
    {
        return true;
    }
    if !super::arrow::reovim_stop_arrow() {
        return true;
    }
    reovim_base::editor_globals::set_did_ai(false);
    reovim_base::editor_globals::set_did_si(false);
    reovim_base::editor_globals::set_can_si(false);
    reovim_base::editor_globals::set_can_si_back(false);
    crate::input::buffer::append_to_redobuff(b"\t");
    let mut padding = if reovim_base::option_values::SMARTTAB.get() && in_indent {
        let width = shift();
        width - super::ui::reovim_get_nolist_virtcol() % width
    } else if !curbuf.soft_tabstops().is_empty()
        || curbuf.read(reovim_state::typed_refs::buf::SOFT_TABSTOP) != 0
    {
        crate::render::tabstop_padding(
            super::ui::reovim_get_nolist_virtcol(),
            i64::from(soft()),
            &curbuf.soft_tabstops(),
        )
    } else {
        crate::render::tabstop_padding(
            super::ui::reovim_get_nolist_virtcol(),
            curbuf.read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
            &curbuf.tabstops(),
        )
    };
    crate::storage::change::insert_char(32);
    loop {
        padding -= 1;
        if padding <= 0 {
            break;
        }
        if reovim_base::live_state::mode_state() & 0x200 != 0 {
            crate::storage::change::insert_char(32);
        } else {
            crate::storage::change::insert_text(b" ");
            if reovim_base::live_state::mode_state() & 0x100 != 0 {
                super::reovim_replace_push_nul();
            }
        }
    }
    if curbuf.read(reovim_state::typed_refs::buf::EXPANDTAB) == 0
        && (!curbuf.soft_tabstops().is_empty()
            || soft() > 0
            || (reovim_base::option_values::SMARTTAB.get() && in_indent))
    {
        let window = crate::cursor::curwin();
        // The tabs are put into a copy of the line, and this copy of the cursor moves in it.
        let mut target = cursor();
        let virtual_replace = reovim_base::live_state::mode_state() & 0x200 != 0;
        let mut copy = crate::cursor::with_buf_line_cstr(curbuf, target.line, <[u8]>::to_vec);
        let saved_list = window.read(reovim_state::typed_refs::win::LIST);
        if !reovim_base::option_values::CPOPTIONS.has_flag(b'L') {
            window
                .to_mut()
                .write(reovim_state::typed_refs::win::LIST, 0);
        }
        let mut first = target;
        first.col = crate::cursor::with_buf_line(curbuf, target.line, |line| {
            let before = &line[..(target.col as usize).min(line.len())];
            let blanks = before
                .iter()
                .rev()
                .take_while(|c| matches!(c, b' ' | b'\t'));
            (before.len() - blanks.count()) as i32
        });
        let insert_start = reovim_base::editor_globals::INSSTART.get();
        if reovim_base::live_state::mode_state() & 0x100 != 0
            && first.line == insert_start.line
            && first.col < insert_start.col
        {
            first.col = insert_start.col;
        }
        let mut vcol = 0;
        let mut wanted = 0;
        for (position, cells) in [(&mut first, &mut vcol), (&mut target, &mut wanted)] {
            crate::input::edit::lifecycle::virtual_column(
                window,
                position,
                Some(cells),
                None,
                None,
            );
        }
        let run = put_tabs(window, &mut copy, first.col as usize, vcol, wanted);
        if let Some(change_column) = run.changed_from {
            let change_column = change_column as i32;
            if first.line == insert_start.line && change_column < insert_start.col {
                reovim_base::editor_globals::INSSTART.update(|p| p.col = change_column);
            }
            first.col = run.end as i32;
            // Below zero when more tabs fit before `wanted` than there are blanks before the cursor:
            // the wrap indent of a lone tab is less than that of the line. The tabs then go on over
            // the blanks after the cursor, and nothing goes away.
            let removed = target.col - first.col;
            if virtual_replace {
                if removed > 0 {
                    copy.drain(first.col as usize..target.col as usize);
                }
            } else {
                // The blanks that go away are not counted as deleted, as in nvim.
                crate::storage::memline::replace_in_line(
                    &mut crate::value::indent::current_buffer_mut(),
                    first.line,
                    change_column as usize..target.col.max(first.col) as usize,
                    &copy[change_column as usize..first.col as usize],
                );
                if removed > 0 {
                    crate::storage::change::inserted_bytes(
                        first.line,
                        change_column,
                        target.col - change_column,
                        first.col - change_column,
                    );
                    if reovim_base::live_state::mode_state() & 0x100 != 0 {
                        for _ in 0..removed {
                            super::reovim_replace_join(run.spaces);
                        }
                    }
                }
            }
            target.col -= removed;
            if virtual_replace {
                super::lifecycle::reovim_backspace_until_column(change_column);
                crate::storage::change::insert_bytes(
                    &copy[change_column as usize..target.col as usize],
                );
            } else {
                set_cursor_col(target.col);
            }
        }
        crate::cursor::win_write(
            crate::cursor::curwin(),
            reovim_state::typed_refs::win::LIST,
            saved_list,
        );
    }
    false
}
