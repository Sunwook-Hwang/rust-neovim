//! Insert completion owns redo text and restores cursor state after formatting services.
use super::{Position, arrow::ArrowHost, buffer, cursor};
use core::ptr;

#[repr(C)]
pub struct LifecycleHost {
    pub arrow: *const ArrowHost,
    pub marks: [usize; 3],
    pub format_option_offset: usize,
    pub mark_host: *const crate::value::marks::MarkHost,
    pub selection_keys: [i32; 12],
    pub restart_visual: *mut i32,
    pub reverse: *const bool,

    pub ui: *const super::ui::InsertUiHost,
}
impl LifecycleHost {
    #[inline]
    pub(crate) unsafe fn auto_format(&self, trailblank: bool, prev_line: bool) {
        unsafe { crate::value::textformat::retired::entry_auto_format(trailblank, prev_line) }
    }
    #[inline]
    pub(crate) unsafe fn check_auto_format(&self, end_insert: bool) {
        unsafe { crate::value::textformat::retired::entry_check_auto_format(end_insert) }
    }
    #[inline]
    pub(crate) unsafe fn selection(&self) {
        unsafe {
            crate::value::normal_mode::reovim_start_selection(crate::host_tables::normal_mode())
        }
    }
    // Keep the large character-size scratch out of callers on nonvirtual cursor paths.
    #[inline(never)]
    pub(crate) unsafe fn advance(&self, window: *mut core::ffi::c_void, column: i32) -> i32 {
        unsafe {
            let mut context = core::mem::MaybeUninit::<super::text::CharacterSizeContext>::uninit();
            crate::cursor::reovim_coladvance(
                window,
                column,
                context.as_mut_ptr().cast(),
                (*self.mark_host).cursor,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn character(&self) -> i32 {
        unsafe { crate::utf8::reovim_utf_ptr2char(cursor_text(self)) }
    }
    #[inline]
    pub(crate) unsafe fn character_at(&self, position: *mut Position) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_position_char(
                position,
                crate::storage::change::retired::reovim_storage_change_host.memline,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn increment(&self) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_increment(
                cursor(&*(*self.arrow).edit),
                crate::storage::change::retired::reovim_storage_change_host.memline,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn check_column(&self, window: *mut core::ffi::c_void) {
        unsafe { crate::cursor::reovim_check_cursor_col(window, (*self.mark_host).cursor) }
    }
    #[inline]
    pub(crate) unsafe fn delete_character(&self, fix: bool) -> i32 {
        unsafe {
            crate::storage::change::reovim_change_delete_character(
                fix,
                &raw const crate::storage::change::retired::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn check_visual(&self) {
        unsafe { crate::cursor::reovim_check_visual_pos((*self.mark_host).cursor) }
    }
    #[inline]
    pub(crate) unsafe fn delete_bytes(&self, count: i32, fix: bool, combine: bool) -> i32 {
        unsafe {
            crate::storage::change::reovim_change_delete_bytes(
                count,
                fix,
                combine,
                &raw const crate::storage::change::retired::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn format_option(&self, character: i32) -> bool {
        unsafe {
            *(&raw const crate::startup::globals_retired::p_paste).cast::<i32>() == 0
                && !crate::text_unicode::reovim_text_strchr(
                    *buffer(&*(*self.arrow).edit)
                        .add(self.format_option_offset)
                        .cast::<*const u8>(),
                    character,
                )
                .is_null()
        }
    }
}

pub(super) unsafe fn virtual_active(h: &LifecycleHost, win: *mut core::ffi::c_void) -> bool {
    unsafe { crate::input::state::reovim_virtual_active(win, (*(*(*h.arrow).edit).buffers).state) }
}
pub(super) unsafe fn adjust_cursor(h: &LifecycleHost) {
    unsafe {
        let e = &*(*h.arrow).edit;
        crate::value::marks::reovim_mark_mb_adjustpos(buffer(e).cast(), cursor(e), h.mark_host);
    }
}
pub(super) unsafe fn cursor_text(h: &LifecycleHost) -> *mut u8 {
    unsafe { super::arrow::current_line(&*h.arrow).add((*cursor(&*(*h.arrow).edit)).col as usize) }
}
pub(super) unsafe fn text_length(h: &LifecycleHost) -> i32 {
    unsafe {
        let e = &*(*h.arrow).edit;
        crate::storage::memline::reovim_ml_length(
            (*cursor(e)).line,
            crate::storage::change::retired::reovim_storage_change_host.memline,
        ) - (*cursor(e)).col
    }
}
unsafe fn compatibility_indent(mut text: *const u8) -> bool {
    unsafe {
        while *text != 0 {
            if *text == b'I' {
                return true;
            }
            text = text.add(1);
        }
        false
    }
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}

/// # Safety
/// Native insert state, marks and services must obey the insert-mode ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_stop_insert(
    end: *mut Position,
    escape: i32,
    no_move: i32,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let a = &*h.arrow;
        let e = &*a.edit;
        super::super::buffer::reovim_stop_redo_ins(e.buffers);
        crate::allocation::reovim_xfree((*e.stack).items.cast(), e.allocation);
        *e.stack = crate::storage::updates::Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let inserted = super::super::buffer::reovim_get_inserted(e.buffers);
        let added = if inserted.data.is_null() {
            0
        } else {
            (inserted.size as i32).wrapping_sub(
                *(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>(),
            )
        };
        if *(&raw const crate::input::edit::retired::did_restart_edit).cast::<i32>() == 0
            || added > 0
        {
            crate::allocation::reovim_xfree((*e.last).data.cast(), e.allocation);
            *e.last = crate::decoration::ApiString {
                data: inserted.data,
                size: inserted.size,
            };
            *e.skip = if added < 0 {
                0
            } else {
                *(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>()
            };
        } else {
            crate::allocation::reovim_xfree(inserted.data.cast(), e.allocation);
        }
        if !*super::retired::arrow_used() && !end.is_null() {
            if !*e.need_undo && h.format_option(97) {
                let saved = *cursor(e);
                let mut character = 120;
                if (*cursor(e)).col > 0 && h.character() == 0 {
                    e.decrement();
                    character = h.character();
                    if !white(character) {
                        *cursor(e) = saved;
                    }
                }
                h.auto_format(true, false);
                if white(character) {
                    if h.character() != 0 {
                        h.increment();
                    }
                    if h.character() == 0
                        && (*cursor(e)).line == saved.line
                        && (*cursor(e)).col == saved.col
                    {
                        (*cursor(e)).extra = saved.extra;
                    }
                }
            }
            h.check_auto_format(true);
            // Re-read the current window/buffer after each formatting or deletion service.
            if no_move == 0
                && *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>()
                && (escape != 0
                    || (!compatibility_indent(
                        *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>(),
                    ) && (*cursor(e)).line != (*end).line))
                && (*end).line <= *buffer(e).add(a.line_count_offset).cast::<i32>()
            {
                let mut saved = *cursor(e);
                let previous_column = (*end).col;
                *cursor(e) = *end;
                h.check_column(*(*e.buffers).current_window);
                let character = loop {
                    if h.character() == 0 && (*cursor(e)).col > 0 {
                        (*cursor(e)).col -= 1;
                    }
                    let character = h.character();
                    if !white(character) || h.delete_character(true) == 0 {
                        break character;
                    }
                };
                if (*cursor(e)).line != saved.line {
                    *cursor(e) = saved;
                } else if (*cursor(e)).col < previous_column {
                    saved = *cursor(e);
                    saved.col += 1;
                    if character != 0 && h.character_at(&mut saved) == 0 {
                        (*cursor(e)).col += 1;
                    }
                }
                if *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
                    h.check_visual();
                }
            }
        }
        *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>() = false;
        if !end.is_null() {
            *buffer(e).add(h.marks[0]).cast::<Position>() = *a.start;
            *buffer(e).add(h.marks[1]).cast::<Position>() =
                *(&raw const crate::startup::globals_retired::Insstart_orig)
                    .cast::<crate::value::mbyte::Position>();
            *buffer(e).add(h.marks[2]).cast::<Position>() = *end;
        }
    }
}

/// # Safety
/// Cursor services and current line storage follow the Native deletion contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_del_char_after_col(limit: i32, host: *const LifecycleHost) -> bool {
    unsafe {
        let h = &*host;
        let e = &*(*h.arrow).edit;
        if limit >= 0 {
            let end_column = (*cursor(e)).col + 1;
            adjust_cursor(h);
            while (*cursor(e)).col < limit {
                let length = crate::utf8::reovim_utf_ptr2len(cursor_text(h));
                if length == 0 {
                    break;
                }
                (*cursor(e)).col += length;
            }
            if *cursor_text(h) == 0 || (*cursor(e)).col == end_column {
                return false;
            }
            h.delete_bytes(end_column - (*cursor(e)).col, false, true);
        } else {
            h.delete_character(false);
        }
        true
    }
}

/// # Safety
/// Selection services and input state follow the Native key dispatch contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_start_select(
    character: i32,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        if !*super::retired::km_startsel() {
            return false;
        }
        let b = &*(*(*h.arrow).edit).buffers;
        let shifted_navigation =
            *b.modifiers & 2 != 0 && h.selection_keys[..6].contains(&character);
        if !shifted_navigation && !h.selection_keys[6..].contains(&character) {
            return false;
        }
        h.selection();
        super::super::buffer::reovim_stuffcharReadbuff(15, b);
        if *b.modifiers != 0 {
            let bytes = [128, 252, *b.modifiers as u8, 0];
            super::super::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), 3, b);
        }
        super::super::buffer::reovim_stuffcharReadbuff(character, b);
        true
    }
}

/// # Safety
/// Native restart flags and current window must be valid for insert mode.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_ctrl_o(host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let b = &*(*(*h.arrow).edit).buffers;
        *h.restart_visual = 0;
        let mode = *(*b.state).mode;
        *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() =
            if mode & 0x200 != 0 {
                86
            } else if mode & 0x100 != 0 {
                82
            } else {
                73
            };
        *super::retired::ins_at_eol() = if virtual_active(h, *b.current_window) {
            false
        } else {
            h.character() == 0
        };
    }
}

/// # Safety
/// Insert/undo state and open-line services follow the Native newline contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_eol(character: i32, host: *const LifecycleHost) -> bool {
    unsafe {
        let h = &*host;
        let a = &*h.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        if super::arrow::reovim_echeck_abbr(character + 256, a) {
            return true;
        }
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return false;
        }
        super::ui::reovim_undisplay_dollar(h.ui);
        let mode = *(*b.state).mode;
        if mode & 0x100 != 0 && mode & 0x200 == 0 {
            super::reovim_replace_push_nul(e);
        }
        if virtual_active(h, *b.current_window) && (*cursor(e)).extra > 0 {
            h.advance(*b.current_window, h.visual_column());
        }
        if *h.reverse {
            (*cursor(e)).col += text_length(h);
        }
        super::super::buffer::reovim_AppendToRedobuff(c"\n".as_ptr().cast(), b);
        let result = crate::storage::change::open::reovim_change_open_line(
            1,
            if h.format_option(114) { 2 } else { 0 },
            *(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>(),
            ptr::null_mut(),
        );
        *(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>() = 0;
        *e.cindent = true;
        a.open_fold();
        result
    }
}

/// # Safety
/// Replace-stack and current buffer services follow the Native virtual-replace contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_replace_do_bs(limit: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let e = &*(*h.arrow).edit;
        let b = &*e.buffers;
        let mode = *(*b.state).mode;
        let character = super::reovim_replace_pop_if_nul(e);
        if character > 0 {
            let mut original_length = 0;
            let mut original_cells = 0;
            let mut start_column = 0;
            if mode & 0x200 != 0 {
                h.virtual_column(
                    *b.current_window,
                    cursor(e),
                    ptr::null_mut(),
                    &mut start_column,
                    ptr::null_mut(),
                );
                original_cells = h.cell_width(*b.current_window, cursor_text(h), start_column);
            }
            reovim_del_char_after_col(limit, h);
            if mode & 0x200 != 0 {
                original_length = text_length(h);
            }
            super::reovim_replace_pop_ins(e);
            if mode & 0x200 != 0 {
                let p = cursor_text(h);
                let inserted_length = text_length(h) - original_length;
                let mut column = start_column;
                let mut index = 0;
                while index < inserted_length {
                    column += h.cell_width(*b.current_window, p.add(index as usize), column);
                    // Native counts cluster bytes from the original p on each iteration.
                    index += crate::grapheme::reovim_utfc_ptr2len(p, (*e.mbyte).compose);
                }
                column -= start_column;
                (*cursor(e)).col += inserted_length;
                while column > original_cells && h.character() == 32 {
                    h.delete_character(false);
                    original_cells += 1;
                }
                (*cursor(e)).col -= inserted_length;
            }
            crate::storage::change::views::reovim_change_bytes(
                (*cursor(e)).line,
                (*cursor(e)).col,
                (&raw const crate::storage::change::retired::reovim_storage_view_host)
                    .cast::<crate::storage::change::views::ViewHost>(),
            );
        } else if character == 0 {
            reovim_del_char_after_col(limit, h);
        }
    }
}
/// # Safety
/// Cursor and replace state must be live for the Native backspace limit contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_backspace_until_column(column: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let e = &*(*h.arrow).edit;
        while (*cursor(e)).col > column {
            (*cursor(e)).col -= 1;
            if *(*(*e.buffers).state).mode & 0x100 != 0 {
                reovim_replace_do_bs(column, h);
            } else if !reovim_del_char_after_col(column, h) {
                break;
            }
        }
    }
}

impl LifecycleHost {
    #[inline]
    pub(crate) unsafe fn visual_column(&self) -> i32 {
        unsafe {
            let e = &*(*self.arrow).edit;
            let v = super::viewport(e);
            crate::cursor::reovim_getviscol((*v).cursor)
        }
    }
    #[inline]
    pub(crate) unsafe fn virtual_column(
        &self,
        a0: *mut core::ffi::c_void,
        a1: *mut Position,
        a2: *mut i32,
        a3: *mut i32,
        a4: *mut i32,
    ) {
        unsafe {
            let e = &*(*self.arrow).edit;
            let v = super::viewport(e);
            crate::cursor::plines::reovim_getvcol(a0, a1, a2, a3, a4, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn cell_width(
        &self,
        a0: *mut core::ffi::c_void,
        a1: *mut u8,
        a2: i32,
    ) -> i32 {
        unsafe {
            let e = &*(*self.arrow).edit;
            let v = super::viewport(e);
            crate::cursor::plines::reovim_win_chartabsize(a0, a1, a2, (*v).text)
        }
    }
}
