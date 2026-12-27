//! Menu state selection and execution preserve Native reentry/state restoration.
use super::MENU_MODE_NAMES;
use super::ownership::{Mapping, Menu, with_root_menus};
use super::retired;
use super::tree::menu_by_name;
use crate::value::abi_types::Exarg;
use reovim_base::Position;
use reovim_state::typed_refs::{BufferTag, FieldOffset, buf};

/// `offsetof(buf_T, b_visual.vi_start)`
const VISUAL_START: FieldOffset<BufferTag, Position> = FieldOffset::new(buf::VISUAL.offset());
/// `offsetof(buf_T, b_visual.vi_end)`
const VISUAL_END: FieldOffset<BufferTag, Position> = FieldOffset::new(buf::VISUAL.offset() + 12);
/// `offsetof(buf_T, b_visual.vi_mode)`
const VISUAL_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(buf::VISUAL.offset() + 24);

pub extern "C" fn reovim_get_menu_mode(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    if state & 128 != 0 {
        6
    } else if active {
        if select { 2 } else { 1 }
    } else if state & 16 != 0 {
        4
    } else if state & 8 != 0 || matches!(state, 0x3000 | 0x2001) {
        5
    } else if finish {
        3
    } else if state & 1 != 0 {
        0
    } else if state & 32 != 0 {
        4
    } else {
        -1
    }
}
pub extern "C" fn reovim_get_menu_mode_flag(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    let mode = reovim_get_menu_mode(state, active, select, finish);
    if mode == -1 { 0 } else { 1 << mode }
}
/// Shows the popup menu for the given editor mode snapshot.
pub fn reovim_show_popupmenu(state: i32, active: bool, select: bool, finish: bool) {
    let mode = reovim_get_menu_mode(state, active, select, finish);
    if mode == -1 {
        return;
    }
    let mode_idx = mode as usize;
    let mode_name = MENU_MODE_NAMES[mode_idx];
    crate::autocmd::fire(
        crate::autocmd::AutoEvent::current(retired::EVENT_MENUPOPUP).named(Some(mode_name)),
    );
    let popup = with_root_menus(|roots| {
        roots.menus().into_iter().find(|menu| {
            menu.name_bytes()
                .strip_prefix(b"PopUp")
                .is_some_and(|rest| rest.starts_with(mode_name.to_bytes()))
        })
    });
    if let Some(menu) = popup.filter(|menu| menu.has_children()) {
        crate::popupmenu::reovim_pum_show_popupmenu(&menu);
    }
}
/// Runs the entry `menu`, by the mode of slot `index` or, when that is negative, by the mode the editor
/// is in. Without a `command` the entry of Normal mode runs.
pub(crate) fn execute_menu(command: Option<&Exarg>, menu: &Menu, mut index: i32) {
    if index < 0 {
        let state = reovim_base::live_state::mode_state();
        if state & 128 != 0 {
            index = 6;
        } else if state & 8 != 0 {
            index = 5;
        } else if retired::get_real_state() & 2 != 0 {
            index = 1;
        } else if (state & 16 != 0 || reovim_base::editor_globals::restart_edit() != 0)
            && reovim_base::editor_globals::CURRENT_SCRIPT.id() == 0
        {
            index = 4;
        } else if let Some(command) = command.filter(|command| command.addr_count != 0) {
            index = 1;
            select_range(command.line1, command.line2);
        }
    }
    if index == -1 || command.is_none() {
        index = 0;
    }
    let bit = index as usize;
    // The menu may be gone when its keys have run, or be another one.
    let mapping = menu
        .mapping(bit)
        .filter(|_| menu.modes.get() & (1 << bit) != 0);
    if let Some(mapping) = mapping {
        if command.is_none() || reovim_base::editor_globals::CURRENT_SCRIPT.id() != 0 {
            reovim_base::editor_globals::add_ex_normal_busy(1);
            let saved = retired::save_current_state();
            retired::exec_normal_cmd(&mapping.keys, mapping.noremap, mapping.silent);
            retired::restore_current_state(saved);
            reovim_base::editor_globals::add_ex_normal_busy(-1);
        } else {
            let Mapping {
                keys,
                noremap,
                silent,
            } = &mapping;
            crate::input::buffer::insert_typeahead(keys, *noremap, 0, true, *silent);
        }
    } else if command.is_some() {
        let mode = match index {
            1 => c"Visual",
            2 => c"Select",
            3 => c"Op-pending",
            4 => c"Insert",
            5 => c"Cmdline",
            6 => c"Terminal",
            _ => c"Normal",
        };
        crate::message::semsg_fmt(
            c"E335: Menu not defined for %s mode",
            &[crate::message::FormatArg::Str(mode)],
        );
    }
}
/// Selects the lines of a range: the last selection when that is the range, all of the lines else.
fn select_range(line1: i32, line2: i32) {
    let buffer = crate::value::window::host::curbuf_live()
        .expect("current buffer must be live during menu execution");
    let mut curwin = crate::value::window::host::curwin_live_mut()
        .expect("current window must be live during menu execution");
    let start = buffer.read(VISUAL_START);
    let mut end = buffer.read(VISUAL_END);
    if start.line == line1 && end.line == line2 {
        reovim_base::editor_globals::set_visual_mode(buffer.read(VISUAL_MODE));
        curwin.set_cursor(start);
        curwin.set_curswant(buffer.read(buf::VISUAL_CURSWANT));
    } else {
        reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
        curwin.set_cursor(Position {
            line: line1,
            col: 1,
            ..curwin.as_ref().cursor()
        });
        end = Position {
            line: line2,
            col: i32::MAX,
            extra: 0,
        };
    }
    reovim_base::editor_globals::set_visual_active(true);
    reovim_base::editor_globals::set_visual_reselect(1);
    check_cursor(curwin.as_ref());
    reovim_base::editor_globals::VISUAL.set(curwin.as_ref().cursor());
    curwin.set_cursor(end);
    check_cursor(curwin.as_ref());
    if reovim_base::option_values::SELECTION.first_byte() == b'e' && cursor_character() != 0 {
        let mut cursor = curwin.as_ref().cursor();
        cursor.col += 1;
        curwin.set_cursor(cursor);
    }
}
/// `:emenu [mode] path`.
pub fn ex_emenu(command: &Exarg) {
    let mut path = command.argument();
    let mut index = -1;
    if let [mode, b' ' | b'\t', ..] = path.to_bytes() {
        index = match mode {
            b'n' => 0,
            b'v' => 1,
            b's' => 2,
            b'o' => 3,
            b'i' => 4,
            b'c' => 5,
            b't' => 6,
            _ => {
                crate::message::semsg_fmt(
                    reovim_base::errors::E_INVARG2,
                    &[crate::message::FormatArg::Str(path)],
                );
                return;
            }
        };
        let blanks = path.to_bytes()[1..]
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        path = &path[1 + blanks..];
    }
    if let Some(menu) = menu_by_name(path) {
        execute_menu(Some(command), &menu, index);
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_gchar_cursor as cursor_character;
