//! The mapping commands and functions, abbreviations and 'langmap'. The mappings are in [`table`].
use crate::decoration::{ApiArray, ApiError};
use crate::script::ScriptEngine;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::mbyte::utf_head_off_slice;
use crate::value::window::host::{curbuf_live, curbuf_live_mut};
use crate::value::{DictMut, TypedPayload, Value, ValueRef};
use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ops::Range;
use core::ptr;
use reovim_base::api_string::ApiString;
use reovim_base::expand::{self, Expand};
use reovim_base::found_names::{FoundNames, NameMatches, highest_first};
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::hashtab::cstr_prefix;
use reovim_base::keycodes::{replace_termcodes, replace_termcodes_short};
use reovim_base::text_unicode::{escape_keys_into, mb_unescape_slice, unescape_keys_bytes};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};
use reovim_base::utf8::decode_with_length_slice;
use std::ffi::CString;
use std::rc::Rc;

pub(crate) mod table;
use table::Change;
pub use table::LuaCallback;
pub(crate) use table::{Action, Mapping, Place, visit_candidates};

/// Safe Rust expansion context for `:map`/`:unmap`/`:abbrev` command-line completion,
/// replacing `expand_mapmodes`, `expand_isabbrev`, and `expand_buffer` `SyncCell` globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MapExpandContext {
    modes: i32,
    is_abbrev: bool,
    local: bool,
}

impl MapExpandContext {
    const fn new() -> Self {
        Self {
            modes: 0,
            is_abbrev: false,
            local: false,
        }
    }
}

/// Safe Rust sorted multi-byte `'langmap'` table, replacing the raw `langmap_mapga` `GArray`.
struct LangmapTable {
    entries: Vec<LanguageEntry>,
}

impl LangmapTable {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    fn set_entry(&mut self, from: i32, to: i32) {
        match self.entries.binary_search_by_key(&from, |e| e.from) {
            Ok(idx) => self.entries[idx].to = to,
            Err(idx) => self.entries.insert(idx, LanguageEntry { from, to }),
        }
    }

    fn adjust_mb(&self, character: i32) -> i32 {
        langmap_lookup(&self.entries, character)
    }
}

std::thread_local! {
    static MAP_EXPAND: RefCell<MapExpandContext> = const { RefCell::new(MapExpandContext::new()) };
    static LANGMAP_TABLE: RefCell<LangmapTable> = const { RefCell::new(LangmapTable::new()) };
}

/// Pure Safe Rust scanner for leading `<buffer>`/`<unique>`/`<nowait>`/`<silent>`/`<script>`/
/// `<special>`/`<expr>` map command arguments. Returns `(byte_offset, saw_buffer)`.
fn skip_map_cmd_args(arg: &[u8]) -> (usize, bool) {
    let mut pos = 0usize;
    let mut local = false;
    loop {
        let rest = &arg[pos..];
        let len = if rest.starts_with(b"<buffer>") {
            local = true;
            8
        } else if [
            b"<unique>".as_slice(),
            b"<nowait>",
            b"<silent>",
            b"<script>",
        ]
        .iter()
        .any(|prefix| rest.starts_with(prefix))
        {
            8
        } else if rest.starts_with(b"<special>") {
            9
        } else if rest.starts_with(b"<expr>") {
            6
        } else {
            break;
        };
        pos += len;
        while pos < arg.len() && matches!(arg[pos], b' ' | b'\t') {
            pos += 1;
        }
    }
    (pos, local)
}
#[derive(Clone, Copy)]
pub struct LanguageEntry {
    pub from: i32,
    pub to: i32,
}
/// The arguments of a mapping command (`MapArguments`), which own their texts.
#[derive(Default)]
struct MapArguments {
    buffer: bool,
    expression: bool,
    noremap: bool,
    nowait: bool,
    script: bool,
    silent: bool,
    unique: bool,
    replace_keycodes: bool,
    lhs: CString,
    /// The left side without simplified keys, when it has one.
    alternate_lhs: Option<CString>,
    rhs: CString,
    original_rhs: CString,
    callback: Option<LuaCallback>,
    /// The right side does nothing, and is not just missing.
    noop: bool,
    description: Option<CString>,
}

/// The script that a mapping says it comes from.
enum Source {
    /// The one that runs now, at its current line.
    Running,
    Given {
        id: i32,
        line: i32,
    },
}

impl MapArguments {
    /// Sets both sides from the texts as the user wrote them. Returns false when the left one is too
    /// long.
    fn set_sides(&mut self, lhs: &[u8], rhs: &[u8], cpo: &[u8]) -> bool {
        let mut simplified = false;
        let Some(keys) = replace_termcodes_short(lhs, 3, Some(&mut simplified), cpo) else {
            return false;
        };
        self.lhs = c_text(keys);
        if simplified {
            let Some(keys) = replace_termcodes_short(lhs, 3 | NO_SIMPLIFY, None, cpo) else {
                return false;
            };
            self.alternate_lhs = Some(c_text(keys));
        }
        self.set_right_side(rhs, 0, cpo);
        true
    }

    /// Sets the right side. The one of a Lua function is the key that calls it.
    fn set_right_side(&mut self, original: &[u8], script: i32, cpo: &[u8]) {
        if let Some(callback) = &self.callback {
            let (bytes, end) = encode_lua_ref_rhs(callback.reference());
            self.rhs = c_text(bytes[..end].to_vec());
            self.original_rhs = CString::default();
            return;
        }
        self.original_rhs = c_text(original.to_vec());
        if self.original_rhs.as_bytes().eq_ignore_ascii_case(b"<nop>") {
            self.rhs = CString::default();
            self.noop = true;
        } else {
            self.rhs = c_text(replace_termcodes(original, script, 2, None, cpo));
            self.noop = !original.is_empty() && self.rhs.is_empty();
        }
    }

    /// What the mapping does. Takes the texts and the Lua function out of the arguments.
    fn take_action(&mut self, noremap: i32, source: Source) -> Rc<Action> {
        let script = match source {
            Source::Running => {
                let mut script = host::current_script();
                script.line = script
                    .line
                    .wrapping_add(host::reovim_debugger_native_source_line());
                host::lua_script(&mut script);
                script
            }
            Source::Given { id, line } => ScriptContext {
                id,
                sequence: 0,
                line,
                channel: 0,
            },
        };
        Rc::new(Action {
            text: core::mem::take(&mut self.rhs),
            original: core::mem::take(&mut self.original_rhs),
            callback: self.callback.take(),
            description: self.description.take(),
            noremap,
            silent: self.silent,
            nowait: self.nowait,
            expression: self.expression,
            replace_keycodes: self.replace_keycodes,
            script,
        })
    }
}
#[repr(C)]
pub struct KeymapOptions {
    pub present: u64,
    pub noremap: bool,
    pub nowait: bool,
    pub silent: bool,
    pub script: bool,
    pub expression: bool,
    pub unique: bool,
    pub callback: i32,
    pub description: ApiString,
    pub replace_keycodes: bool,
}
pub(crate) const COMMAND_MAP: i32 = 275;
pub(crate) const COMMAND_UNMAP: i32 = 500;
pub(crate) const SPECIAL_HIGHLIGHT: i32 = 1;
use crate::ffi::libc_ext::fputc;

const LUA_REF_NONE: i32 = -2;
/// The `noremap` of a `<script>` mapping.
const REMAP_SCRIPT: i32 = -2;
/// The flag of `replace_termcodes()` that keeps keys as they are.
const NO_SIMPLIFY: i32 = 8;
/// The bit of `KeymapOptions::present` for `desc`.
const KEYMAP_HAS_DESCRIPTION: u64 = 1 << 1;
const KEYMAP_HAS_CALLBACK: u64 = 1 << 8;
const MAX_MAP_LHS_LEN: usize = 50;
/// The longest left side that is parsed.
const MAX_PARSED_LHS_LEN: usize = 255;

const MODE_NORMAL: i32 = 1;
const MODE_VISUAL: i32 = 2;
const MODE_OP_PENDING: i32 = 4;
const MODE_CMDLINE: i32 = 8;
const MODE_INSERT: i32 = 16;
const MODE_LANGMAP: i32 = 32;
const MODE_SELECT: i32 = 64;
const MODE_TERMINAL: i32 = 128;
const MODE_VISUAL_SELECT: i32 = MODE_VISUAL | MODE_SELECT;
const MODE_INSERT_CMDLINE: i32 = MODE_INSERT | MODE_CMDLINE;
const MODE_MAP_ALL: i32 = MODE_NORMAL | MODE_VISUAL_SELECT | MODE_OP_PENDING;

const K_SPECIAL: u8 = 128;
const KS_MODIFIER: u8 = 252;
const KS_EXTRA: u8 = 253;
const KE_S_NL: u8 = 88;
const K_SPECIAL_ENCODED: u8 = 254;
const K_NUL_ENCODED: u8 = 255;
const CTRL_C: u8 = 3;
const KEY_BS: u8 = 8;
const KEY_NL: u8 = 10;
const KEY_CR: u8 = 13;
const CTRL_V: u8 = 22;
const CTRL_RBRACKET: i32 = 29;

const API_OBJ_STRING: i32 = 4;

const VAL_DICT: i32 = 5;

impl KeymapOptions {
    /// Takes the Lua function out of the options.
    pub fn take_callback(&mut self) -> Option<LuaCallback> {
        if self.present & KEYMAP_HAS_CALLBACK == 0 {
            return None;
        }
        LuaCallback::take(&mut self.callback)
    }
}

/// Formats byte slices sequentially into a bounded, NUL-terminated output buffer.
fn format_chunks_into(output: &mut [u8], chunks: &[&[u8]]) {
    if output.is_empty() {
        return;
    }
    let limit = output.len() - 1;
    let mut pos = 0;
    for chunk in chunks {
        let take = chunk.len().min(limit.saturating_sub(pos));
        output[pos..pos + take].copy_from_slice(&chunk[..take]);
        pos += take;
    }
    output[pos] = 0;
}

/// Pure Safe Rust equivalent of C `strstr(haystack, needle) != NULL` on byte slices.
fn bytes_contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Pure Safe Rust abbreviation key match: checks mode bitmask and exact byte equality.
fn abbrev_key_matches(entry_mode: i32, state: i32, key: &[u8], word: &[u8]) -> bool {
    entry_mode & state != 0 && key == word
}

/// Parses `:hasmapto()` mode characters into a mapping mode bitmask.
fn parse_hasmapto_modes(modes: &[u8]) -> i32 {
    let mut mode = 0;
    for &byte in modes {
        mode |= match byte {
            b'n' => MODE_NORMAL,
            b'v' => MODE_VISUAL_SELECT,
            b'x' => MODE_VISUAL,
            b's' => MODE_SELECT,
            b'o' => MODE_OP_PENDING,
            b'i' => MODE_INSERT,
            b'l' => MODE_LANGMAP,
            b'c' => MODE_CMDLINE,
            _ => 0,
        };
    }
    mode
}

/// Formats mapping mode bitflags into a 7-byte NUL-terminated buffer, returning the byte count.
fn format_map_mode_chars(mode: i32, out: &mut [u8; 7]) -> usize {
    let mut length = 0;
    let mut push = |byte: u8| {
        out[length] = byte;
        length += 1;
    };
    if mode & MODE_INSERT_CMDLINE == MODE_INSERT_CMDLINE {
        push(b'!');
    } else if mode & MODE_INSERT != 0 {
        push(b'i');
    } else if mode & MODE_LANGMAP != 0 {
        push(b'l');
    } else if mode & MODE_CMDLINE != 0 {
        push(b'c');
    } else if mode & MODE_MAP_ALL == MODE_MAP_ALL {
        push(b' ');
    } else {
        if mode & MODE_NORMAL != 0 {
            push(b'n');
        }
        if mode & MODE_OP_PENDING != 0 {
            push(b'o');
        }
        if mode & MODE_TERMINAL != 0 {
            push(b't');
        }
        if mode & MODE_VISUAL_SELECT == MODE_VISUAL_SELECT {
            push(b'v');
        } else {
            if mode & MODE_VISUAL != 0 {
                push(b'x');
            }
            if mode & MODE_SELECT != 0 {
                push(b's');
            }
        }
    }
    out[length] = 0;
    length
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeymapModeSpec {
    mode_bits: i32,
    abbreviation: bool,
    consumed: usize,
}

/// Pure Safe Rust parser for `nvim_set_keymap`/`nvim_get_keymap` mode shortnames (`""`, `"!"`, `"ia"`, etc.).
fn parse_keymap_mode_spec(mode: &[u8]) -> KeymapModeSpec {
    if mode.is_empty() {
        let (mode_bits, _) = parse_command_mode(b"m", false);
        return KeymapModeSpec {
            mode_bits,
            abbreviation: false,
            consumed: 0,
        };
    }
    let force = mode[0] == b'!';
    let (mode_bits, mut consumed) = parse_command_mode(mode, force);
    if force {
        consumed += 1;
    }
    let abbreviation = (mode_bits & MODE_INSERT_CMDLINE != 0) && mode.get(consumed) == Some(&b'a');
    if abbreviation {
        consumed += 1;
    }
    KeymapModeSpec {
        mode_bits,
        abbreviation,
        consumed,
    }
}

/// `bytes` up to the first NUL.
fn c_text(mut bytes: Vec<u8>) -> CString {
    bytes.truncate(cstr_prefix_bytes(&bytes).len());
    CString::new(bytes).expect("the text ends before its first NUL")
}

/// Takes the escapes for the typeahead out of `bytes`.
fn unescape_keys(bytes: &mut Vec<u8>) {
    let length = unescape_keys_bytes(bytes, K_SPECIAL, K_SPECIAL_ENCODED, KE_S_NL);
    bytes.truncate(length);
}

/// `text` with the escapes that the typeahead needs.
fn escaped_keys(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0; text.len() * 4 + 1];
    let length = escape_keys_into(text, &mut out, K_SPECIAL, K_SPECIAL_ENCODED, KE_S_NL);
    out.truncate(length);
    out
}

/// The number of bytes of the character at the start of `text`, with its composing characters.
fn character_len(text: &[u8]) -> usize {
    cluster_len_slice::<false>(
        text,
        reovim_base::live_state::arabic_shaping(),
        |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
    )
}

fn first_character(text: &[u8]) -> i32 {
    if text.is_empty() {
        return 0;
    }
    decode_with_length_slice(text).1
}

/// Whether `text` starts with a word character of the current buffer.
fn starts_word(text: &[u8]) -> bool {
    let table = curbuf_live().map_or([0; 4], |buffer| buffer.read(buf::CHARTAB));
    reovim_base::unicode::iswordc_tab(first_character(text), &table)
}

/// Whether the shorter one of `left` and `right` is the start of the other.
fn same_start(left: &[u8], right: &[u8]) -> bool {
    left.iter().zip(right).all(|(left, right)| left == right)
}

pub(crate) mod host {
    use super::*;

    pub(crate) use crate::script::api_own::free_value;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_set_sctx as set_script;
    pub(crate) use crate::value::expression::evaluator::debugger::retired::reovim_debugger_native_source_line;

    pub(crate) fn current_script() -> ScriptContext {
        let script = &crate::startup::globals_retired::current_sctx;
        ScriptContext {
            id: script.int(0),
            sequence: script.int(4),
            line: script.int(8),
            channel: script.long(16) as u64,
        }
    }
    pub(crate) fn restore_script(script: ScriptContext) {
        let slot = &crate::startup::globals_retired::current_sctx;
        slot.set_int(0, script.id);
        slot.set_int(4, script.sequence);
        slot.set_int(8, script.line);
        slot.set_long(16, script.channel as i64);
    }
    pub(crate) fn last_set(script: ScriptContext) {
        crate::value::expression::evaluator::message::reovim_message_last_set(
            (&raw const crate::value::expression::evaluator::retired::hosts::reovim_message_host)
                .cast(),
            script,
        );
    }
    pub(crate) fn exists_error(error: MapError, abbreviation: bool, text: &CStr) {
        crate::message::semsg_fmt(
            error.text(abbreviation),
            &[crate::message::FormatArg::Str(text)],
        );
    }
    pub(crate) use crate::input::prompt::prompt_hf::translate;
    pub(crate) use crate::value::expression::evaluator::vars::set_vim_char as set_character;
    pub(crate) fn warn_mapping(from: &[u8], to: &[u8]) {
        let mut text = [0; crate::input::IO_CAPACITY];
        format_chunks_into(
            &mut text,
            &[
                b"'langmap': Mapping from ",
                from,
                b" to ",
                to,
                b" will not work properly",
            ],
        );
        crate::message::give_warning_cstr(
            CStr::from_bytes_until_nul(&text).unwrap_or(c""),
            true,
            true,
        );
    }
    pub(crate) fn report_lua_error(text: &CStr) {
        crate::message::semsg_multiline_fmt(
            reovim_base::message_kind::MessageKind::Emsg,
            c"E5108: %s",
            &[crate::message::FormatArg::Str(text)],
        );
    }

    pub(crate) fn lua_script(script: &mut ScriptContext) {
        // SAFETY: `script` is a live record, which Lua fills in.
        unsafe { crate::upcalls::reovim_lua_set_sctx(core::ptr::from_mut(script).cast()) }
    }
    /// The text that the Lua function of an `<expr>` mapping returns; `None` for another value or an
    /// error, which it reports.
    pub(crate) fn call_lua(reference: i32) -> Option<CString> {
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let none = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        // SAFETY: the function gets no arguments, and `error` is a live record. The result is ours: its
        // text is read as its kind says and then freed, like the message of the error.
        unsafe {
            let result = crate::upcalls::reovim_lua_call_ref(
                reference,
                ptr::null(),
                none,
                0,
                ptr::null_mut(),
                &mut error,
            );
            let text = (result.kind == API_OBJ_STRING).then(|| {
                let string = result.data.string;
                if string.size == 0 || string.data.is_null() {
                    CString::default()
                } else {
                    c_text(core::slice::from_raw_parts(string.data, string.size).to_vec())
                }
            });
            free_value(result);
            if error.kind != -1 {
                report_lua_error(CStr::from_ptr(error.message.cast()));
                crate::decoration::clear_api_error(&mut error);
            }
            text
        }
    }

    pub(crate) use crate::message::filtered_cstr as filter_message;
    pub(crate) use crate::message::msg_outtrans_special_bytes as put_special;
    pub(crate) use crate::message::msg_puts_bytes as put_string;
    pub(crate) use crate::message::msg_puts_hl_bytes as put_highlight;
    pub(crate) use crate::message::reovim_msg_clr_eos as clear_message;
    pub(crate) use crate::message::reovim_msg_ext_set_kind as message_kind;
    pub(crate) use crate::message::reovim_msg_putchar as put_character;
    pub(crate) use crate::message::reovim_msg_start as message_start;
}

/// Whether a mapping of one of `modes` has the keys `text` in its right side (`map_to_exists()`).
fn map_to_exists(text: &[u8], modes: &[u8], abbreviation: bool) -> bool {
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    let right = c_text(replace_termcodes(text, 0, 2, None, cpo.to_bytes()));
    map_to_exists_mode(right.as_bytes(), parse_hasmapto_modes(modes), abbreviation)
}
/// Pure Safe Rust core of `reovim_translate_mapping`: expands K_SPECIAL / modifier sequences
/// via `append_special` and escapes whitespace/special characters according to `cpo` `'B'`.
fn translate_mapping_bytes(
    text: &[u8],
    backslash: bool,
    out: &mut Vec<u8>,
    mut append_special: impl FnMut(i32, i32, &mut Vec<u8>),
) {
    out.reserve(text.len());
    let mut i = 0usize;
    while i < text.len() {
        let mut character = i32::from(text[i]);
        if character == 128 && i + 2 < text.len() {
            let mut modifiers = 0;
            if text[i + 1] == 252 {
                modifiers = i32::from(text[i + 2]);
                i += 3;
                character = i32::from(text.get(i).copied().unwrap_or(0));
            }
            if character == i32::from(K_SPECIAL) && i + 2 < text.len() {
                character = match text[i + 1] {
                    K_SPECIAL_ENCODED => i32::from(K_SPECIAL),
                    K_NUL_ENCODED => 0,
                    second => -(i32::from(second) + (i32::from(text[i + 2]) << 8)),
                };
                i += 2;
            }
            if character < 0 || modifiers != 0 {
                append_special(character, modifiers, out);
                i = (i + 1).min(text.len());
                continue;
            }
        }
        if matches!(character, 32 | 9 | 10 | 22 | 60) || (character == 92 && !backslash) {
            out.push(if backslash { CTRL_V } else { b'\\' });
        }
        if character != 0 {
            out.push(character as u8);
        }
        i += 1;
    }
}

/// Shows one line of the list of mappings.
fn show_mapping(mapping: &Mapping, local: bool) {
    let action = &*mapping.action;
    if host::filter_message(&mapping.keys)
        && host::filter_message(&action.text)
        && action
            .description
            .as_deref()
            .is_none_or(host::filter_message)
    {
        return;
    }
    if reovim_base::editor_globals::msg_col() > 0 || reovim_base::editor_globals::msg_silent() != 0
    {
        host::put_character(i32::from(KEY_NL));
        // Typed at a more prompt.
        if reovim_base::editor_globals::got_int() {
            return;
        }
    }
    let mut modes = [0u8; 7];
    let mut length = format_map_mode_chars(mapping.mode(), &mut modes);
    host::put_string(cstr_prefix_bytes(&modes));
    loop {
        length += 1;
        if length > 3 {
            break;
        }
        host::put_character(32);
    }
    length = host::put_special(mapping.keys(), true, 0) as usize;
    loop {
        host::put_character(32);
        length += 1;
        if length >= 12 {
            break;
        }
    }
    match action.noremap {
        -1 => host::put_highlight(b"*", SPECIAL_HIGHLIGHT, false),
        REMAP_SCRIPT => host::put_highlight(b"&", SPECIAL_HIGHLIGHT, false),
        _ => host::put_character(32),
    }
    host::put_character(if local { 64 } else { 32 });
    if let Some(callback) = &action.callback {
        let description = crate::upcalls::reovim_lua_funcref_text(callback.reference());
        host::put_highlight(description.to_bytes(), SPECIAL_HIGHLIGHT, false);
    } else if action.text.is_empty() {
        host::put_highlight(b"<Nop>", SPECIAL_HIGHLIGHT, false);
    } else {
        host::put_special(action.text.as_bytes(), false, 0);
    }
    if let Some(description) = &action.description {
        host::put_string(b"\n                 ");
        host::put_string(description.as_bytes());
    }
    if reovim_base::option_values::VERBOSE.get() > 0 {
        host::last_set(action.script);
    }
    host::clear_message();
}

/// Shows the mappings of `lists` that have a mode of `mode` and match `lhs`, until the user
/// interrupts. Returns whether there was one.
fn show_mappings(
    place: Place,
    abbreviation: bool,
    lists: Range<usize>,
    mode: i32,
    lhs: &[u8],
) -> bool {
    let shown = table::matching(place, abbreviation, lists, |mapping| {
        !mapping.simplified && mapping.mode() & mode != 0 && same_start(mapping.keys(), lhs)
    });
    let mut any = false;
    for mapping in shown {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        show_mapping(&mapping, place != Place::Global);
        any = true;
    }
    any
}

/// What a mapping command does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapKind {
    Map,
    Noremap,
    Unmap,
    /// Removes the mappings with these keys, not the ones with this right side.
    UnmapKeys,
}

/// Why a mapping command failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MapError {
    Invalid,
    NoMapping,
    Exists,
    GlobalExists,
}

impl MapError {
    /// The message. The one of a mapping that exists has a place for its keys.
    fn text(self, abbreviation: bool) -> &'static CStr {
        match (self, abbreviation) {
            (Self::Invalid, _) => reovim_base::errors::E_INVARG,
            (Self::NoMapping, false) => reovim_base::errors::E_NOMAP,
            (Self::NoMapping, true) => reovim_base::errors::E_NOABBR,
            (Self::GlobalExists, true) => c"E224: Global abbreviation already exists for %s",
            (Self::GlobalExists, false) => c"E225: Global mapping already exists for %s",
            (Self::Exists, true) => c"E226: Abbreviation already exists for %s",
            (Self::Exists, false) => c"E227: Mapping already exists for %s",
        }
    }
}

/// Whether `lhs` can be an abbreviation: all word characters, or only the last one or all but the
/// last one is a word character, and no blank.
fn is_abbreviation(lhs: &[u8]) -> bool {
    let first = starts_word(lhs);
    let (mut last, mut same, mut count) = (first, None, 1);
    let mut offset = character_len(lhs);
    while offset < lhs.len() {
        count += 1;
        last = starts_word(&lhs[offset..]);
        if same.is_none() && last != first {
            same = Some(count - 1);
        }
        offset += character_len(&lhs[offset..]).max(1);
    }
    !(last && count > 2 && same.is_some_and(|same| same < count - 1))
        && !lhs.iter().any(|byte| matches!(byte, b' ' | b'\t'))
}

/// Changes the modes in which <C-C> is mapped for `place`.
fn set_ctrl_c_mapped(place: Place, buffer: &mut LiveBufferMut<'_>, change: impl Fn(i32) -> i32) {
    if place == Place::Global {
        reovim_base::editor_globals::set_mapped_ctrl_c(change(
            reovim_base::editor_globals::mapped_ctrl_c(),
        ));
    } else {
        let modes = buffer.as_ref().read(buf::MAPPED_CTRL_C);
        buffer.write(buf::MAPPED_CTRL_C, change(modes));
    }
}

/// Adds a mapping of `keys` for `buffer` or for all.
fn add_mapping(
    place: Place,
    buffer: &mut LiveBufferMut<'_>,
    abbreviation: bool,
    keys: CString,
    action: &Rc<Action>,
    mode: i32,
    simplified: bool,
) -> Rc<Mapping> {
    if keys.as_bytes().first() == Some(&CTRL_C) {
        set_ctrl_c_mapped(place, buffer, |modes| modes | mode);
    }
    let mapping = Rc::new(Mapping::new(keys, Rc::clone(action), mode, simplified));
    table::add(place, abbreviation, &mapping);
    mapping
}

/// `buf_do_map()`: adds, removes or lists mappings for `buffer`, or for all buffers when `args` say
/// so.
fn do_map(
    kind: MapKind,
    args: &mut MapArguments,
    mode: i32,
    abbreviation: bool,
    buffer: &mut LiveBufferMut<'_>,
) -> Result<(), MapError> {
    let own = Place::of(buffer.as_ref());
    let place = if args.buffer { own } else { Place::Global };
    let unmap = matches!(kind, MapKind::Unmap | MapKind::UnmapKeys);
    let noremap = if args.script {
        REMAP_SCRIPT
    } else if kind == MapKind::Noremap {
        -1
    } else {
        0
    };
    let has_lhs = !args.lhs.is_empty();
    let has_rhs = args.callback.is_some() || !args.rhs.is_empty() || args.noop;
    let print = !has_lhs || (!unmap && !has_rhs);
    if print {
        host::message_kind(reovim_base::message_kind::MessageKind::ListCmd);
    }
    if unmap && !has_lhs {
        return Err(MapError::Invalid);
    }
    let sides = [
        args.lhs.clone(),
        args.alternate_lhs.clone().unwrap_or_default(),
    ];
    let has_alternate = !sides[1].is_empty();
    let mut action = None;
    let mut made = [None, None];
    let mut result = Ok(());
    for spelling in 0..if has_alternate { 2 } else { 1 } {
        let simplified = spelling == 0 && has_alternate;
        let lhs_text = &sides[usize::from(spelling == 1 || (has_alternate && print))];
        let lhs = if has_lhs { lhs_text.as_bytes() } else { &[] };
        if lhs.len() > MAX_MAP_LHS_LEN
            || (has_lhs && abbreviation && !unmap && !is_abbreviation(lhs))
        {
            return Err(MapError::Invalid);
        }
        if has_lhs && has_rhs && abbreviation {
            reovim_base::editor_globals::set_no_abbr(false);
        }
        if print {
            host::message_start();
        }
        if unmap {
            let removed = remove_mappings(kind, place, abbreviation, mode, lhs, simplified);
            if !removed {
                if !simplified {
                    result = Err(MapError::NoMapping);
                }
            } else if lhs.first() == Some(&CTRL_C) {
                set_ctrl_c_mapped(place, buffer, |modes| modes & !mode);
            }
            continue;
        }
        let first = lhs.first().copied().unwrap_or(0);
        let own_list = table::list_of(mode, i32::from(first));
        if !has_lhs || !has_rhs {
            let of_buffer = place == Place::Global
                && show_mappings(own, abbreviation, table::all_lists(abbreviation), mode, lhs);
            let lists = if has_lhs && !abbreviation {
                own_list..own_list + 1
            } else {
                table::all_lists(abbreviation)
            };
            let any = !reovim_base::editor_globals::got_int()
                && show_mappings(place, abbreviation, lists, mode, lhs);
            if !any && !of_buffer {
                crate::input::message(
                    if abbreviation {
                        c"No abbreviation found"
                    } else {
                        c"No mapping found"
                    },
                    0,
                );
            }
            return result;
        }
        let same = |mapping: &Mapping| mapping.mode() & mode != 0 && mapping.keys() == lhs;
        if args.unique && place != Place::Global {
            let lists = table::all_lists(abbreviation);
            if table::find(Place::Global, abbreviation, lists, same).is_some() {
                return Err(MapError::GlobalExists);
            }
        }
        let action = &*action.get_or_insert_with(|| args.take_action(noremap, Source::Running));
        let list = if abbreviation { 0 } else { own_list };
        let (mut done, mut exists) = (false, false);
        table::change(place, abbreviation, list, |mapping| {
            if !same(mapping) {
                return Change::Keep;
            }
            if simplified && !mapping.simplified {
                // Leaves alone what was mapped without a simplified key.
                done = true;
                return Change::Stop;
            }
            if args.unique {
                exists = true;
                return Change::Stop;
            }
            let others = mapping.mode() & !mode;
            if others == 0 && !done {
                done = true;
                let new = Mapping::new(lhs_text.clone(), Rc::clone(action), mode, simplified);
                return Change::Replace(made[spelling].insert(Rc::new(new)).clone());
            }
            mapping.set_mode(others);
            Change::Modes
        });
        if exists {
            return Err(MapError::Exists);
        }
        if !done {
            made[spelling] = Some(add_mapping(
                place,
                buffer,
                abbreviation,
                lhs_text.clone(),
                action,
                mode,
                simplified,
            ));
        }
    }
    if let [Some(first), Some(second)] = &made {
        Mapping::pair(first, second);
    }
    result
}

/// Takes `mode` away from the mappings of the keys `lhs`; without one, and unless only keys count,
/// from the mappings to `lhs`. Returns whether there was one.
fn remove_mappings(
    kind: MapKind,
    place: Place,
    abbreviation: bool,
    mode: i32,
    lhs: &[u8],
    simplified: bool,
) -> bool {
    let remove = |by_keys: bool, list: usize| {
        let mut removed = false;
        table::change(place, abbreviation, list, |mapping| {
            if mapping.mode() & mode == 0 {
                return Change::Keep;
            }
            let text = if by_keys {
                mapping.keys()
            } else {
                mapping.action.text.as_bytes()
            };
            // An abbreviation may have blanks after it.
            let rest = lhs.strip_prefix(text);
            let is_it = rest.is_some_and(|rest| {
                rest.is_empty() || (abbreviation && by_keys && only_white_bytes(rest))
            });
            if !is_it {
                return Change::Keep;
            }
            if simplified && !mapping.simplified {
                return Change::Stop;
            }
            mapping.set_mode(mapping.mode() & !mode);
            removed = true;
            Change::Modes
        });
        removed
    };
    let first = lhs.first().copied().unwrap_or(0);
    let list = if abbreviation {
        0
    } else {
        table::list_of(mode, i32::from(first))
    };
    let mut removed = remove(true, list);
    if !removed && kind == MapKind::Unmap {
        for list in table::all_lists(abbreviation) {
            removed |= remove(false, list);
        }
    }
    removed
}
fn only_white_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| matches!(b, b' ' | b'\t'))
}
fn map_key_matches(entry_key: &[u8], query_key: &[u8], exact: bool) -> bool {
    if exact && entry_key.len() != query_key.len() {
        return false;
    }
    same_start(entry_key, query_key)
}
fn langmap_lookup(entries: &[LanguageEntry], character: i32) -> i32 {
    entries
        .binary_search_by_key(&character, |entry| entry.from)
        .map_or(character, |idx| entries[idx].to)
}
/// Reads the argument of a mapping command and applies it to the current buffer or to all. `args`
/// keeps the left side.
fn apply_mapping(
    kind: MapKind,
    argument: &CStr,
    mode: i32,
    abbreviation: bool,
    args: &mut MapArguments,
) -> Result<(), MapError> {
    if !str_to_mapargs(argument, kind == MapKind::Unmap, args) {
        return Err(MapError::Invalid);
    }
    let mut buffer = curbuf_live_mut().expect("curbuf is live");
    do_map(kind, args, mode, abbreviation, &mut buffer)
}
/// `do_map()`: applies the mapping command whose argument is `argument`.
pub(crate) fn map_from_argument(kind: MapKind, argument: &CStr, mode: i32) {
    let _ = apply_mapping(kind, argument, mode, false, &mut MapArguments::default());
}
/// `add_map()`: maps `lhs` to `rhs`, which is not mapped again.
#[unsafe(export_name = "reovim_upcall_l5i_map_add")]
pub fn add_map(lhs: &[u8], rhs: &[u8], mode: i32, local: bool) {
    let mut args = MapArguments {
        buffer: local,
        ..MapArguments::default()
    };
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    args.set_sides(lhs, rhs, cpo.to_bytes());
    let mut buffer = curbuf_live_mut().expect("curbuf is live");
    let _ = do_map(MapKind::Noremap, &mut args, mode, false, &mut buffer);
}
/// Sets what the argument of the mapping command `command`, whose number is `command_index`,
/// completes to.
pub(crate) fn set_context_in_map_cmd(
    xp: &Expand,
    command: &CStr,
    argument: &CStr,
    force: bool,
    abbreviation: bool,
    unmap: bool,
    command_index: i32,
) {
    if force && command_index != COMMAND_MAP && command_index != COMMAND_UNMAP {
        xp.context.set(expand::NOTHING);
        return;
    }
    let modes = if unmap {
        parse_command_mode(command.to_bytes(), force || abbreviation).0
    } else if abbreviation {
        MODE_INSERT_CMDLINE
    } else {
        MODE_INSERT_CMDLINE | MODE_MAP_ALL
    };
    let (skip, local) = skip_map_cmd_args(argument.to_bytes());
    MAP_EXPAND.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        ctx.modes = modes;
        ctx.is_abbrev = abbreviation;
        ctx.local = local;
    });
    xp.complete(expand::MAPPINGS, argument, skip);
}
/// Pure Safe Rust encoder for Lua callback reference RHS (`<Cmd>lua ...` internal key protocol:
/// `[K_SPECIAL, KS_EXTRA, 103]` + signed decimal `lua_reference` + `\r`).
fn encode_lua_ref_rhs(lua_reference: i32) -> ([u8; 64], usize) {
    let mut bytes = [0u8; 64];
    bytes[..3].copy_from_slice(&[K_SPECIAL, KS_EXTRA, 103]);
    let mut digits = [0u8; 10];
    let mut count = 0usize;
    let mut number = lua_reference.unsigned_abs();
    loop {
        digits[count] = b'0' + (number % 10) as u8;
        count += 1;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    let mut end = 3usize;
    if lua_reference < 0 {
        bytes[end] = b'-';
        end += 1;
    }
    for &digit in digits[..count].iter().rev() {
        bytes[end] = digit;
        end += 1;
    }
    bytes[end] = KEY_CR;
    end += 1;
    (bytes, end)
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ParsedMapArgs<'a> {
    buffer: bool,
    expression: bool,
    nowait: bool,
    script: bool,
    silent: bool,
    unique: bool,
    lhs: &'a [u8],
    rhs: &'a [u8],
}

/// Pure Safe Rust parser for `:map` / `:unmap` argument strings: extracts `<buffer>`, `<nowait>`,
/// `<silent>`, `<special>`, `<script>`, `<expr>`, `<unique>` flags and splits escaped LHS/RHS.
fn parse_str_to_mapargs(text: &[u8], unmap: bool, backslash: bool) -> Option<ParsedMapArgs<'_>> {
    let mut parsed = ParsedMapArgs::default();
    let mut i = text
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(text.len());
    loop {
        let rest = &text[i..];
        let len = if rest.starts_with(b"<buffer>") {
            parsed.buffer = true;
            8
        } else if rest.starts_with(b"<nowait>") {
            parsed.nowait = true;
            8
        } else if rest.starts_with(b"<silent>") {
            parsed.silent = true;
            8
        } else if rest.starts_with(b"<special>") {
            9
        } else if rest.starts_with(b"<script>") {
            parsed.script = true;
            8
        } else if rest.starts_with(b"<expr>") {
            parsed.expression = true;
            6
        } else if rest.starts_with(b"<unique>") {
            parsed.unique = true;
            8
        } else {
            break;
        };
        i += len;
        while i < text.len() && matches!(text[i], b' ' | b'\t') {
            i += 1;
        }
    }
    let lhs_start = i;
    let mut end = lhs_start;
    while end < text.len() && (unmap || !matches!(text[end], b' ' | b'\t')) {
        if (text[end] == CTRL_V || (backslash && text[end] == b'\\')) && end + 1 < text.len() {
            end += 1;
        }
        end += 1;
    }
    let lhs = &text[lhs_start..end];
    if lhs.len() > MAX_PARSED_LHS_LEN {
        return None;
    }
    while end < text.len() && matches!(text[end], b' ' | b'\t') {
        end += 1;
    }
    parsed.lhs = lhs;
    parsed.rhs = &text[end..];
    Some(parsed)
}

/// Parses `text`, the argument of a mapping command, into `args`. Returns false when it is wrong.
fn str_to_mapargs(text: &CStr, unmap: bool, args: &mut MapArguments) -> bool {
    *args = MapArguments::default();
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    let cpo = cpo.to_bytes();
    let Some(parsed) = parse_str_to_mapargs(text.to_bytes(), unmap, !cpo.contains(&b'B')) else {
        return false;
    };
    args.buffer = parsed.buffer;
    args.expression = parsed.expression;
    args.nowait = parsed.nowait;
    args.script = parsed.script;
    args.silent = parsed.silent;
    args.unique = parsed.unique;
    args.set_sides(parsed.lhs, parsed.rhs, cpo) && args.lhs.count_bytes() <= MAX_MAP_LHS_LEN
}
fn parse_command_mode(bytes: &[u8], force: bool) -> (i32, usize) {
    let mode = match bytes.first().copied() {
        Some(b'i') => MODE_INSERT,
        Some(b'l') => MODE_LANGMAP,
        Some(b'c') => MODE_CMDLINE,
        Some(b'n') if bytes.get(1) != Some(&b'o') => MODE_NORMAL,
        Some(b'v') => MODE_VISUAL_SELECT,
        Some(b'x') => MODE_VISUAL,
        Some(b's') => MODE_SELECT,
        Some(b'o') => MODE_OP_PENDING,
        Some(b't') => MODE_TERMINAL,
        _ => {
            return (
                if force {
                    MODE_INSERT_CMDLINE
                } else {
                    MODE_MAP_ALL
                },
                0,
            );
        }
    };
    (mode, 1)
}

fn parse_map_mode_string(bytes: &[u8], abbreviation: bool) -> i32 {
    let bytes = if bytes.is_empty() {
        b" ".as_slice()
    } else {
        bytes
    };
    let mut mode = 0i32;
    for &byte in bytes {
        mode |= match byte {
            b'i' => MODE_INSERT,
            b'l' => MODE_LANGMAP,
            b'c' => MODE_CMDLINE,
            b'n' => MODE_NORMAL,
            b'x' => MODE_VISUAL,
            b's' => MODE_SELECT,
            b'o' => MODE_OP_PENDING,
            b't' => MODE_TERMINAL,
            b'v' => MODE_VISUAL_SELECT,
            b'!' => MODE_INSERT_CMDLINE,
            b' ' => MODE_MAP_ALL,
            _ => return 0,
        };
    }
    if abbreviation && mode & !MODE_INSERT_CMDLINE != 0 {
        return 0;
    }
    if !abbreviation
        && mode & (mode - 1) != 0
        && !((mode & MODE_INSERT_CMDLINE != 0 && mode & !MODE_INSERT_CMDLINE == 0)
            || (mode & MODE_MAP_ALL != 0 && mode & !MODE_MAP_ALL == 0))
    {
        return 0;
    }
    mode
}

/// Takes `mode` away from all mappings or abbreviations of `place` (`map_clear_mode()`).
fn clear_mode(place: Place, mode: i32, abbreviation: bool) {
    for list in table::all_lists(abbreviation) {
        table::change(place, abbreviation, list, |mapping| {
            if mapping.mode() & mode == 0 {
                return Change::Keep;
            }
            mapping.set_mode(mapping.mode() & !mode);
            Change::Modes
        });
    }
    table::trim(place);
}
/// Removes the mappings, or the abbreviations, that only `buffer` has.
#[unsafe(export_name = "reovim_upcall_l5i_map_clear_buffer")]
pub fn clear_buffer_mappings(buffer: LiveBuffer<'_>, abbreviation: bool) {
    clear_mode(Place::of(buffer), 0xff, abbreviation);
}
/// Whether a mapping of the modes `mode` has `right` in its right side.
#[unsafe(export_name = "reovim_upcall_l5i_map_to_exists_mode")]
pub fn map_to_exists_mode(right: &[u8], mode: i32, abbreviation: bool) -> bool {
    [Place::Global, Place::current()].into_iter().any(|place| {
        table::find(
            place,
            abbreviation,
            table::all_lists(abbreviation),
            |mapping| {
                mapping.mode() & mode != 0
                    && bytes_contains_subslice(mapping.action.text.as_bytes(), right)
            },
        )
        .is_some()
    })
}
/// The mapping of the modes `mode` for `keys`, or with keys that start like them, and whether it is
/// one of the current buffer (`check_map()`).
fn check_map(
    keys: &[u8],
    mode: i32,
    exact: bool,
    abbreviation: bool,
) -> Option<(Rc<Mapping>, bool)> {
    [Place::current(), Place::Global]
        .into_iter()
        .find_map(|place| {
            let lists = table::all_lists(abbreviation);
            let found = table::find(place, abbreviation, lists, |mapping| {
                mapping.mode() & mode != 0 && map_key_matches(mapping.keys(), keys, exact)
            })?;
            Some((found, place != Place::Global))
        })
}
/// Updates the main-thread multi-byte `'langmap'` table.
pub fn reovim_langmap_set_entry(from: i32, to: i32) {
    LANGMAP_TABLE.with(|t| t.borrow_mut().set_entry(from, to));
}
/// Queries the main-thread multi-byte `'langmap'` table.
pub fn reovim_langmap_adjust_mb(character: i32) -> i32 {
    LANGMAP_TABLE.with(|t| t.borrow().adjust_mb(character))
}
/// Resets `'langmap'` to no translation (`langmap_init()`).
pub fn reovim_langmap_init() {
    reovim_base::editor_globals::reset_langmap_mapchar();
    LANGMAP_TABLE.with(|t| t.borrow_mut().clear());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LangmapError<'a> {
    MissingCharacter(i32),
    ExtraCharacters(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LangmapPair<'a> {
    from: i32,
    from_bytes: &'a [u8],
    to: i32,
    to_bytes: &'a [u8],
}

/// Pure Safe Rust parser for `'langmap'` (both paired `ab,cd` and semicolon `ab;cd` forms,
/// with `\` escaping). Invokes `on_pair` for each mapped character pair.
fn parse_langmap_bytes<'a>(
    input: &'a [u8],
    cluster_len: impl Fn(&[u8]) -> usize,
    decode_char: impl Fn(&[u8]) -> i32,
    mut on_pair: impl FnMut(LangmapPair<'a>),
) -> Result<(), LangmapError<'a>> {
    let mut source = 0usize;
    while source < input.len() {
        let mut scan = source;
        while scan < input.len() && !matches!(input[scan], b',' | b';') {
            if input[scan] == b'\\' && scan + 1 < input.len() {
                scan += 1;
            }
            scan = (scan + cluster_len(&input[scan..]).max(1)).min(input.len());
        }
        let mut paired = (input.get(scan) == Some(&b';')).then_some(scan + 1);
        while source < input.len() {
            if input[source] == b',' {
                source += 1;
                break;
            }
            if input[source] == b'\\' && source + 1 < input.len() {
                source += 1;
            }
            let from_bytes = &input[source..];
            let from = decode_char(from_bytes);
            let mut to = 0i32;
            let mut to_bytes: &[u8] = b"";
            if let Some(ref mut p) = paired {
                if *p < input.len() && input[*p] != b',' {
                    if input[*p] == b'\\' {
                        *p = (*p + 1).min(input.len());
                    }
                    if *p < input.len() {
                        to_bytes = &input[*p..];
                        to = decode_char(to_bytes);
                    }
                }
            } else {
                source = (source + cluster_len(&input[source..]).max(1)).min(input.len());
                if source < input.len() && input[source] != b',' {
                    if input[source] == b'\\' {
                        source = (source + 1).min(input.len());
                    }
                    if source < input.len() {
                        to_bytes = &input[source..];
                        to = decode_char(to_bytes);
                    }
                }
            }
            if to == 0 {
                return Err(LangmapError::MissingCharacter(from));
            }
            on_pair(LangmapPair {
                from,
                from_bytes,
                to,
                to_bytes,
            });
            source = (source + cluster_len(&input[source..]).max(1)).min(input.len());
            if let Some(ref mut p) = paired {
                *p = (*p + cluster_len(&input[*p..]).max(1)).min(input.len());
                if input.get(source) == Some(&b';') {
                    source = *p;
                    if source < input.len() {
                        if input[source] != b',' {
                            return Err(LangmapError::ExtraCharacters(&input[source..]));
                        }
                        source += 1;
                    }
                    break;
                }
            }
        }
    }
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn did_set_langmap(arguments: &mut crate::options::OptionSet<'_>) -> *const u8 {
    reovim_langmap_init();
    let langmap = reovim_base::option_values::LANGMAP.read();
    let parsed = parse_langmap_bytes(langmap.to_bytes(), character_len, first_character, |pair| {
        if pair.from >= 256 {
            reovim_langmap_set_entry(pair.from, pair.to);
        } else {
            if pair.to > 255 {
                let start = |text: &[u8]| {
                    let length = decode_with_length_slice(text).0;
                    text[..length.min(text.len())].to_vec()
                };
                host::warn_mapping(&start(pair.from_bytes), &start(pair.to_bytes));
            }
            reovim_base::editor_globals::set_langmap_mapchar(pair.from as u8, pair.to as u8);
        }
    });
    match parsed {
        Ok(()) => ptr::null(),
        Err(LangmapError::MissingCharacter(from)) => {
            let format =
                reovim_base::typed_refs::buffer_file_format(Some(arguments.buffer.as_ref()));
            let shown = crate::value::expression::text::transchar(from, format);
            arguments.error.write(
                c"E357: 'langmap': Matching character missing for %s",
                cstr_prefix(&shown).0,
            )
        }
        Err(LangmapError::ExtraCharacters(tail)) => arguments.error.write(
            c"E358: 'langmap': Extra characters after semicolon: %s",
            tail,
        ),
    }
}
/// Maps a `:makemap` mode bitmask and abbreviation flag to its mode prefix bytes (empty slice
/// for global `map`/`abbr`) and command name, or `None` for illegal modes (`E228`).
fn makemap_mode_spec(mode: i32, abbreviation: bool) -> Option<(&'static [u8], &'static CStr)> {
    let default_cmd = if abbreviation { c"abbr" } else { c"map" };
    match mode {
        71 => Some((b"", default_cmd)),
        1 => Some((b"n", default_cmd)),
        2 => Some((b"x", default_cmd)),
        64 => Some((b"s", default_cmd)),
        4 => Some((b"o", default_cmd)),
        3 => Some((b"nx", default_cmd)),
        65 => Some((b"ns", default_cmd)),
        5 => Some((b"no", default_cmd)),
        66 => Some((b"v", default_cmd)),
        6 => Some((b"xo", default_cmd)),
        68 => Some((b"so", default_cmd)),
        67 => Some((b"nv", default_cmd)),
        7 => Some((b"nxo", default_cmd)),
        69 => Some((b"nso", default_cmd)),
        70 => Some((b"vo", default_cmd)),
        24 => Some((b"", if abbreviation { c"abbr" } else { c"map!" })),
        8 => Some((b"c", default_cmd)),
        16 => Some((b"i", default_cmd)),
        32 => Some((b"l", default_cmd)),
        128 => Some((b"t", default_cmd)),
        _ => None,
    }
}

/// Pure Safe Rust formatter for `reovim_put_escstr`: escapes mapping/option strings for `:mkexrc`
/// output (`what = 0` LHS, `1` RHS, `2` option string).
fn format_escstr_bytes(
    text: &[u8],
    what: i32,
    mut unescape_mb: impl FnMut(&[u8], &mut [u8; 6]) -> Option<(usize, usize, i32)>,
    mut append_special: impl FnMut(i32, i32, &mut Vec<u8>),
) -> Vec<u8> {
    if text.is_empty() && what == 1 {
        return b"<Nop>".to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut buffer = [0u8; 6];
    let mut i = 0usize;
    while i < text.len() {
        if let Some((consumed, len, _)) = unescape_mb(&text[i..], &mut buffer) {
            out.extend_from_slice(&buffer[..len]);
            i = (i + consumed.max(1)).min(text.len());
            continue;
        }
        let mut character = i32::from(text[i]);
        if character == 128 && what != 2 {
            let mut modifiers = 0;
            if text.get(i + 1) == Some(&252) {
                modifiers = i32::from(text.get(i + 2).copied().unwrap_or(0));
                i = (i + 3).min(text.len());
                if let Some((consumed, _, ch)) = unescape_mb(&text[i..], &mut buffer) {
                    character = ch;
                    i = (i + consumed).saturating_sub(1).min(text.len());
                } else {
                    character = i32::from(text.get(i).copied().unwrap_or(0));
                }
            }
            if character == 128 {
                let second = text.get(i + 1).copied().unwrap_or(0);
                let third = text.get(i + 2).copied().unwrap_or(0);
                character = match second {
                    254 => 128,
                    255 => -(255 + (88 << 8)),
                    s => -(i32::from(s) + (i32::from(third) << 8)),
                };
                i = (i + 2).min(text.len());
            }
            if character < 0 || modifiers != 0 {
                append_special(character, modifiers, &mut out);
                i = (i + 1).min(text.len());
                continue;
            }
        }
        if character == 10 {
            out.extend_from_slice(if what == 2 { b"\\\x16\n" } else { b"<NL>" });
            i += 1;
            continue;
        }
        if what == 2 && matches!(character, 32 | 9 | 34 | 92) {
            out.push(92);
        } else if !(32..=126).contains(&character)
            || character == 124
            || (what == 0 && character == 32)
            || (what == 1 && i == 0 && character == 32)
            || (what != 2 && character == 60)
        {
            out.push(22);
        }
        out.push(character as u8);
        i += 1;
    }
    out
}

/// `text` with the escapes of a script that sets it: a left side (`what` 0), a right side (1) or an
/// option value (2).
fn escaped_for_script(text: &[u8], what: i32) -> Vec<u8> {
    format_escstr_bytes(
        text,
        what,
        |rest, decoded| {
            // A character has at most four escaped bytes.
            let rest = &rest[..rest.len().min(15)];
            let (read, character, length) =
                mb_unescape_slice(rest, K_SPECIAL, K_SPECIAL_ENCODED, KE_S_NL)?;
            decoded[..length].copy_from_slice(&character[..length]);
            Some((read, length, first_character(&character[..length])))
        },
        append_special_key,
    )
}

/// Writes `text` for a script to the C stream `file`; 0 after an error.
///
/// # Safety
/// `file` is an open C stream, and `text` is NUL-terminated.
pub(crate) unsafe fn put_escstr(file: *mut c_void, text: *const u8, what: i32) -> i32 {
    // SAFETY: as the caller promises.
    let (text, put) = unsafe { (CStr::from_ptr(text.cast()), |byte| fputc(byte, file)) };
    let written = escaped_for_script(text.to_bytes(), what)
        .into_iter()
        .all(|byte| put(i32::from(byte)) >= 0);
    i32::from(written)
}

/// The commands that map again what `buffer` has, or what all buffers have (`makemap()`), and
/// whether every mapping could be written.
#[unsafe(export_name = "reovim_upcall_l5i_map_makemap")]
pub fn makemap(buffer: Option<LiveBuffer<'_>>) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut saved_compatibility = false;
    for abbreviation in [false, true] {
        let lists = table::all_lists(abbreviation);
        let mappings = table::matching(Place::of_opt(buffer), abbreviation, lists, |mapping| {
            let action = &mapping.action;
            // Not the ones of a script, and not <Plug> ones.
            action.noremap != REMAP_SCRIPT
                && action.callback.is_none()
                && !bytes_contains_subslice(action.text.as_bytes(), &[K_SPECIAL, KS_EXTRA, 82])
        });
        for mapping in mappings {
            let action = &mapping.action;
            let (keys, text) = (mapping.keys(), action.text.as_bytes());
            let Some((prefixes, command)) = makemap_mode_spec(mapping.mode(), abbreviation) else {
                crate::message::iemsg_cstr(c"E228: makemap: Illegal mode");
                return (out, false);
            };
            if !saved_compatibility {
                let is_special = |byte: &u8| matches!(*byte, K_SPECIAL | KEY_NL);
                saved_compatibility = text.is_empty() || text.iter().chain(keys).any(is_special);
                if saved_compatibility {
                    out.extend_from_slice(b"let s:cpo_save=&cpo\nset cpo&vim\n");
                }
            }
            let rounds: &[u8] = if prefixes.is_empty() { &[0] } else { prefixes };
            for &prefix in rounds {
                if prefix != 0 {
                    out.push(prefix);
                }
                if action.noremap != 0 {
                    out.extend_from_slice(b"nore");
                }
                out.extend_from_slice(command.to_bytes());
                for (enabled, flag) in [
                    (buffer.is_some(), &b" <buffer>"[..]),
                    (action.nowait, b" <nowait>"),
                    (action.silent, b" <silent>"),
                    (action.expression, b" <expr>"),
                ] {
                    if enabled {
                        out.extend_from_slice(flag);
                    }
                }
                out.push(b' ');
                out.extend(escaped_for_script(keys, 0));
                out.push(b' ');
                out.extend(escaped_for_script(text, 1));
                out.push(b'\n');
            }
        }
    }
    if saved_compatibility {
        out.extend_from_slice(b"let &cpo=s:cpo_save\nunlet s:cpo_save\n");
    }
    (out, true)
}

fn append_special_key(character: i32, modifiers: i32, text: &mut Vec<u8>) {
    text.extend(reovim_base::keycodes::special_key_name(
        character, modifiers,
    ));
}

/// The left-hand sides of mappings and the arguments of `:map` that match: scored against `fuzzy`
/// when that is given.
#[unsafe(export_name = "reovim_upcall_l5i_map_expand")]
pub fn reovim_expand_mappings(
    fuzzy: Option<&CStr>,
    is_match: &mut NameMatches<'_>,
) -> Option<FoundNames> {
    let context = MAP_EXPAND.with(|context| *context.borrow());
    let mut found = FoundNames::with_room(32);
    let mut scores = Vec::new();
    let mut look_at = |name: &CStr| {
        if let Some(pattern) = fuzzy {
            let score = crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_score(
                name.to_bytes(),
                pattern.to_bytes(),
            );
            let Some(score) = score else { return };
            scores.push(score);
        } else if !is_match(name) {
            return;
        }
        found.push(name.to_bytes());
    };
    for argument in [
        c"<silent>",
        c"<unique>",
        c"<script>",
        c"<expr>",
        c"<buffer>",
        c"<nowait>",
        c"<special>",
    ] {
        if !(context.local && argument == c"<buffer>") {
            look_at(argument);
        }
    }
    let backslash = reovim_base::option_values::CPOPTIONS
        .read()
        .to_bytes()
        .contains(&b'B');
    // Abbreviations of the buffer are not completed.
    let place = if context.local && !context.is_abbrev {
        Place::current()
    } else {
        Place::Global
    };
    let lists = table::all_lists(context.is_abbrev);
    let mappings = table::matching(place, context.is_abbrev, lists, |mapping| {
        !mapping.simplified && mapping.mode() & context.modes != 0
    });
    let mut typed = Vec::new();
    for mapping in mappings {
        typed.clear();
        translate_mapping_bytes(mapping.keys(), backslash, &mut typed, append_special_key);
        typed.push(0);
        look_at(CStr::from_bytes_until_nul(&typed).expect("a NUL was added"));
    }
    if fuzzy.is_some() {
        found.arrange(highest_first(&scores));
    } else {
        found.sort_by(Ord::cmp);
    }
    found.drop_repeated(|before, name| before == name);
    (!found.is_empty()).then_some(found)
}

/// A value in the description of a mapping.
pub enum MappingField<'a> {
    Text(&'a [u8]),
    Number(i64),
    /// The reference still belongs to the mapping.
    Callback(i32),
}

/// Gives `put` what maparg() (`compatible`) or nvim_get_keymap() tells of `mapping`, which `buffer`
/// has; `alternate` are its keys in another spelling.
fn describe(
    mapping: &Mapping,
    alternate: Option<&[u8]>,
    buffer: i32,
    abbreviation: bool,
    compatible: bool,
    put: &mut dyn FnMut(&'static CStr, MappingField<'_>),
) {
    use crate::message::with_str2special;
    use MappingField::{Callback, Number, Text};
    let action = &*mapping.action;
    if let Some(callback) = &action.callback {
        put(c"callback", Callback(callback.reference()));
    } else if compatible {
        put(c"rhs", Text(action.original.as_bytes()));
    } else {
        with_str2special(action.text.as_bytes(), false, true, |text| {
            put(c"rhs", Text(text));
        });
    }
    if let Some(description) = &action.description {
        put(c"desc", Text(description.as_bytes()));
    }
    with_str2special(mapping.keys(), compatible, !compatible, |text| {
        put(c"lhs", Text(text));
    });
    put(c"lhsraw", Text(mapping.keys()));
    if let Some(alternate) = alternate {
        put(c"lhsrawalt", Text(alternate));
    }
    let noremap = if !compatible && action.noremap == REMAP_SCRIPT {
        2
    } else {
        i64::from(action.noremap != 0)
    };
    let mut number = |key: &'static CStr, number: i64| put(key, Number(number));
    number(c"noremap", noremap);
    number(c"script", i64::from(action.noremap == REMAP_SCRIPT));
    number(c"expr", i64::from(action.expression));
    number(c"silent", i64::from(action.silent));
    number(c"sid", i64::from(action.script.id));
    number(c"scriptversion", 1);
    number(c"lnum", i64::from(action.script.line));
    number(c"buffer", i64::from(buffer));
    if !compatible {
        number(c"buf", i64::from(buffer));
    }
    number(c"nowait", i64::from(action.nowait));
    number(c"replace_keycodes", i64::from(action.replace_keycodes));
    let mut modes = [0u8; 7];
    format_map_mode_chars(mapping.mode(), &mut modes);
    put(c"mode", Text(cstr_prefix_bytes(&modes)));
    put(c"abbr", Number(i64::from(abbreviation)));
    put(c"mode_bits", Number(i64::from(mapping.mode())));
}

/// Adds the description of `mapping` for maparg() to `dict`.
fn add_description(
    dict: &mut DictMut<'_>,
    mapping: &Mapping,
    alternate: Option<&[u8]>,
    local: bool,
    abbreviation: bool,
) {
    describe(
        mapping,
        alternate,
        i32::from(local),
        abbreviation,
        true,
        &mut |key, field| {
            let key = key.to_bytes();
            match field {
                MappingField::Text(text) => {
                    dict.add_string(key, text);
                }
                MappingField::Number(number) => {
                    dict.insert_value(key, Value::new(TypedPayload::Number(number)));
                }
                MappingField::Callback(reference) => {
                    let name = crate::value::expression::evaluator::userfunc::register_script_ref(
                        ScriptEngine::Lua,
                        crate::upcalls::reovim_lua_copy_ref(reference),
                    );
                    // SAFETY: `name` is the NUL-terminated name of the function that was registered.
                    let name = unsafe { CStr::from_ptr(name.cast()) };
                    let name = crate::value::duplicate_text(name.to_bytes());
                    dict.insert_value(key, Value::new(TypedPayload::Func(name)));
                }
            }
        },
    );
}

/// `hasmapto({what} [, {mode} [, {abbr}]])`
pub fn hasmapto(args: &mut [Value], ret: &mut Value) {
    let (mut what, mut mode) = ([0; 65], [0; 65]);
    let mut arguments = args.iter();
    let what = text_or_empty(arguments.next(), &mut what);
    let mode = arguments
        .next()
        .map_or(&b"nvo"[..], |value| text_or_empty(Some(value), &mut mode));
    let abbreviation = arguments.next().is_some_and(|abbr| number_of(abbr) != 0);
    ret.set_number(i64::from(map_to_exists(what, mode, abbreviation)));
}

/// The number of `value`; 0 when it is no number, which was reported.
fn number_of(value: &Value) -> i64 {
    value.get_number(Some(&mut false))
}

/// The text of `value`; an empty one when it is no text, which was reported.
fn text_or_empty<'a>(value: Option<&'a Value>, buffer: &'a mut [u8; 65]) -> &'a [u8] {
    value
        .and_then(|value| ValueRef::from_value(value).str_bytes(buffer))
        .unwrap_or_default()
}

/// maparg() and mapcheck(), which takes a mapping that only starts like the keys.
fn get_maparg(args: &[Value], ret: &mut Value, exact: bool) {
    ret.set_payload(TypedPayload::Text(ptr::null_mut()));
    let (mut keys, mut mode) = ([0; 65], [0; 65]);
    let mut arguments = args.iter();
    let keys = text_or_empty(arguments.next(), &mut keys);
    if keys.is_empty() {
        return;
    }
    let mode = arguments.next().map_or(Some(&b""[..]), |value| {
        ValueRef::from_value(value).str_bytes(&mut mode)
    });
    let mut flag = || arguments.next().is_some_and(|value| number_of(value) != 0);
    let (abbreviation, dictionary) = (flag(), flag());
    let Some(mode) = mode else { return };
    let (mode, _) = parse_command_mode(mode, false);
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    let cpo = cpo.to_bytes();
    let mut simplified = false;
    let left = c_text(replace_termcodes(keys, 0, 3, Some(&mut simplified), cpo));
    let found = if simplified {
        // The spelling without simplified keys tells what is mapped.
        let alternate = c_text(replace_termcodes(keys, 0, 3 | NO_SIMPLIFY, None, cpo));
        check_map(alternate.as_bytes(), mode, exact, abbreviation)
    } else {
        check_map(left.as_bytes(), mode, exact, abbreviation)
    };
    if dictionary {
        let Some(mut dict) = ret.alloc_dict() else {
            return;
        };
        if let Some((mapping, local)) = found {
            let alternate = simplified.then_some(left.as_bytes());
            add_description(&mut dict, &mapping, alternate, local, abbreviation);
        }
        return;
    }
    let Some((mapping, _)) = found else { return };
    let action = &mapping.action;
    let text = if let Some(callback) = &action.callback {
        let name = crate::upcalls::reovim_lua_funcref_text(callback.reference());
        crate::value::duplicate_text(name.to_bytes())
    } else if action.text.is_empty() {
        crate::value::duplicate_text(b"<Nop>")
    } else {
        crate::message::with_str2special(
            action.text.as_bytes(),
            false,
            false,
            crate::value::duplicate_bytes,
        )
    };
    ret.set_owned_string(text);
}
/// `maparg({name} [, {mode} [, {abbr} [, {dict}]]])`
pub fn maparg(args: &mut [Value], ret: &mut Value) {
    get_maparg(args, ret, true);
}
/// `mapcheck({name} [, {mode} [, {abbr}]])`
pub fn mapcheck(args: &mut [Value], ret: &mut Value) {
    get_maparg(args, ret, false);
}
/// `maplist([{abbr}])`
pub fn maplist(args: &mut [Value], ret: &mut Value) {
    let abbreviation = args.first().is_some_and(|abbr| abbr.get_number(None) != 0);
    let Some(mut list) = ret.alloc_list(-1) else {
        return;
    };
    for place in [Place::Global, Place::current()] {
        let lists = table::all_lists(abbreviation);
        for mapping in table::matching(place, abbreviation, lists, |mapping| !mapping.simplified) {
            let mut simplified = false;
            let left = crate::message::with_str2special(mapping.keys(), true, false, |keys| {
                let cpo = reovim_base::option_values::CPOPTIONS.read();
                replace_termcodes(keys, 0, 3, Some(&mut simplified), cpo.to_bytes())
            });
            let mut value = Value::new(TypedPayload::Unknown);
            if let Some(mut dict) = value.alloc_dict() {
                let alternate = simplified.then(|| cstr_prefix_bytes(&left));
                let local = place != Place::Global;
                add_description(&mut dict, &mapping, alternate, local, abbreviation);
            }
            list.append_value(value);
        }
    }
}
/// The mappings of the mode `mode` that `buffer` has, or that all buffers have.
pub struct Keymaps {
    found: Vec<Rc<Mapping>>,
    buffer: i32,
    abbreviation: bool,
}

impl Keymaps {
    pub fn of(mode: &[u8], buffer: Option<LiveBuffer<'_>>) -> Self {
        let KeymapModeSpec {
            mode_bits,
            abbreviation,
            ..
        } = parse_keymap_mode_spec(mode);
        let lists = table::all_lists(abbreviation);
        let found = table::matching(Place::of_opt(buffer), abbreviation, lists, |mapping| {
            !mapping.simplified && mode_bits & mapping.mode() != 0
        });
        Self {
            found,
            buffer: buffer.map_or(0, |buffer| buffer.read(buf::NUMBER)),
            abbreviation,
        }
    }

    pub fn len(&self) -> usize {
        self.found.len()
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// Gives `put` the keys and values that describe the mapping at `index`.
    pub fn describe(&self, index: usize, put: &mut dyn FnMut(&'static CStr, MappingField<'_>)) {
        let mapping = &self.found[index];
        let alternate = mapping.alternate();
        let alternate = alternate.as_deref().map(Mapping::keys);
        describe(
            mapping,
            alternate,
            self.buffer,
            self.abbreviation,
            false,
            put,
        );
    }
}
/// `:map`, `:unmap` and `:abbreviate` in all their forms.
fn map_command(command: &crate::value::abi_types::Exarg, abbreviation: bool) {
    let name = command.command_text().to_bytes();
    let (mode, used) = parse_command_mode(name, command.forceit != 0 || abbreviation);
    let kind = match name.get(used) {
        Some(b'n') => MapKind::Noremap,
        Some(b'u') => MapKind::Unmap,
        _ => MapKind::Map,
    };
    let mut args = MapArguments::default();
    match apply_mapping(kind, command.argument(), mode, abbreviation, &mut args) {
        Ok(()) => {}
        Err(error @ (MapError::Exists | MapError::GlobalExists)) => {
            host::exists_error(error, abbreviation, &args.lhs);
        }
        Err(error) => {
            crate::message::emsg_cstr(error.text(abbreviation));
        }
    }
}
pub fn ex_abbreviate(command: &crate::value::abi_types::Exarg) {
    map_command(command, true);
}
pub fn ex_unmap(command: &crate::value::abi_types::Exarg) {
    map_command(command, false);
}
pub fn ex_map(command: &crate::value::abi_types::Exarg) {
    if reovim_base::editor_globals::secure() != 0 {
        reovim_base::editor_globals::set_secure(2);
        crate::message::msg_outtrans_bytes(command.command_text().to_bytes(), 0, false);
        crate::message::reovim_msg_putchar(i32::from(b'\n'));
    }
    map_command(command, false);
}
pub fn ex_mapclear(command: &crate::value::abi_types::Exarg) {
    clear_mappings(command, command.forceit != 0, false);
}
pub fn ex_abclear(command: &crate::value::abi_types::Exarg) {
    clear_mappings(command, true, true);
}
/// Removes the mappings of the modes that the name of `command` and `force` tell.
fn clear_mappings(command: &crate::value::abi_types::Exarg, force: bool, abbreviation: bool) {
    let argument = command.argument().to_bytes();
    let local = argument == b"<buffer>";
    if !local && !argument.is_empty() {
        crate::message::emsg_cstr(reovim_base::errors::E_INVARG);
        return;
    }
    let (mode, _) = parse_command_mode(command.command_text().to_bytes(), force);
    let place = if local {
        Place::current()
    } else {
        Place::Global
    };
    clear_mode(place, mode, abbreviation);
}

/// `mapset({mode}, {abbr}, {dict})` or `mapset({dict})`
pub fn mapset(args: &mut [Value], _ret: &mut Value) {
    if crate::input::check_secure() {
        return;
    }
    let missing = || crate::message::emsg_cstr(c"E460: Entries missing in mapset() dict argument");
    let mut buffer = [0; 65];
    let unknown = Value::unknown();
    let argument = |at: usize| args.get(at).unwrap_or(&unknown);
    let (mode_text, abbreviation, dictionary) = if argument(0).kind == VAL_DICT {
        let entries = argument(0).as_dict();
        let mode = entries.and_then(|entries| entries.find_value(b"mode"));
        let abbreviation = entries
            .and_then(|entries| entries.find_value(b"abbr"))
            .map_or(-1, |value| value.get_number(None));
        let Some(mode) = mode.filter(|_| abbreviation >= 0) else {
            missing();
            return;
        };
        let mode = text_or_empty(Some(mode), &mut buffer);
        (mode, abbreviation != 0, entries)
    } else {
        let Some(mode) = ValueRef::from_value(argument(0)).str_bytes(&mut buffer) else {
            return;
        };
        let abbreviation = argument(1).get_number(None) != 0;
        if !crate::value::arg_check::ArgType::Dict.check(argument(2), 2) {
            return;
        }
        (mode, abbreviation, argument(2).as_dict())
    };
    let mode = parse_map_mode_string(mode_text, abbreviation);
    if mode == 0 {
        crate::message::semsg_fmt(
            c"E1276: Illegal map mode string: '%s'",
            &[crate::message::FormatArg::Str(&c_text(mode_text.to_vec()))],
        );
        return;
    }
    let find = |key: &[u8]| dictionary.and_then(|entries| entries.find_value(key));
    let text = |key: &[u8]| {
        let mut buffer = [0; 65];
        find(key).map(|value| c_text(text_or_empty(Some(value), &mut buffer).to_vec()))
    };
    let number = |key: &[u8]| find(key).map_or(0, number_of);
    let (lhs, raw, alternate) = (text(b"lhs"), text(b"lhsraw"), text(b"lhsrawalt"));
    let mut right = text(b"rhs");
    let callback = find(b"callback")
        .and_then(crate::value::expression::evaluator::userfunc::lua_function)
        .map(LuaCallback::copy_of);
    if callback.is_some() {
        right = Some(CString::default());
    }
    let (Some(lhs), Some(raw), Some(right)) = (lhs, raw, right) else {
        missing();
        return;
    };
    let mut noremap = if number(b"noremap") != 0 { -1 } else { 0 };
    if number(b"script") != 0 {
        noremap = REMAP_SCRIPT;
    }
    let mut new = MapArguments {
        expression: number(b"expr") != 0,
        silent: number(b"silent") != 0,
        nowait: number(b"nowait") != 0,
        replace_keycodes: number(b"replace_keycodes") != 0,
        description: text(b"desc"),
        callback,
        ..MapArguments::default()
    };
    let (id, line) = (number(b"sid") as i32, number(b"lnum") as i32);
    let local = number(b"buffer") != 0;
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    let cpo = cpo.to_bytes();
    new.set_right_side(right.as_bytes(), id, cpo);
    // The old mapping goes first.
    let mut old = MapArguments {
        buffer: local,
        ..MapArguments::default()
    };
    old.set_sides(lhs.as_bytes(), b"", cpo);
    let mut buffer = curbuf_live_mut().expect("curbuf is live");
    let _ = do_map(
        MapKind::UnmapKeys,
        &mut old,
        mode,
        abbreviation,
        &mut buffer,
    );
    let source = if id == 0 {
        Source::Running
    } else {
        Source::Given { id, line }
    };
    let action = new.take_action(noremap, source);
    let place = if local {
        Place::of(buffer.as_ref())
    } else {
        Place::Global
    };
    let first = add_mapping(place, &mut buffer, abbreviation, raw, &action, mode, false);
    if let Some(alternate) = alternate {
        let second = add_mapping(
            place,
            &mut buffer,
            abbreviation,
            alternate,
            &action,
            mode,
            true,
        );
        Mapping::pair(&first, &second);
    }
}

/// Returns the prefix of `bytes` before the first embedded NUL byte (if any).
fn cstr_prefix_bytes(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(pos) => &bytes[..pos],
        None => bytes,
    }
}

/// Scans backward from `column` (down to `minimum`) to locate the abbreviation word start
/// byte offset and character count, or `None` if no valid abbreviation word precedes `column`.
fn scan_abbr_word_bounds(
    line: &[u8],
    column: usize,
    minimum: usize,
    mut prev_char: impl FnMut(usize) -> usize,
    mut is_word: impl FnMut(usize) -> bool,
    mut cluster_len: impl FnMut(usize) -> usize,
) -> Option<(usize, usize)> {
    if column == 0 || column > line.len() {
        return None;
    }
    let mut previous = prev_char(column);
    let mut identifier = true;
    let vim_abbreviation = if !is_word(previous) {
        true
    } else {
        if previous > 0 {
            identifier = is_word(prev_char(previous));
        }
        false
    };
    let mut characters = 1usize;
    while previous > minimum {
        previous = prev_char(previous);
        if matches!(line[previous], 9..=13 | 32)
            || (!vim_abbreviation && identifier != is_word(previous))
        {
            previous += cluster_len(previous);
            break;
        }
        characters += 1;
    }
    let start = previous.max(minimum);
    if start >= column {
        None
    } else {
        Some((start, characters))
    }
}

/// Encodes a special or `K_SPECIAL` (`128`) abbreviation trigger key into `out`, returning
/// `Some(3)` if encoded as a 3-byte key sequence, or `None` for ordinary characters.
fn encode_abbr_trigger_special(character: i32, out: &mut [u8; 32]) -> Option<usize> {
    if character < 0 || character == 128 {
        out[0] = 128;
        out[1] = if character == 128 {
            254
        } else {
            character.wrapping_neg() as u8
        };
        out[2] = if character == 128 {
            88
        } else {
            (character.wrapping_neg() as u32 >> 8) as u8
        };
        Some(3)
    } else {
        None
    }
}

/// Normalizes an ordinary abbreviation trigger character, returning `(needs_ctrl_v, codepoint)`.
fn prepare_abbr_trigger_char(character: i32) -> (bool, i32) {
    let needs_ctrl_v = character < 256 && !(32..=126).contains(&character);
    let normalized = if character >= 256 {
        character - 256
    } else {
        character
    };
    (needs_ctrl_v, normalized)
}

/// An abbreviation that ends at the cursor, and the characters of its left side.
struct Abbreviation {
    action: Rc<Action>,
    characters: usize,
}

/// The abbreviation in `line` before `column`; what is before `minimum` is not part of it.
fn find_abbreviation(
    character: i32,
    line: &[u8],
    column: usize,
    minimum: usize,
) -> Option<Abbreviation> {
    if reovim_base::key_input::with(|keys| keys.typeahead.no_abbreviation()) != 0
        || (super::buffer::reovim_noremap_keys() && character != CTRL_RBRACKET)
        || column == 0
    {
        return None;
    }
    let (start, characters) = scan_abbr_word_bounds(
        &line[..column],
        column,
        minimum,
        |at| {
            at.checked_sub(1)
                .map_or(0, |at| at - utf_head_off_slice(line, at))
        },
        |at| starts_word(&line[at..]),
        |at| character_len(&line[at..]),
    )?;
    let word = &line[start..column];
    let state = reovim_base::live_state::mode_state();
    let mut unescaped = Vec::new();
    let found = [Place::current(), Place::Global]
        .into_iter()
        .find_map(|place| {
            table::find(place, true, table::all_lists(true), |mapping| {
                let mut keys = mapping.keys();
                if keys.contains(&K_SPECIAL) {
                    unescaped.clear();
                    unescaped.extend_from_slice(keys);
                    unescape_keys(&mut unescaped);
                    keys = &unescaped;
                }
                abbrev_key_matches(mapping.mode(), state, keys, word)
            })
        })?;
    Some(Abbreviation {
        action: Rc::clone(&found.action),
        characters,
    })
}

/// Replaces the abbreviation in `line` before `column`, if `character` ends one: its right side and
/// `character` are typed. `line` is not read any more when an expression runs.
#[unsafe(export_name = "reovim_upcall_l5i_map_check_abbr")]
pub fn check_abbr(character: i32, line: &[u8], column: usize, minimum: usize) -> bool {
    let Some(found) = find_abbreviation(character, line, column, minimum) else {
        return false;
    };
    replace_abbreviation(character, &found);
    true
}

/// [`check_abbr`] for the text before the cursor, which is at `at`.
pub(crate) fn check_abbr_at(character: i32, at: reovim_base::Position, minimum: i32) -> bool {
    let column = at.col.max(0) as usize;
    let found = reovim_base::live_state::current_buffer().and_then(|buffer| {
        crate::cursor::with_buf_line(buffer, at.line, |line| {
            find_abbreviation(
                character,
                line,
                column.min(line.len()),
                minimum.max(0) as usize,
            )
        })
    });
    if let Some(found) = &found {
        replace_abbreviation(character, found);
    }
    found.is_some()
}

fn replace_abbreviation(character: i32, found: &Abbreviation) {
    let action = &*found.action;
    let mut character = character;
    let mut typed = Vec::new();
    if character != CTRL_RBRACKET {
        let mut encoded = [0u8; 32];
        if let Some(length) = encode_abbr_trigger_special(character, &mut encoded) {
            typed.extend_from_slice(&encoded[..length]);
        } else {
            let (needs_ctrl_v, normalized) = prepare_abbr_trigger_char(character);
            if needs_ctrl_v {
                typed.push(CTRL_V);
            }
            character = normalized;
            let length = crate::unicode::char2bytes_slice(character, &mut encoded);
            typed.extend(escaped_keys(cstr_prefix_bytes(&encoded[..length])));
        }
        super::buffer::insert_typeahead(&typed, 1, 0, true, action.silent);
    }
    let evaluated;
    let text = if action.expression {
        evaluated = evaluate_mapping(action, character);
        evaluated.as_deref()
    } else {
        Some(action.text.as_bytes())
    };
    if let Some(text) = text {
        super::buffer::insert_typeahead(text, action.noremap, 0, true, action.silent);
        reovim_base::key_input::with(|keys| {
            let length = keys.typeahead.no_abbreviation() + (text.len() + typed.len()) as i32 + 1;
            keys.typeahead.set_no_abbreviation(length);
        });
    }
    for _ in 0..found.characters {
        super::buffer::insert_typeahead(&[KEY_BS], 1, 0, true, action.silent);
    }
}

/// The keys that an `<expr>` mapping gives when `character` was typed (`eval_map_expr()`). The
/// expression can remove the mapping; its action stays with the caller.
pub(crate) fn evaluate_mapping(action: &Action, character: i32) -> Option<Vec<u8>> {
    use crate::cursor::{curwin, win_read, win_write};
    use reovim_base::editor_globals as globals;
    use reovim_base::typed_refs::win;
    globals::add_expr_map_lock(1);
    host::set_character(character);
    let cursor = win_read(curwin(), win::CURSOR);
    let (column, row) = (globals::msg_col(), globals::msg_row());
    let text = if let Some(callback) = &action.callback {
        host::call_lua(callback.reference())
    } else {
        let mut expression = action.text.as_bytes().to_vec();
        unescape_keys(&mut expression);
        crate::input::digraph::evaluate_string(&c_text(expression), false, false)
    };
    globals::add_expr_map_lock(-1);
    win_write(curwin(), win::CURSOR, cursor);
    globals::set_msg_col(column);
    globals::set_msg_row(row);
    let text = text?;
    Some(if action.replace_keycodes {
        let cpo = reovim_base::option_values::CPOPTIONS.read();
        c_text(replace_termcodes(
            text.as_bytes(),
            0,
            2,
            None,
            cpo.to_bytes(),
        ))
        .into_bytes()
    } else {
        escaped_keys(text.as_bytes())
    })
}

/// Why nvim_set_keymap() or nvim_del_keymap() failed.
pub struct KeymapError {
    pub is_validation: bool,
    pub message: Vec<u8>,
}

/// nvim_set_keymap() and, with `unmap`, nvim_del_keymap(), for `buffer` only when `local`. Takes the
/// callback out of `options`; `description` is the one that they have.
#[allow(clippy::too_many_arguments)]
pub fn modify_keymap(
    channel: u64,
    buffer: &mut LiveBufferMut<'_>,
    local: bool,
    unmap: bool,
    mode: &[u8],
    lhs: &[u8],
    rhs: &[u8],
    options: Option<(&KeymapOptions, &[u8])>,
    callback: Option<LuaCallback>,
) -> Result<(), KeymapError> {
    let mut args = MapArguments {
        callback,
        buffer: local,
        ..MapArguments::default()
    };
    if let Some((options, description)) = options {
        args.nowait = options.nowait;
        args.noremap = options.noremap;
        args.silent = options.silent;
        args.script = options.script;
        args.expression = options.expression;
        args.unique = options.unique;
        args.replace_keycodes = options.replace_keycodes;
        if options.present & KEYMAP_HAS_DESCRIPTION != 0 {
            args.description = Some(c_text(description.to_vec()));
        }
    }
    let saved = host::set_script(channel);
    let result = modify_keymap_from(buffer, unmap, mode, lhs, rhs, &mut args);
    host::restore_script(saved);
    result
}

fn modify_keymap_from(
    buffer: &mut LiveBufferMut<'_>,
    unmap: bool,
    mode: &[u8],
    lhs: &[u8],
    rhs: &[u8],
    args: &mut MapArguments,
) -> Result<(), KeymapError> {
    let invalid = |parts: &[&[u8]]| {
        Err(KeymapError {
            is_validation: true,
            message: parts.concat(),
        })
    };
    if args.replace_keycodes && !args.expression {
        return invalid(&[br#""replace_keycodes" requires "expr""#]);
    }
    let cpo = reovim_base::option_values::CPOPTIONS.read();
    let is_short = args.set_sides(lhs, rhs, cpo.to_bytes());
    let alternate = args.alternate_lhs.as_deref().unwrap_or_default();
    if !is_short || args.lhs.count_bytes().max(alternate.count_bytes()) > MAX_MAP_LHS_LEN {
        let lhs = cstr_prefix_bytes(lhs);
        return invalid(&[b"LHS exceeds maximum map length: ", lhs]);
    }
    let KeymapModeSpec {
        mode_bits,
        abbreviation,
        consumed,
    } = parse_keymap_mode_spec(mode);
    if !mode.is_empty() && consumed != mode.len() {
        return invalid(&[
            b"Invalid mode shortname: \"",
            cstr_prefix_bytes(mode),
            b"\"",
        ]);
    }
    if args.lhs.is_empty() {
        return invalid(&[b"Invalid (empty) LHS"]);
    }
    assert!(!(unmap && args.noremap));
    if unmap && !args.rhs.is_empty() {
        return invalid(&[b"Gave nonempty RHS in unmap command: ", args.rhs.as_bytes()]);
    }
    if unmap && args.callback.is_some() {
        return invalid(&[b"Gave nonempty RHS for unmap"]);
    }
    if !unmap && args.callback.is_none() && args.rhs.is_empty() {
        args.noop = true;
    }
    let kind = match (unmap, args.noremap) {
        (true, _) => MapKind::Unmap,
        (false, true) => MapKind::Noremap,
        (false, false) => MapKind::Map,
    };
    do_map(kind, args, mode_bits, abbreviation, buffer).map_err(|error| {
        // A missing abbreviation is a missing mapping here. The place for the keys is at the end of
        // the text.
        let text = error
            .text(abbreviation && error != MapError::NoMapping)
            .to_bytes();
        let message = match text.strip_suffix(b"%s") {
            Some(text) => [text, cstr_prefix_bytes(lhs)].concat(),
            None => text.to_vec(),
        };
        KeymapError {
            is_validation: false,
            message,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{parse_command_mode, parse_map_mode_string};

    #[test]
    fn parse_command_mode_distinguishes_normal_from_noremap_and_defaults() {
        assert_eq!(parse_command_mode(b"nmap", false), (1, 1));
        assert_eq!(parse_command_mode(b"n", false), (1, 1));
        assert_eq!(parse_command_mode(b"noremap", false), (71, 0));
        assert_eq!(parse_command_mode(b"noremap", true), (24, 0));
        assert_eq!(parse_command_mode(b"imap", false), (16, 1));
        assert_eq!(parse_command_mode(b"vmap", false), (66, 1));
        assert_eq!(parse_command_mode(b"tmap", false), (128, 1));
        assert_eq!(parse_command_mode(b"", false), (71, 0));
        assert_eq!(parse_command_mode(b"", true), (24, 0));
    }

    #[test]
    fn parse_map_mode_string_validates_combinations_and_abbreviations() {
        assert_eq!(parse_map_mode_string(b"", false), 71);
        assert_eq!(parse_map_mode_string(b"", true), 0);
        assert_eq!(parse_map_mode_string(b"!", false), 24);
        assert_eq!(parse_map_mode_string(b"!", true), 24);
        assert_eq!(parse_map_mode_string(b"ic", true), 24);
        assert_eq!(parse_map_mode_string(b"n", true), 0);
        assert_eq!(parse_map_mode_string(b"v", false), 66);
        assert_eq!(parse_map_mode_string(b"nv", false), 67);
        assert_eq!(parse_map_mode_string(b"ni", false), 0);
        assert_eq!(parse_map_mode_string(b"z", false), 0);
    }

    #[test]
    fn only_white_map_key_matches_and_langmap_lookup() {
        assert!(super::only_white_bytes(b""));
        assert!(super::only_white_bytes(b" \t  \t"));
        assert!(!super::only_white_bytes(b" \tx"));

        assert!(super::map_key_matches(b"jk", b"jk", true));
        assert!(!super::map_key_matches(b"jk", b"j", true));
        assert!(super::map_key_matches(b"jk", b"j", false));
        assert!(!super::map_key_matches(b"jk", b"k", false));

        let table = [
            super::LanguageEntry {
                from: 0x0430,
                to: b'f' as i32,
            },
            super::LanguageEntry {
                from: 0x0431,
                to: b',' as i32,
            },
            super::LanguageEntry {
                from: 0x0432,
                to: b'd' as i32,
            },
        ];
        assert_eq!(super::langmap_lookup(&table, 0x0430), b'f' as i32);
        assert_eq!(super::langmap_lookup(&table, 0x0432), b'd' as i32);
        assert_eq!(super::langmap_lookup(&table, 0x0440), 0x0440);
        assert_eq!(super::langmap_lookup(&[], 0x0430), 0x0430);

        assert!(super::bytes_contains_subslice(b"hello world", b""));
        assert!(super::bytes_contains_subslice(b"", b""));
        assert!(super::bytes_contains_subslice(b"hello world", b"world"));
        assert!(super::bytes_contains_subslice(b"hello world", b"hello"));
        assert!(!super::bytes_contains_subslice(b"hello world", b"worlds"));
        assert!(!super::bytes_contains_subslice(b"hi", b"hello"));

        assert!(super::abbrev_key_matches(0b101, 0b001, b"teh", b"teh"));
        assert!(!super::abbrev_key_matches(0b100, 0b001, b"teh", b"teh"));
        assert!(!super::abbrev_key_matches(0b101, 0b001, b"teh", b"the"));
        assert!(!super::abbrev_key_matches(0b101, 0b001, b"teh", b"te"));
    }

    #[test]
    fn parse_str_to_mapargs_extracts_flags_escapes_and_rejects_long_lhs() {
        let parsed = super::parse_str_to_mapargs(
            b"  <buffer> <silent> <expr> <special> a\\ b  :echo 1<CR>",
            false,
            true,
        )
        .expect("valid mapargs");
        assert!(parsed.buffer && parsed.silent && parsed.expression);
        assert!(!parsed.nowait && !parsed.script && !parsed.unique);
        assert_eq!(parsed.lhs, b"a\\ b");
        assert_eq!(parsed.rhs, b":echo 1<CR>");

        // When unmap=true, spaces are part of lhs.
        let unmapped =
            super::parse_str_to_mapargs(b"<nowait> foo bar", true, true).expect("valid unmap");
        assert!(unmapped.nowait);
        assert_eq!(unmapped.lhs, b"foo bar");
        assert_eq!(unmapped.rhs, b"");

        // LHS >= 256 bytes is rejected.
        let too_long = vec![b'x'; 256];
        assert!(super::parse_str_to_mapargs(&too_long, false, true).is_none());
    }

    #[test]
    fn translate_mapping_bytes_escapes_specials_and_respects_cpo_b() {
        let translated = |text: &[u8], backslash, append: fn(i32, i32, &mut Vec<u8>)| {
            let mut out = Vec::new();
            super::translate_mapping_bytes(text, backslash, &mut out, append);
            out
        };
        let normal = translated(b"a b\\<c>", false, |_, _, _| {});
        assert_eq!(normal, b"a\\ b\\\\\\<c>");

        let cpo_b = translated(b"a b\\<c>", true, |_, _, _| {});
        assert_eq!(cpo_b, b"a\x16 b\\\x16<c>");

        let with_special = translated(&[128, 252, 4, b'a', b'x'], false, |ch, mods, buf| {
            assert_eq!((ch, mods), (i32::from(b'a'), 4));
            buf.extend_from_slice(b"<C-a>");
        });
        assert_eq!(with_special, b"<C-a>x");
    }

    #[test]
    fn makemap_mode_spec_and_format_escstr_bytes_cover_all_modes() {
        assert_eq!(
            super::makemap_mode_spec(71, false),
            Some((&b""[..], c"map"))
        );
        assert_eq!(
            super::makemap_mode_spec(24, false),
            Some((&b""[..], c"map!"))
        );
        assert_eq!(
            super::makemap_mode_spec(24, true),
            Some((&b""[..], c"abbr"))
        );
        assert_eq!(
            super::makemap_mode_spec(7, false),
            Some((&b"nxo"[..], c"map"))
        );
        assert_eq!(super::makemap_mode_spec(999, false), None);

        assert_eq!(
            super::format_escstr_bytes(b"", 1, |_, _| None, |_, _, _| {}),
            b"<Nop>"
        );
        assert_eq!(
            super::format_escstr_bytes(b" a|\n<", 1, |_, _| None, |_, _, _| {}),
            b"\x16 a\x16|<NL>\x16<"
        );
        assert_eq!(
            super::format_escstr_bytes(b"a b\"\n", 2, |_, _| None, |_, _, _| {}),
            b"a\\ b\\\"\\\x16\n"
        );
        assert_eq!(
            super::format_escstr_bytes(
                &[128, 252, 4, b'a'],
                0,
                |_, _| None,
                |ch, mods, buf| {
                    assert_eq!((ch, mods), (i32::from(b'a'), 4));
                    buf.extend_from_slice(b"<C-a>");
                }
            ),
            b"<C-a>"
        );
    }

    #[test]
    fn parse_langmap_bytes_handles_pairs_semicolon_escapes_and_errors() {
        let ascii_decode = |s: &[u8]| i32::from(s[0]);

        let mut pairs = Vec::new();
        super::parse_langmap_bytes(
            b"ab,cd\\,e,xy;XY",
            |_| 1,
            ascii_decode,
            |p| {
                pairs.push((p.from as u8, p.to as u8));
            },
        )
        .expect("valid langmap");
        assert_eq!(
            pairs,
            vec![
                (b'a', b'b'),
                (b'c', b'd'),
                (b',', b'e'),
                (b'x', b'X'),
                (b'y', b'Y'),
            ]
        );

        let missing = super::parse_langmap_bytes(b"abc", |_| 1, ascii_decode, |_| {});
        assert_eq!(
            missing,
            Err(super::LangmapError::MissingCharacter(b'c'.into()))
        );

        let extra = super::parse_langmap_bytes(b"ab;XYZ", |_| 1, ascii_decode, |_| {});
        assert_eq!(extra, Err(super::LangmapError::ExtraCharacters(b"Z")));
    }

    #[test]
    fn langmap_table_inserts_overwrites_sorts_and_clears() {
        let mut table = super::LangmapTable::new();
        table.set_entry(0x0432, b'd' as i32);
        table.set_entry(0x0430, b'f' as i32);
        table.set_entry(0x0431, b',' as i32);
        assert_eq!(table.adjust_mb(0x0430), b'f' as i32);
        assert_eq!(table.adjust_mb(0x0431), b',' as i32);
        assert_eq!(table.adjust_mb(0x0432), b'd' as i32);
        assert_eq!(table.adjust_mb(0x0440), 0x0440);
        // Overwrite existing entry.
        table.set_entry(0x0430, b'a' as i32);
        assert_eq!(table.adjust_mb(0x0430), b'a' as i32);
        table.clear();
        assert_eq!(table.adjust_mb(0x0430), 0x0430);
    }

    #[test]
    fn skip_map_cmd_args_parses_flags_and_buffer_local() {
        assert_eq!(super::skip_map_cmd_args(b"lhs rhs"), (0, false));
        assert_eq!(
            super::skip_map_cmd_args(b"<silent> <buffer> <expr>   foo"),
            (27, true)
        );
        assert_eq!(
            super::skip_map_cmd_args(b"<nowait>\t<special> <unique> bar"),
            (28, false)
        );
    }

    #[test]
    fn abbr_word_bounds_trigger_encoding_and_cstr_prefix() {
        assert_eq!(super::cstr_prefix_bytes(b"hello\0world"), b"hello");
        assert_eq!(super::cstr_prefix_bytes(b"plain"), b"plain");
        assert_eq!(super::cstr_prefix_bytes(b"\0"), b"");

        fn is_ascii_word(line: &[u8]) -> impl Fn(usize) -> bool + '_ {
            move |idx: usize| line[idx].is_ascii_alphanumeric()
        }
        // Full-id abbreviation: `foo bar` at col 7 -> `bar` (start=4, chars=3).
        let line1 = b"foo bar";
        assert_eq!(
            super::scan_abbr_word_bounds(line1, 7, 0, |i| i - 1, is_ascii_word(line1), |_| 1,),
            Some((4, 3))
        );
        // Mixed non-word + word boundary: `a+bc` at col 4 -> `bc` (start=2, chars=2).
        let line2 = b"a+bc";
        assert_eq!(
            super::scan_abbr_word_bounds(line2, 4, 0, |i| i - 1, is_ascii_word(line2), |_| 1,),
            Some((2, 2))
        );
        // Non-id end (Vim abbreviation): `a+#` at col 3 -> `a+#` (start=0, chars=3).
        let line3 = b"a+#";
        assert_eq!(
            super::scan_abbr_word_bounds(line3, 3, 0, |i| i - 1, is_ascii_word(line3), |_| 1,),
            Some((0, 3))
        );
        // Respects minimum column clamp.
        assert_eq!(
            super::scan_abbr_word_bounds(line1, 7, 7, |i| i - 1, is_ascii_word(line1), |_| 1,),
            None
        );

        let mut out = [0u8; 32];
        assert_eq!(super::encode_abbr_trigger_special(128, &mut out), Some(3));
        assert_eq!(&out[..3], &[128, 254, 88]);
        assert_eq!(
            super::encode_abbr_trigger_special(-(0x1234), &mut out),
            Some(3)
        );
        assert_eq!(&out[..3], &[128, 0x34, 0x12]);
        assert_eq!(
            super::encode_abbr_trigger_special(b' ' as i32, &mut out),
            None
        );

        assert_eq!(super::prepare_abbr_trigger_char(b' ' as i32), (false, 32));
        assert_eq!(super::prepare_abbr_trigger_char(b'\t' as i32), (true, 9));
        assert_eq!(super::prepare_abbr_trigger_char(300), (false, 44));

        let (pos_buf, pos_len) = super::encode_lua_ref_rhs(42);
        assert_eq!(&pos_buf[..pos_len], &[128, 253, 103, b'4', b'2', 13]);
        let (neg_buf, neg_len) = super::encode_lua_ref_rhs(-7);
        assert_eq!(&neg_buf[..neg_len], &[128, 253, 103, b'-', b'7', 13]);
    }

    #[test]
    fn format_chunks_into_truncates_safely_and_nul_terminates() {
        let mut buf = [0xAAu8; 12];
        super::format_chunks_into(&mut buf, &[b"hi ", b"there"]);
        assert_eq!(&buf[..9], b"hi there\0");

        let mut small = [0xAAu8; 6];
        super::format_chunks_into(&mut small, &[b"abcd", b"efgh"]);
        assert_eq!(&small, b"abcde\0");

        let mut empty = [];
        super::format_chunks_into(&mut empty, &[b"ignored"]);
    }

    #[test]
    fn format_map_mode_chars_and_parse_hasmapto_modes() {
        let mut buf = [0u8; 7];
        let len = super::format_map_mode_chars(super::MODE_INSERT_CMDLINE, &mut buf);
        assert_eq!(&buf[..=len], b"!\0");

        let len = super::format_map_mode_chars(super::MODE_MAP_ALL, &mut buf);
        assert_eq!(&buf[..=len], b" \0");

        let len = super::format_map_mode_chars(
            super::MODE_NORMAL | super::MODE_VISUAL_SELECT | super::MODE_OP_PENDING,
            &mut buf,
        );
        assert_eq!(&buf[..=len], b" \0");

        let len = super::format_map_mode_chars(super::MODE_NORMAL | super::MODE_VISUAL, &mut buf);
        assert_eq!(&buf[..=len], b"nx\0");

        let len =
            super::format_map_mode_chars(super::MODE_OP_PENDING | super::MODE_TERMINAL, &mut buf);
        assert_eq!(&buf[..=len], b"ot\0");

        assert_eq!(
            super::parse_hasmapto_modes(b"nvo"),
            super::MODE_NORMAL | super::MODE_VISUAL_SELECT | super::MODE_OP_PENDING
        );
        assert_eq!(
            super::parse_hasmapto_modes(b"xsilc?"),
            super::MODE_VISUAL
                | super::MODE_SELECT
                | super::MODE_INSERT
                | super::MODE_LANGMAP
                | super::MODE_CMDLINE
        );
    }

    #[test]
    fn parse_keymap_mode_spec_handles_empty_force_abbrev_and_invalid_tails() {
        assert_eq!(
            super::parse_keymap_mode_spec(b""),
            super::KeymapModeSpec {
                mode_bits: super::MODE_MAP_ALL,
                abbreviation: false,
                consumed: 0,
            }
        );
        assert_eq!(
            super::parse_keymap_mode_spec(b"!"),
            super::KeymapModeSpec {
                mode_bits: super::MODE_INSERT_CMDLINE,
                abbreviation: false,
                consumed: 1,
            }
        );
        assert_eq!(
            super::parse_keymap_mode_spec(b"!a"),
            super::KeymapModeSpec {
                mode_bits: super::MODE_INSERT_CMDLINE,
                abbreviation: true,
                consumed: 2,
            }
        );
        assert_eq!(
            super::parse_keymap_mode_spec(b"ia"),
            super::KeymapModeSpec {
                mode_bits: super::MODE_INSERT,
                abbreviation: true,
                consumed: 2,
            }
        );
        let bad = super::parse_keymap_mode_spec(b"na");
        assert_eq!(bad.mode_bits, super::MODE_NORMAL);
        assert!(!bad.abbreviation);
        assert_eq!(bad.consumed, 1);
    }
}
