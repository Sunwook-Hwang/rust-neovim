//! Mapping selection borrows typeahead storage; expression callbacks may replace mappings.
use super::{buffer, mapping, state};
use core::{ffi::CStr, ptr};

pub(crate) const BEEP_FLAGS: u32 = 64;
#[repr(C)]
pub struct MappingReaderHost(pub u8);
const RECURSIVE_ERROR_TEXT: *const u8 = c"E223: Recursive mapping".as_ptr().cast();
#[allow(unused)]
pub(crate) mod mr_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn buffers() -> *const buffer::BufferHost {
        &raw const super::buffer::retired::reovim_input_buffer_host
    }
    #[inline(always)]
    pub(crate) fn mappings() -> *const mapping::MappingHost {
        &raw const super::mapping::retired::reovim_mapping_host
    }
    #[inline(always)]
    pub(crate) fn no_zero_mapping() -> *const i32 {
        (&raw const crate::startup::globals_retired::no_zero_mapping).cast()
    }
    #[inline(always)]
    pub(crate) fn paste() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_paste).cast()
    }
    #[inline(always)]
    pub(crate) fn language_remap() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_lrm).cast()
    }
    #[inline(always)]
    pub(crate) fn busy() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::vgetc_busy).cast()
    }
    #[inline(always)]
    pub(crate) fn maximum_depth() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_mmd).cast()
    }
    #[inline(always)]
    pub(crate) fn collect() -> *mut bool {
        (&raw mut crate::startup::globals_retired::may_garbage_collect).cast()
    }
    #[inline(always)]
    pub(crate) fn did_error() -> *const i32 {
        (&raw const crate::startup::globals_retired::did_emsg).cast()
    }
    #[inline(always)]
    pub(crate) fn message_didout() -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didout).cast()
    }
    #[inline(always)]
    pub(crate) fn message_row() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_row).cast()
    }
    #[inline(always)]
    pub(crate) fn command_row() -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdline_row).cast()
    }
    #[inline(always)]
    pub(crate) fn error_silent() -> *const i32 {
        (&raw const crate::startup::globals_retired::emsg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn recursive_error_text() -> *const u8 {
        RECURSIVE_ERROR_TEXT
    }
}
impl MappingReaderHost {
    #[inline]
    pub(crate) unsafe fn compose(
        &self,
        first: *const u8,
        second: *const u8,
        state: *mut i32,
    ) -> bool {
        unsafe {
            crate::grapheme::reovim_composinglike(
                first,
                second,
                state,
                (*mr_hf::mappings()).grapheme_break(),
                *(*mr_hf::mappings()).arabic_shape() != 0
                    && *(*mr_hf::mappings()).terminal_bidi() == 0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn recursive_error(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            {
                crate::message::reovim_emsg(
                    crate::input::prompt::prompt_hf::translate(mr_hf::recursive_error_text()),
                    m,
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn redraw_command_line(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::completion::reovim_redrawcmdline((*m).options())
        }
    }
    #[inline]
    pub(crate) unsafe fn redraw_command(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::completion::reovim_redrawcmd((*m).options())
        }
    }
    #[inline]
    pub(crate) unsafe fn beep(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(BEEP_FLAGS)
        }
    }
}

use crate::ffi::libc_ext::strncmp;

/// Apply the language map under the same typing/mapping conditions as LANGMAP_ADJUST.
/// # Safety
/// Hosts borrow live native input state and language tables.
pub unsafe fn language(character: i32, condition: bool, _h: &MappingReaderHost) -> i32 {
    unsafe {
        let _b = &*mr_hf::buffers();
        let m = &*mr_hf::mappings();
        if **m.language_option() == 0
            || !condition
            || (*mr_hf::language_remap() == 0
                && if *mr_hf::busy() != 0 {
                    (*crate::input::buffer::buffer_hf::type_buffer()).mapped != 0
                } else {
                    !*crate::input::buffer::buffer_hf::key_typed()
                })
            || *crate::input::buffer::buffer_hf::key_stuffed() != 0
            || character < 0
        {
            return character;
        }
        if character < 256 {
            *m.language_characters().add(character as usize) as i32
        } else {
            mapping::reovim_langmap_adjust_mb(character, mr_hf::mappings())
        }
    }
}

/// Typed keys decoded once per mapping lookup (RS-059): the `K_SPECIAL` state machine, merged
/// modifiers and 'langmap' give the same result for every candidate map.
struct TypedKeys {
    /// `decoded[i]` is the decoded key at typeahead position `i + 1`.
    decoded: Vec<i32>,
    special: i32,
    modifiers: i32,
}

impl TypedKeys {
    /// # Safety
    /// `bytes` holds at least `index + 1` live typeahead bytes.
    unsafe fn at(&mut self, index: usize, bytes: *const u8, h: &MappingReaderHost) -> i32 {
        // SAFETY: the caller keeps `index` below the typeahead length.
        unsafe {
            while self.decoded.len() < index {
                let mut character = *bytes.add(self.decoded.len() + 1) as i32;
                if self.special > 0 {
                    if self.special == 2 && character == 252 {
                        self.modifiers = 1;
                    } else if self.special == 1 && self.modifiers == 1 {
                        self.modifiers = character;
                    }
                    self.special -= 1;
                } else {
                    if character == 128 {
                        self.special = 2;
                    } else if buffer::reovim_merge_modifiers(
                        character,
                        &mut self.modifiers,
                        mr_hf::buffers(),
                    ) == character
                    {
                        character = language(character, true, h);
                    }
                    self.modifiers = 0;
                }
                self.decoded.push(character);
            }
            self.decoded[index - 1]
        }
    }
}

/// # Safety
/// Native callers provide live typeahead, key/depth pointers and mapping storage.
pub unsafe extern "C" fn reovim_handle_mapping(
    key_length: *mut i32,
    timed_out: *const bool,
    depth: *mut i32,
    host: *const MappingReaderHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let b = &*mr_hf::buffers();
        let t = crate::input::buffer::buffer_hf::type_buffer();
        let mode = *crate::input::state::state_hf::mode();
        let real_mode = state::reovim_get_real_state(crate::input::buffer::buffer_hf::state());
        let bytes = (*t).bytes.add((*t).offset as usize);
        let plug = (*t).length >= 3 && *bytes == 128 && *bytes.add(1) == 253 && *bytes.add(2) == 83;
        let mut first = *bytes as i32;
        let mut keylen = *key_length;
        let mut selected: *mut mapping::MapBlock = ptr::null_mut();
        let mut best_length = 0;
        let mut maximum_match = 0;
        if *crate::input::buffer::buffer_hf::no_mapping() == 0
            && (*mr_hf::no_zero_mapping() == 0 || first != b'0' as i32)
            && ((*t).mapped == 0 || plug || *(*t).noremap.add((*t).offset as usize) & 5 == 0)
            && !(*mr_hf::paste() != 0 && mode & 24 != 0)
            && !(mode == 0x2001 && (first == 13 || first == 32))
            && mode != 0x3000
            && !buffer::reovim_at_ins_compl_key(mr_hf::buffers())
        {
            let initial_special = if first == 128 { 2 } else { 0 };
            if initial_special == 0 {
                first = language(first, mode & 24 == 0 && real_mode != 64, h);
            }
            let mut entry =
                mapping::reovim_get_buf_maphash_list(real_mode, first, mr_hf::mappings());
            let mut global = mapping::reovim_get_maphash_list(real_mode, first, mr_hf::mappings());
            if entry.is_null() {
                entry = global;
                global = ptr::null_mut();
            }
            let mut best: *mut mapping::MapBlock = ptr::null_mut();
            // RS-059: the typed keys decode the same way for every candidate map, so decode
            // each position once, on first use, and compare candidates against the cache.
            let mut typed = TypedKeys {
                decoded: Vec::new(),
                special: initial_special,
                modifiers: 0,
            };
            while !entry.is_null() {
                if *(*entry).keys as i32 == first
                    && (*entry).mode & real_mode != 0
                    && ((*entry).mode & 32 == 0 || (*t).mapped == 0)
                {
                    let mut matched = 1;
                    while matched < (*t).length {
                        let character = typed.at(matched as usize, bytes, h);
                        if *(*entry).keys.add(matched as usize) as i32 != character {
                            break;
                        }
                        matched += 1;
                    }
                    // ASCII lead bytes cannot exceed a nonempty decoded cluster.
                    // Keep escaped/non-ASCII mapping and composing checks intact.
                    if !(0..128).contains(&first) {
                        let mut mapping_keys = (*entry).keys.cast_const();
                        let mut decoded = [0u8; 6];
                        let unescaped = crate::text_unicode::reovim_text_mb_unescape(
                            &mut mapping_keys,
                            decoded.as_mut_ptr(),
                            128,
                            254,
                            88,
                        );
                        if !unescaped.is_null()
                            && crate::grapheme::reovim_utf_byte2len(first)
                                > crate::grapheme::cluster_from_length_with::<false>(
                                    unescaped,
                                    usize::MAX,
                                    crate::utf8::byte_length(unescaped, usize::MAX),
                                    |first, second, state| h.compose(first, second, state),
                                )
                        {
                            matched = 0;
                        }
                    }
                    keylen = (*entry).key_length;
                    if matched == keylen || (matched == (*t).length && (*t).length < keylen) {
                        let noremap = (*t).noremap.add((*t).offset as usize);
                        let script_allowed = *noremap != 2
                            || (*(*entry).keys == 128
                                && *(*entry).keys.add(1) == 253
                                && *(*entry).keys.add(2) == 82);
                        let mut remappable = true;
                        if script_allowed {
                            for index in 0..matched {
                                if *noremap.add(index as usize) & 5 != 0 {
                                    remappable = false;
                                    break;
                                }
                            }
                        }
                        if script_allowed && (plug || remappable) {
                            if keylen > (*t).length {
                                if !*timed_out && (best.is_null() || (*best).nowait == 0) {
                                    keylen = -2;
                                    selected = entry;
                                    break;
                                }
                            } else if keylen > best_length
                                || (keylen == best_length
                                    && !best.is_null()
                                    && (*best).mode & 32 == 0
                                    && (*entry).mode & 32 != 0)
                            {
                                best = entry;
                                best_length = keylen;
                            }
                        }
                    } else {
                        maximum_match = maximum_match.max(matched);
                    }
                }
                if (*entry).next.is_null() {
                    entry = global;
                    global = ptr::null_mut();
                } else {
                    entry = (*entry).next;
                }
            }
            if keylen != -2 && !best.is_null() {
                selected = best;
                keylen = best_length;
            }
        }
        if (selected.is_null() || maximum_match > best_length) && keylen != -2 {
            if *crate::input::buffer::buffer_hf::no_mapping() == 0
                || *crate::input::buffer::buffer_hf::allow_keys() != 0
            {
                if first == 128 && ((*t).length < 2 || (*bytes.add(1) == 252 && (*t).length < 4)) {
                    keylen = -1;
                } else {
                    keylen =
                        buffer::reovim_check_simplify_modifier(maximum_match + 1, mr_hf::buffers());
                    if keylen < 0 {
                        return 0;
                    }
                }
            } else {
                keylen = 0;
            }
            if keylen == 0 && selected.is_null() {
                *key_length = keylen;
                return 1;
            }
            if keylen > 0 {
                *key_length = keylen;
                return 2;
            }
            if keylen >= 0 {
                keylen = best_length;
            }
        }
        if keylen < 0 || keylen > (*t).length {
            *key_length = keylen;
            return 3;
        }
        let mapping_mode = (*selected).mode;
        if keylen > (*t).mapped && mapping_mode & 32 == 0 {
            buffer::reovim_gotchars(
                (*t).bytes.add(((*t).offset + (*t).mapped) as usize),
                (keylen - (*t).mapped) as usize,
                mr_hf::buffers(),
            );
        }
        *crate::input::buffer::buffer_hf::command_silent() = (*t).silent > 0;
        buffer::reovim_del_typebuf(keylen, 0, mr_hf::buffers());
        *depth += 1;
        if *depth as i64 >= *mr_hf::maximum_depth() {
            h.recursive_error();
            if *crate::input::state::state_hf::mode() & 8 != 0 {
                h.redraw_command_line();
            } else {
                b.set_cursor();
            }
            buffer::reovim_flush_buffers(0, mr_hf::buffers());
            *depth = 0;
            *key_length = keylen;
            return 0;
        }
        if *crate::input::buffer::buffer_hf::visual_active()
            && *crate::input::buffer::buffer_hf::visual_select()
            && mapping_mode & 2 != 0
        {
            *crate::input::buffer::buffer_hf::visual_select() = false;
            buffer::reovim_ins_typebuf(
                [128u8, 245, 88, 0].as_ptr().cast_mut(),
                -1,
                0,
                true,
                false,
                mr_hf::buffers(),
            );
        }
        // An expression can delete/redefine the selected entry. Snapshot before it runs.
        let expression = (*selected).expression != 0;
        let remap = (*selected).noremap;
        let silent = (*selected).silent != 0;
        let alternate = (*selected).alternate;
        let alternate_length = if alternate.is_null() {
            0
        } else {
            (*alternate).key_length
        };
        let mut saved_keys = ptr::null_mut();
        let mut saved_alternate = ptr::null_mut();
        let alloc = &*crate::input::buffer::buffer_hf::input();
        let mut replacement;
        if expression {
            let busy = *mr_hf::busy();
            let collect = *mr_hf::collect();
            let previous_error = *mr_hf::did_error();
            *mr_hf::busy() = 0;
            *mr_hf::collect() = false;
            saved_keys = alloc.save_string((*selected).keys, (*selected).key_length as usize);
            if !alternate.is_null() {
                saved_alternate = alloc.save_string((*alternate).keys, alternate_length as usize);
            }
            replacement = mapping::reovim_eval_map_expr(selected, 0, mr_hf::mappings());
            if replacement.is_null() || *replacement == 0 {
                if previous_error != *mr_hf::did_error() {
                    alloc.free(replacement.cast());
                    replacement = alloc.save_string([128u8, 253, 53, 0].as_ptr(), 3);
                    if *crate::input::state::state_hf::mode() & 8 != 0 {
                        *mr_hf::message_didout() = true;
                        *mr_hf::message_row() = (*mr_hf::message_row()).max(*mr_hf::command_row());
                        h.redraw_command();
                    }
                } else if *crate::input::state::state_hf::mode() & 17 != 0 {
                    b.set_cursor();
                }
            }
            *mr_hf::busy() = busy;
            *mr_hf::collect() = collect;
        } else {
            replacement = (*selected).text;
        }
        let result = if replacement.is_null() {
            0
        } else {
            if keylen > (*t).mapped && mapping_mode & 32 != 0 {
                buffer::reovim_gotchars(
                    replacement,
                    CStr::from_ptr(replacement.cast()).to_bytes().len(),
                    mr_hf::buffers(),
                );
            }
            let (keys, other) = if expression {
                (saved_keys, saved_alternate)
            } else {
                (
                    (*selected).keys,
                    if alternate.is_null() {
                        ptr::null_mut()
                    } else {
                        (*alternate).keys
                    },
                )
            };
            let noremap = if remap != 0 {
                remap
            } else if strncmp(replacement.cast(), keys.cast(), keylen as usize) == 0
                || (!other.is_null()
                    && strncmp(replacement.cast(), other.cast(), alternate_length as usize) == 0)
            {
                -3
            } else {
                0
            };
            let result = buffer::reovim_ins_typebuf(
                replacement,
                noremap,
                0,
                true,
                *crate::input::buffer::buffer_hf::command_silent() || silent,
                mr_hf::buffers(),
            );
            if expression {
                alloc.free(replacement.cast());
            }
            result
        };
        alloc.free(saved_keys.cast());
        alloc.free(saved_alternate.cast());
        *key_length = keylen;
        if result == 0 { 0 } else { 2 }
    }
}

/// # Safety
/// Host script index remains live during the call.
pub unsafe extern "C" fn reovim_using_script(_host: *const MappingReaderHost) -> i32 {
    unsafe { i32::from(*crate::input::buffer::buffer_hf::current_script() >= 0) }
}

/// # Safety
/// Host input state and beep service satisfy the original getchar contract.
pub unsafe extern "C" fn reovim_beep_flush(host: *const MappingReaderHost) {
    unsafe {
        let h = &*host;
        if *mr_hf::error_silent() == 0 {
            buffer::reovim_flush_buffers(0, mr_hf::buffers());
            h.beep();
        }
    }
}

pub(crate) const VIEW_WIDTH: usize = 504;
pub(crate) const CURSOR_LINE_ROW: usize = 592;
pub(crate) const WRAP: usize = 1108;
pub(crate) const SHOW_COLUMNS: i32 = 10;
#[repr(C)]
pub struct ReaderHost(pub u8);
#[allow(unused)]
pub(crate) mod rh_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn mapping() -> *const MappingReaderHost {
        &raw const super::buffer::retired::reovim_mapping_reader_host
    }
    #[inline(always)]
    pub(crate) fn os() -> *const crate::input::os::OsHost {
        &raw const crate::input::os::retired::reovim_os_input_host
    }
    #[inline(always)]
    pub(crate) fn insert_ui() -> *const crate::input::edit::ui::InsertUiHost {
        &raw const crate::input::edit::retired::reovim_insert_ui_host
    }
    #[inline(always)]
    pub(crate) fn normal_busy() -> *const i32 {
        (&raw const crate::startup::globals_retired::ex_normal_busy).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn was_empty() -> *mut bool {
        (&raw mut crate::startup::globals_retired::typebuf_was_empty).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn autoindent() -> *const bool {
        (&raw const crate::startup::globals_retired::did_ai).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn mode_displayed() -> *const bool {
        (&raw const crate::startup::globals_retired::mode_displayed).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn timeout() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_timeout).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn terminal_timeout() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ttimeout).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn timeout_length() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_tm).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn terminal_timeout_length() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_ttm).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn command_window() -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn previous_normal_key() -> *mut i32 {
        &raw mut super::buffer::retired::reovim_reader_previous_normal_key
    }
    #[inline(always)]
    pub(crate) fn pending_exmode() -> *const bool {
        (&raw const crate::startup::globals_retired::pending_exmode_active).cast()
    }
    #[inline(always)]
    pub(crate) fn exmode() -> *mut bool {
        (&raw mut crate::startup::globals_retired::exmode_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn lazy_redraw() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_lz).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn command_star() -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdline_star).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn show_mode() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_smd).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn redraw_command() -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>()
    }
}
impl ReaderHost {
    #[inline]
    pub(crate) unsafe fn push_show(&self) {
        unsafe {
            crate::value::normal_mode::showcmd::reovim_push_showcmd(
                crate::input::hosts::normal_mode(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn pop_show(&self) {
        unsafe {
            crate::value::normal_mode::showcmd::reovim_pop_showcmd(
                crate::input::hosts::normal_mode(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn hide_mode(&self, force: bool) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::upcalls_l6_screen::reovim_upcall_l6s_unshowmode(force)
        }
    }
    #[inline]
    pub(crate) unsafe fn display_mode(&self) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::upcalls_l6_screen::reovim_upcall_l6s_showmode()
        }
    }
    #[inline]
    pub(crate) unsafe fn command_active(&self) -> bool {
        unsafe {
            {
                let line = crate::completion::boundary::reovim_get_cmdline_info(
                    &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
                );
                !(*(line
                    .cast::<u8>()
                    .add(*(*crate::host_tables::option()).cmdline_offsets())
                    .cast::<*mut u8>()))
                .is_null()
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn put_command(&self, character: i8, shift: bool) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::completion::reovim_putcmdline(character, shift, (*m).options())
        }
    }
    #[inline]
    pub(crate) unsafe fn unput_command(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::completion::reovim_unputcmdline((*m).options())
        }
    }
}

unsafe fn window(_h: &ReaderHost) -> *mut u8 {
    unsafe { *crate::input::buffer::buffer_hf::current_window() as *mut u8 }
}
unsafe fn column(h: &ReaderHost) -> *mut i32 {
    unsafe { window(h).add(crate::input::edit::ui::COLUMN).cast() }
}
unsafe fn row(h: &ReaderHost) -> *mut i32 {
    unsafe { window(h).add(crate::input::edit::ui::ROW).cast() }
}

// Keep viewport/CharsizeArg primitives with their window owner, but own the
// temporary escape-position traversal and cursor restoration in Rust.
unsafe fn escape_position(h: &ReaderHost) -> (i32, i32) {
    unsafe {
        let arrow = &crate::input::edit::retired::reovim_insert_arrow_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        crate::input::edit::ui::validate_cursor(*crate::input::buffer::buffer_hf::current_window());
        let old_column = *column(h);
        let old_row = *row(h);
        let cursor = (*crate::input::buffer::buffer_hf::current_window() as *mut u8)
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast::<crate::value::mbyte::Position>();
        if (*cursor).col != 0 {
            let mut correction = 0;
            if *column(h) > 0 {
                let line = super::edit::arrow::current_line(arrow);
                let mut tail = line.add((*cursor).col as usize);
                while matches!(*tail, b' ' | b'\t') {
                    tail = tail.add(1);
                }
                if *rh_hf::autoindent() && *tail == 0 {
                    *column(h) = 0;
                    let end = line.add((*cursor).col as usize);
                    let mut context: super::edit::text::CharacterSizeContext = core::mem::zeroed();
                    let raw = ptr::addr_of_mut!(context).cast();
                    let sizes = &crate::cursor::retired::reovim_cursor_host;
                    let typ = sizes.init_size(
                        raw,
                        *crate::input::buffer::buffer_hf::current_window(),
                        (*cursor).line,
                        line,
                    );
                    let mut info = crate::render::char_info(line);
                    let mut virtual_column = 0;
                    while info.ptr < end {
                        if !matches!(info.chr.value, 32 | 9) {
                            *column(h) = virtual_column;
                        }
                        virtual_column += sizes
                            .char_size(typ, virtual_column, info.ptr, info.chr.value, raw)
                            .width;
                        let next = info.ptr.add(info.chr.len as usize);
                        info = if *next < 128 {
                            crate::render::char_info(next)
                        } else {
                            crate::render::reovim_utfc_next_direct(
                                info,
                                crate::grapheme::utf8proc_grapheme_break_stateful,
                                crate::value::mbyte::MbyteHost::arabic_shaping(),
                            )
                        };
                    }
                    let width = *window(h).add(VIEW_WIDTH).cast::<i32>();
                    *row(h) = *window(h).add(CURSOR_LINE_ROW).cast::<i32>() + *column(h) / width;
                    *column(h) %= width;
                    *column(h) +=
                        h.column_offset(*crate::input::buffer::buffer_hf::current_window());
                } else {
                    *column(h) -= 1;
                    correction = (*cursor).col - 1;
                }
            } else if *window(h).add(WRAP).cast::<i32>() != 0 && *row(h) != 0 {
                *row(h) -= 1;
                *column(h) = *window(h).add(VIEW_WIDTH).cast::<i32>() - 1;
                correction = (*cursor).col - 1;
            }
            if correction > 0 && *column(h) > 0 {
                let line = super::edit::arrow::current_line(arrow);
                correction -= crate::value::mbyte::reovim_utf_head_off(
                    line,
                    line.add(correction as usize),
                    crate::input::edit::edit_hf::mbyte(),
                );
                if crate::value::mbyte::ptr2cells_direct(line.add(correction as usize)) > 1 {
                    *column(h) -= 1;
                }
            }
        }
        b.set_cursor();
        b.flush_ui();
        let result = (*column(h), *row(h));
        *column(h) = old_column;
        *row(h) = old_row;
        result
    }
}

/// # Safety
/// Native input state is borrowed for the call; services may reenter and replace
/// typeahead or the current buffer/window. Storage is re-read after those calls.
pub unsafe extern "C" fn reovim_vgetorpeek(advance: bool, host: *const ReaderHost) -> i32 {
    unsafe {
        let h = &*host;
        let mapping = &*rh_hf::mapping();
        let b = &*mr_hf::buffers();
        let t = crate::input::buffer::buffer_hf::type_buffer();
        let state = &*crate::input::buffer::buffer_hf::state();
        let os = &*rh_hf::os();
        let ui = &*rh_hf::insert_ui();
        if *mr_hf::busy() > 0 && *rh_hf::normal_busy() == 0 {
            return 0;
        }
        *mr_hf::busy() += 1;
        if advance {
            *crate::input::buffer::buffer_hf::key_stuffed().cast_mut() = 0;
            *rh_hf::was_empty() = false;
        }
        buffer::reovim_init_typebuf(b);
        buffer::reovim_start_stuff(b);
        buffer::reovim_check_end_reg_executing(advance, b);
        let mut timed_out = false;
        let mut depth = 0;
        let mut mode_deleted = false;
        let mut character;
        loop {
            character = if *crate::input::buffer::buffer_hf::noflush_character() != 0 {
                let result = *crate::input::buffer::buffer_hf::noflush_character();
                if advance {
                    *crate::input::buffer::buffer_hf::noflush_character() = 0;
                }
                result
            } else {
                buffer::reovim_read_readbuffers(advance, b)
            };
            if character != 0 && !*crate::input::state::state_hf::interrupted() {
                if advance {
                    *crate::input::buffer::buffer_hf::key_stuffed().cast_mut() = 1;
                }
                if (*t).no_abbreviation == 0 {
                    (*t).no_abbreviation = 1;
                }
            } else {
                loop {
                    buffer::reovim_check_end_reg_executing(advance, b);
                    if (*t).mapped != 0 {
                        super::os::reovim_line_breakcheck(os);
                    } else {
                        let local_control = *(*(*mr_hf::mappings()).current_buffer() as *mut u8)
                            .add(super::os::BUFFER_MAPPED_OFFSET)
                            .cast::<i32>();
                        if (*super::os::os_hf::mapped_control_c() | local_control)
                            & state::reovim_get_real_state(crate::input::buffer::buffer_hf::state())
                            != 0
                        {
                            *super::os::os_hf::interrupt_control_c() = false;
                        }
                        super::os::reovim_os_breakcheck(os);
                        *super::os::os_hf::interrupt_control_c() = true;
                    }
                    let mut key_length = 0;
                    if *crate::input::state::state_hf::interrupted() {
                        character = buffer::reovim_inchar((*t).bytes, (*t).capacity - 1, 0, b);
                        character = if (character != 0 || (*t).mapped != 0)
                            && *crate::input::state::state_hf::mode() & 24 != 0
                        {
                            27
                        } else {
                            3
                        };
                        buffer::reovim_flush_buffers(2, b);
                        if advance {
                            *(*t).bytes = character as u8;
                            buffer::reovim_gotchars((*t).bytes, 1, b);
                        }
                        *crate::input::buffer::buffer_hf::command_silent() = false;
                        break;
                    }
                    if (*t).length > 0 {
                        match reovim_handle_mapping(
                            &mut key_length,
                            &timed_out,
                            &mut depth,
                            mapping,
                        ) {
                            2 => continue,
                            0 => {
                                character = -1;
                                break;
                            }
                            1 => {
                                character = *(*t).bytes.add((*t).offset as usize) as i32;
                                if advance {
                                    *crate::input::buffer::buffer_hf::command_silent() =
                                        (*t).silent > 0;
                                    *crate::input::buffer::buffer_hf::key_typed().cast_mut() =
                                        (*t).mapped == 0;
                                    if (*t).mapped == 0 {
                                        buffer::reovim_gotchars(
                                            (*t).bytes.add((*t).offset as usize),
                                            1,
                                            b,
                                        );
                                    }
                                    *crate::input::buffer::buffer_hf::key_noremap().cast_mut() =
                                        *(*t).noremap.add((*t).offset as usize) as i32;
                                    buffer::reovim_del_typebuf(1, 0, b);
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                    character = 0;
                    let mut new_column = *column(h);
                    let mut new_row = *row(h);
                    if advance
                        && (*t).length == 1
                        && *(*t).bytes.add((*t).offset as usize) == 27
                        && *crate::input::buffer::buffer_hf::no_mapping() == 0
                        && *rh_hf::normal_busy() == 0
                        && (*t).mapped == 0
                        && *crate::input::state::state_hf::mode() & 16 != 0
                        && (*rh_hf::timeout() != 0
                            || (key_length == -1 && *rh_hf::terminal_timeout() != 0))
                    {
                        character = buffer::reovim_inchar(
                            (*t).bytes.add(((*t).offset + (*t).length) as usize),
                            3,
                            25,
                            b,
                        );
                        if character == 0 {
                            if *rh_hf::mode_displayed() {
                                h.hide_mode(true);
                                mode_deleted = true;
                            }
                            (new_column, new_row) = escape_position(h);
                        }
                    }
                    if character < 0 {
                        continue;
                    }
                    for index in 1..=character {
                        *(*t).noremap.add(((*t).offset + index) as usize) = 0;
                    }
                    (*t).length += character;
                    if (*t).length >= (*t).mapped + crate::input::buffer::MAX_MAPPING {
                        timed_out = true;
                        continue;
                    }
                    if *rh_hf::normal_busy() > 0 {
                        if (*t).length > 0 {
                            timed_out = true;
                            continue;
                        }
                        character = if *crate::input::state::state_hf::mode() & 8 != 0
                            || (*rh_hf::command_window() > 0 && *rh_hf::previous_normal_key() == 27)
                        {
                            3
                        } else {
                            27
                        };
                        *rh_hf::previous_normal_key() = character;
                        if advance {
                            *rh_hf::was_empty() = true;
                        }
                        if *rh_hf::pending_exmode() {
                            *rh_hf::exmode() = true;
                        }
                        (*t).no_abbreviation = 0;
                        break;
                    }
                    if (*crate::input::state::state_hf::mode() & 16 != 0
                        || *rh_hf::lazy_redraw() != 0)
                        && *crate::input::state::state_hf::mode() & 8 == 0
                        && advance
                        && *((&raw const crate::startup::globals_retired::must_redraw)
                            .cast::<i32>())
                            != 0
                        && !*crate::input::state::state_hf::wait_return()
                    {
                        crate::input::edit::redraw::screen();
                        b.set_cursor();
                    }
                    let mut show_index = 0;
                    let mut partial = false;
                    if (*t).length > 0 && advance && !*rh_hf::exmode() {
                        if (*crate::input::state::state_hf::mode() & 17 != 0
                            || *crate::input::state::state_hf::mode() == 32)
                            && *crate::input::state::state_hf::mode() != 0x2001
                        {
                            let tail = (*t).bytes.add(((*t).offset + (*t).length - 1) as usize);
                            if *crate::input::state::state_hf::mode() & 16 != 0
                                && crate::value::expression::text::reovim_ptr2cells((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>(), tail)
                                    == 1
                            {
                                super::edit::ui::reovim_edit_putchar(*tail as i32, false, ui);
                                b.set_cursor();
                                partial = true;
                            }
                            let old_column = *column(h);
                            let old_row = *row(h);
                            *column(h) = new_column;
                            *row(h) = new_row;
                            h.push_show();
                            if (*t).length > SHOW_COLUMNS {
                                show_index = (*t).length - SHOW_COLUMNS;
                            }
                            while show_index < (*t).length {
                                let byte = *(*t).bytes.add(((*t).offset + show_index) as usize);
                                show_index += 1;
                                buffer::reovim_add_byte_to_showcmd(byte, b);
                            }
                            *column(h) = old_column;
                            *row(h) = old_row;
                        }
                        if *crate::input::state::state_hf::mode() & 8 != 0
                            && h.command_active()
                            && *rh_hf::command_star() == 0
                        {
                            let tail = (*t).bytes.add(((*t).offset + (*t).length - 1) as usize);
                            if crate::value::expression::text::reovim_ptr2cells((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>(), tail)
                                == 1
                                && *tail < 128
                            {
                                h.put_command(*tail as i8, false);
                                partial = true;
                            }
                        }
                    }
                    if (*t).length == 0 {
                        timed_out = false;
                    }
                    let wait = if !advance {
                        0
                    } else if (*t).length == 0
                        || !(*rh_hf::timeout() != 0
                            || (*rh_hf::terminal_timeout() != 0 && key_length == -1))
                    {
                        -1
                    } else if key_length == -1 && *rh_hf::terminal_timeout_length() >= 0 {
                        *rh_hf::terminal_timeout_length() as i32
                    } else {
                        *rh_hf::timeout_length() as i32
                    };
                    let waiting_length = (*t).length;
                    character = buffer::reovim_inchar(
                        (*t).bytes.add(((*t).offset + (*t).length) as usize),
                        (*t).capacity - (*t).offset - (*t).length - 1,
                        wait as isize,
                        b,
                    );
                    if show_index != 0 {
                        h.pop_show();
                    }
                    if partial {
                        if *crate::input::state::state_hf::mode() & 16 != 0 {
                            super::edit::ui::reovim_edit_unputchar(ui);
                        }
                        if *crate::input::state::state_hf::mode() & 8 != 0 && h.command_active() {
                            h.unput_command();
                        } else {
                            b.set_cursor();
                        }
                    }
                    if character < 0 {
                        continue;
                    }
                    if character == 0 {
                        if !advance {
                            break;
                        }
                        if waiting_length > 0 {
                            timed_out = true;
                            continue;
                        }
                    } else {
                        while *(*t).bytes.add(((*t).offset + (*t).length) as usize) != 0 {
                            *(*t).noremap.add(((*t).offset + (*t).length) as usize) = 0;
                            (*t).length += 1;
                        }
                    }
                }
            }
            if character >= 0 && (!advance || character != 0) {
                break;
            }
        }
        if advance
            && *rh_hf::show_mode() != 0
            && *crate::input::buffer::buffer_hf::message_silent() == 0
            && *crate::input::state::state_hf::mode() & 16 != 0
        {
            if character == 27
                && !mode_deleted
                && *crate::input::buffer::buffer_hf::no_mapping() == 0
                && *rh_hf::mode_displayed()
            {
                if (*t).length != 0 && !*crate::input::buffer::buffer_hf::key_typed() {
                    *rh_hf::redraw_command() = true;
                } else {
                    h.hide_mode(false);
                }
            } else if character != 27 && mode_deleted {
                if (*t).length != 0 && !*crate::input::buffer::buffer_hf::key_typed() {
                    *rh_hf::redraw_command() = true;
                } else {
                    h.display_mode();
                }
            }
        }
        if timed_out && character == 27 {
            buffer::reovim_gotchars_ignore(b);
        }
        *mr_hf::busy() -= 1;
        character
    }
}

impl ReaderHost {
    #[inline]
    pub(crate) unsafe fn column_offset(&self, a0: *mut core::ffi::c_void) -> i32 {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_win_col_off(a0, v)
        }
    }
}
