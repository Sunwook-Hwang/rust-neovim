//! Mapping lookup, mode clearing and language maps operate on native tables.
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use crate::script::{self, Object, ScriptEngine};
use crate::value::{Payload, Value};
use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr;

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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MappingScriptContext {
    pub id: i32,
    pub sequence: i32,
    pub line: i32,
    pub channel: u64,
}
#[repr(C)]
pub struct MapBlock {
    pub next: *mut MapBlock,
    pub alternate: *mut MapBlock,
    pub keys: *mut u8,
    pub text: *mut u8,
    pub original: *mut u8,
    pub lua_reference: i32,
    pub key_length: i32,
    pub mode: i32,
    pub simplified: i32,
    pub noremap: i32,
    pub silent: i8,
    pub nowait: i8,
    pub expression: i8,
    pub script: MappingScriptContext,
    pub description: *mut u8,
    pub replace_keycodes: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LanguageEntry {
    pub from: i32,
    pub to: i32,
}
#[repr(C)]
pub struct MapArguments {
    pub buffer: bool,
    pub expression: bool,
    pub noremap: bool,
    pub nowait: bool,
    pub script: bool,
    pub silent: bool,
    pub unique: bool,
    pub replace_keycodes: bool,
    pub lhs: [u8; 51],
    pub lhs_length: usize,
    pub alternate_lhs: [u8; 51],
    pub alternate_length: usize,
    pub rhs: *mut u8,
    pub rhs_length: usize,
    pub lua_reference: i32,
    pub noop: bool,
    pub original_rhs: *mut u8,
    pub original_length: usize,
    pub description: *mut u8,
}

impl Default for MapArguments {
    fn default() -> Self {
        Self {
            buffer: false,
            expression: false,
            noremap: false,
            nowait: false,
            script: false,
            silent: false,
            unique: false,
            replace_keycodes: false,
            lhs: [0; 51],
            lhs_length: 0,
            alternate_lhs: [0; 51],
            alternate_length: 0,
            rhs: ptr::null_mut(),
            rhs_length: 0,
            lua_reference: 0,
            noop: false,
            original_rhs: ptr::null_mut(),
            original_length: 0,
            description: ptr::null_mut(),
        }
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
pub(crate) const BUFFER_CONTROL_C: usize = 12496;
pub(crate) const EXPANSION_CONTEXT_OFFSET: usize = 8;
pub(crate) const EXPANSION_PATTERN_OFFSET: usize = 0;
pub(crate) const COMMAND_MAP: i32 = 275;
pub(crate) const COMMAND_UNMAP: i32 = 500;
pub(crate) const EXPANSION_NOTHING: i32 = 0;
pub(crate) const EXPANSION_MAPPINGS: i32 = 16;
pub(crate) const SPECIAL_HIGHLIGHT: i32 = 1;
pub(crate) const BUFFER_MAPS: usize = 5624;
pub(crate) const BUFFER_ABBREVIATION: usize = 7672;
pub(crate) const BUFFER_HANDLE: usize = 0;
pub(crate) const FUNCTION_FLAGS: usize = 4;
pub(crate) const FUNCTION_LUA: usize = 96;
use crate::ffi::libc_ext::{fputc, fputs};

const LUA_REF_NONE: i32 = -2;
const MAX_MAP_LHS_LEN: usize = 50;
const MAPHASH_BUCKETS: usize = 256;
const ABBR_BUCKETS: usize = 1;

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

const MAPTYPE_MAP: i32 = 0;
const MAPTYPE_UNMAP: i32 = 1;
const MAPTYPE_NOREMAP: i32 = 2;
const MAPTYPE_UNMAP_LHS_ONLY: i32 = 3;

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

const API_OBJ_INTEGER: i32 = 2;
const API_OBJ_STRING: i32 = 4;
const API_OBJ_DICT: i32 = 6;
const API_OBJ_LUAREF: i32 = 7;

const VAL_UNKNOWN: i32 = 0;
const VAL_FUNC: i32 = 3;
const VAL_DICT: i32 = 5;

const fn bucket_count(abbreviation: bool) -> usize {
    if abbreviation {
        ABBR_BUCKETS
    } else {
        MAPHASH_BUCKETS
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

fn alloc_xmalloc_cstr_prefix(bytes: &[u8]) -> *mut u8 {
    crate::value::operators::XmallocLineBuf::from_slice(cstr_prefix_bytes(bytes))
        .into_xmalloc_cstr()
}
pub(crate) mod host {
    pub(crate) use super::retired::host_retired::*;
    use super::*;

    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object as free_object;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_dict_to_value as dict_to_value;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_find_buffer as find_buffer;
    #[inline]
    pub(crate) fn set_script(channel: u64) -> MappingScriptContext {
        // SAFETY: Single-threaded editor runtime; `api_set_sctx` returns a valid `ScriptContext`.
        let ctx = unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_set_sctx(channel)
        };
        MappingScriptContext {
            id: ctx.id,
            sequence: ctx.sequence,
            line: ctx.line,
            channel: ctx.channel,
        }
    }
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_api_error as api_error;
    #[inline]
    pub(crate) fn clear_lua(reference: &mut i32) {
        if *reference != LUA_REF_NONE {
            // SAFETY: Single-threaded editor runtime; `*reference` is a live Lua ref.
            unsafe { free_lua(*reference) };
            *reference = LUA_REF_NONE;
        }
    }

    #[inline]
    pub(crate) fn word_character(text: &CStr) -> bool {
        // SAFETY: `text` is NUL-terminated; `curbuf` is live on the editor thread.
        unsafe {
            crate::value::expression::text::reovim_vim_iswordp_buf(
                text.as_ptr().cast(),
                *current_buffer(),
            )
        }
    }
    #[inline]
    pub(crate) fn last_set(context: MappingScriptContext) {
        crate::value::expression::evaluator::message::reovim_message_last_set(
            evaluation_messages(),
            crate::value::expression::evaluator::parser::ScriptContext {
                id: context.id,
                sequence: context.sequence,
                line: context.line,
                channel: context.channel,
            },
        );
    }
    pub(crate) use crate::ex_session::reovim_put_eol as put_end_of_line;
    #[inline]
    pub(crate) fn missing_mapping(abbreviation: bool) {
        crate::input::message(
            if abbreviation {
                c"No abbreviation found"
            } else {
                c"No mapping found"
            },
            0,
        );
    }
    #[inline]
    pub(crate) fn exists_error(code: i32, abbreviation: bool, text: &CStr) {
        // SAFETY: `text` is NUL-terminated and error format table is static on the main thread.
        unsafe {
            crate::message::typed_error(
                api_exists_errors()[(code - 5) as usize * 2 + usize::from(abbreviation)],
                text.as_ptr().cast(),
                false,
            )
        }
    }
    #[inline]
    pub(crate) fn dictionary_string(
        dictionary: Option<&crate::value::Dict>,
        key: &CStr,
        save: bool,
    ) -> *mut u8 {
        // SAFETY: `dictionary` is a live `Dict` or null (which has no keys), `key` is NUL-terminated, and number buffer is static.
        unsafe {
            crate::value::reovim_tv_dict_get_string(
                dictionary.map_or(ptr::null(), ptr::from_ref),
                key.as_ptr().cast(),
                save,
                dictionary_number_buffer(),
            )
        }
    }
    pub(crate) use crate::input::prompt::prompt_hf::translate;
    pub(crate) use crate::value::expression::evaluator::vars::reovim_vars_set_char as set_character;
    pub(crate) fn missing_character(output: &mut [u8], character: i32) {
        // SAFETY: `reovim_text_translate` writes a NUL-terminated string into `translate_buf()` on the main thread.
        let translated = unsafe {
            let buffer = *current_buffer();
            let ptr = crate::text::reovim_text_translate(
                character,
                crate::value::expression::text::translate_buf(),
                crate::value::expression::text::chartab(),
                *crate::value::expression::text::initialized(),
                reovim_base::typed_refs::buffer_file_format(
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer.cast()),
                ),
                reovim_base::editor_globals::DY_FLAGS.intersects(crate::unicode::DY_FLAG_UHEX),
            );
            CStr::from_ptr(ptr.cast()).to_bytes()
        };
        format_chunks_into(
            output,
            &[
                b"E357: 'langmap': Matching character missing for ",
                translated,
            ],
        );
    }
    pub(crate) fn extra_characters(output: &mut [u8], text: &[u8]) {
        format_chunks_into(
            output,
            &[b"E358: 'langmap': Extra characters after semicolon: ", text],
        );
    }
    pub(crate) fn warn_mapping(from: &[u8], to: &[u8]) {
        // SAFETY: `io_buffer()` has `IO_CAPACITY` bytes and `reovim_swmsg` reads the NUL-terminated buffer on the main thread.
        unsafe {
            let io_buf = core::slice::from_raw_parts_mut(
                crate::message::host::io_buffer(),
                crate::input::IO_CAPACITY,
            );
            format_chunks_into(
                io_buf,
                &[
                    b"'langmap': Mapping from ",
                    from,
                    b" to ",
                    to,
                    b" will not work properly",
                ],
            );
            crate::message::reovim_swmsg(true);
        }
    }
    pub(crate) fn report_lua_error(text: &CStr) {
        if crate::message::reovim_emsg_not_now() != 0 {
            return;
        }
        // SAFETY: `multiline_buffer()` has `multiline_capacity()` bytes and `reovim_semsg_multiline` is live on the main thread.
        unsafe {
            let ml_buf = core::slice::from_raw_parts_mut(
                crate::message::host::multiline_buffer(),
                crate::message::host::multiline_capacity(),
            );
            format_chunks_into(ml_buf, &[b"E5108: ", text.to_bytes()]);
            crate::message::reovim_semsg_multiline(c"emsg".as_ptr().cast());
        }
    }

    #[inline]
    pub(crate) fn lua_script(context: &mut MappingScriptContext) {
        // SAFETY: Single-threaded editor runtime; `context` is a valid mutable `MappingScriptContext`.
        unsafe {
            crate::upcalls::reovim_lua_set_sctx((context as *mut MappingScriptContext).cast())
        }
    }
    #[inline]
    pub(crate) fn lua_description(reference: i32, arena: Option<&mut c_void>) -> *mut u8 {
        // SAFETY: Single-threaded editor runtime; `arena` is either live or null for an owned string.
        unsafe {
            crate::upcalls::reovim_lua_funcref_str(
                reference,
                arena.map_or(ptr::null_mut(), |a| (a as *mut c_void).cast()),
            )
        }
    }
    pub(crate) use crate::upcalls::reovim_lua_copy_ref as retain_lua;
    pub(crate) use crate::upcalls::reovim_lua_free_ref as free_lua;
    #[inline]
    pub(crate) fn call_lua(reference: i32, error: &mut crate::decoration::ApiError) -> ApiObject {
        // SAFETY: Single-threaded editor runtime; `error` is a valid mutable `ApiError`.
        unsafe {
            crate::upcalls::reovim_lua_call_ref(
                reference,
                ptr::null(),
                ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
                0,
                ptr::null_mut(),
                error,
            )
        }
    }
    pub(crate) use crate::decoration::clear_api_error as clear_error;
    pub(crate) use crate::input::digraph::evaluate_string as eval_string;
    pub(crate) use crate::value::control::reovim_value_bool as boolean;

    pub(crate) use crate::message::reovim_message_filtered as filter_message;
    pub(crate) use crate::message::reovim_msg_clr_eos as clear_message;
    pub(crate) use crate::message::reovim_msg_ext_set_kind as message_kind;
    pub(crate) use crate::message::reovim_msg_outtrans_special as put_special;
    pub(crate) use crate::message::reovim_msg_putchar as put_character;
    pub(crate) use crate::message::reovim_msg_puts as put_string;
    pub(crate) use crate::message::reovim_msg_puts_hl as put_highlight;
    pub(crate) use crate::message::reovim_msg_start as message_start;
    pub(crate) use crate::message::reovim_str2special_save as special_save;
    #[inline]
    pub(crate) fn special_arena(
        text: &CStr,
        spaces: bool,
        less: bool,
        arena: Option<&mut crate::script::api_object::UiArena>,
    ) -> *mut u8 {
        // SAFETY: `text` is NUL-terminated and `arena` is either a live `UiArena` or null.
        unsafe {
            crate::message::reovim_str2special_arena(
                text.as_ptr().cast(),
                spaces,
                less,
                arena.map_or(ptr::null_mut(), |a| {
                    (a as *mut crate::script::api_object::UiArena).cast()
                }),
            )
        }
    }
}

macro_rules! export {
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    (@emit [$($uns:tt)*] $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native mapping tables and arguments satisfy the original mapping contract.
        #[allow(non_snake_case, clippy::too_many_arguments)]
        pub $($uns)* fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Caller / single-threaded editor runtime upholds the mapping contract.
            unsafe { $body }
        }
    };
}
export!(reovim_map_to_exists,(text:*const u8,modes:*const u8,abbreviation:bool)->bool,h,{
    let mut allocation=ptr::null_mut();
    let right=crate::keycodes::reovim_replace_termcodes(text,CStr::from_ptr(text.cast()).count_bytes(),&mut allocation,0,2,ptr::null_mut(),reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());
    let mode=parse_hasmapto_modes(CStr::from_ptr(modes.cast()).to_bytes());
    let result=reovim_map_to_exists_mode(right,mode,abbreviation);
    crate::input::free(allocation.cast());
    result
});
/// Pure Safe Rust core of `reovim_translate_mapping`: expands K_SPECIAL / modifier sequences
/// via `append_special` and escapes whitespace/special characters according to `cpo` `'B'`.
fn translate_mapping_bytes(
    text: &[u8],
    backslash: bool,
    mut append_special: impl FnMut(i32, i32, &mut Vec<u8>),
) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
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
                append_special(character, modifiers, &mut out);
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
    out
}

export!(reovim_translate_mapping,(text:*const u8,compatibility:*const u8)->*mut u8,h,{
    let backslash=CStr::from_ptr(compatibility.cast()).to_bytes().contains(&b'B');
    let out=translate_mapping_bytes(
        CStr::from_ptr(text.cast()).to_bytes(),
        backslash,
        |character,modifiers,buf| {
            let name=crate::keycodes::reovim_get_special_key_name(character,modifiers);
            buf.extend_from_slice(CStr::from_ptr(name.cast()).to_bytes());
        },
    );
    crate::value::operators::XmallocLineBuf::from_vec(out).into_xmalloc_cstr()
});

fn hash(mode: i32, first: i32) -> usize {
    if mode & (MODE_MAP_ALL | MODE_TERMINAL) != 0 {
        first as usize
    } else {
        (first ^ i32::from(K_SPECIAL)) as usize
    }
}
export!(reovim_showmap,(entry:*mut MapBlock,local:bool)->(),h,{
    if host::filter_message((*entry).keys) && host::filter_message((*entry).text)
        && ((*entry).description.is_null() || host::filter_message((*entry).description)) {return;}
    if reovim_base::editor_globals::msg_col()>0 || reovim_base::editor_globals::msg_silent()!=0 {
        host::put_character(i32::from(KEY_NL));if reovim_base::editor_globals::got_int() {return;}
    }
    let mut modes=[0u8;7];
    let mut length=format_map_mode_chars((*entry).mode,&mut modes);
    host::put_string(modes.as_ptr());
    loop {length+=1;if length>3 {break;}host::put_character(32);}
    length=host::put_special((*entry).keys,true,0) as usize;
    loop {host::put_character(32);length+=1;if length>=12 {break;}}
    match (*entry).noremap {
        -1=>host::put_highlight(c"*".as_ptr().cast(),SPECIAL_HIGHLIGHT,false),
        LUA_REF_NONE=>host::put_highlight(c"&".as_ptr().cast(),SPECIAL_HIGHLIGHT,false),
        _=>host::put_character(32),
    }
    host::put_character(if local {64} else {32});
    if (*entry).lua_reference != LUA_REF_NONE {
        let description=host::lua_description((*entry).lua_reference,None);
        host::put_highlight(description,SPECIAL_HIGHLIGHT,false);
        crate::input::free(description.cast());
    } else if *(*entry).text==0 {host::put_highlight(c"<Nop>".as_ptr().cast(),SPECIAL_HIGHLIGHT,false);}
    else {host::put_special((*entry).text,false,0);}
    if !(*entry).description.is_null() {
        host::put_string(c"\n                 ".as_ptr().cast());host::put_string((*entry).description);
    }
    if reovim_base::option_values::VERBOSE.get()>0 {host::last_set((*entry).script);}
    host::clear_message();
});
export!(reovim_buf_do_map,(maptype:i32,args:*mut MapArguments,mode:i32,abbreviation:bool,buffer:*mut c_void)->i32,h,{
    use reovim_state::typed_refs::{BufferRef, BufferTag, FieldOffset};
    const BUF_MAPS: FieldOffset<BufferTag, *mut MapBlock> = FieldOffset::new(BUFFER_MAPS);
    const BUF_ABBR: FieldOffset<BufferTag, *mut MapBlock> = FieldOffset::new(BUFFER_ABBREVIATION);
    const BUF_CTRL_C: FieldOffset<BufferTag, i32> = FieldOffset::new(BUFFER_CONTROL_C);
    let buf_ref = BufferRef::from_raw_unchecked(buffer);
    let mut maptype=maptype;
    let maps=if (*args).buffer {buf_ref.field(BUF_MAPS)} else {host::global_maps()};
    let abbreviations=if (*args).buffer {buf_ref.field(BUF_ABBR)} else {host::global_abbreviation()};
    let buffer_maps=buf_ref.field(BUF_MAPS);
    let mut results=[ptr::null_mut::<MapBlock>();2];
    let mut result=0;
    let lhs_only=maptype==MAPTYPE_UNMAP_LHS_ONLY;if lhs_only {maptype=MAPTYPE_UNMAP;}
    let noremap=if (*args).script {LUA_REF_NONE} else if maptype==MAPTYPE_NOREMAP {-1} else {0};
    let has_lhs=(*args).lhs[0]!=0;
    let has_rhs=(*args).lua_reference != LUA_REF_NONE || *(*args).rhs!=0 || (*args).noop;
    let print= !has_lhs || (maptype!=MAPTYPE_UNMAP && !has_rhs);
    if print {host::message_kind(c"list_cmd".as_ptr().cast());}
    let simplified=(*args).alternate_length!=0;
    'finish: {
        if maptype==MAPTYPE_UNMAP && !has_lhs {result=1;break 'finish;}
        for (key_round,result_slot) in results.iter_mut().enumerate() {
            if key_round==1 && !simplified {break;}
            let round_simplified=key_round==0 && simplified;
            let (lhs_arr,length)=if key_round==1 || (simplified && print) {
                (&(*args).alternate_lhs,(*args).alternate_length as i32)
            } else {(&(*args).lhs,(*args).lhs_length as i32)};
            let mut did_it=false;let mut did_local=false;
            let lhs_bytes: &[u8] = if !has_lhs {
                &[]
            } else {
                if length > MAX_MAP_LHS_LEN as i32 {result=1;break 'finish;}
                &lhs_arr[..length.max(0) as usize]
            };
            if has_lhs && abbreviation && maptype!=MAPTYPE_UNMAP {
                let first=host::word_character(CStr::from_ptr(lhs_bytes.as_ptr().cast()));
                let mut last=first;let mut same= -1;let mut count=1;
                let mut offset=advance_cluster(CStr::from_ptr(lhs_bytes.as_ptr().cast()));
                while offset<lhs_bytes.len() {
                    count+=1;last=host::word_character(CStr::from_ptr(lhs_bytes[offset..].as_ptr().cast()));
                    if same== -1 && last!=first {same=count-1;}
                    offset+=advance_cluster(CStr::from_ptr(lhs_bytes[offset..].as_ptr().cast()));
                }
                if (last && count>2 && same>=0 && same<count-1)
                    || lhs_bytes.iter().any(|byte|matches!(byte,b' '|b'\t')) {
                    result=1;break 'finish;
                }
            }
            if has_lhs && has_rhs && abbreviation {reovim_base::editor_globals::set_no_abbr(false);}
            if print {host::message_start();}
            if (*args).unique && maps==buffer_maps && has_lhs && has_rhs && maptype!=MAPTYPE_UNMAP {
                for index in 0..bucket_count(abbreviation) {
                    if reovim_base::editor_globals::got_int() {break;}
                    let mut entry=if abbreviation {*host::global_abbreviation()} else {*host::global_maps().add(index)};
                    while !entry.is_null() && !reovim_base::editor_globals::got_int() {
                        if (*entry).mode & mode!=0 && (*entry).key_length==length
                            && core::slice::from_raw_parts((*entry).keys,lhs_bytes.len()) == lhs_bytes {
                            result=6;break 'finish;
                        }
                        entry=(*entry).next;
                    }
                }
            }
            if maps!=buffer_maps && !has_rhs && maptype!=MAPTYPE_UNMAP {
                for index in 0..bucket_count(abbreviation) {
                    if reovim_base::editor_globals::got_int() {break;}
                    let mut entry= *head(reovim_state::typed_refs::BufferRef::from_raw(buffer),true,abbreviation,index);
                    while !entry.is_null() && !reovim_base::editor_globals::got_int() {
                        if (*entry).simplified==0 && (*entry).mode & mode!=0
                            && (!has_lhs || { let n = (*entry).key_length.min(length) as usize; core::slice::from_raw_parts((*entry).keys,n) == &lhs_bytes[..n] }) {
                            reovim_showmap(entry,true);did_local=true;
                        }
                        entry=(*entry).next;
                    }
                }
            }
            for round in 0..if maptype==MAPTYPE_UNMAP && !lhs_only {2} else {1} {
                if did_it || reovim_base::editor_globals::got_int() {break;}
                let (start,end)=if (round==0 && has_lhs) || abbreviation {
                    let start=if abbreviation {0} else {hash(mode,i32::from(lhs_bytes[0]))};(start,start+1)
                } else {(0,MAPHASH_BUCKETS)};
                for index in start..end {
                    if reovim_base::editor_globals::got_int() {break;}
                    let mut link=if abbreviation {abbreviations} else {maps.add(index)};
                    while !(*link).is_null() && !reovim_base::editor_globals::got_int() {
                        let entry= *link;
                        if (*entry).mode & mode==0 {link=ptr::addr_of_mut!((*entry).next);continue;}
                        if !has_lhs {
                            if (*entry).simplified==0 {reovim_showmap(entry,maps!=host::global_maps());did_it=true;}
                        } else {
                            let (source,n)=if round!=0 {((*entry).text,CStr::from_ptr((*entry).text.cast()).count_bytes() as i32)}
                                else {((*entry).keys,(*entry).key_length)};
                            let m = n.min(length) as usize;
                            if core::slice::from_raw_parts(source, m) == &lhs_bytes[..m] {
                                if maptype==MAPTYPE_UNMAP {
                                    if n!=length && (!abbreviation || round!=0 || n>length || !only_white_bytes(&lhs_bytes[n as usize..])) {
                                        link=ptr::addr_of_mut!((*entry).next);continue;
                                    }
                                    if round_simplified && (*entry).simplified==0 {break;}
                                    (*entry).mode &= !mode;did_it=true;
                                } else if !has_rhs {
                                    if (*entry).simplified==0 {reovim_showmap(entry,maps!=host::global_maps());did_it=true;}
                                } else if n!=length {link=ptr::addr_of_mut!((*entry).next);continue;}
                                else if round_simplified && (*entry).simplified==0 {did_it=true;break;}
                                else if (*args).unique {result=5;break 'finish;}
                                else {
                                    (*entry).mode &= !mode;
                                    if (*entry).mode==0 && !did_it {
                                        if !(*entry).alternate.is_null() {
                                            (*(*entry).alternate).alternate=ptr::null_mut();(*entry).alternate=ptr::null_mut();
                                        } else {
                                            host::clear_lua(&mut (*entry).lua_reference);
                                            crate::input::free((*entry).text.cast());
                                            crate::input::free((*entry).original.cast());
                                            crate::input::free((*entry).description.cast());
                                        }
                                        (*entry).text=(*args).rhs;(*entry).original=(*args).original_rhs;
                                        (*entry).lua_reference=(*args).lua_reference;(*entry).noremap=noremap;
                                        (*entry).nowait=i8::from((*args).nowait);(*entry).silent=i8::from((*args).silent);
                                        (*entry).mode=mode;(*entry).simplified=i32::from(round_simplified);
                                        (*entry).expression=i8::from((*args).expression);
                                        (*entry).replace_keycodes=(*args).replace_keycodes;
                                        (*entry).script= *host::current_script();
                                        (*entry).script.line=(*entry).script.line.wrapping_add(retired::reovim_mapping_source_line());
                                        host::lua_script(&mut (*entry).script);
                                        (*entry).description=(*args).description;
                                        *result_slot=entry;did_it=true;
                                    }
                                }
                                if (*entry).mode==0 {free(&mut *link);continue;}
                                let new_hash=hash((*entry).mode,*(*entry).keys as i32);
                                if !abbreviation && new_hash!=index {
                                    *link=(*entry).next;(*entry).next= *maps.add(new_hash);*maps.add(new_hash)=entry;continue;
                                }
                            }
                        }
                        link=ptr::addr_of_mut!((*entry).next);
                    }
                }
            }
            if maptype==MAPTYPE_UNMAP {
                if !did_it {if !round_simplified {result=2;}}
                else if lhs_bytes.first() == Some(&CTRL_C) {
                    if maps==buffer_maps {
                        buf_ref.write(BUF_CTRL_C, buf_ref.read(BUF_CTRL_C) & !mode);
                    } else {
                        reovim_base::editor_globals::set_mapped_ctrl_c(reovim_base::editor_globals::mapped_ctrl_c() & !mode);
                    }
                }
                continue;
            }
            if !has_lhs || !has_rhs {
                if !did_it && !did_local {host::missing_mapping(abbreviation);}
                break 'finish;
            }
            if !did_it {
                *result_slot=reovim_map_add(buffer,maps,abbreviations,lhs_bytes.as_ptr(),args,noremap,mode,abbreviation,0,0,round_simplified);
            }
        }
        if !results[0].is_null() && !results[1].is_null() {
            (*results[0]).alternate=results[1];(*results[1]).alternate=results[0];
        }
    }
    if results.iter().any(|entry|!entry.is_null()) {
        (*args).rhs=ptr::null_mut();(*args).original_rhs=ptr::null_mut();
        (*args).lua_reference= LUA_REF_NONE;(*args).description=ptr::null_mut();
    }
    result
});
fn only_white_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| matches!(b, b' ' | b'\t'))
}
fn map_key_matches(entry_key: &[u8], query_key: &[u8], exact: bool, ignore_modifier: bool) -> bool {
    if exact && entry_key.len() != query_key.len() {
        return false;
    }
    let source = if ignore_modifier
        && entry_key.len() >= 3
        && entry_key[0] == K_SPECIAL
        && entry_key[1] == KS_MODIFIER
    {
        &entry_key[3..]
    } else {
        entry_key
    };
    let compared = source.len().min(query_key.len());
    source[..compared] == query_key[..compared]
}
fn langmap_lookup(entries: &[LanguageEntry], character: i32) -> i32 {
    entries
        .binary_search_by_key(&character, |entry| entry.from)
        .map_or(character, |idx| entries[idx].to)
}
export!(reovim_do_map,(maptype:i32,argument:*mut u8,mode:i32,abbreviation:bool)->i32,h,{
    let mut args = MapArguments::default();
    let parsed=reovim_str_to_mapargs(argument,maptype==MAPTYPE_UNMAP,&raw mut args);
    let result=match parsed {
        0=>reovim_buf_do_map(maptype,&raw mut args,mode,abbreviation,*host::current_buffer()),
        1=>1,
        _=>{debug_assert!(false,"Unknown return code from str_to_mapargs");-1}
    };
    crate::input::free(args.rhs.cast());crate::input::free(args.original_rhs.cast());
    result
});
export!(reovim_set_context_in_map_cmd,(expansion:*mut c_void,command:*mut u8,argument:*mut u8,force:bool,abbreviation:bool,unmap:bool,command_index:i32)->*mut u8,h,{
    let context=expansion.cast::<u8>().add(EXPANSION_CONTEXT_OFFSET).cast::<i32>();
    if force && command_index!=COMMAND_MAP && command_index!=COMMAND_UNMAP {
        *context=EXPANSION_NOTHING;
    } else {
        let modes=if unmap {parse_command_mode(CStr::from_ptr(command.cast()).to_bytes(),force||abbreviation).0}
            else if abbreviation {MODE_INSERT_CMDLINE} else {MODE_INSERT_CMDLINE|MODE_MAP_ALL};
        *context=EXPANSION_MAPPINGS;
        let rest=CStr::from_ptr(argument.cast()).to_bytes();
        let (skip,local)=skip_map_cmd_args(rest);
        MAP_EXPAND.with(|ctx|{
            let mut ctx=ctx.borrow_mut();
            ctx.modes=modes;
            ctx.is_abbrev=abbreviation;
            ctx.local=local;
        });
        let argument=argument.add(skip);
        *expansion.cast::<u8>().add(EXPANSION_PATTERN_OFFSET).cast::<*mut u8>()=argument;
    }
    ptr::null_mut()
});
export!(reovim_map_add,(buffer:*mut c_void,maps:*mut *mut MapBlock,abbreviations:*mut *mut MapBlock,keys:*const u8,args:*mut MapArguments,noremap:i32,mode:i32,abbreviation:bool,script_id:i32,line:i32,simplified:bool)->*mut MapBlock,h,{
    use reovim_state::typed_refs::{BufferRef, BufferTag, FieldOffset};
    const BUF_MAPS: FieldOffset<BufferTag, *mut MapBlock> = FieldOffset::new(BUFFER_MAPS);
    const BUF_CTRL_C: FieldOffset<BufferTag, i32> = FieldOffset::new(BUFFER_CONTROL_C);
    let entry=crate::input::allocate(core::mem::size_of::<MapBlock>()).cast::<MapBlock>();
    ptr::write_bytes(entry,0,1);
    if *keys==CTRL_C {
        let buf_ref = BufferRef::from_raw_unchecked(buffer);
        if maps == buf_ref.field(BUF_MAPS) {
            buf_ref.write(BUF_CTRL_C, buf_ref.read(BUF_CTRL_C) | mode);
        } else {
            reovim_base::editor_globals::set_mapped_ctrl_c(reovim_base::editor_globals::mapped_ctrl_c() | mode);
        }
    }
    let length=CStr::from_ptr(keys.cast()).count_bytes();
    (*entry).keys=crate::input::save_string(keys,length);
    (*entry).text=(*args).rhs;(*entry).original=(*args).original_rhs;
    (*entry).lua_reference=(*args).lua_reference;
    (*entry).key_length=length as i32;(*entry).noremap=noremap;
    (*entry).nowait=i8::from((*args).nowait);(*entry).silent=i8::from((*args).silent);
    (*entry).mode=mode;(*entry).simplified=i32::from(simplified);
    (*entry).expression=i8::from((*args).expression);
    (*entry).replace_keycodes=(*args).replace_keycodes;
    if script_id!=0 {
        (*entry).script.id=script_id;(*entry).script.line=line;
    } else {
        (*entry).script= *host::current_script();
        (*entry).script.line=(*entry).script.line.wrapping_add(retired::reovim_mapping_source_line());
        host::lua_script(&mut (*entry).script);
    }
    (*entry).description=(*args).description;
    let link=if abbreviation {abbreviations} else {maps.add(hash(mode,*(*entry).keys as i32))};
    (*entry).next= *link;*link=entry;
    entry
});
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

/// Pure Safe Rust bounded C-string copy into a fixed-size destination array (at most `max_bytes`
/// followed by a trailing NUL).
fn copy_bounded_cstr(dst: &mut [u8], src: &[u8], max_bytes: usize) -> usize {
    let count = src.len().min(max_bytes).min(dst.len().saturating_sub(1));
    dst[..count].copy_from_slice(&src[..count]);
    if count < dst.len() {
        dst[count] = 0;
    }
    count
}

export!(reovim_set_maparg_rhs,(original:*const u8,length:usize,lua_reference:i32,script:i32,compatibility:*const u8,args:*mut MapArguments)->(),h,{
    (*args).lua_reference=lua_reference;
    if lua_reference == LUA_REF_NONE {
        (*args).original_length=length;
        let orig_slice = if length > 0 {
            core::slice::from_raw_parts(original, length)
        } else {
            &[][..]
        };
        (*args).original_rhs=crate::value::operators::XmallocLineBuf::from_slice(orig_slice).into_xmalloc_cstr();
        if CStr::from_ptr(original.cast()).to_bytes().eq_ignore_ascii_case(b"<nop>") {
            (*args).rhs=crate::input::save_string(c"".as_ptr().cast(),0);
            (*args).rhs_length=0;(*args).noop=true;
        } else {
            let mut allocation=ptr::null_mut();
            let replaced=crate::keycodes::reovim_replace_termcodes(original,length,&mut allocation,script,2,ptr::null_mut(),compatibility);
            (*args).rhs_length=CStr::from_ptr(replaced.cast()).count_bytes();
            (*args).noop=length!=0 && (*args).rhs_length==0;
            (*args).rhs=replaced;
        }
    } else {
        (*args).original_rhs=crate::input::save_string(c"".as_ptr().cast(),0);
        (*args).original_length=0;
        let (bytes, end) = encode_lua_ref_rhs(lua_reference);
        (*args).rhs_length=end;
        (*args).rhs=crate::input::save_string(bytes.as_ptr(),end);
    }
});
export!(reovim_set_maparg_lhs_rhs,(lhs:*const u8,lhs_length:usize,rhs:*const u8,rhs_length:usize,lua_reference:i32,compatibility:*const u8,args:*mut MapArguments)->bool,h,{
    (*args).lua_reference=lua_reference;
    let mut buffer=[0u8;128];let mut allocation=buffer.as_mut_ptr();let mut simplified=false;
    let replaced=crate::keycodes::reovim_replace_termcodes(lhs,lhs_length,&mut allocation,0,3,&mut simplified,compatibility);
    if replaced.is_null() {return false;}
    let replaced_bytes = CStr::from_ptr(replaced.cast()).to_bytes();
    (*args).lhs_length = replaced_bytes.len();
    copy_bounded_cstr(&mut (*args).lhs, replaced_bytes, MAX_MAP_LHS_LEN);
    if simplified {
        let replaced=crate::keycodes::reovim_replace_termcodes(lhs,lhs_length,&mut allocation,0,11,ptr::null_mut(),compatibility);
        if replaced.is_null() {return false;}
        let alt_bytes = CStr::from_ptr(replaced.cast()).to_bytes();
        (*args).alternate_length = alt_bytes.len();
        copy_bounded_cstr(&mut (*args).alternate_lhs, alt_bytes, MAX_MAP_LHS_LEN);
    } else {(*args).alternate_length=0;}
    reovim_set_maparg_rhs(rhs,rhs_length,lua_reference,0,compatibility,args);
    true
});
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
    if lhs.len() >= MAPHASH_BUCKETS {
        return None;
    }
    while end < text.len() && matches!(text[end], b' ' | b'\t') {
        end += 1;
    }
    parsed.lhs = lhs;
    parsed.rhs = &text[end..];
    Some(parsed)
}

export!(reovim_str_to_mapargs,(text:*const u8,unmap:bool,args:*mut MapArguments)->i32,h,{
    ptr::write_bytes(args,0,1);
    let backslash= !reovim_base::option_values::CPOPTIONS.has_flag(b'B');
    let Some(parsed)=parse_str_to_mapargs(CStr::from_ptr(text.cast()).to_bytes(),unmap,backslash) else {
        return 1;
    };
    (*args).buffer=parsed.buffer;
    (*args).expression=parsed.expression;
    (*args).nowait=parsed.nowait;
    (*args).script=parsed.script;
    (*args).silent=parsed.silent;
    (*args).unique=parsed.unique;
    let mut lhs=[0u8;MAPHASH_BUCKETS];
    lhs[..parsed.lhs.len()].copy_from_slice(parsed.lhs);
    if !reovim_set_maparg_lhs_rhs(lhs.as_ptr(),parsed.lhs.len(),parsed.rhs.as_ptr(),parsed.rhs.len(),LUA_REF_NONE,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast(),args) {return 1;}
    i32::from((*args).lhs_length>MAX_MAP_LHS_LEN)
});
fn head(
    buffer: Option<reovim_state::typed_refs::BufferRef>,
    local: bool,
    abbreviation: bool,
    index: usize,
) -> *mut *mut MapBlock {
    // SAFETY: `buffer` is a valid `BufferRef` when `local` is true; global map arrays have 256 buckets.
    unsafe {
        use reovim_state::typed_refs::{BufferTag, FieldOffset};
        const BUF_ABBR: FieldOffset<BufferTag, *mut MapBlock> =
            FieldOffset::new(BUFFER_ABBREVIATION);
        const BUF_MAPS: FieldOffset<BufferTag, *mut MapBlock> = FieldOffset::new(BUFFER_MAPS);
        if abbreviation {
            if let Some(buf) = buffer.filter(|_| local) {
                buf.field(BUF_ABBR)
            } else {
                host::global_abbreviation()
            }
        } else if let Some(buf) = buffer.filter(|_| local) {
            buf.field(BUF_MAPS).add(index)
        } else {
            host::global_maps().add(index)
        }
    }
}
fn free(link: &mut *mut MapBlock) {
    // SAFETY: `*link` is a live heap-allocated `MapBlock` node owned by the mapping list.
    unsafe {
        let entry = *link;
        crate::input::free((*entry).keys.cast());
        if !(*entry).alternate.is_null() {
            (*(*entry).alternate).alternate = ptr::null_mut();
        } else {
            host::clear_lua(&mut (*entry).lua_reference);
            crate::input::free((*entry).text.cast());
            crate::input::free((*entry).original.cast());
            crate::input::free((*entry).description.cast());
        }
        *link = (*entry).next;
        crate::input::free(entry.cast());
    }
}
export!(reovim_mapblock_free,(link:*mut *mut MapBlock)->(),h,{free(&mut *link);});
export!(safe reovim_get_maphash_list,(mode:i32,first:i32)->*mut MapBlock,h,{*host::global_maps().add(hash(mode,first))});
export!(safe reovim_get_buf_maphash_list,(mode:i32,first:i32)->*mut MapBlock,h,{*head(reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer()),true,false,hash(mode,first))});
export!(reovim_map_mode_to_chars,(mode:i32,buffer:*mut u8)->(),_h,{
    format_map_mode_chars(mode, &mut *buffer.cast::<[u8; 7]>());
});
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

export!(reovim_get_map_mode,(command:*mut *mut u8,force:i32)->i32,_h,{
    let text = *command;
    let bytes = CStr::from_ptr(text.cast()).to_bytes();
    let (mode, consumed) = parse_command_mode(bytes, force != 0);
    *command = text.add(consumed);
    mode
});
export!(reovim_get_map_mode_string,(string:*const u8,abbreviation:bool)->i32,_h,{
    let bytes = CStr::from_ptr(string.cast()).to_bytes();
    parse_map_mode_string(bytes, abbreviation)
});
export!(reovim_map_clear_mode,(buffer:*mut c_void,mode:i32,local:bool,abbreviation:bool)->(),h,{
    let buf = reovim_state::typed_refs::BufferRef::from_raw(buffer);
    for index in 0..bucket_count(abbreviation) {
        let mut link=head(buf,local,abbreviation,index);
        while !(*link).is_null() {
            let entry= *link;
            if (*entry).mode & mode !=0 {
                (*entry).mode &= !mode;
                if (*entry).mode==0 { free(&mut *link);continue; }
                let next_hash=hash((*entry).mode,*(*entry).keys as i32);
                if !abbreviation && next_hash!=index {
                    *link=(*entry).next;
                    let target=head(buf,local,false,next_hash);
                    (*entry).next= *target;*target=entry;continue;
                }
            }
            link=ptr::addr_of_mut!((*entry).next);
        }
    }
});
export!(reovim_map_to_exists_mode,(right:*const u8,mode:i32,abbreviation:bool)->bool,h,{
    let needle = CStr::from_ptr(right.cast()).to_bytes();
    let cur = reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer());
    for local in [false,true] {
        for index in 0..bucket_count(abbreviation) {
            let mut entry= *head(cur,local,abbreviation,index);
            while !entry.is_null() {
                if (*entry).mode & mode !=0 {
                    let text = CStr::from_ptr((*entry).text.cast()).to_bytes();
                    if bytes_contains_subslice(text, needle) { return true; }
                }
                entry=(*entry).next;
            }
        }
    }
    false
});
export!(reovim_check_map,(keys:*const u8,mode:i32,exact:bool,ignore_modifier:bool,abbreviation:bool,entry_out:*mut *mut MapBlock,local_out:*mut i32,lua_out:*mut i32)->*mut u8,h,{
    *lua_out= LUA_REF_NONE;
    let query_bytes=CStr::from_ptr(keys.cast()).to_bytes();
    let cur = reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer());
    for local in [true,false] {
        for index in 0..bucket_count(abbreviation) {
            let mut entry= *head(cur,local,abbreviation,index);
            while !entry.is_null() {
                if (*entry).mode & mode !=0 {
                    let entry_bytes=core::slice::from_raw_parts((*entry).keys,(*entry).key_length as usize);
                    if map_key_matches(entry_bytes,query_bytes,exact,ignore_modifier) {
                        if !entry_out.is_null() { *entry_out=entry; }
                        if !local_out.is_null() { *local_out=i32::from(local); }
                        *lua_out=(*entry).lua_reference;
                        return if (*entry).lua_reference == LUA_REF_NONE { (*entry).text } else { ptr::null_mut() };
                    }
                }
                entry=(*entry).next;
            }
        }
    }
    ptr::null_mut()
});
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

fn advance_cluster(text: &CStr) -> usize {
    // SAFETY: `text` is NUL-terminated and editor globals are live on the main thread.
    unsafe {
        crate::grapheme::reovim_cluster_len(
            text.as_ptr().cast(),
            0,
            false,
            host::grapheme_break(),
            reovim_base::live_state::arabic_shaping(),
        ) as usize
    }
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

export!(reovim_did_set_langmap,(arguments:*mut crate::options::OptionSet)->*const u8,h,{
    reovim_langmap_init();
    let langmap = reovim_base::option_values::LANGMAP.read(); let input = langmap.to_bytes();
    let arabic = reovim_base::live_state::arabic_shaping();
    let res = parse_langmap_bytes(
        input,
        |rest| {
            crate::grapheme::reovim_cluster_len(
                rest.as_ptr(),
                0,
                false,
                host::grapheme_break(),
                arabic,
            ) as usize
        },
        |rest| crate::utf8::reovim_utf_ptr2char(rest.as_ptr()),
        |pair| {
            if pair.from >= 256 {
                reovim_langmap_set_entry(pair.from, pair.to);
            } else {
                if pair.to > 255 {
                    let from_len = (crate::utf8::reovim_utf_ptr2len(pair.from_bytes.as_ptr())
                        as usize)
                        .min(pair.from_bytes.len());
                    let to_len = (crate::utf8::reovim_utf_ptr2len(pair.to_bytes.as_ptr()) as usize)
                        .min(pair.to_bytes.len());
                    host::warn_mapping(&pair.from_bytes[..from_len], &pair.to_bytes[..to_len]);
                }
                reovim_base::editor_globals::set_langmap_mapchar(pair.from as u8, pair.to as u8);
            }
        },
    );
    match res {
        Ok(()) => ptr::null(),
        Err(LangmapError::MissingCharacter(from)) => {
            host::missing_character(
                core::slice::from_raw_parts_mut((*arguments).error, (*arguments).error_capacity),
                from,
            );
            (*arguments).error
        }
        Err(LangmapError::ExtraCharacters(tail)) => {
            host::extra_characters(
                core::slice::from_raw_parts_mut((*arguments).error, (*arguments).error_capacity),
                tail,
            );
            (*arguments).error
        }
    }
});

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

export!(reovim_put_escstr,(file:*mut c_void,text:*const u8,what:i32)->i32,h,{
    let out = format_escstr_bytes(
        CStr::from_ptr(text.cast()).to_bytes(),
        what,
        |rest, buf| {
            let mut cursor = rest.as_ptr();
            let decoded = crate::text_unicode::reovim_text_mb_unescape(
                &mut cursor,
                buf.as_mut_ptr(),
                i32::from(K_SPECIAL),
                i32::from(K_SPECIAL_ENCODED),
                i32::from(KE_S_NL),
            );
            if decoded.is_null() {
                None
            } else {
                let consumed = cursor.offset_from(rest.as_ptr()) as usize;
                let len = CStr::from_ptr(decoded.cast()).to_bytes().len();
                let ch = crate::utf8::reovim_utf_ptr2char(decoded);
                Some((consumed, len, ch))
            }
        },
        |character, modifiers, buf| {
            let name = crate::keycodes::reovim_get_special_key_name(character, modifiers);
            buf.extend_from_slice(CStr::from_ptr(name.cast()).to_bytes());
        },
    );
    for byte in out {
        if fputc(i32::from(byte), file) < 0 {
            return 0;
        }
    }
    1
});
export!(reovim_makemap,(file:*mut c_void,buffer:*mut c_void)->i32,h,{
    let mut saved_compatibility=false;
    for abbreviation in [false,true] {
        for index in 0..bucket_count(abbreviation) {
            let mut entry= *head(reovim_state::typed_refs::BufferRef::from_raw(buffer),!buffer.is_null(),abbreviation,index);
            while !entry.is_null() {
                let current=entry;entry=(*current).next;
                if (*current).noremap == LUA_REF_NONE || (*current).lua_reference != LUA_REF_NONE {continue;}
                if CStr::from_ptr((*current).text.cast()).to_bytes().windows(3).any(|bytes|bytes==[K_SPECIAL,KS_EXTRA,82]) {continue;}
                let Some((prefixes, command)) = makemap_mode_spec((*current).mode, abbreviation) else {
                    crate::message::reovim_iemsg(host::translate(c"E228: makemap: Illegal mode".as_ptr().cast()));
                    return 0;
                };
                let rounds: &[u8] = if prefixes.is_empty() { &[0] } else { prefixes };
                for &prefix in rounds {
                    if !saved_compatibility {
                        saved_compatibility= *(*current).text==0
                            || CStr::from_ptr((*current).text.cast()).to_bytes().iter().any(|byte|matches!(*byte,K_SPECIAL|KEY_NL))
                            || CStr::from_ptr((*current).keys.cast()).to_bytes().iter().any(|byte|matches!(*byte,K_SPECIAL|KEY_NL));
                        if saved_compatibility && (fputs(c"let s:cpo_save=&cpo".as_ptr().cast(),file)<0
                            || host::put_end_of_line(file)<0 || fputs(c"set cpo&vim".as_ptr().cast(),file)<0
                            || host::put_end_of_line(file)<0) {return 0;}
                    }
                    if prefix!=0 && fputc(i32::from(prefix),file)<0 {return 0;}
                    if (*current).noremap!=0 && fputs(c"nore".as_ptr().cast(),file)<0 {return 0;}
                    if fputs(command.as_ptr().cast(),file)<0 {return 0;}
                    for (enabled,text) in [(!buffer.is_null(),c" <buffer>"),((*current).nowait!=0,c" <nowait>"),
                        ((*current).silent!=0,c" <silent>"),((*current).expression!=0,c" <expr>")] {
                        if enabled && fputs(text.as_ptr().cast(),file)<0 {return 0;}
                    }
                    if fputc(32,file)<0 || reovim_put_escstr(file,(*current).keys,0)==0
                        || fputc(32,file)<0 || reovim_put_escstr(file,(*current).text,1)==0
                        || host::put_end_of_line(file)<0 {return 0;}
                }
            }
        }
    }
    if saved_compatibility && (fputs(c"let &cpo=s:cpo_save".as_ptr().cast(),file)<0
        || host::put_end_of_line(file)<0 || fputs(c"unlet s:cpo_save".as_ptr().cast(),file)<0
        || host::put_end_of_line(file)<0) {return 0;}
    1
});

fn order_and_dedup_mapping_candidates<T>(
    candidates: &mut Vec<(i32, T)>,
    fuzzy: bool,
    bytes_of: impl Fn(&T) -> &[u8],
    mut on_dup: impl FnMut(T),
) {
    if candidates.len() <= 1 {
        return;
    }
    if fuzzy {
        // Stable sort preserves insertion index for equal scores, matching `reovim_fuzzy_match_str_sort`.
        candidates.sort_by_key(|a| core::cmp::Reverse(a.0));
    } else {
        candidates.sort_by(|a, b| bytes_of(&a.1).cmp(bytes_of(&b.1)));
    }
    let mut write = 1usize;
    let total = candidates.len();
    for read in 1..total {
        if bytes_of(&candidates[write - 1].1) != bytes_of(&candidates[read].1) {
            if write != read {
                candidates.swap(write, read);
            }
            write += 1;
        }
    }
    for (_, dup) in candidates.drain(write..) {
        on_dup(dup);
    }
}

export!(reovim_ExpandMappings,(pattern:*mut u8,expression:*mut crate::regex::Match,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{
    let fuzzy=crate::completion::reovim_cmdline_fuzzy_complete(pattern);
    *count=0;*matches=ptr::null_mut();
    let mut candidates: Vec<(i32, *mut u8)> = Vec::new();
    let score=|text:*mut u8| {
        if fuzzy {crate::options::host::fuzzy_string_match(text,pattern)}
        else if crate::regex::reovim_vim_regexec_string(expression,text,0,false) {0}
        else {i32::MIN}
    };
    let expand_ctx=MAP_EXPAND.with(|ctx|*ctx.borrow());
    for (index,text) in [c"<silent>",c"<unique>",c"<script>",c"<expr>",c"<buffer>",c"<nowait>",c"<special>"].iter().enumerate() {
        if index==4 && expand_ctx.local {continue;}
        let value=text.as_ptr().cast::<u8>().cast_mut();
        let value_score=score(value);
        if value_score!=i32::MIN {
            candidates.push((value_score, crate::input::save_string(value,text.count_bytes())));
        }
    }
    for index in 0..bucket_count(expand_ctx.is_abbrev) {
        // The native abbreviation completion always uses the global list.
        let mut entry=if expand_ctx.is_abbrev {*host::global_abbreviation()}
            else {*head(reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer()),expand_ctx.local,false,index)};
        while !entry.is_null() {
            if (*entry).simplified==0 && (*entry).mode & expand_ctx.modes!=0 {
                let text=reovim_translate_mapping((*entry).keys,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());
                if !text.is_null() {
                    let value_score=score(text);
                    if value_score!=i32::MIN {candidates.push((value_score, text));}
                    else {crate::input::free(text.cast());}
                }
            }
            entry=(*entry).next;
        }
    }
    if candidates.is_empty() {return 0;}
    order_and_dedup_mapping_candidates(
        &mut candidates,
        fuzzy,
        |&p| CStr::from_ptr(p.cast()).to_bytes(),
        |dup| crate::input::free(dup.cast()),
    );
    let out = crate::allocation::reovim_xmalloc(candidates.len() * core::mem::size_of::<*mut u8>())
        .cast::<*mut u8>();
    for (i, (_, text)) in candidates.iter().enumerate() {
        *out.add(i) = *text;
    }
    *matches = out;
    let result = candidates.len() as i32;
    *count = result;
    i32::from(result != 0)
});

fn api_text(text: Option<&CStr>) -> ApiObject {
    let (data, size) = match text {
        Some(s) => (s.as_ptr().cast_mut().cast(), s.count_bytes()),
        None => (ptr::null_mut(), 0),
    };
    ApiObject {
        kind: API_OBJ_STRING,
        data: ApiData {
            string: ApiString { data, size },
        },
    }
}
fn api_number(number: i64) -> ApiObject {
    ApiObject {
        kind: API_OBJ_INTEGER,
        data: ApiData { integer: number },
    }
}
fn put_pair(dict: &mut ApiDict, key: &CStr, value: ApiObject) {
    // SAFETY: `dict` was allocated with sufficient capacity for all inserted pairs.
    unsafe {
        dict.items.add(dict.size).write(ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.count_bytes(),
            },
            value,
        });
        dict.size += 1;
    }
}
export!(reovim_mapblock_fill_dict,(entry:*const MapBlock,alternate:*const u8,buffer:i32,abbreviation:bool,compatible:bool,arena:*mut crate::script::api_object::UiArena)->ApiDict,h,{
    let cap = 17
        + usize::from(!(*entry).description.is_null())
        + usize::from(!alternate.is_null());
    let mut dict = crate::options::host::arena_dict(arena.cast(), cap);
    let lhs=host::special_arena(CStr::from_ptr((*entry).keys.cast()),compatible,!compatible,arena.as_mut());
    let mode=crate::options::host::cmdline_arena_alloc(arena,7,false);reovim_map_mode_to_chars((*entry).mode,mode);
    let noremap=if !compatible && (*entry).noremap== LUA_REF_NONE {2} else {i64::from((*entry).noremap!=0)};
    let reference=(*entry).lua_reference;
    let opt_cstr = |p: *const u8| (!p.is_null()).then(|| CStr::from_ptr(p.cast()));
    if reference!= LUA_REF_NONE {
        put_pair(&mut dict,c"callback",ApiObject{kind:API_OBJ_LUAREF,data:ApiData{integer:host::retain_lua(reference) as i64}});
    } else {
        let rhs_ptr = if compatible {(*entry).original} else {host::special_arena(CStr::from_ptr((*entry).text.cast()),false,true,arena.as_mut())};
        put_pair(&mut dict,c"rhs",api_text(opt_cstr(rhs_ptr)));
    }
    if !(*entry).description.is_null() {put_pair(&mut dict,c"desc",api_text(opt_cstr((*entry).description)));}
    put_pair(&mut dict,c"lhs",api_text(opt_cstr(lhs)));put_pair(&mut dict,c"lhsraw",api_text(opt_cstr((*entry).keys)));
    if !alternate.is_null() {put_pair(&mut dict,c"lhsrawalt",api_text(opt_cstr(alternate)));}
    for (key,value) in [
        (c"noremap",noremap),(c"script",i64::from((*entry).noremap== LUA_REF_NONE)),
        (c"expr",i64::from((*entry).expression!=0)),(c"silent",i64::from((*entry).silent!=0)),
        (c"sid",(*entry).script.id as i64),(c"scriptversion",1),(c"lnum",(*entry).script.line as i64),(c"buffer",buffer as i64),
    ] {put_pair(&mut dict,key,api_number(value));}
    if !compatible {put_pair(&mut dict,c"buf",api_number(buffer as i64));}
    for (key,value) in [(c"nowait",i64::from((*entry).nowait!=0)),(c"replace_keycodes",i64::from((*entry).replace_keycodes))] {put_pair(&mut dict,key,api_number(value));}
    put_pair(&mut dict,c"mode",api_text(opt_cstr(mode)));put_pair(&mut dict,c"abbr",api_number(i64::from(abbreviation)));put_pair(&mut dict,c"mode_bits",api_number((*entry).mode as i64));dict
});
export!(reovim_f_hasmapto,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    let name=crate::value::typval_retired::reovim_value_string(arguments,ptr::null_mut(),false);let mut buffer=[0u8;65];let mut abbreviation=false;
    let mode=if (*arguments.add(1)).kind==VAL_UNKNOWN {c"nvo".as_ptr().cast()} else {
        let mode=crate::value::typval_retired::reovim_value_string(arguments.add(1),buffer.as_mut_ptr(),false);
        if (*arguments.add(2)).kind!=VAL_UNKNOWN {abbreviation=crate::input::value_number(arguments.add(2))!=0;}
        mode
    };
    (*result).data.number=i64::from(reovim_map_to_exists(name,mode,abbreviation));
});
export!(reovim_get_maparg,(arguments:*mut Value,result:*mut Value,exact:i32)->(),h,{
    (*result).kind=2;(*result).data.string=ptr::null_mut();
    let keys=crate::value::typval_retired::reovim_value_string(arguments,ptr::null_mut(),false).cast_mut();if *keys==0 {return;}
    let mut buffer=[0u8;65];let mut abbreviation=false;let mut dictionary=false;
    let mode=if (*arguments.add(1)).kind!=VAL_UNKNOWN {
        let mode=crate::value::typval_retired::reovim_value_string(arguments.add(1),buffer.as_mut_ptr(),true);
        if (*arguments.add(2)).kind!=VAL_UNKNOWN {abbreviation=crate::input::value_number(arguments.add(2))!=0;
            if (*arguments.add(3)).kind!=VAL_UNKNOWN {dictionary=crate::input::value_number(arguments.add(3))!=0;}
        }
        mode
    } else {c"".as_ptr().cast()};
    if mode.is_null() {return;}
    let mut mode=mode.cast_mut();let mode=reovim_get_map_mode(&mut mode,0);
    let mut allocation=ptr::null_mut();let mut alternate=ptr::null_mut();let mut simplified=false;
    let left=crate::keycodes::reovim_replace_termcodes(keys,CStr::from_ptr(keys.cast()).count_bytes(),&mut allocation,0,3,&mut simplified,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());
    let mut entry=ptr::null_mut();let mut local=0;let mut lua= LUA_REF_NONE;
    let mut right=reovim_check_map(left,mode,exact!=0,false,abbreviation,&mut entry,&mut local,&mut lua);
    if simplified {
        crate::keycodes::reovim_replace_termcodes(keys,CStr::from_ptr(keys.cast()).count_bytes(),&mut alternate,0,11,ptr::null_mut(),reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());
        right=reovim_check_map(alternate,mode,exact!=0,false,abbreviation,&mut entry,&mut local,&mut lua);
    }
    if !dictionary {
        if !right.is_null() {(*result).data.string=if *right==0 {crate::input::save_string(c"<Nop>".as_ptr().cast(),5)} else {host::special_save(right,false,false)};}
        else if lua!= LUA_REF_NONE {(*result).data.string=host::lua_description((*entry).lua_reference,None);}
    } else if !entry.is_null() && (!right.is_null() || lua!= LUA_REF_NONE) {
        let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
        let dict=reovim_mapblock_fill_dict(entry,if simplified {left} else {ptr::null_mut()},local,abbreviation,true,&mut arena);
        host::dict_to_value(dict,result);let memory=crate::options::host::cmdline_arena_finish(&mut arena);crate::options::host::cmdline_arena_free(memory);
    } else {crate::value::reovim_tv_dict_alloc_ret(result);}
    crate::input::free(allocation.cast());crate::input::free(alternate.cast());
});
export!(reovim_f_maparg,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{reovim_get_maparg(arguments,result,1)});
export!(reovim_f_mapcheck,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{reovim_get_maparg(arguments,result,0)});
export!(reovim_f_maplist,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    let abbreviation=(*arguments).kind!=VAL_UNKNOWN && host::boolean(arguments)!=0;
    crate::value::reovim_tv_list_alloc_ret(result,-1);
    let cur_buf = reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer());
    for local in 0..=1 {
        for hash in 0..bucket_count(abbreviation) {
            let mut entry = *head(cur_buf, local != 0, abbreviation, hash);
            while !entry.is_null() {
                if (*entry).simplified==0 {
                    let mut allocation=ptr::null_mut();let mut simplified=false;
                    let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
                    let left=host::special_arena(CStr::from_ptr((*entry).keys.cast()),true,false,Some(&mut arena));
                    crate::keycodes::reovim_replace_termcodes(left,CStr::from_ptr(left.cast()).count_bytes(),&mut allocation,0,3,&mut simplified,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());
                    let dict=reovim_mapblock_fill_dict(entry,if simplified {allocation} else {ptr::null_mut()},local,abbreviation,true,&mut arena);
                    let mut value=Value{kind:VAL_UNKNOWN,lock:0,data:Payload{pointer:ptr::null_mut()}};host::dict_to_value(dict,&mut value);assert_eq!(value.kind,VAL_DICT);
                    crate::value::reovim_tv_list_append_dict((*result).data.list,value.data.dict);
                    let memory=crate::options::host::cmdline_arena_finish(&mut arena);crate::options::host::cmdline_arena_free(memory);crate::input::free(allocation.cast());
                }
                entry=(*entry).next;
            }
        }
    }
});
export!(reovim_keymap_array,(mode:ApiString,buffer:*mut c_void,arena:*mut crate::script::api_object::UiArena)->ApiArray,h,{
    let mode_bytes = if mode.size > 0 && !mode.data.is_null() {
        core::slice::from_raw_parts(mode.data, mode.size)
    } else {
        &[]
    };
    let KeymapModeSpec { mode_bits, abbreviation, .. } = parse_keymap_mode_spec(mode_bytes);
    let buf_ref = reovim_state::typed_refs::BufferRef::from_raw(buffer);
    let buffer_number = buf_ref.map_or(0, |b| b.read(reovim_state::typed_refs::buf::NUMBER));
    let buckets = bucket_count(abbreviation);
    let mut count: usize = 0;
    for hash in 0..buckets {
        let mut entry = *head(buf_ref, buf_ref.is_some(), abbreviation, hash);
        while !entry.is_null() {
            if (*entry).simplified == 0 && mode_bits & (*entry).mode != 0 {
                count += 1;
            }
            entry = (*entry).next;
        }
    }
    let items = if count > 0 {
        crate::options::host::cmdline_arena_alloc(arena, count * core::mem::size_of::<ApiObject>(), true)
            .cast::<ApiObject>()
    } else {
        ptr::null_mut()
    };
    let mut idx: usize = 0;
    for hash in 0..buckets {
        let mut entry = *head(buf_ref, buf_ref.is_some(), abbreviation, hash);
        while !entry.is_null() {
            if (*entry).simplified == 0 && mode_bits & (*entry).mode != 0 {
                let alternate = if (*entry).alternate.is_null() {
                    ptr::null_mut()
                } else {
                    (*(*entry).alternate).keys
                };
                let dict = reovim_mapblock_fill_dict(
                    entry,
                    alternate,
                    buffer_number,
                    abbreviation,
                    false,
                    arena,
                );
                items.add(idx).write(ApiObject {
                    kind: API_OBJ_DICT,
                    data: ApiData { dict },
                });
                idx += 1;
            }
            entry = (*entry).next;
        }
    }
    ApiArray {
        size: idx,
        capacity: count,
        items,
    }
});
export!(reovim_do_exmap,(command:*mut c_void,abbreviation:i32)->(),h,{
    let mut text= *command.cast::<u8>().add(crate::options::COMPLETION_EX_COMMAND).cast::<*mut u8>();
    let force= *command.cast::<u8>().add(crate::options::EX_FORCE).cast::<i32>()!=0;let mode=reovim_get_map_mode(&mut text,i32::from(force || abbreviation!=0));
    let map_type=match *text {b'n'=>MAPTYPE_NOREMAP,b'u'=>MAPTYPE_UNMAP,_=>MAPTYPE_MAP};let mut args = MapArguments::default();
    let argument= *command.cast::<u8>().add(crate::input::EX_ARGUMENT).cast::<*mut u8>();
    let parsed=reovim_str_to_mapargs(argument,map_type==MAPTYPE_UNMAP,&mut args);
    if parsed==0 {
        match reovim_buf_do_map(map_type,&mut args,mode,abbreviation!=0,*host::current_buffer()) {
            1=>{(crate::value::typval_retired::reovim_value_message)(host::invalid_argument());},
            2=>{(crate::value::typval_retired::reovim_value_message)(host::no_mapping()[usize::from(abbreviation!=0)]);},
            code @ (5|6)=>host::exists_error(code,abbreviation!=0,CStr::from_ptr(args.lhs.as_ptr().cast())),_=>{},
        }
    } else if parsed==1 {(crate::value::typval_retired::reovim_value_message)(host::invalid_argument());}
    else {debug_assert!(false,"Unknown str_to_mapargs return code");}
    crate::input::free(args.rhs.cast());crate::input::free(args.original_rhs.cast());
});

export!(reovim_f_mapset,(arguments:*mut Value,_result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    if crate::input::check_secure() {return;}
    let mut number_buffer=[0u8;65];
    let dictionary;let abbreviation;
    let mode_text=if (*arguments).kind==VAL_DICT {
        dictionary=(*arguments).data.dict;
        let mode=host::dictionary_string(dictionary.as_ref(),c"mode",false);
        abbreviation=crate::value::reovim_tv_dict_get_bool(dictionary,c"abbr".as_ptr().cast(),-1) as i32;
        if mode.is_null() || abbreviation<0 {(crate::value::typval_retired::reovim_value_message)(host::missing_entries());return;}
        mode.cast_const()
    } else {
        let mode=crate::value::typval_retired::reovim_value_string(arguments,number_buffer.as_mut_ptr(),true);if mode.is_null() {return;}
        abbreviation=host::boolean(arguments.add(1)) as i32;
        if crate::value::expression::entry_tv_check_for_dict_arg(arguments,2)==0 {return;}
        dictionary=(*arguments.add(2)).data.dict;mode
    };
    let mode=reovim_get_map_mode_string(mode_text,abbreviation!=0);
    if mode==0 {crate::message::typed_error(host::illegal_mode_format(), mode_text, false);return;}
    let lhs=host::dictionary_string(dictionary.as_ref(),c"lhs",false);
    let raw=host::dictionary_string(dictionary.as_ref(),c"lhsraw",false);
    let alternate=host::dictionary_string(dictionary.as_ref(),c"lhsrawalt",false);
    let mut right=host::dictionary_string(dictionary.as_ref(),c"rhs",false);let mut lua= LUA_REF_NONE;
    let callback=crate::value::reovim_tv_dict_find(dictionary,c"callback".as_ptr().cast(),8);
    if !callback.is_null() && (*callback).value.kind==VAL_FUNC {
        let function=crate::value::expression::evaluator::userfunc::reovim_user_find_func((*callback).value.data.string);
        if !function.is_null() && *function.cast::<u8>().add(FUNCTION_FLAGS).cast::<i32>() & 0x800!=0 {
            lua=host::retain_lua(*function.cast::<u8>().add(FUNCTION_LUA).cast::<i32>());right=c"".as_ptr().cast_mut().cast();
        }
    }
    if lhs.is_null() || raw.is_null() || right.is_null() {(crate::value::typval_retired::reovim_value_message)(host::missing_entries());host::free_lua(lua);return;}
    let mut noremap=if crate::value::reovim_tv_dict_get_number_def(dictionary,c"noremap".as_ptr().cast(),0)!=0 {-1} else {0};
    if crate::value::reovim_tv_dict_get_number_def(dictionary,c"script".as_ptr().cast(),0)!=0 {noremap= LUA_REF_NONE;}
    let mut args = MapArguments {
        expression: crate::value::reovim_tv_dict_get_number_def(dictionary, c"expr".as_ptr().cast(), 0) != 0,
        silent: crate::value::reovim_tv_dict_get_number_def(dictionary, c"silent".as_ptr().cast(), 0) != 0,
        nowait: crate::value::reovim_tv_dict_get_number_def(dictionary, c"nowait".as_ptr().cast(), 0) != 0,
        replace_keycodes: crate::value::reovim_tv_dict_get_number_def(dictionary, c"replace_keycodes".as_ptr().cast(), 0) != 0,
        description: host::dictionary_string(dictionary.as_ref(), c"desc", true),
        ..MapArguments::default()
    };
    let script=crate::value::reovim_tv_dict_get_number_def(dictionary,c"sid".as_ptr().cast(),0) as i32;
    let line=crate::value::reovim_tv_dict_get_number_def(dictionary,c"lnum".as_ptr().cast(),0) as i32;
    let local=crate::value::reovim_tv_dict_get_number_def(dictionary,c"buffer".as_ptr().cast(),0)!=0;
    reovim_set_maparg_rhs(right,CStr::from_ptr(right.cast()).count_bytes(),lua,script,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast(),&mut args);
    let cur_buf = reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer());
    let maps=head(cur_buf,local,false,0);
    let abbreviations=head(cur_buf,local,true,0);
    let mut unmap = MapArguments { lua_reference: LUA_REF_NONE, ..MapArguments::default() };
    reovim_set_maparg_lhs_rhs(lhs,CStr::from_ptr(lhs.cast()).count_bytes(),c"".as_ptr().cast(),0,LUA_REF_NONE,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast(),&mut unmap);unmap.buffer=local;
    reovim_buf_do_map(MAPTYPE_UNMAP_LHS_ONLY,&mut unmap,mode,abbreviation!=0,*host::current_buffer());crate::input::free(unmap.rhs.cast());crate::input::free(unmap.original_rhs.cast());
    let first=reovim_map_add(*host::current_buffer(),maps,abbreviations,raw,&mut args,noremap,mode,abbreviation!=0,script,line,false);
    let second=if !alternate.is_null() {reovim_map_add(*host::current_buffer(),maps,abbreviations,alternate,&mut args,noremap,mode,abbreviation!=0,script,line,true)} else {ptr::null_mut()};
    if !first.is_null() && !second.is_null() {(*first).alternate=second;(*second).alternate=first;}
});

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

export!(reovim_check_abbr,(character:i32,line:*mut u8,column:i32,minimum:i32)->bool,h,{
    if (*crate::input::buffer::buffer_hf::type_buffer()).no_abbreviation!=0 || (super::buffer::reovim_noremap_keys() && character!=CTRL_RBRACKET) || column<=0 {return false;}
    let col_usize = column as usize;
    let min_usize = minimum.max(0) as usize;
    let line_slice = core::slice::from_raw_parts(line, col_usize);
    let Some((start, characters)) = scan_abbr_word_bounds(
        line_slice,
        col_usize,
        min_usize,
        |idx| {
            if idx == 0 {
                0
            } else {
                let prev = idx - 1;
                prev - crate::value::mbyte::reovim_utf_head_off(line, line.add(prev)) as usize
            }
        },
        |idx| host::word_character(CStr::from_ptr(line.add(idx).cast())),
        |idx| {
            crate::grapheme::reovim_cluster_len(
                line.add(idx),
                0,
                false,
                host::grapheme_break(),
                reovim_base::live_state::arabic_shaping(),
            ) as usize
        },
    ) else {
        return false;
    };
    let word_slice = &line_slice[start..col_usize];
    let cur_buf = reovim_state::typed_refs::BufferRef::from_raw(*host::current_buffer());
    let mut entry= *head(cur_buf,true,true,0);let mut global= *host::global_abbreviation();
    if entry.is_null() {entry=global;global=ptr::null_mut();}
    let mut unescaped_buf: Vec<u8> = Vec::new();
    while !entry.is_null() {
        let raw_key = CStr::from_ptr((*entry).keys.cast()).to_bytes();
        let key_slice = if raw_key.contains(&K_SPECIAL) {
            unescaped_buf.clear();
            unescaped_buf.extend_from_slice(raw_key);
            unescaped_buf.push(0);
            crate::text_unicode::reovim_text_unescape_keys(unescaped_buf.as_mut_ptr(),i32::from(K_SPECIAL),i32::from(K_SPECIAL_ENCODED),i32::from(KE_S_NL));
            let len = CStr::from_ptr(unescaped_buf.as_ptr().cast()).count_bytes();
            &unescaped_buf[..len]
        } else {
            core::slice::from_raw_parts((*entry).keys, (*entry).key_length.max(0) as usize)
        };
        let matched = abbrev_key_matches((*entry).mode, *crate::options::host::state(), key_slice, word_slice);
        if matched {break;}
        if (*entry).next.is_null() {entry=global;global=ptr::null_mut();} else {entry=(*entry).next;}
    }
    if entry.is_null() {return false;}
    let mut character=character;let mut typed=[0u8;32];let mut size=0;
    if character!=CTRL_RBRACKET {
        if let Some(special_len) = encode_abbr_trigger_special(character, &mut typed) {
            size = special_len;
        } else {
            let (needs_ctrl_v, normalized) = prepare_abbr_trigger_char(character);
            if needs_ctrl_v { typed[0] = CTRL_V; size = 1; }
            character = normalized;
            let encoded = crate::unicode::char2bytes_slice(character, &mut typed[size..]);
            typed[size + encoded] = 0;
            let escaped=crate::text_unicode::reovim_text_escape_keys(typed.as_ptr().add(size),i32::from(K_SPECIAL),i32::from(K_SPECIAL_ENCODED),i32::from(KE_S_NL),crate::options::retired::xmalloc);
            if !escaped.is_null() {
                let escaped_bytes = CStr::from_ptr(escaped.cast()).to_bytes();
                typed[size..size + escaped_bytes.len()].copy_from_slice(escaped_bytes);
                size += escaped_bytes.len();
                crate::input::free(escaped.cast());
            }
        }
        typed[size]=0;super::buffer::reovim_ins_typebuf(typed.as_mut_ptr(),1,0,true,(*entry).silent!=0);
    }
    // Expression evaluation may delete the mapping; retain only copied flags afterwards.
    let noremap=(*entry).noremap;let silent=(*entry).silent!=0;let expression=(*entry).expression!=0;
    let right=if expression {reovim_eval_map_expr(entry,character)} else {(*entry).text};
    if !right.is_null() {
        super::buffer::reovim_ins_typebuf(right,noremap,0,true,silent);
        (*crate::input::buffer::buffer_hf::type_buffer()).no_abbreviation+=CStr::from_ptr(right.cast()).count_bytes() as i32+size as i32+1;
        if expression {crate::input::free(right.cast());}
    }
    typed[0]=KEY_BS;typed[1]=0;
    for _ in 0..characters {super::buffer::reovim_ins_typebuf(typed.as_mut_ptr(),1,0,true,silent);}
    true
});

export!(reovim_eval_map_expr,(entry:*mut MapBlock,character:i32)->*mut u8,h,{
    let mut expression_buf: Vec<u8> = Vec::new();
    if (*entry).lua_reference== LUA_REF_NONE {
        expression_buf.extend_from_slice(CStr::from_ptr((*entry).text.cast()).to_bytes());
        expression_buf.push(0);
        crate::text_unicode::reovim_text_unescape_keys(expression_buf.as_mut_ptr(),i32::from(K_SPECIAL),i32::from(K_SPECIAL_ENCODED),i32::from(KE_S_NL));
    }
    let replace=(*entry).replace_keycodes;
    reovim_base::editor_globals::add_expr_map_lock(1);host::set_character(character);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let saved_cursor=cursor.read();let saved_column= reovim_base::editor_globals::msg_col();let saved_row= reovim_base::editor_globals::msg_row();
    let mut text=ptr::null_mut();
    let reference=(*entry).lua_reference;
    if reference!= LUA_REF_NONE {
        let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};let result=host::call_lua(reference,&mut error);
        if result.kind==API_OBJ_STRING {
            let string=result.data.string;
            let raw = if string.size == 0 || string.data.is_null() {
                &[][..]
            } else {
                core::slice::from_raw_parts(string.data, string.size)
            };
            text = alloc_xmalloc_cstr_prefix(raw);
        }
        host::free_object(result);
        if error.kind!= -1 {host::report_lua_error(CStr::from_ptr(error.message.cast()));host::clear_error(&mut error);}
    } else {text=host::eval_string(CStr::from_bytes_until_nul(&expression_buf).unwrap_or(c""),false,false);}
    reovim_base::editor_globals::add_expr_map_lock(-1);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();cursor.write(saved_cursor);
    reovim_base::editor_globals::set_msg_col(saved_column);reovim_base::editor_globals::set_msg_row(saved_row);
    if text.is_null() {return ptr::null_mut();}
    let mut result=ptr::null_mut();
    if replace {crate::keycodes::reovim_replace_termcodes(text,CStr::from_ptr(text.cast()).count_bytes(),&mut result,0,2,ptr::null_mut(),reovim_base::option_values::CPOPTIONS.read().as_ptr().cast());}
    else {result=crate::text_unicode::reovim_text_escape_keys(text,i32::from(K_SPECIAL),i32::from(K_SPECIAL_ENCODED),i32::from(KE_S_NL),crate::options::retired::xmalloc);}
    crate::input::free(text.cast());result
});

export!(reovim_modify_keymap,(channel:u64,buffer:i32,unmap:bool,mode:ApiString,lhs:ApiString,rhs:ApiString,options:*mut KeymapOptions,error:*mut crate::decoration::ApiError)->(),h,{
    let mut lua= LUA_REF_NONE;
    if !options.is_null() && (*options).present & host::callback_present()!=0 {
        lua=(*options).callback;(*options).callback= LUA_REF_NONE;
    }
    let global=buffer== -1;let buffer=if global {0} else {buffer};let target=host::find_buffer(buffer,error);
    if target.is_null() {host::free_lua(lua);return;}
    let saved=host::set_script(channel);let mut args = MapArguments { lua_reference: lua, ..MapArguments::default() };
    if !options.is_null() {
        args.nowait=(*options).nowait;args.noremap=(*options).noremap;args.silent=(*options).silent;args.script=(*options).script;
        args.expression=(*options).expression;args.unique=(*options).unique;args.replace_keycodes=(*options).replace_keycodes;
        if (*options).present & host::description_present()!=0 {
            let text=(*options).description;
            let raw = if text.size == 0 || text.data.is_null() {
                &[][..]
            } else {
                core::slice::from_raw_parts(text.data, text.size)
            };
            args.description = alloc_xmalloc_cstr_prefix(raw);
        }
    }
    args.buffer= !global;
    'mapping: {
        if args.replace_keycodes && !args.expression {host::api_error(error,true,cr#""replace_keycodes" requires "expr""#.as_ptr().cast(),ptr::null());break 'mapping;}
        if !reovim_set_maparg_lhs_rhs(lhs.data,lhs.size,rhs.data,rhs.size,lua,reovim_base::option_values::CPOPTIONS.read().as_ptr().cast(),&mut args) || args.lhs_length>MAX_MAP_LHS_LEN || args.alternate_length>MAX_MAP_LHS_LEN {
            host::api_error(error,true,c"LHS exceeds maximum map length: %s".as_ptr().cast(),lhs.data);break 'mapping;
        }
        let mode_bytes = if mode.size > 0 && !mode.data.is_null() {
            core::slice::from_raw_parts(mode.data, mode.size)
        } else {
            &[]
        };
        let KeymapModeSpec { mode_bits, abbreviation, consumed } = parse_keymap_mode_spec(mode_bytes);
        if !mode_bytes.is_empty() && consumed != mode_bytes.len() {host::api_error(error,true,cr#"Invalid mode shortname: "%s""#.as_ptr().cast(),mode.data);break 'mapping;}
        if args.lhs_length==0 {host::api_error(error,true,c"Invalid (empty) LHS".as_ptr().cast(),ptr::null());break 'mapping;}
        let noremap=args.noremap;assert!(!(unmap && noremap));
        if !unmap && lua== LUA_REF_NONE && args.rhs_length==0 && !args.noop {
            if rhs.size==0 {args.noop=true;} else {std::process::abort();}
        } else if unmap && (args.rhs_length!=0 || args.lua_reference!= LUA_REF_NONE) {
            if args.rhs_length!=0 {host::api_error(error,true,c"Gave nonempty RHS in unmap command: %s".as_ptr().cast(),args.rhs);}
            else {host::api_error(error,true,c"Gave nonempty RHS for unmap".as_ptr().cast(),ptr::null());}
            break 'mapping;
        }
        let map_type=if unmap {MAPTYPE_UNMAP} else if noremap {MAPTYPE_NOREMAP} else {MAPTYPE_MAP};
        match reovim_buf_do_map(map_type,&mut args,mode_bits,abbreviation,target) {
            0=>{},1=>host::api_error(error,false,host::invalid_argument(),ptr::null()),2=>host::api_error(error,false,host::no_mapping()[0],ptr::null()),
            code @ (5|6)=>{let index=(code-5) as usize*2+usize::from(abbreviation);host::api_error(error,false,host::api_exists_errors()[index],lhs.data);},
            _=>{debug_assert!(false,"Unrecognized buf_do_map return code");},
        }
    }
    *host::current_script().cast_mut()=saved;
    host::clear_lua(&mut args.lua_reference);crate::input::free(args.rhs.cast());crate::input::free(args.original_rhs.cast());crate::input::free(args.description.cast());
});

pub mod entry;
pub mod retired;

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

        assert!(super::map_key_matches(b"jk", b"jk", true, false));
        assert!(!super::map_key_matches(b"jk", b"j", true, false));
        assert!(super::map_key_matches(b"jk", b"j", false, false));
        assert!(super::map_key_matches(
            &[128, 252, 4, b'a'],
            b"a",
            false,
            true
        ));
        assert!(!super::map_key_matches(
            &[128, 252, 4, b'a'],
            b"a",
            false,
            false
        ));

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
        let normal = super::translate_mapping_bytes(b"a b\\<c>", false, |_, _, _| {});
        assert_eq!(normal, b"a\\ b\\\\\\<c>");

        let cpo_b = super::translate_mapping_bytes(b"a b\\<c>", true, |_, _, _| {});
        assert_eq!(cpo_b, b"a\x16 b\\\x16<c>");

        let with_special =
            super::translate_mapping_bytes(&[128, 252, 4, b'a', b'x'], false, |ch, mods, buf| {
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

        let mut dst = [0xFFu8; 8];
        let n = super::copy_bounded_cstr(&mut dst, b"abcdefghij", 5);
        assert_eq!(n, 5);
        assert_eq!(&dst[..6], b"abcde\0");
    }

    #[test]
    fn order_and_dedup_mapping_candidates_handles_lex_and_fuzzy_modes() {
        let mut lex = vec![(0, "zz"), (0, "aa"), (0, "mm"), (0, "aa")];
        let mut dups = Vec::new();
        super::order_and_dedup_mapping_candidates(
            &mut lex,
            false,
            |s| s.as_bytes(),
            |d| dups.push(d),
        );
        assert_eq!(lex, vec![(0, "aa"), (0, "mm"), (0, "zz")]);
        assert_eq!(dups, vec!["aa"]);

        // Fuzzy mode sorts by descending score while preserving insertion order on ties.
        let mut fuz = vec![(10, "first"), (30, "best"), (10, "second"), (30, "best")];
        let mut fdups = Vec::new();
        super::order_and_dedup_mapping_candidates(
            &mut fuz,
            true,
            |s| s.as_bytes(),
            |d| fdups.push(d),
        );
        assert_eq!(fuz, vec![(30, "best"), (10, "first"), (10, "second")]);
        assert_eq!(fdups, vec!["best"]);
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
        assert_eq!(super::bucket_count(true), 1);
        assert_eq!(super::bucket_count(false), 256);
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
