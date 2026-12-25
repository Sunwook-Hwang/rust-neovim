//! Mapping selection borrows typeahead storage; expression callbacks may replace mappings.
use super::{buffer, mapping, state};
use crate::cursor::{
    curbuf, curwin, ptr2cells_slice, win_read, win_write, with_buf_line, with_buf_line_cstr,
    with_line_walker,
};
use crate::value::mbyte::Position;
use core::{ffi::CStr, ptr};
use reovim_base::key_input::{self, MAX_MAPPING};
use reovim_base::key_text::merge_ctrl_modifiers;
use reovim_base::live_state::{MappingOff, mode_state};
use reovim_state::typed_refs::{WindowRef, win};

pub(crate) const BEEP_FLAGS: u32 = 64;
#[inline]
pub(crate) fn compose(first: &core::ffi::CStr, second: &core::ffi::CStr, state: &mut i32) -> bool {
    // SAFETY: `first` and `second` are NUL-terminated UTF-8 strings; grapheme globals are live.
    unsafe {
        crate::grapheme::reovim_composinglike(
            first.as_ptr().cast(),
            second.as_ptr().cast(),
            state,
            super::mapping::host::grapheme_break(),
            reovim_base::live_state::arabic_shaping(),
        )
    }
}
#[inline]
pub(crate) fn recursive_error() {
    crate::message::emsg_cstr(c"E223: Recursive mapping");
}
pub(crate) use crate::completion::reovim_redrawcmd as redraw_command;
pub(crate) use crate::completion::reovim_redrawcmdline as redraw_command_line;
#[inline]
pub(crate) fn beep() {
    crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(BEEP_FLAGS)
}

/// Pure Safe Rust equivalent of C `strncmp(a, b, n) == 0` on NUL-terminated byte slices.
fn cstr_prefix_eq(a: &[u8], b: &[u8], n: usize) -> bool {
    let a_len = a.len().min(n);
    let b_len = b.len().min(n);
    a_len == b_len && a[..a_len] == b[..b_len]
}

/// Apply the language map under the same typing/mapping conditions as LANGMAP_ADJUST.
pub fn language(character: i32, condition: bool) -> i32 {
    if reovim_base::option_values::LANGMAP.first_byte() == 0
        || !condition
        || (!reovim_base::option_values::LANGREMAP.get()
            && if reovim_base::editor_globals::vgetc_busy() != 0 {
                buffer::reovim_typebuf_maplen() != 0
            } else {
                !reovim_base::editor_globals::key_typed()
            })
        || reovim_base::editor_globals::key_stuffed()
        || character < 0
    {
        return character;
    }
    if character < 256 {
        i32::from(reovim_base::editor_globals::langmap_mapchar(
            character as u8,
        ))
    } else {
        mapping::reovim_langmap_adjust_mb(character)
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
    fn at(&mut self, index: usize, bytes: &[u8]) -> i32 {
        while self.decoded.len() < index {
            let mut character = bytes[self.decoded.len() + 1] as i32;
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
                } else if merge_ctrl_modifiers(character, &mut self.modifiers) == character {
                    character = language(character, true);
                }
                self.modifiers = 0;
            }
            self.decoded.push(character);
        }
        self.decoded[index - 1]
    }
}

/// The start of the typeahead: enough to compare any mapping with, however much text waits.
struct FirstKeys {
    bytes: [u8; Self::SIZE],
    flags: [u8; Self::SIZE],
    /// Length of all the typeahead.
    length: i32,
    mapped: i32,
    silent: bool,
}

impl FirstKeys {
    const SIZE: usize = 64;

    fn read() -> Self {
        key_input::with(|keys| {
            let typeahead = &keys.typeahead;
            let (text, flags) = (typeahead.text(), typeahead.flags());
            let (bytes, flags) = match (text.first_chunk(), flags.first_chunk()) {
                (Some(bytes), Some(flags)) => (*bytes, *flags),
                _ => {
                    let mut first = ([0; Self::SIZE], [0; Self::SIZE]);
                    first.0[..text.len()].copy_from_slice(text);
                    first.1[..flags.len()].copy_from_slice(flags);
                    first
                }
            };
            Self {
                bytes,
                flags,
                length: typeahead.len(),
                mapped: typeahead.mapped(),
                silent: typeahead.is_silent(),
            }
        })
    }

    /// How many bytes of the typeahead are in `bytes`.
    fn known(&self) -> usize {
        Self::SIZE.min(self.length as usize)
    }
}

const _: () = assert!(FirstKeys::SIZE > MAX_MAPPING as usize);

/// # Safety
/// The lists of mappings are valid; an expression mapping may change them.
unsafe fn handle_mapping(
    waiting: &FirstKeys,
    key_length: &mut i32,
    timed_out: bool,
    depth: &mut i32,
) -> i32 {
    unsafe {
        let mode = mode_state();
        let real_mode = state::reovim_get_real_state();
        let bytes = &waiting.bytes[..waiting.known()];
        let plug = bytes.starts_with(&[128, 253, 83]);
        let mut first = i32::from(waiting.bytes[0]);
        let mut keylen = *key_length;
        let mut selected: *mut mapping::MapBlock = ptr::null_mut();
        let mut best_length = 0;
        let mut maximum_match = 0;
        if !MappingOff::is_active()
            && (reovim_base::editor_globals::no_zero_mapping() == 0 || first != b'0' as i32)
            && (waiting.mapped == 0 || plug || waiting.flags[0] & 5 == 0)
            && !(reovim_base::option_values::PASTE.get() && mode & 24 != 0)
            && !(mode == 0x2001 && (first == 13 || first == 32))
            && mode != 0x3000
            && !buffer::reovim_at_ins_compl_key()
        {
            let initial_special = if first == 128 { 2 } else { 0 };
            if initial_special == 0 {
                first = language(first, mode & 24 == 0 && real_mode != 64);
            }
            let mut entry = mapping::reovim_get_buf_maphash_list(real_mode, first);
            let mut global = mapping::reovim_get_maphash_list(real_mode, first);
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
                    && ((*entry).mode & 32 == 0 || waiting.mapped == 0)
                {
                    let mut matched = 1;
                    while (matched as usize) < bytes.len() {
                        let character = typed.at(matched as usize, bytes);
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
                                    |first, second, state| {
                                        compose(
                                            core::ffi::CStr::from_ptr(first.cast()),
                                            core::ffi::CStr::from_ptr(second.cast()),
                                            &mut *state,
                                        )
                                    },
                                )
                        {
                            matched = 0;
                        }
                    }
                    keylen = (*entry).key_length;
                    if matched == keylen || (matched == waiting.length && matched < keylen) {
                        let script_allowed = waiting.flags[0] != 2
                            || (*(*entry).keys == 128
                                && *(*entry).keys.add(1) == 253
                                && *(*entry).keys.add(2) == 82);
                        let remappable = waiting.flags[..matched as usize]
                            .iter()
                            .all(|flag| flag & 5 == 0);
                        if script_allowed && (plug || remappable) {
                            if keylen > waiting.length {
                                if !timed_out && (best.is_null() || (*best).nowait == 0) {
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
            if !MappingOff::is_active() || reovim_base::editor_globals::allow_keys() != 0 {
                if first == 128
                    && (waiting.length < 2 || (waiting.bytes[1] == 252 && waiting.length < 4))
                {
                    keylen = -1;
                } else if bytes[0] != 128
                    && (maximum_match == 0
                        || !bytes[..bytes.len().min(maximum_match as usize + 1)].contains(&128))
                {
                    keylen = 0;
                } else {
                    keylen = buffer::reovim_check_simplify_modifier(maximum_match + 1);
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
        let (length, mapped, silent) = key_input::with(|keys| {
            let typeahead = &keys.typeahead;
            (
                typeahead.len(),
                typeahead.mapped().max(0),
                typeahead.is_silent(),
            )
        });
        if keylen < 0 || keylen > length {
            *key_length = keylen;
            return 3;
        }
        let mapping_mode = (*selected).mode;
        if keylen > mapped && mapping_mode & 32 == 0 {
            let typed = FirstKeys::read();
            buffer::record(&typed.bytes[mapped as usize..keylen as usize]);
        }
        reovim_base::editor_globals::set_cmd_silent(silent);
        buffer::delete_typeahead(keylen as usize, 0);
        *depth += 1;
        if *depth as i64 >= reovim_base::option_values::MAXMAPDEPTH.get() {
            recursive_error();
            if mode_state() & 8 != 0 {
                redraw_command_line();
            } else {
                crate::input::buffer::host::set_cursor();
            }
            buffer::reovim_flush_buffers(0);
            *depth = 0;
            *key_length = keylen;
            return 0;
        }
        if reovim_base::editor_globals::visual_active()
            && reovim_base::editor_globals::visual_select()
            && mapping_mode & 2 != 0
        {
            reovim_base::editor_globals::set_visual_select(false);
            buffer::insert_typeahead(&[128, 245, 88], -1, 0, true, false);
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
        let mut replacement;
        if expression {
            let busy = reovim_base::editor_globals::vgetc_busy();
            let collect = reovim_base::editor_globals::may_garbage_collect();
            let previous_error = reovim_base::editor_globals::did_emsg();
            reovim_base::editor_globals::set_vgetc_busy(0);
            reovim_base::editor_globals::set_may_garbage_collect(false);
            saved_keys =
                crate::input::save_string((*selected).keys, (*selected).key_length as usize);
            if !alternate.is_null() {
                saved_alternate =
                    crate::input::save_string((*alternate).keys, alternate_length as usize);
            }
            replacement = mapping::reovim_eval_map_expr(selected, 0);
            if replacement.is_null() || *replacement == 0 {
                if previous_error != reovim_base::editor_globals::did_emsg() {
                    crate::input::free(replacement.cast());
                    replacement = crate::input::save_string([128u8, 253, 53, 0].as_ptr(), 3);
                    if mode_state() & 8 != 0 {
                        reovim_base::editor_globals::set_msg_didout(true);
                        reovim_base::editor_globals::set_msg_row(
                            (reovim_base::editor_globals::msg_row())
                                .max(reovim_base::editor_globals::cmdline_row()),
                        );
                        redraw_command();
                    }
                } else if mode_state() & 17 != 0 {
                    crate::input::buffer::host::set_cursor();
                }
            }
            reovim_base::editor_globals::set_vgetc_busy(busy);
            reovim_base::editor_globals::set_may_garbage_collect(collect);
        } else {
            replacement = (*selected).text;
        }
        let inserted = if replacement.is_null() {
            false
        } else {
            let typed = keylen > buffer::reovim_typebuf_maplen();
            if typed && mapping_mode & 32 != 0 {
                buffer::record(CStr::from_ptr(replacement.cast()).to_bytes());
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
            let repl_bytes = core::ffi::CStr::from_ptr(replacement.cast()).to_bytes();
            let keys_bytes = core::ffi::CStr::from_ptr(keys.cast()).to_bytes();
            let noremap = if remap != 0 {
                remap
            } else if cstr_prefix_eq(repl_bytes, keys_bytes, keylen as usize)
                || (!other.is_null()
                    && cstr_prefix_eq(
                        repl_bytes,
                        core::ffi::CStr::from_ptr(other.cast()).to_bytes(),
                        alternate_length as usize,
                    ))
            {
                -3
            } else {
                0
            };
            let inserted = buffer::insert_typeahead(
                repl_bytes,
                noremap,
                0,
                true,
                reovim_base::editor_globals::cmd_silent() || silent,
            );
            if expression {
                crate::input::free(replacement.cast());
            }
            inserted
        };
        crate::input::free(saved_keys.cast());
        crate::input::free(saved_alternate.cast());
        *key_length = keylen;
        if inserted { 2 } else { 0 }
    }
}

pub extern "C" fn reovim_using_script() -> i32 {
    i32::from(super::buffer::retired::with_getchar_state(|s| {
        s.curscript >= 0
    }))
}

/// Flush input buffers and beep unless silent.
pub extern "C" fn reovim_beep_flush() {
    if reovim_base::editor_globals::emsg_silent() == 0 {
        buffer::reovim_flush_buffers(0);
        beep();
    }
}

pub(crate) const SHOW_COLUMNS: i32 = 10;
#[allow(unused)]
pub(crate) mod rh_hf {
    use super::*;
}
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as display_mode;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_unshowmode as hide_mode;
pub(crate) use crate::value::normal_mode::showcmd::reovim_pop_showcmd as pop_show;
pub(crate) use crate::value::normal_mode::showcmd::reovim_push_showcmd as push_show;
#[inline]
pub(crate) fn command_active() -> bool {
    // SAFETY: Single-threaded editor runtime; cmdline info pointer and offset are live.
    unsafe {
        let line = crate::completion::boundary::reovim_get_cmdline_info();
        !(*(line
            .cast::<u8>()
            .add(*crate::options::host::cmdline_offsets())
            .cast::<*mut u8>()))
        .is_null()
    }
}
pub(crate) use crate::completion::reovim_putcmdline as put_command;
pub(crate) use crate::completion::reovim_unputcmdline as unput_command;

/// Where the cursor of the current window is shown (`w_wcol`, `w_wrow`).
#[derive(Clone, Copy)]
struct ScreenPosition {
    column: i32,
    row: i32,
}

fn screen_position() -> ScreenPosition {
    let window = curwin();
    ScreenPosition {
        column: win_read(window, win::WCOL),
        row: win_read(window, win::WROW),
    }
}

/// Runs `show` with the cursor shown at `at`, and puts the old position back.
fn with_screen_position(at: ScreenPosition, show: impl FnOnce()) {
    let set = |to: ScreenPosition| {
        win_write(curwin(), win::WCOL, to.column);
        win_write(curwin(), win::WROW, to.row);
    };
    let old = screen_position();
    set(at);
    show();
    set(old);
}

/// Where the cursor goes when the <Esc> that was typed ends Insert mode: one character to the
/// left, or to the last character that is not blank when autoindent put the blanks there.
fn escape_position() -> ScreenPosition {
    let window = curwin();
    crate::cursor::viewport::validate_cursor_win(window);
    let mut at = screen_position();
    let pos = reovim_base::window_cursor::cursor();
    let view_width = win_read(window, win::VIEW_WIDTH);
    let mut correction = 0;
    if pos.col != 0 && at.column > 0 {
        let blank_to_end = with_buf_line(curbuf(), pos.line, |line| {
            line.get(pos.col as usize..)
                .unwrap_or_default()
                .iter()
                .all(|byte| matches!(byte, b' ' | b'\t'))
        });
        if reovim_base::editor_globals::did_ai() && blank_to_end {
            let column = column_after_text(window, pos);
            at.row = win_read(window, win::CLINE_ROW) + column / view_width;
            at.column = column % view_width + crate::cursor::viewport::col_off(window);
        } else {
            at.column -= 1;
            correction = pos.col - 1;
        }
    } else if pos.col != 0 && win_read(window, win::WRAP) != 0 && at.row != 0 {
        at.row -= 1;
        at.column = view_width - 1;
        correction = pos.col - 1;
    }
    if correction > 0 && at.column > 0 {
        let wide = with_buf_line_cstr(curbuf(), pos.line, |line| {
            let start = correction as usize;
            let head = start - crate::value::mbyte::utf_head_off_slice(line, start);
            ptr2cells_slice(&line[head..]) > 1
        });
        if wide {
            at.column -= 1;
        }
    }
    with_screen_position(at, || {
        crate::input::buffer::host::set_cursor();
        crate::input::buffer::host::flush_ui();
    });
    at
}

/// The virtual column of the last character before `pos` that is not blank, 0 when there is none.
fn column_after_text(window: WindowRef, pos: Position) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    with_line_walker(curbuf(), pos.line, |line| {
        let fast = line.init_size(&mut context, window, pos.line);
        let (mut at, mut column, mut found) = (0, 0, 0);
        while at < pos.col as usize {
            let (character, next) = line.char_at(at);
            if !matches!(character, 32 | 9) {
                found = column;
            }
            column += line.width_at(&mut context, fast, at, column);
            at = next;
        }
        found
    })
}

/// Room for the keys of one read, with their escapes.
const READ_SIZE: usize = 211;

fn typeahead_length() -> i32 {
    key_input::with(|keys| keys.typeahead.len())
}

/// Adds what `inchar_slice` read to the typeahead.
fn append_typed(typed: &[u8], length: i32) {
    if length > 0 {
        key_input::with(|keys| keys.typeahead.append_typed(&typed[..length as usize]));
    }
}

/// The last byte of the typeahead when it is shown in one cell.
fn last_key_of_one_cell() -> Option<u8> {
    key_input::with(|keys| keys.typeahead.text().last().copied())
        .filter(|key| (b' '..=b'~').contains(key))
}

/// Peek or consume the next key from the typeahead/mapping pipeline.
pub fn reovim_vgetorpeek(advance: bool) -> i32 {
    if reovim_base::editor_globals::vgetc_busy() > 0
        && reovim_base::editor_globals::ex_normal_busy() == 0
    {
        return 0;
    }
    reovim_base::editor_globals::add_vgetc_busy(1);
    if advance {
        reovim_base::editor_globals::set_key_stuffed(false);
        reovim_base::editor_globals::set_typebuf_was_empty(0);
    }
    let (mut may_be_stuffed, mapped) = key_input::with(|keys| {
        let stuffed = !keys.nothing_stuffed();
        if stuffed {
            keys.start_stuff();
        }
        (stuffed, keys.typeahead.mapped())
    });
    // What is known of the mapped keys until the typeahead can have changed.
    let mut known_mapped = Some(mapped);
    buffer::reovim_check_end_reg_executing(advance);
    let mut timed_out = false;
    let mut depth = 0;
    let mut mode_deleted = false;
    let mut character;
    loop {
        character = {
            let noflush = super::buffer::retired::with_getchar_state(|s| s.take_noflush(advance));
            if noflush != 0 {
                noflush
            } else if may_be_stuffed {
                key_input::with(|keys| i32::from(keys.read_stuffed(advance)))
            } else {
                0
            }
        };
        if character != 0 && !reovim_base::editor_globals::got_int() {
            if advance {
                reovim_base::editor_globals::set_key_stuffed(true);
            }
            key_input::with(|keys| {
                if keys.typeahead.no_abbreviation() == 0 {
                    keys.typeahead.set_no_abbreviation(1);
                }
            });
        } else {
            loop {
                buffer::reovim_check_end_reg_executing(advance);
                let mapped = known_mapped.take();
                if mapped.unwrap_or_else(buffer::reovim_typebuf_maplen) != 0 {
                    super::os::reovim_line_breakcheck();
                } else {
                    const BUF_MAPPED: reovim_state::typed_refs::FieldOffset<
                        reovim_state::typed_refs::BufferTag,
                        i32,
                    > = reovim_state::typed_refs::FieldOffset::new(super::os::BUFFER_MAPPED_OFFSET);
                    let local_control = crate::value::window::host::curbuf_live()
                        .expect("live curbuf")
                        .read(BUF_MAPPED);
                    if (reovim_base::editor_globals::mapped_ctrl_c() | local_control)
                        & state::reovim_get_real_state()
                        != 0
                    {
                        reovim_base::editor_globals::set_ctrl_c_interrupts(false);
                    }
                    super::os::reovim_os_breakcheck();
                    reovim_base::editor_globals::set_ctrl_c_interrupts(true);
                }
                let mut key_length = 0;
                if reovim_base::editor_globals::got_int() {
                    character = buffer::inchar_slice(&mut [0; READ_SIZE], 0);
                    character = if (character != 0 || buffer::reovim_typebuf_maplen() != 0)
                        && mode_state() & 24 != 0
                    {
                        27
                    } else {
                        3
                    };
                    buffer::reovim_flush_buffers(2);
                    if advance {
                        buffer::record(&[character as u8]);
                    }
                    reovim_base::editor_globals::set_cmd_silent(false);
                    break;
                }
                let waiting = FirstKeys::read();
                if waiting.length > 0 {
                    // SAFETY: the lists of mappings are valid between two keys.
                    let mapped =
                        unsafe { handle_mapping(&waiting, &mut key_length, timed_out, &mut depth) };
                    match mapped {
                        2 => continue,
                        0 => {
                            character = -1;
                            break;
                        }
                        1 => {
                            // No mapping applies and the typeahead is as it was read.
                            character = i32::from(waiting.bytes[0]);
                            if advance {
                                reovim_base::editor_globals::set_cmd_silent(waiting.silent);
                                reovim_base::editor_globals::set_key_typed(waiting.mapped == 0);
                                if waiting.mapped == 0 {
                                    buffer::record(&waiting.bytes[..1]);
                                }
                                super::buffer::retired::with_getchar_state(|s| {
                                    s.key_noremap = i32::from(waiting.flags[0]);
                                });
                                buffer::delete_typeahead(1, 0);
                            }
                            break;
                        }
                        _ => {}
                    }
                }
                character = 0;
                let mut shown_at = screen_position();
                if advance
                    && key_input::with(|keys| keys.typeahead.text() == [27])
                    && !MappingOff::is_active()
                    && reovim_base::editor_globals::ex_normal_busy() == 0
                    && buffer::reovim_typebuf_maplen() == 0
                    && mode_state() & 16 != 0
                    && (reovim_base::option_values::TIMEOUT.get()
                        || (key_length == -1 && reovim_base::option_values::TTIMEOUT.get()))
                {
                    let mut typed = [0; 4];
                    character = buffer::inchar_slice(&mut typed, 25);
                    append_typed(&typed, character);
                    if character == 0 {
                        if reovim_base::editor_globals::mode_displayed() {
                            hide_mode(true);
                            mode_deleted = true;
                        }
                        shown_at = escape_position();
                    }
                }
                if character < 0 {
                    continue;
                }
                if typeahead_length() >= buffer::reovim_typebuf_maplen() + MAX_MAPPING {
                    timed_out = true;
                    continue;
                }
                if reovim_base::editor_globals::ex_normal_busy() > 0 {
                    if typeahead_length() > 0 {
                        timed_out = true;
                        continue;
                    }
                    character = if mode_state() & 8 != 0
                        || (reovim_base::editor_globals::cmdwin_type() > 0
                            && super::buffer::retired::with_getchar_state(|s| {
                                s.previous_normal_key == 27
                            })) {
                        3
                    } else {
                        27
                    };
                    super::buffer::retired::with_getchar_state(|s| {
                        s.previous_normal_key = character;
                    });
                    if advance {
                        reovim_base::editor_globals::set_typebuf_was_empty(1);
                    }
                    if reovim_base::editor_globals::pending_exmode_active() {
                        reovim_base::editor_globals::set_exmode_active(true);
                    }
                    key_input::with(|keys| keys.typeahead.set_no_abbreviation(0));
                    break;
                }
                if (mode_state() & 16 != 0 || reovim_base::option_values::LAZYREDRAW.get())
                    && mode_state() & 8 == 0
                    && advance
                    && reovim_base::editor_globals::must_redraw() != 0
                    && !reovim_base::editor_globals::need_wait_return()
                {
                    crate::input::edit::redraw::screen();
                    crate::input::buffer::host::set_cursor();
                }
                let mut show_index = 0;
                let mut partial = false;
                let length = typeahead_length();
                if length > 0 && advance && !reovim_base::editor_globals::exmode_active() {
                    if (mode_state() & 17 != 0 || mode_state() == 32) && mode_state() != 0x2001 {
                        if mode_state() & 16 != 0
                            && let Some(key) = last_key_of_one_cell()
                        {
                            super::edit::ui::reovim_edit_putchar(i32::from(key), false);
                            crate::input::buffer::host::set_cursor();
                            partial = true;
                        }
                        with_screen_position(shown_at, || {
                            push_show();
                            show_index = (length - SHOW_COLUMNS).max(0);
                            while let Some(byte) = key_input::with(|keys| {
                                keys.typeahead.text().get(show_index as usize).copied()
                            }) {
                                show_index += 1;
                                buffer::reovim_add_byte_to_showcmd(byte);
                            }
                        });
                    }
                    if mode_state() & 8 != 0
                        && command_active()
                        && reovim_base::editor_globals::cmdline_star() == 0
                        && let Some(key) = last_key_of_one_cell()
                    {
                        put_command(key as i8, false);
                        partial = true;
                    }
                }
                if length == 0 {
                    timed_out = false;
                }
                let wait = if !advance {
                    0
                } else if length == 0
                    || !(reovim_base::option_values::TIMEOUT.get()
                        || (reovim_base::option_values::TTIMEOUT.get() && key_length == -1))
                {
                    -1
                } else if key_length == -1 && reovim_base::option_values::TTIMEOUTLEN.get() >= 0 {
                    reovim_base::option_values::TTIMEOUTLEN.get() as i32
                } else {
                    reovim_base::option_values::TIMEOUTLEN.get() as i32
                };
                let mut typed = [0; READ_SIZE];
                character = buffer::inchar_slice(&mut typed, wait as isize);
                if show_index != 0 {
                    pop_show();
                }
                if partial {
                    if mode_state() & 16 != 0 {
                        super::edit::ui::reovim_edit_unputchar();
                    }
                    if mode_state() & 8 != 0 && command_active() {
                        unput_command();
                    } else {
                        crate::input::buffer::host::set_cursor();
                    }
                }
                if character < 0 {
                    continue;
                }
                if character == 0 {
                    if !advance {
                        break;
                    }
                    if length > 0 {
                        timed_out = true;
                        continue;
                    }
                } else {
                    append_typed(&typed, character);
                }
            }
        }
        if character >= 0 && (!advance || character != 0) {
            break;
        }
        may_be_stuffed = true;
    }
    if advance
        && reovim_base::option_values::SHOWMODE.get()
        && reovim_base::editor_globals::msg_silent() == 0
        && mode_state() & 16 != 0
    {
        if character == 27
            && !mode_deleted
            && !MappingOff::is_active()
            && reovim_base::editor_globals::mode_displayed()
        {
            if typeahead_length() != 0 && !reovim_base::editor_globals::key_typed() {
                reovim_base::editor_globals::set_redraw_cmdline(true);
            } else {
                hide_mode(false);
            }
        } else if character != 27 && mode_deleted {
            if typeahead_length() != 0 && !reovim_base::editor_globals::key_typed() {
                reovim_base::editor_globals::set_redraw_cmdline(true);
            } else {
                display_mode();
            }
        }
    }
    if timed_out && character == 27 {
        buffer::reovim_gotchars_ignore();
    }
    reovim_base::editor_globals::add_vgetc_busy(-1);
    character
}

#[cfg(test)]
mod reader_safe_tests {
    use super::cstr_prefix_eq;

    #[test]
    fn cstr_prefix_eq_matches_c_strncmp_semantics_including_raw_bytes() {
        assert!(cstr_prefix_eq(b"abcdef", b"abcxyz", 3));
        assert!(!cstr_prefix_eq(b"abcdef", b"abcxyz", 4));
        assert!(cstr_prefix_eq(b"ab", b"ab", 10));
        assert!(!cstr_prefix_eq(b"ab", b"abc", 10));
        assert!(cstr_prefix_eq(b"anything", b"other", 0));
        assert!(cstr_prefix_eq(b"\xff\xfe\x01", b"\xff\xfe\x02", 2));
        assert!(!cstr_prefix_eq(b"\xff\xfe\x01", b"\xff\xfe\x02", 3));
    }
}
