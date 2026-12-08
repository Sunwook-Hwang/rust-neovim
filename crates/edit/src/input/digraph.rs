//! Digraph lookup, editing and list construction share Rust kernels directly.
use super::HistoryFunctionData;
use crate::garray::GArray;
use crate::value::{List, Value};
use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr;
pub mod retired;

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

pub(crate) use crate::completion::reovim_putcmdline as put_command;
pub(crate) use crate::value::expression::text::reovim_char2cells as cells;
#[inline]
fn error_ptr(text: *const u8) -> bool {
    // SAFETY: Caller supplies a valid NUL-terminated C string pointer for translation/emsg.
    // SAFETY: `text` is a valid NUL-terminated error message string; `emsg` is live.
    unsafe {
        crate::message::reovim_emsg(
            retired::reovim_digraph_translate(CStr::from_ptr(text.cast()))
                .as_ptr()
                .cast(),
        )
    }
}
#[inline]
fn error(text: &CStr) -> bool {
    error_ptr(text.as_ptr().cast())
}
pub(crate) use crate::message::reovim_msg_advance as advance_message;
pub(crate) use crate::value::expression::text::reovim_getdigits_int32 as digits;
#[inline]
fn composing(character: i32) -> bool {
    // SAFETY: `reovim_utf_iscomposing_first` is a pure Unicode predicate with a static callback.
    unsafe {
        crate::grapheme::reovim_utf_iscomposing_first(character, retired::utf8proc_grapheme_break)
    }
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
        // SAFETY: Single-threaded editor runtime; `cells` and `put_command` obey cmdline invariants.
        unsafe {
            if cells(first) == 1 && first < 128 && reovim_base::editor_globals::cmdline_star() == 0
            {
                put_command(first as i8, true);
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
        // SAFETY: `message` has 7 bytes (>= max UTF-8 4 bytes + NUL).
        let length = unsafe { crate::unicode::reovim_utf_char2bytes(first, message.as_mut_ptr()) };
        message[length as usize] = 0;
        if let Ok(msg_cstr) = CStr::from_bytes_until_nul(&message) {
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
                error_ptr(retired::e_number_exp_ptr());
                return;
            }
        }
    }
}
fn header(text: &CStr) {
    // SAFETY: `text` is NUL-terminated and message output globals are live on the main thread.
    unsafe {
        if (reovim_base::editor_globals::msg_col()) > 0 {
            crate::input::put_character(10);
        }
        crate::input::output_translated(text.as_ptr().cast(), retired::HLF_CM, false);
        crate::input::put_character(10);
    }
}
fn print(entry: &Digraph, previous: Option<&mut i32>) {
    if entry.result == 0 {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `header_table` is null-terminated and message output globals are live.
    unsafe {
        if let Some(previous) = previous {
            let mut section = (&raw const retired::header_table).cast::<Header>();
            while !(*section).text.is_null() {
                if *previous < (*section).start
                    && entry.result >= (*section).start
                    && entry.result < (*section.add(1)).start
                {
                    header(CStr::from_ptr(
                        retired::reovim_digraph_translate(CStr::from_ptr((*section).text.cast()))
                            .as_ptr()
                            .cast(),
                    ));
                    break;
                }
                section = section.add(1);
            }
            *previous = entry.result;
        }
        if (reovim_base::editor_globals::msg_col()) > *crate::input::input_hf::columns() - 13 {
            crate::input::put_character(10);
        }
        if (reovim_base::editor_globals::msg_col()) % 13 != 0 {
            advance_message(((reovim_base::editor_globals::msg_col()) / 13 + 1) * 13);
        }
        let mut buffer = [0u8; 30];
        buffer[0] = entry.first;
        buffer[1] = entry.second;
        buffer[2] = b' ';
        crate::input::output_translated(buffer.as_ptr(), 0, false);
        let prefix = usize::from(composing(entry.result));
        if prefix != 0 {
            buffer[0] = b' ';
        }
        let count =
            crate::unicode::reovim_utf_char2bytes(entry.result, buffer.as_mut_ptr().add(prefix))
                as usize;
        buffer[prefix + count] = 0;
        crate::input::output_translated(buffer.as_ptr(), retired::HLF_8, false);
        let prefix = usize::from(cells(entry.result) == 1);
        if prefix != 0 {
            buffer[0] = b' ';
        }
        format_digraph_number(&mut buffer[prefix..], entry.result);
        crate::input::output_translated(buffer.as_ptr(), 0, false);
    }
}
pub fn reovim_listdigraphs(use_headers: bool) {
    let mut previous = 0;
    // SAFETY: Single-threaded editor runtime; message/interrupt globals and breakcheck are live.
    unsafe {
        crate::input::set_message_kind(c"list_cmd".as_ptr().cast());
        crate::input::put_character(10);
        for entry in retired::DIGRAPHDEFAULT.iter().take_while(|e| e.first != 0) {
            if *crate::input::input_hf::interrupted() {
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
            if *crate::input::input_hf::interrupted() {
                break;
            }
            if previous >= 0 && use_headers {
                header(CStr::from_ptr(
                    retired::reovim_digraph_translate(c"Custom").as_ptr().cast(),
                ));
            }
            previous = -1;
            print(entry, None);
            super::os::reovim_fast_breakcheck();
        }
    }
}
fn append_pair(entry: &Digraph, list: &mut List) {
    // SAFETY: `list` is a valid allocated `List` and editor list API is live on the main thread.
    unsafe {
        let pair = crate::value::reovim_tv_list_alloc(2);
        crate::value::reovim_tv_list_append_list(list, pair);
        let mut buffer = [0u8; 30];
        buffer[0] = entry.first;
        buffer[1] = entry.second;
        crate::value::reovim_tv_list_append_string(pair, buffer.as_ptr(), -1);
        let count =
            crate::unicode::reovim_utf_char2bytes(entry.result, buffer.as_mut_ptr()) as usize;
        buffer[count] = 0;
        crate::value::reovim_tv_list_append_string(pair, buffer.as_ptr(), -1);
    }
}
pub fn reovim_digraph_getlist_common(all: bool, result: &mut Value) {
    let result_ptr = &raw mut *result;
    // SAFETY: `result` is a valid caller-owned `&mut Value` and editor list API is live.
    unsafe {
        let user_entries = DIGRAPH_STATE.with_borrow(|s| s.user.clone());
        crate::value::reovim_tv_list_alloc_ret(
            result_ptr,
            size_of::<[Digraph; retired::DEFAULT_COUNT]>() as isize + user_entries.len() as isize,
        );
        if all {
            for entry in retired::DIGRAPHDEFAULT.iter().take_while(|e| e.first != 0) {
                if *crate::input::input_hf::interrupted() {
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
            if *crate::input::input_hf::interrupted() {
                break;
            }
            append_pair(entry, &mut *result.data.list);
        }
    }
}
fn characters(argument: &Value) -> Option<(i32, i32)> {
    // SAFETY: `argument` is a valid `Value` reference; `buffer` has 65 bytes for `string_buffer_checked`.
    unsafe {
        let mut buffer = [0u8; 65];
        let text = string_buffer_checked(&raw const *argument, buffer.as_mut_ptr());
        let mut cursor = text;
        if !cursor.is_null() && *cursor != 0 {
            let first = crate::text_unicode::reovim_text_char_adv(&mut cursor);
            if *cursor != 0 {
                let second = crate::text_unicode::reovim_text_char_adv(&mut cursor);
                if *cursor == 0 {
                    return reovim_check_digraph_chars_valid(first, second)
                        .then_some((first, second));
                }
            }
        }
        crate::input::argument_error(
            c"E1214: Digraph must be just two characters: %s",
            CStr::from_ptr(text.cast()),
        );
        None
    }
}
fn set(chars: &Value, digraph: &Value) -> bool {
    let Some((first, second)) = characters(chars) else {
        return false;
    };
    // SAFETY: `digraph` is a valid `Value` reference; `buffer` has 65 bytes for `string_buffer_checked`.
    unsafe {
        let mut buffer = [0u8; 65];
        let text = string_buffer_checked(&raw const *digraph, buffer.as_mut_ptr());
        if text.is_null() {
            return false;
        }
        let mut cursor = text;
        let result = crate::text_unicode::reovim_text_char_adv(&mut cursor);
        if *cursor != 0 {
            crate::input::argument_error(
                c"E1215: Digraph must be one character: %s",
                CStr::from_ptr(text.cast()),
            );
            return false;
        }
        register(first, second, result);
        true
    }
}
/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_digraph_get(
    arguments: *mut Value,
    result: *mut Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let text = crate::input::value_string_checked(arguments);
        if text.is_null() {
            return;
        }
        if CStr::from_ptr(text.cast()).to_bytes().len() != 2 {
            crate::input::argument_error(
                c"E1214: Digraph must be just two characters: %s",
                CStr::from_ptr(text.cast()),
            );
            return;
        }
        let code = lookup(*text as i8 as i32, *text.add(1) as i8 as i32, false);
        let mut buffer = [0u8; 65];
        let count = crate::unicode::reovim_utf_char2bytes(code, buffer.as_mut_ptr()) as usize;
        buffer[count] = 0;
        (*result).data.string = crate::input::save_string(
            buffer.as_ptr(),
            CStr::from_ptr(buffer.as_ptr().cast()).to_bytes().len(),
        );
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

fn keymap_field<T>(offset: usize) -> *mut T {
    // SAFETY: Main-thread editor runtime; `curbuf` is live.
    unsafe { (*retired::curbuf_ptr()).cast::<u8>().add(offset).cast() }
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
pub fn reovim_keymap_ga_clear(array: &mut GArray) {
    // SAFETY: `array.data` holds `array.len` initialized `KeymapEntry` items with xmalloc'd strings.
    unsafe {
        let entries = array.data.cast::<KeymapEntry>();
        for index in 0..array.len as usize {
            crate::input::free((*entries.add(index)).from.cast());
            crate::input::free((*entries.add(index)).to.cast());
        }
    }
}
pub fn reovim_keymap_unload() {
    // SAFETY: Single-threaded editor runtime; `curbuf` keymap fields and `p_cpo` are live globals.
    unsafe {
        if *keymap_field::<i16>(retired::B_KMAP_STATE) & 2 == 0 {
            return;
        }
        let saved = *retired::p_cpo_ptr();
        (*retired::p_cpo_ptr()) = c"C".as_ptr().cast_mut().cast();
        let array = keymap_field::<GArray>(retired::B_KMAP_GA);
        let entries = (*array).data.cast::<KeymapEntry>();
        let mut command = [0u8; 30];
        let mut index = 0usize;
        while index < (*keymap_field::<GArray>(retired::B_KMAP_GA)).len as usize {
            copy_parts_slice(
                &mut command,
                &[
                    b"<buffer> ",
                    CStr::from_ptr((*entries.add(index)).from.cast()).to_bytes(),
                ],
            );
            super::mapping::reovim_do_map(1, command.as_mut_ptr(), 32, false);
            index += 1;
        }
        reovim_keymap_ga_clear(&mut *keymap_field::<GArray>(retired::B_KMAP_GA));
        (*retired::p_cpo_ptr()) = saved;
        crate::garray::clear(keymap_field(retired::B_KMAP_GA));
        *keymap_field::<i16>(retired::B_KMAP_STATE) &= !2;
        redraw();
    }
}
pub fn reovim_keymap_init() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curbuf` keymap fields and `p_enc` are live globals.
    unsafe {
        *keymap_field::<i16>(retired::B_KMAP_STATE) &= !1;
        let name = *keymap_field::<*mut u8>(retired::B_P_KEYMAP);
        if *name == 0 {
            reovim_keymap_unload();
            command(c"unlet! b:keymap_name");
        } else {
            let name = CStr::from_ptr(name.cast()).to_bytes();
            let encoding =
                CStr::from_ptr((*((&raw mut (*retired::p_enc_ptr())).cast_const())).cast())
                    .to_bytes();
            let mut file = vec![0u8; name.len() + encoding.len() + 14];
            copy_parts_slice(&mut file, &[b"keymap/", name, b"_", encoding, b".vim"]);
            if retired::source_runtime(file.as_mut_ptr(), 0) == 0 {
                let name = *keymap_field::<*mut u8>(retired::B_P_KEYMAP);
                copy_parts_slice(
                    &mut file,
                    &[b"keymap/", CStr::from_ptr(name.cast()).to_bytes(), b".vim"],
                );
                if retired::source_runtime(file.as_mut_ptr(), 0) == 0 {
                    return c"E544: Keymap file not found".as_ptr().cast_mut().cast();
                }
            }
        }
        ptr::null_mut()
    }
}

/// # Safety
/// `command` must be a valid `Exarg` pointer for `:loadkeymap`.
pub unsafe fn reovim_ex_loadkeymap(command: *mut c_void) {
    // SAFETY: Caller supplies a valid `Exarg` pointer; `curbuf` and `p_cpo` are live globals.
    unsafe {
        if !source_getter(&*command.cast::<crate::command::ranges::Exarg>()) {
            error(c"E105: Using :loadkeymap not in a sourced file");
            return;
        }
        let saved = *retired::p_cpo_ptr();
        reovim_keymap_unload();
        *keymap_field::<i16>(retired::B_KMAP_STATE) = 0;
        let array = keymap_field::<GArray>(retired::B_KMAP_GA);
        array.write(GArray {
            len: 0,
            maxlen: 0,
            itemsize: core::mem::size_of::<KeymapEntry>() as i32,
            growsize: 20,
            data: ptr::null_mut(),
        });
        (*retired::p_cpo_ptr()) = c"C".as_ptr().cast_mut().cast();
        loop {
            let line =
                retired::reovim_keymap_line(&mut *command.cast::<crate::value::abi_types::Exarg>());
            if line.is_null() {
                break;
            }
            let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
            if let Some((from, to)) = parse_keymap_line(line_bytes) {
                let array = keymap_field::<GArray>(retired::B_KMAP_GA);
                crate::garray::grow(array, 1);
                let entry = (*array)
                    .data
                    .cast::<KeymapEntry>()
                    .add((*array).len as usize);
                (*array).len += 1;
                (*entry).from = crate::input::save_string(from.as_ptr(), from.len());
                (*entry).to = crate::input::save_string(to.as_ptr(), to.len());
                if from.len() + to.len() >= 200 || from.is_empty() || to.is_empty() {
                    if to.is_empty() {
                        error(c"E791: Empty keymap entry");
                    }
                    crate::input::free((*entry).from.cast());
                    crate::input::free((*entry).to.cast());
                    (*keymap_field::<GArray>(retired::B_KMAP_GA)).len -= 1;
                }
            }
            crate::input::free(line.cast());
        }
        let mut index = 0;
        let mut buffer = [0u8; 211];
        while index < (*keymap_field::<GArray>(retired::B_KMAP_GA)).len {
            let entry = (*keymap_field::<GArray>(retired::B_KMAP_GA))
                .data
                .cast::<KeymapEntry>()
                .add(index as usize);
            copy_parts_slice(
                &mut buffer,
                &[
                    b"<buffer> ",
                    CStr::from_ptr((*entry).from.cast()).to_bytes(),
                    b" ",
                    CStr::from_ptr((*entry).to.cast()).to_bytes(),
                ],
            );
            super::mapping::reovim_do_map(0, buffer.as_mut_ptr(), 32, false);
            index += 1;
        }
        (*retired::p_cpo_ptr()) = saved;
        *keymap_field::<i16>(retired::B_KMAP_STATE) |= 2;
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
    // SAFETY: Caller supplies valid `win_T`, format C string, and output buffer pointers.
    unsafe {
        use reovim_state::typed_refs::{BufferRef, BufferTag, FieldOffset, WindowRef, buf, win};
        const BUF_IMINSERT: FieldOffset<BufferTag, i64> = FieldOffset::new(retired::B_P_IMINSERT);
        const BUF_KMAP_STATE: FieldOffset<BufferTag, i16> = FieldOffset::new(retired::B_KMAP_STATE);
        let win_ref = WindowRef::from_raw_unchecked(window);
        let buffer = win_ref.read(win::BUFFER);
        if BufferRef::from_raw_unchecked(buffer).read(BUF_IMINSERT) != 1 {
            return 0;
        }
        let old_buffer = *retired::curbuf_ptr();
        let old_window = *retired::curwin_ptr();
        *retired::curbuf_ptr() = buffer;
        (*retired::curwin_ptr()) = window;
        reovim_base::editor_globals::add_emsg_skip(1);
        let expression = *b"b:keymap_name\0";
        let evaluated = evaluate_string(
            CStr::from_bytes_until_nul(&expression).unwrap_or(c""),
            false,
            false,
        );
        reovim_base::editor_globals::add_emsg_skip(-1);
        *retired::curbuf_ptr() = old_buffer;
        (*retired::curwin_ptr()) = old_window;
        let mut name = evaluated;
        if name.is_null() || *name == 0 {
            let buf_ref = BufferRef::from_raw_unchecked(win_ref.read(win::BUFFER));
            name = if buf_ref.read(BUF_KMAP_STATE) & 2 != 0 {
                buf_ref.read(buf::KEYMAP)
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
}
