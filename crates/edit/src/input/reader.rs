//! Mapping selection borrows typeahead storage; expression callbacks may replace mappings.
use super::{buffer, mapping, state};
use crate::cursor::{
    curbuf, curwin, ptr2cells_slice, win_read, win_write, with_buf_line, with_buf_line_cstr,
    with_line_walker,
};
use crate::event::loop_state::NothingDue;
use crate::value::mbyte::Position;
use core::{
    ffi::CStr,
    ops::{ControlFlow, Range},
    ptr,
    ptr::NonNull,
};
use reovim_base::key_input::{self, MAX_MAPPING, Typeahead};
use reovim_base::key_text::merge_ctrl_modifiers;
use reovim_base::live_state::{MappingOff, mode_state};
use reovim_base::typed_refs::buf;
use reovim_state::typed_refs::{LiveWindow, WindowRef, win};
use std::rc::Rc;

pub(crate) const BEEP_FLAGS: u32 = 64;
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
    language_of_key(character, condition, buffer::reovim_typebuf_maplen)
}

/// `language` when the caller knows how to get the number of mapped bytes in the typeahead.
#[inline]
fn language_of_key(character: i32, condition: bool, mapped: impl FnOnce() -> i32) -> i32 {
    if reovim_base::option_values::LANGMAP.first_byte() == 0
        || !condition
        || (!reovim_base::option_values::LANGREMAP.get()
            && if reovim_base::editor_globals::vgetc_busy() != 0 {
                mapped() != 0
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

/// The most of the typeahead that is compared with nearly all mappings. Only mapset() makes longer ones.
const COMPARED: usize = 64;
const _: () = assert!(COMPARED > MAX_MAPPING as usize);

/// Typed keys decoded once per mapping lookup (RS-059): the `K_SPECIAL` state machine, merged
/// modifiers and 'langmap' give the same result for every candidate map.
struct TypedKeys<'a, D> {
    bytes: &'a [u8],
    /// Bytes of `bytes` that come from a mapping.
    mapped: i32,
    /// `decoded[i]` is the decoded key at typeahead position `i + 1`, for `i < known`. As long as `bytes`.
    decoded: D,
    known: usize,
    special: i32,
    modifiers: i32,
}

impl<'a, D: AsRef<[i32]> + AsMut<[i32]>> TypedKeys<'a, D> {
    fn new(bytes: &'a [u8], decoded: D, mapped: i32, special: i32) -> Self {
        Self {
            bytes,
            mapped,
            decoded,
            known: 0,
            special,
            modifiers: 0,
        }
    }

    fn decode_next(&mut self) {
        let mut character = i32::from(self.bytes[self.known + 1]);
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
                character = language_of_key(character, true, || self.mapped);
            }
            self.modifiers = 0;
        }
        self.decoded.as_mut()[self.known] = character;
        self.known += 1;
    }

    /// How many bytes at the start are those of a mapping with `keys`; the first byte is.
    ///
    /// The mappings of a leader key share their start: what an earlier one had decoded is
    /// compared as it is, and only the bytes after it are decoded.
    fn matched(&mut self, keys: &[u8]) -> usize {
        let compared = self.bytes.len().min(keys.len());
        let mut at = 1;
        loop {
            let end = compared.min(self.known + 1);
            let decoded = &self.decoded.as_ref()[at - 1..end - 1];
            let different = |(&key, &typed): (&u8, &i32)| i32::from(key) != typed;
            if let Some(same) = keys[at..end].iter().zip(decoded).position(different) {
                return at + same;
            }
            if end == compared {
                return compared;
            }
            at = end;
            self.decode_next();
        }
    }
}

/// The first key of the typeahead, for which no mapping applies.
struct FirstKey {
    byte: u8,
    noremap: u8,
    mapped: bool,
    silent: bool,
}

impl FirstKey {
    fn of(typeahead: &Typeahead) -> Self {
        Self {
            byte: typeahead.text()[0],
            noremap: typeahead.flags()[0],
            mapped: typeahead.mapped() != 0,
            silent: typeahead.is_silent(),
        }
    }
}

/// A mapping whose keys are all typed.
struct Candidate {
    mapping: Rc<mapping::Mapping>,
    length: usize,
    language: bool,
    nowait: bool,
}

/// The mapping that applies to the first `length` bytes of the typeahead.
struct Selected {
    mapping: Rc<mapping::Mapping>,
    length: i32,
    /// Bytes at the start of the typeahead that come from a mapping, and whether it is silent.
    mapped: i32,
    silent: bool,
}

/// The waiting keys as they are compared with the mappings.
struct Typed<'t> {
    text: &'t [u8],
    flags: &'t [u8],
    /// Bytes at the start that come from a mapping.
    mapped: i32,
    /// The first key, after 'langmap'.
    first: i32,
    /// They start with <Plug>.
    plug: bool,
    timed_out: bool,
}

/// How the mappings match the waiting keys.
struct Best {
    /// The longest part of a mapping that is typed, when that is not all of it.
    maximum_match: usize,
    /// The mapping that applies, and the length of its keys.
    found: Option<(Rc<mapping::Mapping>, usize)>,
}

impl Typed<'_> {
    /// The mapping that applies, `None` when more keys are needed to tell. Not a part of `look_up`:
    /// most keys start no mapping, and each would pay for the room that this needs.
    #[inline(never)]
    fn best_mapping(&self, real_mode: i32) -> Option<Best> {
        let &Self {
            text,
            flags,
            mapped,
            first,
            plug,
            timed_out,
        } = self;
        let bytes = &text[..text.len().min(COMPARED)];
        let special = if text[0] == 128 { 2 } else { 0 };
        let mut maximum_match = 0;
        let mut best: Option<Candidate> = None;
        // Made for the first candidate.
        let mut typed = None;
        let mut needs_more = false;
        mapping::visit_candidates(real_mode, first, |entry| {
            let keys = entry.keys();
            if keys.first().is_none_or(|&key| i32::from(key) != first)
                || entry.mode() & real_mode == 0
                || (entry.mode() & 32 != 0 && mapped != 0)
            {
                return ControlFlow::Continue(());
            }
            let mut matched = if keys.len() > COMPARED {
                TypedKeys::new(text, vec![0; text.len()], mapped, special).matched(keys)
            } else {
                let new = || TypedKeys::new(bytes, [0; COMPARED], mapped, special);
                typed.get_or_insert_with(new).matched(keys)
            };
            // ASCII lead bytes cannot exceed a nonempty decoded cluster.
            if !(0..128).contains(&first) && is_part_of_character(first, keys) {
                matched = 0;
            }
            if matched != keys.len() && matched != text.len() {
                maximum_match = maximum_match.max(matched);
                return ControlFlow::Continue(());
            }
            let script_allowed = flags[0] != 2 || keys.starts_with(&[128, 253, 82]);
            let remappable = || flags[..matched].iter().all(|flag| flag & 5 == 0);
            if !script_allowed || !(plug || remappable()) {
                return ControlFlow::Continue(());
            }
            if keys.len() > text.len() {
                if !timed_out && best.as_ref().is_none_or(|best| !best.nowait) {
                    needs_more = true;
                    return ControlFlow::Break(());
                }
            } else if best.as_ref().is_none_or(|best| {
                keys.len() > best.length
                    || (keys.len() == best.length && !best.language && entry.mode() & 32 != 0)
            }) {
                best = Some(Candidate {
                    mapping: Rc::clone(entry),
                    length: keys.len(),
                    language: entry.mode() & 32 != 0,
                    nowait: entry.action.nowait,
                });
            }
            ControlFlow::Continue(())
        });
        (!needs_more).then(|| Best {
            maximum_match,
            found: best.map(|best| (best.mapping, best.length)),
        })
    }
}

/// What the start of the typeahead is.
enum Found {
    Nothing,
    Key(FirstKey),
    Mapping(Selected),
    /// More keys are needed to tell; `key`: to complete the first key.
    Incomplete {
        key: bool,
    },
    /// The first `compared + 1` bytes can hold a modifier to simplify; if they do not,
    /// `selected` applies, or no mapping.
    Modified {
        compared: i32,
        selected: Option<Selected>,
    },
}

/// Compares the typeahead with the mappings. It is read in place, so nothing in here may read or
/// change the waiting keys by another way, show a message or run a script.
fn look_up(timed_out: bool) -> Found {
    // This can show an error, so it goes first.
    let mappings_off = MappingOff::is_active();
    let completing = !mappings_off && buffer::reovim_at_ins_compl_key();
    key_input::with(|keys| {
        let typeahead = &keys.typeahead;
        let (text, flags) = (typeahead.text(), typeahead.flags());
        let Some(&first_byte) = text.first() else {
            return Found::Nothing;
        };
        let mapped = typeahead.mapped();
        let mode = mode_state();
        let mut first = i32::from(first_byte);
        let mut maximum_match = 0;
        let mut selected = None;
        let plug = text.starts_with(&[128, 253, 83]);
        if !mappings_off
            && (reovim_base::editor_globals::no_zero_mapping() == 0 || first_byte != b'0')
            && (mapped == 0 || plug || flags[0] & 5 == 0)
            && !(reovim_base::option_values::PASTE.get() && mode & 24 != 0)
            && !(mode == 0x2001 && matches!(first_byte, 13 | b' '))
            && mode != 0x3000
            && !completing
        {
            let real_mode = state::reovim_get_real_state();
            let special = if first == 128 { 2 } else { 0 };
            if special == 0 {
                first = language_of_key(first, mode & 24 == 0 && real_mode != 64, || mapped);
            }
            if mapping::may_start(real_mode, first) {
                let typed = Typed {
                    text,
                    flags,
                    mapped,
                    first,
                    plug,
                    timed_out,
                };
                match typed.best_mapping(real_mode) {
                    None => return Found::Incomplete { key: false },
                    Some(best) => {
                        maximum_match = best.maximum_match;
                        selected = best.found.map(|(mapping, length)| Selected {
                            mapping,
                            length: length as i32,
                            mapped: mapped.max(0),
                            silent: typeahead.is_silent(),
                        });
                    }
                }
            }
        }
        let best_length = selected.as_ref().map_or(0, |best| best.length as usize);
        if (selected.is_none() || maximum_match > best_length)
            && (!mappings_off || reovim_base::editor_globals::allow_keys() != 0)
        {
            if first == 128 && (text.len() < 2 || (text[1] == 252 && text.len() < 4)) {
                return Found::Incomplete { key: true };
            }
            if first_byte == 128
                || (maximum_match != 0 && text[..text.len().min(maximum_match + 1)].contains(&128))
            {
                return Found::Modified {
                    compared: maximum_match as i32,
                    selected,
                };
            }
        }
        match selected {
            Some(selected) => Found::Mapping(selected),
            None => Found::Key(FirstKey::of(typeahead)),
        }
    })
}

/// Whether the key `first` is only the first byte of the character that `keys` start with.
/// Not a part of `look_up`, which would do half of it for each key.
#[inline(never)]
fn is_part_of_character(first: i32, keys: &[u8]) -> bool {
    crate::text_unicode::mb_unescape_slice(keys, 128, 254, 88).is_some_and(
        |(_, character, length)| {
            crate::grapheme::reovim_utf_byte2len(first) as usize
                > crate::grapheme::cluster_len_slice::<false>(
                    &character[..length],
                    reovim_base::live_state::arabic_shaping(),
                    |one, two, state| {
                        crate::utf8proc::grapheme_break_stateful(one, two, Some(state))
                    },
                )
        },
    )
}

/// Notes that these keys of the typeahead, typed and the keys of a mapping, were read.
fn record_waiting(typed: Range<usize>) {
    let (mut short, mut long) = ([0; MAX_MAPPING as usize], Vec::new());
    let keys = match short.get_mut(..typed.len()) {
        Some(keys) => keys,
        None => {
            long.resize(typed.len(), 0);
            &mut long[..]
        }
    };
    key_input::with(|input| keys.copy_from_slice(&input.typeahead.text()[typed]));
    buffer::record(keys);
}

/// Puts the text of the mapping `selected` in the place of its keys; false after an error. An
/// expression mapping may remove itself: `selected` keeps it alive.
#[inline(never)]
fn apply_mapping(selected: &Selected, depth: &mut i32) -> bool {
    use reovim_base::editor_globals as globals;
    let (mapping, keylen) = (&*selected.mapping, selected.length);
    let action = &*mapping.action;
    let mapping_mode = mapping.mode();
    if keylen > selected.mapped && mapping_mode & 32 == 0 {
        record_waiting(selected.mapped as usize..keylen as usize);
    }
    globals::set_cmd_silent(selected.silent);
    buffer::delete_typeahead(keylen as usize, 0);
    *depth += 1;
    if i64::from(*depth) >= reovim_base::option_values::MAXMAPDEPTH.get() {
        recursive_error();
        if mode_state() & 8 != 0 {
            redraw_command_line();
        } else {
            crate::input::buffer::host::set_cursor();
        }
        buffer::reovim_flush_buffers(0);
        *depth = 0;
        return false;
    }
    if globals::visual_active() && globals::visual_select() && mapping_mode & 2 != 0 {
        globals::set_visual_select(false);
        buffer::insert_typeahead(&[128, 245, 88], -1, 0, true, false);
    }
    // The other spelling as it is before an expression runs. Only keys that can be mapped again are
    // compared with it.
    let alternate = (action.noremap == 0).then(|| mapping.alternate()).flatten();
    let evaluated;
    let replacement = if action.expression {
        evaluated = replacement_of_expression(action);
        evaluated.as_deref()
    } else {
        Some(action.text.as_bytes())
    };
    let Some(replacement) = replacement else {
        return false;
    };
    let typed = keylen > buffer::reovim_typebuf_maplen();
    if typed && mapping_mode & 32 != 0 {
        buffer::record(replacement);
    }
    let starts_alike = |keys: &[u8], length: usize| cstr_prefix_eq(replacement, keys, length);
    let noremap = if action.noremap != 0 {
        action.noremap
    } else if starts_alike(mapping.keys(), keylen as usize)
        || alternate.is_some_and(|other| starts_alike(other.keys(), other.keys().len()))
    {
        // It starts with its own keys: they are not mapped again.
        -3
    } else {
        0
    };
    let silent = globals::cmd_silent() || action.silent;
    buffer::insert_typeahead(replacement, noremap, 0, true, silent)
}

/// The keys that the expression of a mapping gives; when it fails, one that does nothing.
fn replacement_of_expression(action: &mapping::Action) -> Option<Vec<u8>> {
    use reovim_base::editor_globals as globals;
    let busy = globals::vgetc_busy();
    let collect = globals::may_garbage_collect();
    let previous_error = globals::did_emsg();
    globals::set_vgetc_busy(0);
    globals::set_may_garbage_collect(false);
    let mut replacement = mapping::evaluate_mapping(action, 0);
    if replacement.as_ref().is_none_or(Vec::is_empty) {
        if previous_error != globals::did_emsg() {
            replacement = Some(vec![128, 253, 53]);
            if mode_state() & 8 != 0 {
                globals::set_msg_didout(true);
                globals::set_msg_row(globals::msg_row().max(globals::cmdline_row()));
                redraw_command();
            }
        } else if mode_state() & 17 != 0 {
            crate::input::buffer::host::set_cursor();
        }
    }
    globals::set_vgetc_busy(busy);
    globals::set_may_garbage_collect(collect);
    replacement
}

pub extern "C" fn reovim_using_script() -> i32 {
    i32::from(super::script_files::is_open())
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
    crate::completion::boundary::reovim_cmdline_is_active()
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
fn column_after_text(window: LiveWindow<'_>, pos: Position) -> i32 {
    let mut context = crate::input::empty_character_size_context(window);
    with_line_walker(curbuf(), pos.line, |line| {
        let fast = crate::cursor::plines::init(&mut context, pos.line);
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

/// Room for the keys of one read, with their escapes, unless a long mapping made the typeahead larger.
const READ_SIZE: usize = buffer::INITIAL_LENGTH as usize;

fn typeahead_length() -> i32 {
    key_input::with(|keys| keys.typeahead.len())
}

/// Adds what `inchar_slice` read to the typeahead. A NUL there comes from `nvim_input()` alone (a
/// key has its own code): nvim drops it with all that was read after it. In the typeahead it would be
/// a key that a look ahead takes for no key at all.
fn append_typed(typed: &[u8], length: i32) {
    if length > 0 {
        let read = &typed[..length as usize];
        let read = memchr::memchr(0, read).map_or(read, |end| &read[..end]);
        key_input::with(|keys| keys.typeahead.append_typed(read));
    }
}

/// The last byte of the typeahead when it is shown in one cell.
fn last_key_of_one_cell() -> Option<u8> {
    key_input::with(|keys| keys.typeahead.text().last().copied())
        .filter(|key| (b' '..=b'~').contains(key))
}

/// Peek or consume the next key from the typeahead/mapping pipeline.
pub fn reovim_vgetorpeek(advance: bool) -> i32 {
    next_key(advance, None).0
}

/// Looks at the next key. The second value is for a `take_key` that follows at once.
pub(super) fn peek_key() -> (i32, Option<NothingDue>) {
    next_key(false, None)
}

/// Takes the next key. With `polled`, the poll of the main loop before it is the one of the `peek_key` just before.
pub(super) fn take_key(polled: Option<NothingDue>) -> i32 {
    next_key(true, polled).0
}

fn next_key(advance: bool, mut polled: Option<NothingDue>) -> (i32, Option<NothingDue>) {
    if reovim_base::editor_globals::vgetc_busy() > 0
        && reovim_base::editor_globals::ex_normal_busy() == 0
    {
        return (0, None);
    }
    // Set when a peek returns the key that waited, with nothing done since the poll.
    let mut nothing_due = None;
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
                let mut polled = polled.take();
                if mapped.unwrap_or_else(buffer::reovim_typebuf_maplen) != 0 {
                    super::os::reovim_line_breakcheck();
                } else {
                    let local_control = crate::value::window::host::curbuf_live()
                        .expect("live curbuf")
                        .read(buf::MAPPED_CTRL_C);
                    if (reovim_base::editor_globals::mapped_ctrl_c() | local_control)
                        & state::reovim_get_real_state()
                        != 0
                    {
                        reovim_base::editor_globals::set_ctrl_c_interrupts(false);
                    }
                    polled = polled.or_else(super::os::breakcheck_due);
                    reovim_base::editor_globals::set_ctrl_c_interrupts(true);
                }
                if reovim_base::editor_globals::got_int() {
                    character = buffer::inchar_slice(&mut [0; READ_SIZE], 0, None);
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
                let mut found = look_up(timed_out);
                if let Found::Modified { compared, selected } = found {
                    found = match buffer::reovim_check_simplify_modifier(compared + 1) {
                        ..0 => {
                            character = -1;
                            break;
                        }
                        0 => match selected {
                            Some(selected) => Found::Mapping(selected),
                            None => {
                                Found::Key(key_input::with(|keys| FirstKey::of(&keys.typeahead)))
                            }
                        },
                        _ => continue,
                    };
                }
                let mut incomplete_key = false;
                match found {
                    Found::Mapping(selected) => {
                        if apply_mapping(&selected, &mut depth) {
                            continue;
                        }
                        character = -1;
                        break;
                    }
                    Found::Key(key) => {
                        character = i32::from(key.byte);
                        if advance {
                            reovim_base::editor_globals::set_cmd_silent(key.silent);
                            reovim_base::editor_globals::set_key_typed(!key.mapped);
                            if !key.mapped {
                                buffer::record(&[key.byte]);
                            }
                            super::buffer::retired::with_getchar_state(|s| {
                                s.key_noremap = i32::from(key.noremap);
                            });
                            buffer::delete_typeahead(1, 0);
                        } else {
                            nothing_due = polled;
                        }
                        break;
                    }
                    Found::Incomplete { key } => incomplete_key = key,
                    Found::Nothing | Found::Modified { .. } => {}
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
                        || (incomplete_key && reovim_base::option_values::TTIMEOUT.get()))
                {
                    let mut typed = [0; 4];
                    character = buffer::inchar_slice(&mut typed, 25, None);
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
                        || (reovim_base::option_values::TTIMEOUT.get() && incomplete_key))
                {
                    -1
                } else if incomplete_key && reovim_base::option_values::TTIMEOUTLEN.get() >= 0 {
                    reovim_base::option_values::TTIMEOUTLEN.get() as i32
                } else {
                    reovim_base::option_values::TIMEOUTLEN.get() as i32
                };
                let room = key_input::with(|keys| keys.typeahead.read_room());
                let mut usual = [0; READ_SIZE];
                let mut long = Vec::new();
                let typed = match usual.get_mut(..room) {
                    Some(typed) => typed,
                    None => {
                        long.resize(room, 0);
                        &mut long[..]
                    }
                };
                // A peek did nothing since the poll.
                let polled = if advance { None } else { polled };
                character = buffer::inchar_slice(typed, wait as isize, polled);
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
                    append_typed(typed, character);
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
    (character, nothing_due)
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
