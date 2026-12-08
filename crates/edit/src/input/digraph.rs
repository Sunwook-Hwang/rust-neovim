//! Digraph lookup, editing and list construction share Rust kernels directly.
use super::HistoryFunctionData;
use crate::garray::GArray;
use crate::value::{List, Value};
use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr;
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, buf,
};
pub mod retired;

const BUF_IMINSERT: FieldOffset<BufferTag, i64> = FieldOffset::new(retired::B_P_IMINSERT);
const BUF_KMAP_STATE: FieldOffset<BufferTag, i16> = FieldOffset::new(retired::B_KMAP_STATE);
const BUF_KMAP_GA: FieldOffset<BufferTag, GArray> = FieldOffset::new(retired::B_KMAP_GA);
const BUF_KEYMAP: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(retired::B_P_KEYMAP);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Digraph {
    pub first: u8,
    pub second: u8,
    pub result: i32,
}
#[repr(C)]
pub struct Header {
    pub start: i32,
    pub text: *const u8,
}

use super::buffer::host::error;
pub(crate) use crate::completion::reovim_putcmdline as put_command;
pub(crate) use crate::message::reovim_msg_advance as advance_message;
pub(crate) use crate::value::expression::text::reovim_char2cells as cells;
pub(crate) use crate::value::expression::text::reovim_getdigits_int32 as digits;
#[inline]
fn composing(character: i32) -> bool {
    crate::grapheme::utf_iscomposing_first(character)
}
#[inline]
fn is_interrupted() -> bool {
    crate::value::normal_mode::got_int_active()
}
#[inline]
fn output_msg(text: &CStr, hl: i32) {
    crate::input::msg_outtrans(text, hl, false);
}
/// Format a digraph codepoint as `" %3d"` (NUL-terminated, truncated to `out.len() - 1`).
fn format_digraph_number(out: &mut [u8], number: i32) {
    use core::fmt::Write;
    struct SliceWriter<'a> {
        buf: &'a mut [u8],
        pos: usize,
    }
    impl Write for SliceWriter<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let limit = self.buf.len().saturating_sub(1);
            let avail = limit.saturating_sub(self.pos);
            let n = s.len().min(avail);
            self.buf[self.pos..self.pos + n].copy_from_slice(&s.as_bytes()[..n]);
            self.pos += n;
            Ok(())
        }
    }
    if out.is_empty() {
        return;
    }
    let mut w = SliceWriter { buf: out, pos: 0 };
    let _ = write!(w, " {number:3}");
    let pos = w.pos;
    out[pos] = 0;
}
pub(crate) use crate::value::expression::reovim_tv_check_for_opt_bool_arg as optional_bool;
pub(crate) use crate::value::reovim_tv_get_string_buf_chk as string_buffer_checked;
#[inline]
fn boolean(value: &Value) -> i64 {
    // SAFETY: `value` is a live `Value` reference.
    unsafe { crate::value::reovim_tv_get_number_chk(&raw const *value, ptr::null_mut()) }
}
#[inline]
fn command(text: &CStr) -> i32 {
    // do_cmdline_cmd(): DOCMD_VERBOSE | DOCMD_NOWAIT | DOCMD_KEYTYPED.
    // SAFETY: `text` is a valid NUL-terminated `&CStr`; `reovim_do_cmdline` does not mutate it.
    unsafe {
        crate::command::commandline::reovim_do_cmdline(
            text.as_ptr().cast_mut().cast(),
            None,
            ptr::null_mut(),
            0x01 | 0x02 | 0x08,
        )
    }
}
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf as redraw;
#[inline]
pub(crate) fn evaluate_string(source: &CStr, join: bool, simple: bool) -> *mut u8 {
    // SAFETY: `source` is a valid NUL-terminated expression string; editor evaluator is live.
    unsafe {
        crate::value::expression::evaluator::reovim_eval_to_string_eap(
            source.as_ptr().cast_mut().cast(),
            join,
            ptr::null_mut(),
            simple,
        )
    }
}
#[inline]
fn format_keymap(out: &mut [u8], format: &CStr, name: &CStr) -> i32 {
    let mut args = [
        Value {
            kind: 2,
            lock: 0,
            data: crate::value::Payload {
                string: name.as_ptr().cast_mut().cast(),
            },
        },
        Value {
            kind: 0,
            lock: 0,
            data: crate::value::Payload { number: 0 },
        },
    ];
    // SAFETY: `out` is a writable slice and `format`/`name` are NUL-terminated strings.
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            out.as_mut_ptr(),
            out.len(),
            format.as_ptr().cast(),
            ptr::null_mut(),
            args.as_mut_ptr(),
        )
    }
}
#[inline]
fn source_getter(command: &crate::command::ranges::Exarg) -> bool {
    // SAFETY: `command` is a valid `Exarg` reference on the main editor thread.
    unsafe {
        crate::command::lines::reovim_cmd_getline_equal(
            command.ea_getline,
            command.cookie,
            retired::getsourceline as *const c_void,
        )
    }
}
#[repr(C)]
pub struct KeymapEntry {
    pub from: *mut u8,
    pub to: *mut u8,
}
fn find_digraph_exact(
    first: i32,
    second: i32,
    meta: bool,
    user: &[Digraph],
    defaults: &[Digraph],
) -> i32 {
    if first < 0 || second < 0 {
        return second;
    }
    // No stored digraph key can match an integer outside the byte range.
    if first > u8::MAX as i32 || second > u8::MAX as i32 {
        return if first == 32 && meta {
            second | 0x80
        } else {
            second
        };
    }
    let (f, s) = (first as u8, second as u8);
    let mut result = user
        .iter()
        .find(|entry| entry.first == f && entry.second == s)
        .map_or(0, |entry| entry.result);
    if result == 0 {
        result = defaults
            .iter()
            .take_while(|entry| entry.first != 0)
            .find(|entry| entry.first == f && entry.second == s)
            .map_or(0, |entry| entry.result);
    }
    if result != 0 {
        result
    } else if first == 32 && meta {
        second | 0x80
    } else {
        second
    }
}

fn lookup_digraph(
    first: i32,
    second: i32,
    meta: bool,
    user: &[Digraph],
    defaults: &[Digraph],
) -> i32 {
    let mut result = find_digraph_exact(first, second, meta, user, defaults);
    if result == second && first != second {
        result = find_digraph_exact(second, first, meta, user, defaults);
        if result == first {
            result = second;
        }
    }
    result
}

fn find_digraph_for_char(
    character: i32,
    user: &[Digraph],
    defaults: &[Digraph],
) -> Option<(u8, u8)> {
    user.iter()
        .chain(defaults.iter().take_while(|entry| entry.first != 0))
        .find(|entry| entry.result == character)
        .map(|entry| (entry.first, entry.second))
}

/// Owned user digraph table and backspace-combining state, replacing the raw
/// `user_digraphs` `GArray` and `reovim_digraph_backspaced`/`last_character` globals.
struct DigraphState {
    user: Vec<Digraph>,
    backspaced: i32,
    last_character: i32,
}

impl DigraphState {
    const fn new() -> Self {
        Self {
            user: Vec::new(),
            backspaced: 0,
            last_character: 0,
        }
    }

    fn register(&mut self, first: u8, second: u8, result: i32) {
        if let Some(entry) = self
            .user
            .iter_mut()
            .find(|e| e.first == first && e.second == second)
        {
            entry.result = result;
            return;
        }
        self.user.push(Digraph {
            first,
            second,
            result,
        });
    }

    fn lookup(&self, first: i32, second: i32, meta: bool, defaults: &[Digraph]) -> i32 {
        lookup_digraph(first, second, meta, &self.user, defaults)
    }

    fn find_exact(&self, first: i32, second: i32, meta: bool, defaults: &[Digraph]) -> i32 {
        find_digraph_exact(first, second, meta, &self.user, defaults)
    }

    fn find_for_char(&self, character: i32, defaults: &[Digraph]) -> Option<(u8, u8)> {
        find_digraph_for_char(character, &self.user, defaults)
    }

    fn do_digraph(
        &mut self,
        mut character: i32,
        enabled: bool,
        k_bs: i32,
        defaults: &[Digraph],
    ) -> i32 {
        if character == -1 {
            self.backspaced = -1;
        } else if enabled {
            if self.backspaced >= 0 {
                character = self.lookup(self.backspaced, character, false, defaults);
            }
            self.backspaced = -1;
            if (character == k_bs || character == 8) && self.last_character >= 0 {
                self.backspaced = self.last_character;
            }
        }
        self.last_character = character;
        character
    }
}

std::thread_local! {
    static DIGRAPH_STATE: RefCell<DigraphState> = const { RefCell::new(DigraphState::new()) };
}

fn lookup(first: i32, second: i32, meta: bool) -> i32 {
    DIGRAPH_STATE.with_borrow(|s| s.lookup(first, second, meta, &retired::DIGRAPHDEFAULT))
}

pub fn reovim_digraph_get(first: i32, second: i32, meta: bool) -> i32 {
    lookup(first, second, meta)
}
pub fn reovim_do_digraph(character: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `p_dg` option global is initialized.
    let enabled = unsafe { *retired::p_dg_ptr() != 0 };
    DIGRAPH_STATE.with_borrow_mut(|s| {
        s.do_digraph(character, enabled, retired::K_BS, &retired::DIGRAPHDEFAULT)
    })
}
pub fn reovim_get_digraph_for_char(character: i32) -> *mut u8 {
    if let Some((first, second)) =
        DIGRAPH_STATE.with_borrow(|s| s.find_for_char(character, &retired::DIGRAPHDEFAULT))
    {
        return retired::store_digraph_result(first, second);
    }
    ptr::null_mut()
}
/// Unwind-safe RAII guard that increments `no_mapping` and `allow_keys` while reading a digraph key.
struct DigraphKeyGuard {
    no_mapping: *mut i32,
    allow_keys: *mut i32,
}

impl DigraphKeyGuard {
    fn enter() -> Self {
        let no_mapping = retired::no_mapping_ptr();
        let allow_keys = retired::allow_keys_ptr();
        // SAFETY: Single-threaded editor runtime; `no_mapping` and `allow_keys` are initialized globals.
        unsafe {
            *no_mapping += 1;
            *allow_keys += 1;
        }
        Self {
            no_mapping,
            allow_keys,
        }
    }
}

impl Drop for DigraphKeyGuard {
    fn drop(&mut self) {
        // SAFETY: Same initialized main-thread globals acquired in `DigraphKeyGuard::enter`.
        unsafe {
            *self.no_mapping -= 1;
            *self.allow_keys -= 1;
        }
    }
}

fn read_key() -> i32 {
    let _guard = DigraphKeyGuard::enter();
    super::buffer::reovim_plain_vgetc()
}
pub fn reovim_get_digraph(command_line: bool) -> i32 {
    let first = read_key();
    if first == 27 {
        return 0;
    }
    if first < 0 {
        return first;
    }
    if command_line {
        if first < 128 && reovim_base::editor_globals::cmdline_star() == 0 {
            // SAFETY: Single-threaded editor runtime; char-width and cmdline state are live.
            unsafe {
                if cells(first) == 1 {
                    put_command(first as i8, true);
                }
            }
        }
    } else {
        retired::add_to_showcmd(first);
    }
    let second = read_key();
    if second == 27 {
        0
    } else {
        lookup(first, second, true)
    }
}
fn register(first: i32, second: i32, result: i32) {
    DIGRAPH_STATE.with_borrow_mut(|s| s.register(first as u8, second as u8, result));
}
pub fn reovim_check_digraph_chars_valid(first: i32, second: i32) -> bool {
    if second == 0 {
        let mut message = [0u8; 7];
        let length = crate::unicode::char2bytes_slice(first, &mut message);
        message[length] = 0;
        if let Ok(msg_cstr) = CStr::from_bytes_until_nul(&message[..=length]) {
            crate::input::argument_error(
                c"E1214: Digraph must be just two characters: %s",
                msg_cstr,
            );
        }
        return false;
    }
    if first == 27 || second == 27 {
        error(c"E104: Escape not allowed in digraph");
        return false;
    }
    true
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DigraphParseStep {
    Entry {
        first: u8,
        second: u8,
        code: i32,
        next_pos: usize,
    },
    InvalidChars {
        first: u8,
        second: u8,
    },
    ExpectedNumber,
}

/// Pure Safe Rust parser for one `:digraphs` definition entry (`<c1><c2> <decimal>`).
fn parse_next_digraph_entry(input: &[u8]) -> Option<DigraphParseStep> {
    let mut i = 0;
    while i < input.len() && matches!(input[i], b' ' | b'\t') {
        i += 1;
    }
    if i >= input.len() {
        return None;
    }
    let first = input[i];
    let second = input.get(i + 1).copied().unwrap_or(0);
    if first == 0 || second == 0 || first == 27 || second == 27 {
        return Some(DigraphParseStep::InvalidChars { first, second });
    }
    i += 2;
    while i < input.len() && matches!(input[i], b' ' | b'\t') {
        i += 1;
    }
    if i >= input.len() || !input[i].is_ascii_digit() {
        return Some(DigraphParseStep::ExpectedNumber);
    }
    let mut acc: i32 = 0;
    let mut overflow = false;
    while i < input.len() && input[i].is_ascii_digit() {
        let d = (input[i] - b'0') as i32;
        if !overflow {
            match acc.checked_mul(10).and_then(|v| v.checked_add(d)) {
                Some(v) => acc = v,
                None => overflow = true,
            }
        }
        i += 1;
    }
    if overflow {
        return Some(DigraphParseStep::ExpectedNumber);
    }
    Some(DigraphParseStep::Entry {
        first,
        second,
        code: acc,
        next_pos: i,
    })
}

pub fn reovim_putdigraph(mut rest: &[u8]) {
    while let Some(step) = parse_next_digraph_entry(rest) {
        match step {
            DigraphParseStep::Entry {
                first,
                second,
                code,
                next_pos,
            } => {
                register(first as i32, second as i32, code);
                rest = &rest[next_pos..];
            }
            DigraphParseStep::InvalidChars { first, second } => {
                let _ = reovim_check_digraph_chars_valid(first as i32, second as i32);
                return;
            }
            DigraphParseStep::ExpectedNumber => {
                error(c"E39: Number expected");
                return;
            }
        }
    }
}
fn header(text: &CStr) {
    if reovim_base::editor_globals::msg_col() > 0 {
        crate::input::msg_putchar(10);
    }
    output_msg(text, retired::HLF_CM);
    crate::input::msg_putchar(10);
}

fn format_digraph_pair(entry: &Digraph) -> [u8; 4] {
    [entry.first, entry.second, b' ', 0]
}

fn format_digraph_glyph(code: i32) -> [u8; 8] {
    let mut buffer = [0u8; 8];
    let prefix = usize::from(composing(code));
    if prefix != 0 {
        buffer[0] = b' ';
    }
    let count = crate::unicode::char2bytes_slice(code, &mut buffer[prefix..]);
    buffer[prefix + count] = 0;
    buffer
}

fn format_digraph_codepoint_with(code: i32, single_cell: bool) -> [u8; 30] {
    let mut buffer = [0u8; 30];
    let prefix = usize::from(single_cell);
    if prefix != 0 {
        buffer[0] = b' ';
    }
    format_digraph_number(&mut buffer[prefix..], code);
    buffer
}

fn format_digraph_codepoint(code: i32) -> [u8; 30] {
    // SAFETY: `cells` queries static character width tables for `code`.
    let single_cell = unsafe { cells(code) } == 1;
    format_digraph_codepoint_with(code, single_cell)
}

const fn next_tab_stop_col(msg_col: i32) -> Option<i32> {
    if msg_col % 13 != 0 {
        Some((msg_col / 13 + 1) * 13)
    } else {
        None
    }
}

fn find_digraph_header(
    previous: i32,
    code: i32,
    table: &[retired::HeaderEntry],
) -> Option<&'static CStr> {
    table.windows(2).find_map(|w| {
        let text = w[0].text?;
        (previous < w[0].start && code >= w[0].start && code < w[1].start).then_some(text)
    })
}

fn print(entry: &Digraph, previous: Option<&mut i32>) {
    if entry.result == 0 {
        return;
    }
    if let Some(previous) = previous {
        if let Some(raw_title) =
            find_digraph_header(*previous, entry.result, &retired::HEADER_TABLE)
        {
            header(retired::reovim_digraph_translate(raw_title));
        }
        *previous = entry.result;
    }
    if reovim_base::editor_globals::msg_col() > crate::value::window::host::columns_val() - 13 {
        crate::input::msg_putchar(10);
    }
    if let Some(target_col) = next_tab_stop_col(reovim_base::editor_globals::msg_col()) {
        // SAFETY: Single-threaded editor runtime; message output state is live.
        unsafe {
            advance_message(target_col);
        }
    }
    let pair_buf = format_digraph_pair(entry);
    if let Ok(pair_cstr) = CStr::from_bytes_until_nul(&pair_buf) {
        output_msg(pair_cstr, 0);
    }
    let glyph_buf = format_digraph_glyph(entry.result);
    if let Ok(glyph_cstr) = CStr::from_bytes_until_nul(&glyph_buf) {
        output_msg(glyph_cstr, retired::HLF_8);
    }
    let num_buf = format_digraph_codepoint(entry.result);
    if let Ok(num_cstr) = CStr::from_bytes_until_nul(&num_buf) {
        output_msg(num_cstr, 0);
    }
}
pub fn reovim_listdigraphs(use_headers: bool) {
    let mut previous = 0;
    crate::input::msg_ext_set_kind(c"list_cmd");
    crate::input::msg_putchar(10);
    for entry in retired::DIGRAPHDEFAULT.iter().take_while(|e| e.first != 0) {
        if is_interrupted() {
            break;
        }
        let mut temporary = *entry;
        temporary.result = DIGRAPH_STATE.with_borrow(|s| {
            s.find_exact(
                i32::from(temporary.first),
                i32::from(temporary.second),
                false,
                &retired::DIGRAPHDEFAULT,
            )
        });
        if temporary.result != 0 && temporary.result != i32::from(temporary.second) {
            print(&temporary, use_headers.then_some(&mut previous));
        }
        super::os::reovim_fast_breakcheck();
    }
    let user_entries = DIGRAPH_STATE.with_borrow(|s| s.user.clone());
    for entry in &user_entries {
        if is_interrupted() {
            break;
        }
        if previous >= 0 && use_headers {
            header(retired::reovim_digraph_translate(c"Custom"));
        }
        previous = -1;
        print(entry, None);
        super::os::reovim_fast_breakcheck();
    }
}
fn encode_digraph_pair_strings(entry: &Digraph) -> ([u8; 3], [u8; 8]) {
    let key_buf = [entry.first, entry.second, 0];
    let mut char_buf = [0u8; 8];
    let count = crate::unicode::char2bytes_slice(entry.result, &mut char_buf);
    char_buf[count] = 0;
    (key_buf, char_buf)
}

fn append_pair(entry: &Digraph, list: &mut List) {
    let (key_buf, char_buf) = encode_digraph_pair_strings(entry);
    // SAFETY: `list` is a valid allocated `List` and editor list API is live on the main thread.
    unsafe {
        let pair = crate::value::reovim_tv_list_alloc(2);
        crate::value::reovim_tv_list_append_list(list, pair);
        crate::value::reovim_tv_list_append_string(pair, key_buf.as_ptr(), -1);
        crate::value::reovim_tv_list_append_string(pair, char_buf.as_ptr(), -1);
    }
}
pub fn reovim_digraph_getlist_common(all: bool, result: &mut Value) {
    let result_ptr = &raw mut *result;
    let user_entries = DIGRAPH_STATE.with_borrow(|s| s.user.clone());
    // SAFETY: `result` is a valid caller-owned `&mut Value` and editor list API is live.
    unsafe {
        crate::value::reovim_tv_list_alloc_ret(
            result_ptr,
            size_of::<[Digraph; retired::DEFAULT_COUNT]>() as isize + user_entries.len() as isize,
        );
        if all {
            for entry in retired::DIGRAPHDEFAULT.iter().take_while(|e| e.first != 0) {
                if is_interrupted() {
                    break;
                }
                let mut temporary = *entry;
                temporary.result = find_digraph_exact(
                    i32::from(temporary.first),
                    i32::from(temporary.second),
                    false,
                    &user_entries,
                    &retired::DIGRAPHDEFAULT,
                );
                if temporary.result != 0 && temporary.result != i32::from(temporary.second) {
                    append_pair(&temporary, &mut *result.data.list);
                }
            }
        }
        for entry in &user_entries {
            if is_interrupted() {
                break;
            }
            append_pair(entry, &mut *result.data.list);
        }
    }
}

fn value_string_bytes<'a>(value: &'a Value, buffer: &'a mut [u8; 65]) -> Option<&'a [u8]> {
    // SAFETY: `value` is a live `Value` reference and `buffer` has 65 bytes for `string_buffer_checked`.
    unsafe {
        let text = string_buffer_checked(&raw const *value, buffer.as_mut_ptr());
        if text.is_null() {
            None
        } else {
            Some(CStr::from_ptr(text.cast()).to_bytes())
        }
    }
}

fn argument_error_bytes(format: &CStr, bytes: &[u8]) {
    let mut stack = [0u8; 65];
    if bytes.len() < stack.len() {
        stack[..bytes.len()].copy_from_slice(bytes);
        if let Ok(msg) = CStr::from_bytes_until_nul(&stack[..=bytes.len()]) {
            crate::input::argument_error(format, msg);
        }
    } else {
        let mut owned = Vec::with_capacity(bytes.len() + 1);
        owned.extend_from_slice(bytes);
        owned.push(0);
        if let Ok(msg) = CStr::from_bytes_until_nul(&owned) {
            crate::input::argument_error(format, msg);
        }
    }
}

fn parse_two_digraph_chars(bytes: &[u8]) -> Option<(i32, i32)> {
    if bytes.is_empty() {
        return None;
    }
    let (n1, first) = crate::utf8::decode_with_length_slice(bytes);
    let rest = &bytes[n1..];
    if rest.is_empty() {
        return None;
    }
    let (n2, second) = crate::utf8::decode_with_length_slice(rest);
    (n2 == rest.len()).then_some((first, second))
}

fn parse_one_digraph_char(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() {
        return Some(0);
    }
    let (n, ch) = crate::utf8::decode_with_length_slice(bytes);
    (n == bytes.len()).then_some(ch)
}

fn characters(argument: &Value) -> Option<(i32, i32)> {
    let mut buffer = [0u8; 65];
    let text = value_string_bytes(argument, &mut buffer)?;
    if let Some((first, second)) = parse_two_digraph_chars(text) {
        return reovim_check_digraph_chars_valid(first, second).then_some((first, second));
    }
    argument_error_bytes(c"E1214: Digraph must be just two characters: %s", text);
    None
}
fn set(chars: &Value, digraph: &Value) -> bool {
    let Some((first, second)) = characters(chars) else {
        return false;
    };
    let mut buffer = [0u8; 65];
    let Some(text) = value_string_bytes(digraph, &mut buffer) else {
        return false;
    };
    let Some(result) = parse_one_digraph_char(text) else {
        argument_error_bytes(c"E1215: Digraph must be one character: %s", text);
        return false;
    };
    register(first, second, result);
    true
}
fn encode_digraph_lookup(bytes: &[u8], buffer: &mut [u8; 65]) -> Option<usize> {
    if bytes.len() != 2 {
        return None;
    }
    let code = lookup(i32::from(bytes[0] as i8), i32::from(bytes[1] as i8), false);
    let count = crate::unicode::char2bytes_slice(code, buffer);
    buffer[count] = 0;
    Some(CStr::from_bytes_until_nul(&buffer[..=count]).map_or(count, |s| s.to_bytes().len()))
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_digraph_get(
    arguments: *mut Value,
    result: *mut Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    let bytes = unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let text = crate::input::value_string_checked(arguments);
        if text.is_null() {
            return;
        }
        CStr::from_ptr(text.cast()).to_bytes()
    };
    let mut buffer = [0u8; 65];
    let Some(out_len) = encode_digraph_lookup(bytes, &mut buffer) else {
        argument_error_bytes(c"E1214: Digraph must be just two characters: %s", bytes);
        return;
    };
    // SAFETY: `result` is a valid caller-owned `Value` pointer; `save_string` returns xmalloc-owned string.
    unsafe {
        (*result).data.string = crate::input::save_string(buffer.as_ptr(), out_len);
    }
}
/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_digraph_getlist(
    arguments: *mut Value,
    result: *mut Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        if optional_bool(arguments, 0) == 0 {
            return;
        }
        let all = (*arguments).kind != 0 && boolean(&*arguments) != 0;
        reovim_digraph_getlist_common(all, &mut *result);
    }
}
/// # Safety
/// `arguments` (at least 2 values) and `result` must satisfy the Vimscript builtin ABI contract.
pub unsafe fn reovim_f_digraph_set(
    arguments: *mut Value,
    result: *mut Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies at least 2 valid `Value` arguments and a valid `result` pointer.
    unsafe {
        (*result).kind = 7;
        (*result).data.small = i32::from(set(&*arguments, &*arguments.add(1)));
    }
}
/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_digraph_setlist(
    arguments: *mut Value,
    result: *mut Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        (*result).kind = 7;
        (*result).data.small = 0;
        if (*arguments).kind != 4 {
            error(c"E1216: digraph_setlist() argument must be a list of lists with two items");
            return;
        }
        let list = (*arguments).data.list;
        if list.is_null() {
            (*result).data.small = 1;
            return;
        }
        let mut item = (*list).first;
        while !item.is_null() {
            if (*item).value.kind != 4 {
                error(c"E1216: digraph_setlist() argument must be a list of lists with two items");
                return;
            }
            let pair = (*item).value.data.list;
            if pair.is_null() || (*pair).len != 2 {
                error(c"E1216: digraph_setlist() argument must be a list of lists with two items");
                return;
            }
            let first = (*pair).first;
            if !set(&(*first).value, &(*(*first).next).value) {
                return;
            }
            item = (*item).next;
        }
        (*result).data.small = 1;
    }
}

#[inline]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("curbuf is live")
}

#[inline]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("curbuf is live")
}

fn copy_parts_slice(out: &mut [u8], parts: &[&[u8]]) {
    let Some(limit) = out.len().checked_sub(1) else {
        return;
    };
    let mut length = 0usize;
    for part in parts {
        let used = part.len().min(limit.saturating_sub(length));
        out[length..length + used].copy_from_slice(&part[..used]);
        length += used;
    }
    out[length] = 0;
}

fn build_keymap_runtime_path(name: &[u8], encoding: Option<&[u8]>) -> Vec<u8> {
    let extra = encoding.map_or(0, |enc| 1 + enc.len());
    let mut path = Vec::with_capacity(7 + name.len() + extra + 5);
    path.extend_from_slice(b"keymap/");
    path.extend_from_slice(name);
    if let Some(enc) = encoding {
        path.push(b'_');
        path.extend_from_slice(enc);
    }
    path.extend_from_slice(b".vim\0");
    path
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeymapPairError {
    TooLong,
    EmptyFrom,
    EmptyTarget,
}

fn validate_keymap_pair(from: &[u8], to: &[u8]) -> Result<(), KeymapPairError> {
    if to.is_empty() {
        return Err(KeymapPairError::EmptyTarget);
    }
    if from.is_empty() {
        return Err(KeymapPairError::EmptyFrom);
    }
    if from.len() + to.len() >= 200 {
        return Err(KeymapPairError::TooLong);
    }
    Ok(())
}

/// Parse a `:loadkeymap` line into `(from, to)` whitespace-delimited tokens.
/// Returns `None` for blank or `"`-comment lines.
fn parse_keymap_line(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let start = line.iter().position(|b| !matches!(b, b' ' | b'\t'))?;
    let rest = &line[start..];
    if rest.first() == Some(&b'"') {
        return None;
    }
    let from_end = rest
        .iter()
        .position(|b| matches!(b, b' ' | b'\t'))
        .unwrap_or(rest.len());
    let from = &rest[..from_end];
    let after_from = &rest[from_end..];
    let to_start = after_from
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(after_from.len());
    let after_ws = &after_from[to_start..];
    let to_end = after_ws
        .iter()
        .position(|b| matches!(b, b' ' | b'\t'))
        .unwrap_or(after_ws.len());
    Some((from, &after_ws[..to_end]))
}
fn format_keymap_cmd(out: &mut [u8], from: &[u8], to: Option<&[u8]>) {
    match to {
        Some(target) => copy_parts_slice(out, &[b"<buffer> ", from, b" ", target]),
        None => copy_parts_slice(out, &[b"<buffer> ", from]),
    }
}

pub fn reovim_keymap_ga_clear(array: &mut GArray) {
    if array.data.is_null() || array.len <= 0 {
        return;
    }
    // SAFETY: `array.data` holds `array.len` initialized `KeymapEntry` items with xmalloc'd strings.
    unsafe {
        let entries =
            core::slice::from_raw_parts(array.data.cast::<KeymapEntry>(), array.len as usize);
        for entry in entries {
            crate::input::free(entry.from.cast());
            crate::input::free(entry.to.cast());
        }
    }
}
pub fn reovim_keymap_unload() {
    let mut curbuf = curbuf_live_mut();
    if curbuf.read(BUF_KMAP_STATE) & 2 == 0 {
        return;
    }
    let array_ptr = curbuf.field_ptr(BUF_KMAP_GA);
    // SAFETY: Single-threaded editor runtime; `curbuf`'s keymap array and `p_cpo` are live globals.
    unsafe {
        let saved = *retired::p_cpo_ptr();
        *retired::p_cpo_ptr() = c"C".as_ptr().cast_mut().cast();
        let entries = if (*array_ptr).data.is_null() || (*array_ptr).len <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts(
                (*array_ptr).data.cast::<KeymapEntry>(),
                (*array_ptr).len as usize,
            )
        };
        let mut command = [0u8; 30];
        for entry in entries {
            format_keymap_cmd(
                &mut command,
                CStr::from_ptr(entry.from.cast()).to_bytes(),
                None,
            );
            super::mapping::reovim_do_map(1, command.as_mut_ptr(), 32, false);
        }
        reovim_keymap_ga_clear(&mut *array_ptr);
        *retired::p_cpo_ptr() = saved;
        crate::garray::clear(array_ptr);
        curbuf.write(BUF_KMAP_STATE, curbuf.read(BUF_KMAP_STATE) & !2);
        redraw();
    }
}
pub fn reovim_keymap_init() -> *mut u8 {
    let mut curbuf = curbuf_live_mut();
    curbuf.write(BUF_KMAP_STATE, curbuf.read(BUF_KMAP_STATE) & !1);
    let name_bytes = curbuf.read_cstr_bytes(BUF_KEYMAP).to_vec();
    if name_bytes.is_empty() {
        let _ = curbuf;
        reovim_keymap_unload();
        command(c"unlet! b:keymap_name");
        return ptr::null_mut();
    }
    // SAFETY: Single-threaded editor runtime; `p_enc` is a live NUL-terminated option string.
    unsafe {
        let encoding = CStr::from_ptr((*retired::p_enc_ptr()).cast()).to_bytes();
        let mut file = build_keymap_runtime_path(&name_bytes, Some(encoding));
        if retired::source_runtime(file.as_mut_ptr(), 0) == 0 {
            let fallback_name = curbuf_live().read_cstr_bytes(BUF_KEYMAP);
            let mut fallback = build_keymap_runtime_path(fallback_name, None);
            if retired::source_runtime(fallback.as_mut_ptr(), 0) == 0 {
                return c"E544: Keymap file not found".as_ptr().cast_mut().cast();
            }
        }
    }
    ptr::null_mut()
}

/// # Safety
/// `command` must be a valid `Exarg` pointer for `:loadkeymap`.
pub unsafe fn reovim_ex_loadkeymap(command: *mut c_void) {
    if command.is_null() {
        return;
    }
    // SAFETY: Caller supplies a valid `Exarg` pointer; `curbuf` and `p_cpo` are live globals.
    unsafe {
        if !source_getter(&*command.cast::<crate::command::ranges::Exarg>()) {
            error(c"E105: Using :loadkeymap not in a sourced file");
            return;
        }
        let saved = *retired::p_cpo_ptr();
        reovim_keymap_unload();
        let mut curbuf = curbuf_live_mut();
        curbuf.write(BUF_KMAP_STATE, 0);
        curbuf.write(
            BUF_KMAP_GA,
            GArray {
                len: 0,
                maxlen: 0,
                itemsize: core::mem::size_of::<KeymapEntry>() as i32,
                growsize: 20,
                data: ptr::null_mut(),
            },
        );
        let array_ptr = curbuf.field_ptr(BUF_KMAP_GA);
        *retired::p_cpo_ptr() = c"C".as_ptr().cast_mut().cast();
        loop {
            let line =
                retired::reovim_keymap_line(&mut *command.cast::<crate::value::abi_types::Exarg>());
            if line.is_null() {
                break;
            }
            let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
            if let Some((from, to)) = parse_keymap_line(line_bytes) {
                match validate_keymap_pair(from, to) {
                    Ok(()) => {
                        crate::garray::grow(array_ptr, 1);
                        let entry = (*array_ptr)
                            .data
                            .cast::<KeymapEntry>()
                            .add((*array_ptr).len as usize);
                        (*array_ptr).len += 1;
                        (*entry).from = crate::input::save_string(from.as_ptr(), from.len());
                        (*entry).to = crate::input::save_string(to.as_ptr(), to.len());
                    }
                    Err(KeymapPairError::EmptyTarget) => {
                        error(c"E791: Empty keymap entry");
                    }
                    Err(KeymapPairError::EmptyFrom | KeymapPairError::TooLong) => {}
                }
            }
            crate::input::free(line.cast());
        }
        let entries = if (*array_ptr).data.is_null() || (*array_ptr).len <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts(
                (*array_ptr).data.cast::<KeymapEntry>(),
                (*array_ptr).len as usize,
            )
        };
        let mut buffer = [0u8; 211];
        for entry in entries {
            format_keymap_cmd(
                &mut buffer,
                CStr::from_ptr(entry.from.cast()).to_bytes(),
                Some(CStr::from_ptr(entry.to.cast()).to_bytes()),
            );
            super::mapping::reovim_do_map(0, buffer.as_mut_ptr(), 32, false);
        }
        *retired::p_cpo_ptr() = saved;
        curbuf.write(BUF_KMAP_STATE, curbuf.read(BUF_KMAP_STATE) | 2);
        redraw();
    }
}
/// # Safety
/// `window`, `format`, and `output` (with at least `length` writable bytes) must be valid pointers.
pub unsafe fn reovim_get_keymap_str(
    window: *mut c_void,
    format: *mut u8,
    output: *mut u8,
    length: i32,
) -> i32 {
    if length <= 0 || output.is_null() || format.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies valid `win_T`, format C string, and `output` with `length` writable bytes.
    unsafe {
        let Some(win_live) = LiveWindow::from_raw(window) else {
            return 0;
        };
        let Some(buf_live) = win_live.buffer() else {
            return 0;
        };
        if buf_live.read(BUF_IMINSERT) != 1 {
            return 0;
        }
        let old_buffer = *retired::curbuf_ptr();
        let old_window = *retired::curwin_ptr();
        *retired::curbuf_ptr() = buf_live.as_ptr();
        *retired::curwin_ptr() = window;
        reovim_base::editor_globals::add_emsg_skip(1);
        let evaluated = evaluate_string(c"b:keymap_name", false, false);
        reovim_base::editor_globals::add_emsg_skip(-1);
        *retired::curbuf_ptr() = old_buffer;
        *retired::curwin_ptr() = old_window;
        let mut name = evaluated;
        if name.is_null() || *name == 0 {
            let fresh_buf = win_live.buffer().expect("window has buffer");
            name = if fresh_buf.read(BUF_KMAP_STATE) & 2 != 0 {
                fresh_buf.read(buf::KEYMAP)
            } else {
                c"lang".as_ptr().cast_mut().cast()
            };
        }
        let mut written = format_keymap(
            core::slice::from_raw_parts_mut(output, length as usize),
            CStr::from_ptr(format.cast()),
            CStr::from_ptr(name.cast()),
        );
        crate::input::free(evaluated.cast());
        if written < 0 || written > length - 1 {
            *output = 0;
            written = 0;
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Digraph, copy_parts_slice, find_digraph_exact, find_digraph_for_char,
        format_digraph_number, lookup_digraph, parse_keymap_line,
    };

    #[test]
    fn lookup_digraph_respects_user_override_reverse_and_meta_fallback() {
        let defaults = [
            Digraph {
                first: b'a',
                second: b'!',
                result: 0x00e0,
            },
            Digraph {
                first: 0,
                second: 0,
                result: 0,
            },
            Digraph {
                first: b'z',
                second: b'z',
                result: 0x9999,
            },
        ];
        let user = [Digraph {
            first: b'a',
            second: b'!',
            result: 0x1234,
        }];

        // User table overrides default table.
        assert_eq!(
            lookup_digraph(i32::from(b'a'), i32::from(b'!'), false, &user, &defaults),
            0x1234
        );
        // Reversed key order falls back to matching pair.
        assert_eq!(
            lookup_digraph(i32::from(b'!'), i32::from(b'a'), false, &[], &defaults),
            0x00e0
        );
        // Entries past the NUL sentinel in defaults are ignored.
        assert_eq!(
            find_digraph_exact(i32::from(b'z'), i32::from(b'z'), false, &[], &defaults),
            i32::from(b'z')
        );
        // Meta-space sets high bit when no digraph matches.
        assert_eq!(
            find_digraph_exact(32, i32::from(b'A'), true, &[], &defaults),
            i32::from(b'A') | 0x80
        );
        // Negative / out-of-byte-range inputs fall back to second.
        assert_eq!(
            find_digraph_exact(-1, i32::from(b'x'), true, &[], &defaults),
            i32::from(b'x')
        );
        assert_eq!(
            find_digraph_exact(300, i32::from(b'x'), false, &[], &defaults),
            i32::from(b'x')
        );
    }

    #[test]
    fn find_digraph_for_char_searches_user_then_defaults_until_sentinel() {
        let defaults = [
            Digraph {
                first: b'a',
                second: b'e',
                result: 0x00e6,
            },
            Digraph {
                first: 0,
                second: 0,
                result: 0,
            },
            Digraph {
                first: b'x',
                second: b'y',
                result: 0x2603,
            },
        ];
        let user = [Digraph {
            first: b'A',
            second: b'E',
            result: 0x00e6,
        }];

        assert_eq!(
            find_digraph_for_char(0x00e6, &user, &defaults),
            Some((b'A', b'E'))
        );
        assert_eq!(
            find_digraph_for_char(0x00e6, &[], &defaults),
            Some((b'a', b'e'))
        );
        assert_eq!(find_digraph_for_char(0x2603, &[], &defaults), None);
        assert_eq!(find_digraph_for_char(0x0041, &[], &[]), None);
    }

    #[test]
    fn parse_next_digraph_entry_handles_valid_invalid_and_overflow() {
        use super::{DigraphParseStep, parse_next_digraph_entry};

        assert_eq!(parse_next_digraph_entry(b"   \t "), None);
        assert_eq!(
            parse_next_digraph_entry(b" ab 123 cd 456"),
            Some(DigraphParseStep::Entry {
                first: b'a',
                second: b'b',
                code: 123,
                next_pos: 7,
            })
        );
        assert_eq!(
            parse_next_digraph_entry(b"a"),
            Some(DigraphParseStep::InvalidChars {
                first: b'a',
                second: 0,
            })
        );
        assert_eq!(
            parse_next_digraph_entry(b"\x1ba 65"),
            Some(DigraphParseStep::InvalidChars {
                first: 27,
                second: b'a',
            })
        );
        assert_eq!(
            parse_next_digraph_entry(b"ab xyz"),
            Some(DigraphParseStep::ExpectedNumber)
        );
        assert_eq!(
            parse_next_digraph_entry(b"ab 999999999999999"),
            Some(DigraphParseStep::ExpectedNumber)
        );
    }

    #[test]
    fn format_digraph_number_copy_parts_and_parse_keymap_line() {
        let mut buf = [0xAAu8; 8];
        format_digraph_number(&mut buf, 65);
        assert_eq!(&buf[..5], b"  65\0");
        format_digraph_number(&mut buf, 1234);
        assert_eq!(&buf[..6], b" 1234\0");
        let mut tiny = [0xAAu8; 3];
        format_digraph_number(&mut tiny, 999);
        assert_eq!(&tiny, b" 9\0");
        format_digraph_number(&mut [], 7);

        let mut parts_buf = [0xFFu8; 10];
        copy_parts_slice(&mut parts_buf, &[b"keymap/" as &[u8], b"abc", b".vim"]);
        assert_eq!(&parts_buf, b"keymap/ab\0");
        copy_parts_slice(&mut [], &[b"abc"]);

        assert_eq!(parse_keymap_line(b"   "), None);
        assert_eq!(parse_keymap_line(b"  \" comment"), None);
        assert_eq!(
            parse_keymap_line(b"  a\tb  extra"),
            Some((&b"a"[..], &b"b"[..]))
        );
        assert_eq!(
            parse_keymap_line(b"onlyfrom"),
            Some((&b"onlyfrom"[..], &b""[..]))
        );
    }

    #[test]
    fn digraph_state_register_overwrite_and_do_digraph_backspace_combining() {
        let defaults = [
            Digraph {
                first: b'a',
                second: b'e',
                result: 0x00e6,
            },
            Digraph {
                first: 0,
                second: 0,
                result: 0,
            },
        ];
        let mut state = super::DigraphState::new();
        assert_eq!(
            state.lookup(b'a' as i32, b'e' as i32, false, &defaults),
            0x00e6
        );
        assert_eq!(state.find_for_char(0x00e6, &defaults), Some((b'a', b'e')));

        // User registration overrides default and updates in place on duplicate key.
        state.register(b'a', b'e', 0x00c6);
        assert_eq!(state.user.len(), 1);
        assert_eq!(
            state.lookup(b'a' as i32, b'e' as i32, false, &defaults),
            0x00c6
        );
        state.register(b'a', b'e', 0x00e4);
        assert_eq!(state.user.len(), 1);
        assert_eq!(
            state.lookup(b'a' as i32, b'e' as i32, false, &defaults),
            0x00e4
        );

        let k_bs = super::retired::K_BS;
        // Backspace-combining state machine: 'a', BS, 'e' -> 0x00e4.
        assert_eq!(state.do_digraph(-1, true, k_bs, &defaults), -1);
        assert_eq!(
            state.do_digraph(b'a' as i32, true, k_bs, &defaults),
            b'a' as i32
        );
        assert_eq!(state.do_digraph(8, true, k_bs, &defaults), 8);
        assert_eq!(state.do_digraph(b'e' as i32, true, k_bs, &defaults), 0x00e4);

        // Disabled 'digraph' passes characters through unchanged.
        assert_eq!(
            state.do_digraph(b'a' as i32, false, k_bs, &defaults),
            b'a' as i32
        );
        assert_eq!(state.do_digraph(8, false, k_bs, &defaults), 8);
        assert_eq!(
            state.do_digraph(b'e' as i32, false, k_bs, &defaults),
            b'e' as i32
        );
    }

    #[test]
    fn digraph_char_parsers_and_keymap_helpers() {
        use super::{
            KeymapPairError, build_keymap_runtime_path, format_digraph_pair,
            parse_one_digraph_char, parse_two_digraph_chars, validate_keymap_pair,
        };

        assert_eq!(
            parse_two_digraph_chars(b"ab"),
            Some((i32::from(b'a'), i32::from(b'b')))
        );
        assert_eq!(
            parse_two_digraph_chars("a한".as_bytes()),
            Some((i32::from(b'a'), 0xD55C))
        );
        assert_eq!(parse_two_digraph_chars(b""), None);
        assert_eq!(parse_two_digraph_chars(b"a"), None);
        assert_eq!(parse_two_digraph_chars(b"abc"), None);

        assert_eq!(parse_one_digraph_char(b""), Some(0));
        assert_eq!(parse_one_digraph_char(b"x"), Some(i32::from(b'x')));
        assert_eq!(parse_one_digraph_char("한".as_bytes()), Some(0xD55C));
        assert_eq!(parse_one_digraph_char(b"xy"), None);

        assert_eq!(
            build_keymap_runtime_path(b"greek", Some(b"utf-8")),
            b"keymap/greek_utf-8.vim\0"
        );
        assert_eq!(
            build_keymap_runtime_path(b"greek", None),
            b"keymap/greek.vim\0"
        );

        assert_eq!(validate_keymap_pair(b"a", b"b"), Ok(()));
        assert_eq!(
            validate_keymap_pair(b"a", b""),
            Err(KeymapPairError::EmptyTarget)
        );
        assert_eq!(
            validate_keymap_pair(b"", b"b"),
            Err(KeymapPairError::EmptyFrom)
        );
        assert_eq!(
            validate_keymap_pair(&[b'x'; 100], &[b'y'; 100]),
            Err(KeymapPairError::TooLong)
        );

        let d = Digraph {
            first: b'a',
            second: b'e',
            result: 0x00e6,
        };
        assert_eq!(&format_digraph_pair(&d), b"ae \0");

        assert_eq!(
            super::find_digraph_header(0, 0x00a1, &super::retired::HEADER_TABLE),
            Some(c"Latin supplement")
        );
        assert_eq!(
            super::find_digraph_header(0x00a1, 0x00a2, &super::retired::HEADER_TABLE),
            None
        );
        assert_eq!(
            super::find_digraph_header(0x00ff, 0x0391, &super::retired::HEADER_TABLE),
            Some(c"Greek and Coptic")
        );
    }

    #[test]
    fn formatting_tab_stops_and_keymap_command_helpers() {
        use super::{
            encode_digraph_lookup, encode_digraph_pair_strings, format_digraph_codepoint_with,
            format_digraph_glyph, format_keymap_cmd, next_tab_stop_col,
        };

        // Pure Safe Rust `format_digraph_glyph` adds a leading space for composing codepoints.
        let non_composing = format_digraph_glyph(0x00e6);
        assert_eq!(&non_composing[..3], [0xc3, 0xa6, 0]);
        let composing = format_digraph_glyph(0x0301);
        assert_eq!(&composing[..4], [b' ', 0xcc, 0x81, 0]);

        let cp_single = format_digraph_codepoint_with(65, true);
        assert_eq!(&cp_single[..6], b"   65\0");
        let cp_wide = format_digraph_codepoint_with(0x3042, false);
        assert_eq!(&cp_wide[..7], b" 12354\0");

        assert_eq!(next_tab_stop_col(0), None);
        assert_eq!(next_tab_stop_col(13), None);
        assert_eq!(next_tab_stop_col(1), Some(13));
        assert_eq!(next_tab_stop_col(14), Some(26));

        let d = Digraph {
            first: b'a',
            second: b'e',
            result: 0x00e6,
        };
        let (key_buf, char_buf) = encode_digraph_pair_strings(&d);
        assert_eq!(key_buf, [b'a', b'e', 0]);
        assert_eq!(&char_buf[..3], [0xc3, 0xa6, 0]);

        let mut unmap_cmd = [0u8; 30];
        format_keymap_cmd(&mut unmap_cmd, b"abc", None);
        assert_eq!(&unmap_cmd[..13], b"<buffer> abc\0");

        let mut map_cmd = [0u8; 30];
        format_keymap_cmd(&mut map_cmd, b"a", Some(b"alpha"));
        assert_eq!(&map_cmd[..17], b"<buffer> a alpha\0");

        let mut out = [0u8; 65];
        assert_eq!(encode_digraph_lookup(b"", &mut out), None);
        assert_eq!(encode_digraph_lookup(b"a", &mut out), None);
        assert_eq!(encode_digraph_lookup(b"abc", &mut out), None);
        let len = encode_digraph_lookup(b"ae", &mut out).expect("2-byte digraph key");
        assert_eq!(&out[..len], "\u{00e6}".as_bytes());
    }
}
