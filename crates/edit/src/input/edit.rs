//! Replace-stack ownership, replay text and literal input use the Rust input kernels.
use crate::{decoration::ApiString, value::mbyte::Position};
use core::{cell::RefCell, ffi::c_void, ptr};
use reovim_base::{typed_refs::BufferTypeKind, yank_register::RegisterLine};
pub(crate) const PROMPT_TEXT_OFFSET: usize = 11176;
pub(crate) const BYTE_LIMIT: usize = 21;
pub(crate) const ZERO_KEY: i32 = -22783;
pub(crate) mod edit_hf {
    use super::cursor;
    #[inline(always)]
    pub(crate) fn keycodes() -> [i32; 3] {
        [128, 254, 88]
    }
    pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd as show_command;
    #[inline(always)]
    pub(crate) fn decrement() -> i32 {
        reovim_base::window_cursor::update_cursor(|pos| {
            crate::storage::memline::reovim_ml_decrement(pos)
        })
    }
}

/// Where the inserted text ends when a cursor key or <Esc> ends the insertion.
#[derive(Clone, Copy)]
pub(crate) enum InsertEnd {
    /// The cursor went to another buffer already: its text and marks stay as they are.
    OtherBuffer,
    /// Where the cursor is. Ending the insertion can format text and delete an unused indent, so
    /// this is asked again after each step instead of being kept as a copy.
    Cursor,
    /// The insertion ended here and the cursor moved on.
    At(Position),
}

impl InsertEnd {
    pub(crate) fn position(self) -> Option<Position> {
        match self {
            Self::OtherBuffer => None,
            Self::Cursor => Some(reovim_base::window_cursor::cursor()),
            Self::At(pos) => Some(pos),
        }
    }

    /// The argument of the C function `start_arrow`: NULL, the cursor of the current window or a
    /// position of the caller.
    ///
    /// # Safety
    /// `end` is null or points to a position.
    pub(crate) unsafe fn from_live_pointer(end: *const Position) -> Self {
        let live =
            reovim_base::window_cursor::current().field_ptr(reovim_state::typed_refs::win::CURSOR);
        if end.is_null() {
            Self::OtherBuffer
        } else if core::ptr::eq(end, live) {
            Self::Cursor
        } else {
            // SAFETY: not null, so it points to a position.
            Self::At(unsafe { *end })
        }
    }
}

/// Safe Rust representation of the temporary character placed by `edit_putchar`
/// (`pc_status`, `pc_schar`, `pc_attr`, `pc_row`, `pc_col`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PutCharState {
    None,
    RightLeftDoubleWidth,
    DoubleWidth,
    SavedCell {
        row: i32,
        col: i32,
        schar: u32,
        attr: i32,
    },
}

/// Safe Rust state machine for `dont_sync_undo` (`TriState`: kFalse / MAYBE / kTrue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UndoSyncState {
    Sync,
    Pending,
    SkipNext,
}

impl UndoSyncState {
    pub(crate) fn arm_skip(&mut self) {
        *self = Self::Pending;
    }

    pub(crate) fn advance(&mut self) {
        *self = match *self {
            Self::Pending => Self::SkipNext,
            Self::Sync | Self::SkipNext => Self::Sync,
        };
    }

    pub(crate) fn preserve_across_event(&mut self) {
        if matches!(*self, Self::SkipNext) {
            *self = Self::Pending;
        }
    }

    pub(crate) fn should_sync_undo(self) -> bool {
        matches!(self, Self::Sync)
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::Sync;
    }
}

/// Safe Rust state for reverse-insert mode (`revins_on`, `revins_chars`, `revins_legal`, `revins_scol`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RevinsState {
    pub(crate) on: bool,
    pub(crate) chars: i32,
    pub(crate) legal: i32,
    pub(crate) scol: i32,
}

impl RevinsState {
    const fn new() -> Self {
        Self {
            on: false,
            chars: 0,
            legal: 0,
            scol: 0,
        }
    }

    pub(crate) fn reset_for_insert(&mut self, on: bool) {
        self.on = on;
        self.chars = 0;
        self.legal = 0;
        self.scol = -1;
    }

    pub(crate) fn check_legal(&mut self) {
        if self.legal == 0 {
            self.scol = -1;
        } else {
            self.legal = 0;
        }
    }

    pub(crate) fn record_char(&mut self) {
        self.chars += 1;
        self.legal += 1;
    }
}

/// Safe Rust owned buffer for the last inserted text (`last_insert` + `last_insert_skip`).
/// Always stores a NUL-terminated `Box<[u8]>` so C/FFI readers can borrow a stable pointer
/// without manual `xmalloc`/`xfree`.
pub(crate) struct LastInsertBuf {
    bytes: Option<Box<[u8]>>,
    skip: usize,
}

impl LastInsertBuf {
    const fn new() -> Self {
        Self {
            bytes: None,
            skip: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.bytes = None;
        self.skip = 0;
    }

    pub(crate) fn set_bytes(&mut self, content: &[u8], skip: usize) {
        let mut owned = Vec::with_capacity(content.len() + 1);
        owned.extend_from_slice(content);
        owned.push(0);
        self.bytes = Some(owned.into_boxed_slice());
        self.skip = skip.min(content.len());
    }

    pub(crate) fn as_slice(&self) -> Option<&[u8]> {
        let boxed = self.bytes.as_deref()?;
        let len = boxed.len().saturating_sub(1);
        Some(&boxed[self.skip.min(len)..len])
    }

    pub(crate) fn as_api_string(&self) -> ApiString {
        let Some(boxed) = self.bytes.as_deref() else {
            return ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
        };
        let len = boxed.len().saturating_sub(1);
        let skip = self.skip.min(len);
        ApiString {
            data: boxed[skip..].as_ptr().cast_mut(),
            size: len - skip,
        }
    }

    pub(crate) fn trim_trailing_esc(bytes: &[u8]) -> &[u8] {
        bytes.strip_suffix(&[27]).unwrap_or(bytes)
    }
}

/// Safe Rust runtime state for insert mode, replacing all 22 `SyncCell` globals in
/// `input/edit/retired.rs`.
pub(crate) struct EditRuntimeState {
    pub(crate) compl_busy: bool,
    pub(crate) insstart_textlen: i32,
    pub(crate) insstart_blank_vcol: i32,
    pub(crate) update_insstart_orig: bool,
    pub(crate) last_insert: LastInsertBuf,
    pub(crate) new_insert_skip: i32,
    pub(crate) did_restart_edit: i32,
    pub(crate) can_cindent: bool,
    pub(crate) revins: RevinsState,
    pub(crate) ins_need_undo: bool,
    pub(crate) undo_sync: UndoSyncState,
    pub(crate) o_lnum: i32,
    pub(crate) put_char: PutCharState,
    pub(crate) escape_disabled: bool,
}

impl EditRuntimeState {
    const fn new() -> Self {
        Self {
            compl_busy: false,
            insstart_textlen: 0,
            insstart_blank_vcol: 0,
            update_insstart_orig: true,
            last_insert: LastInsertBuf::new(),
            new_insert_skip: 0,
            did_restart_edit: 0,
            can_cindent: false,
            revins: RevinsState::new(),
            ins_need_undo: false,
            undo_sync: UndoSyncState::Sync,
            o_lnum: 0,
            put_char: PutCharState::None,
            escape_disabled: false,
        }
    }
}

std::thread_local! {
    static EDIT_STATE: RefCell<EditRuntimeState> = const { RefCell::new(EditRuntimeState::new()) };
}

#[inline]
pub(crate) fn with_edit_state<R>(f: impl FnOnce(&mut EditRuntimeState) -> R) -> R {
    EDIT_STATE.with(|cell| f(&mut cell.borrow_mut()))
}

/// Unwind-safe RAII guard for `compl_busy`.
pub(crate) struct ComplBusyGuard;

impl ComplBusyGuard {
    pub(crate) fn enter() -> Self {
        with_edit_state(|s| s.compl_busy = true);
        Self
    }
}

impl Drop for ComplBusyGuard {
    fn drop(&mut self) {
        with_edit_state(|s| s.compl_busy = false);
    }
}

macro_rules! export {
    (safe $name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        pub fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Single-threaded editor runtime; insert state and buffer/window globals are live.
            unsafe{$body}
        }
    };
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Input state, buffer offsets and ownership obey the Native insert-mode contract.
        pub unsafe fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Caller upholds the enclosing unsafe fn and Native insert-mode contract.
            unsafe{$body}
        }
    };
}
use reovim_base::window_cursor::{
    self, cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};
// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
#[allow(unused_imports)]
pub(crate) use crate::value::mbyte::retired::pack_unicode_property;
pub use crate::value::mbyte::retired::reovim_input_unicode_property;

/// Whether the current buffer is of the type `kind`.
fn current_buffer_has_type(kind: BufferTypeKind) -> bool {
    crate::value::window::host::curbuf_live().is_some_and(|buffer| buffer.has_type(kind))
}

fn buffer() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is a live global buffer pointer.
    unsafe { *crate::input::state::state_hf::buffer() as *mut u8 }
}

/// Safe Rust replace-mode undo stack (`replace_stack`), replacing the raw
/// `Vector<u8>` + `reovim_xrealloc` / `ptr::copy` implementation.
struct ReplaceStack {
    buf: Vec<u8>,
}

impl ReplaceStack {
    const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn push(&mut self, text: &[u8], offset: usize) {
        if self.buf.len() < offset {
            return;
        }
        let pos = self.buf.len() - offset;
        self.buf.splice(pos..pos, text.iter().copied());
    }

    fn pop_if_nul(&mut self) -> i32 {
        match self.buf.last().copied() {
            None => -1,
            Some(0) => {
                self.buf.pop();
                0
            }
            Some(b) => i32::from(b),
        }
    }

    fn join(&mut self, mut offset: i32) {
        for i in (0..self.buf.len()).rev() {
            if self.buf[i] == 0 {
                let old = offset;
                offset = offset.wrapping_sub(1);
                if old <= 0 {
                    self.buf.remove(i);
                    return;
                }
            }
        }
    }

    fn pop_last_cluster(&mut self, head_off: impl FnOnce(&[u8]) -> usize) -> Vec<u8> {
        let length = head_off(&self.buf) + 1;
        let start = self.buf.len() - length;
        self.buf.split_off(start)
    }

    fn clear(&mut self) {
        self.buf = Vec::new();
    }
}

std::thread_local! {
    static REPLACE_STACK: RefCell<ReplaceStack> = const { RefCell::new(ReplaceStack::new()) };
}

pub(crate) fn replace_stack_clear() {
    REPLACE_STACK.with_borrow_mut(ReplaceStack::clear);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiteralStep {
    Continue,
    Done,
    Unget(i32),
}

/// Reads the character code of `i_CTRL-V_digit`. The letters that choose a base do not exclude each
/// other: each stays in effect when another one follows, wherever it comes in the code. `U1F44Dx` is
/// a finished Unicode code whose last key is used up, and `u6o12` stays a Unicode code.
struct LiteralDecoder {
    hex: bool,
    octal: bool,
    /// Digit limit of the last `u` or `U`.
    unicode: Option<usize>,
    value: i32,
    count: usize,
}

impl LiteralDecoder {
    const fn new() -> Self {
        Self {
            hex: false,
            octal: false,
            unicode: None,
            value: 0,
            count: 0,
        }
    }

    fn step(&mut self, nc: i32) -> LiteralStep {
        let key = u8::try_from(nc).unwrap_or(0);
        match key {
            b'x' | b'X' => self.hex = true,
            b'o' | b'O' => self.octal = true,
            b'u' => self.unicode = Some(4),
            b'U' => self.unicode = Some(8),
            _ => {
                let radix = if self.hex || self.unicode.is_some() {
                    16
                } else if self.octal {
                    8
                } else {
                    10
                };
                let Some(digit) = char::from(key).to_digit(radix) else {
                    return LiteralStep::Unget(nc);
                };
                self.value = self
                    .value
                    .wrapping_mul(radix as i32)
                    .wrapping_add(digit as i32);
                self.count += 1;
            }
        }
        if self.unicode.is_none() {
            self.value = self.value.min(255);
        }
        let limit = if self.hex {
            2
        } else {
            self.unicode.unwrap_or(3)
        };
        if self.count >= limit {
            LiteralStep::Done
        } else {
            LiteralStep::Continue
        }
    }
}

export!(reovim_replace_push,(text:*const u8,length:usize)->(),h,{
    let bytes = if length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(text, length)
    };
    let offset = reovim_base::editor_globals::replace_offset() as usize;
    REPLACE_STACK.with_borrow_mut(|stack| stack.push(bytes, offset));
});
pub fn reovim_replace_push_nul() {
    let offset = reovim_base::editor_globals::replace_offset() as usize;
    REPLACE_STACK.with_borrow_mut(|stack| stack.push(&[0], offset));
}
pub fn reovim_replace_pop_if_nul() -> i32 {
    REPLACE_STACK.with_borrow_mut(ReplaceStack::pop_if_nul)
}
pub fn reovim_replace_join(offset: i32) {
    REPLACE_STACK.with_borrow_mut(|stack| stack.join(offset));
}
export!(safe reovim_mb_replace_pop_ins,()->(),h,{
    let popped = REPLACE_STACK.with_borrow_mut(|stack| {
        stack.pop_last_cluster(|buf| {
            crate::value::mbyte::reovim_utf_head_off(buf.as_ptr(), buf.as_ptr().add(buf.len() - 1))
                as usize
        })
    });
    crate::storage::change::insert_bytes(&popped);
});
export!(safe reovim_replace_pop_ins,()->(),h,{let mode=crate::input::state::state_hf::mode().cast_mut();let old=*mode;*mode=1;while reovim_replace_pop_if_nul()>0{reovim_mb_replace_pop_ins();edit_hf::decrement();}*mode=old;});
pub fn reovim_free_last_insert() {
    with_edit_state(|s| s.last_insert.clear());
}
pub fn reovim_get_last_insert() -> ApiString {
    with_edit_state(|s| s.last_insert.as_api_string())
}
/// The text of the last insert without the <Esc> that ended it.
pub(crate) fn last_insert_text() -> Option<RegisterLine> {
    with_edit_state(|s| {
        let text = LastInsertBuf::trim_trailing_esc(s.last_insert.as_slice()?);
        Some(RegisterLine::new(text))
    })
}
pub fn reovim_get_last_insert_save() -> *mut u8 {
    last_insert_text().map_or(ptr::null_mut(), RegisterLine::into_raw)
}
export!(safe reovim_set_last_insert, (character: i32) -> (), h, {
    let mut stack = [0u8; BYTE_LIMIT * 3 + 5];
    let mut len = 0usize;
    if character < 32 || character == 127 {
        stack[len] = 22;
        len += 1;
    }
    let keycodes = edit_hf::keycodes();
    if (0..128).contains(&character) && character != keycodes[0] {
        stack[len] = character as u8;
        len += 1;
    } else {
        let start = stack.as_mut_ptr().add(len);
        let end = crate::text_unicode::reovim_text_add_keychar(
            character,
            start,
            keycodes[0],
            keycodes[1],
            keycodes[2],
        );
        len += end.offset_from(start) as usize;
    }
    stack[len] = 27;
    len += 1;
    with_edit_state(|s| s.last_insert.set_bytes(&stack[..len], 0));
});
pub fn reovim_get_can_cindent() -> bool {
    with_edit_state(|s| s.can_cindent)
}
pub fn reovim_set_can_cindent(value: bool) {
    with_edit_state(|s| s.can_cindent = value);
}
pub fn reovim_ins_need_undo_get() -> bool {
    with_edit_state(|s| s.ins_need_undo)
}
export!(reovim_buf_prompt_text,(buf:*const c_void)->*mut u8,h,{let text=reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf.cast_mut()).read(reovim_state::typed_refs::buf::PROMPT_TEXT);if text.is_null(){c"% ".as_ptr().cast_mut().cast()}else{text}});
export!(safe reovim_prompt_text,()->*mut u8,h,{reovim_buf_prompt_text(buffer().cast())});
/// Whether the cursor of a prompt buffer is in the text that can be edited.
pub fn reovim_prompt_curpos_editable() -> bool {
    let start = text::prompt_start();
    let cursor = cursor();
    (cursor.line, cursor.col) >= (start.line, start.col)
}
export!(reovim_truncate_spaces,(text:*mut u8,length:usize)->(),h,{let mut index=(length as i32).wrapping_sub(1);while index>=0&&matches!(*text.add(index as usize),b' '|b'\t'){if *crate::input::state::state_hf::mode()&0x100!=0{reovim_replace_join(0);}index-=1;}*text.add((index+1)as usize)=0;});
/// Adds a character typed with CTRL-V to the redo buffer; a digit is written as its number.
pub fn reovim_redo_literal(character: i32) {
    if (48..=57).contains(&character) {
        super::buffer::append_to_redobuff(format!("{character:03}").as_bytes());
    } else {
        super::buffer::reovim_append_char_to_redobuff(character);
    }
}
export!(safe reovim_get_literal,(no_simplify:bool)->i32,h,{
    if reovim_base::editor_globals::got_int(){return 3;}
    let keys_as_typed = reovim_base::live_state::MappingOff::enter();
    let mut decoder = LiteralDecoder::new();
    let mut nc;
    loop {
        nc = super::buffer::reovim_plain_vgetc();
        if !no_simplify {
            let mut m = reovim_base::editor_globals::mod_mask();
            nc = reovim_base::key_text::merge_ctrl_modifiers(nc, &mut m);
            reovim_base::editor_globals::set_mod_mask(m);
        }
        if reovim_base::editor_globals::mod_mask() & !2 != 0 {
            break;
        }
        if *crate::input::state::state_hf::mode() & 8 == 0
            && (!(0..=255).contains(&nc) || crate::utf8::lead_length(nc as u8) == 1)
        {
            edit_hf::show_command(nc);
        }
        match decoder.step(nc) {
            LiteralStep::Continue => {}
            LiteralStep::Done => {
                nc = 0;
                break;
            }
            LiteralStep::Unget(unconsumed) => {
                nc = unconsumed;
                break;
            }
        }
    }
    let mut cc = decoder.value;
    if decoder.count == 0 {
        cc = if nc == ZERO_KEY { 10 } else { nc };
        nc = 0;
    }
    if cc == 0 {
        cc = 10;
    }
    drop(keys_as_typed);
    if nc != 0 {
        super::buffer::reovim_vungetc(nc);
        reovim_base::editor_globals::set_mod_mask(0);
    }
    reovim_base::editor_globals::set_got_int(false);
    cc
});

pub mod arrow;

pub mod lifecycle;

pub mod movement;

pub mod motion;

pub mod controller;

pub mod text;

pub mod ui;

pub mod escape;

pub mod redraw;

pub mod register;

pub mod machine;

pub mod start;

pub mod dispatch;

pub mod spacing;

pub mod backspace;

pub(crate) mod retired;

#[cfg(test)]
mod tests {
    use super::{
        ComplBusyGuard, LastInsertBuf, LiteralDecoder, LiteralStep, PutCharState, ReplaceStack,
        RevinsState, UndoSyncState, with_edit_state,
    };

    #[test]
    fn undo_sync_state_machine_transitions() {
        let mut sync = UndoSyncState::Sync;
        assert!(sync.should_sync_undo());

        sync.arm_skip();
        assert!(!sync.should_sync_undo());
        sync.advance();
        assert_eq!(sync, UndoSyncState::SkipNext);
        assert!(!sync.should_sync_undo());

        // K_EVENT preserves SkipNext back to Pending for the next loop turn.
        sync.preserve_across_event();
        assert_eq!(sync, UndoSyncState::Pending);
        sync.advance();
        assert_eq!(sync, UndoSyncState::SkipNext);

        // Next non-event turn expires SkipNext back to Sync.
        sync.advance();
        assert_eq!(sync, UndoSyncState::Sync);
        assert!(sync.should_sync_undo());

        sync.arm_skip();
        sync.reset();
        assert_eq!(sync, UndoSyncState::Sync);
    }

    #[test]
    fn last_insert_buf_skip_trim_and_clear() {
        let mut buf = LastInsertBuf::new();
        assert!(buf.as_slice().is_none());
        assert!(buf.as_api_string().data.is_null());

        buf.set_bytes(b"1ihello\x1b", 2);
        assert_eq!(buf.as_slice(), Some(&b"hello\x1b"[..]));
        assert_eq!(
            LastInsertBuf::trim_trailing_esc(buf.as_slice().unwrap()),
            b"hello"
        );
        assert_eq!(LastInsertBuf::trim_trailing_esc(b"plain"), b"plain");

        // Skip clamped to content length.
        buf.set_bytes(b"ab", 99);
        assert_eq!(buf.as_slice(), Some(&b""[..]));

        buf.clear();
        assert!(buf.as_slice().is_none());
        assert!(buf.as_api_string().data.is_null());
    }

    #[test]
    fn revins_and_compl_busy_guard_unwind_safety() {
        let mut rev = RevinsState::new();
        rev.reset_for_insert(true);
        assert!(rev.on);
        assert_eq!(rev.scol, -1);
        rev.record_char();
        assert_eq!((rev.chars, rev.legal), (1, 1));
        rev.scol = 4;
        rev.check_legal();
        assert_eq!((rev.legal, rev.scol), (0, 4));
        rev.check_legal();
        assert_eq!(rev.scol, -1);

        let _ = std::panic::catch_unwind(|| {
            let _guard = ComplBusyGuard::enter();
            assert!(with_edit_state(|s| s.compl_busy));
            panic!("simulated completion panic");
        });
        assert!(!with_edit_state(|s| s.compl_busy));

        assert_eq!(
            PutCharState::SavedCell {
                row: 1,
                col: 2,
                schar: 65,
                attr: 7
            },
            PutCharState::SavedCell {
                row: 1,
                col: 2,
                schar: 65,
                attr: 7
            }
        );
    }

    #[test]
    fn replace_stack_push_offset_pop_join_and_cluster() {
        let mut stack = ReplaceStack::new();
        assert_eq!(stack.pop_if_nul(), -1);

        // Push with offset > len is a no-op.
        stack.push(b"x", 1);
        assert_eq!(stack.pop_if_nul(), -1);

        stack.push(b"a", 0);
        stack.push(&[0], 0);
        stack.push(b"b", 0);
        // Insert before trailing "b" using offset = 1.
        stack.push(b"Z", 1);
        assert_eq!(&stack.buf, b"a\0Zb");

        // pop_if_nul returns byte without popping when non-NUL.
        assert_eq!(stack.pop_if_nul(), i32::from(b'b'));
        assert_eq!(&stack.buf, b"a\0Zb");

        // join(0) removes the last NUL separator.
        stack.join(0);
        assert_eq!(&stack.buf, b"aZb");

        // pop_last_cluster splits off trailing UTF-8 cluster cleanly.
        stack.push("한".as_bytes(), 0);
        let popped = stack.pop_last_cluster(|buf| {
            let mut off = 0;
            let idx = buf.len() - 1;
            while idx > off && (buf[idx - off] & 0xc0) == 0x80 {
                off += 1;
            }
            off
        });
        assert_eq!(popped, "한".as_bytes());
        assert_eq!(&stack.buf, b"aZb");

        stack.push(&[0], 0);
        assert_eq!(stack.pop_if_nul(), 0);
        assert_eq!(&stack.buf, b"aZb");

        stack.clear();
        assert_eq!(stack.pop_if_nul(), -1);
    }

    #[test]
    fn literal_decoder_handles_decimal_hex_octal_unicode_and_clamp() {
        // Decimal: "065" -> 'A', stops at 3 digits.
        let mut dec = LiteralDecoder::new();
        assert_eq!(dec.step(i32::from(b'0')), LiteralStep::Continue);
        assert_eq!(dec.step(i32::from(b'6')), LiteralStep::Continue);
        assert_eq!(dec.step(i32::from(b'5')), LiteralStep::Done);
        assert_eq!(dec.value, 65);
        assert_eq!(dec.count, 3);

        // Decimal clamping: "999" -> 255.
        let mut clamp = LiteralDecoder::new();
        assert_eq!(clamp.step(i32::from(b'9')), LiteralStep::Continue);
        assert_eq!(clamp.step(i32::from(b'9')), LiteralStep::Continue);
        assert_eq!(clamp.step(i32::from(b'9')), LiteralStep::Done);
        assert_eq!(clamp.value, 255);

        // Hex: "x4a" -> 0x4a.
        let mut hex = LiteralDecoder::new();
        assert_eq!(hex.step(i32::from(b'x')), LiteralStep::Continue);
        assert_eq!(hex.step(i32::from(b'4')), LiteralStep::Continue);
        assert_eq!(hex.step(i32::from(b'a')), LiteralStep::Done);
        assert_eq!(hex.value, 0x4a);

        // Octal: "o77" followed by '8' -> ungets '8', value 0o77.
        let mut oct = LiteralDecoder::new();
        assert_eq!(oct.step(i32::from(b'o')), LiteralStep::Continue);
        assert_eq!(oct.step(i32::from(b'7')), LiteralStep::Continue);
        assert_eq!(oct.step(i32::from(b'7')), LiteralStep::Continue);
        assert_eq!(
            oct.step(i32::from(b'8')),
            LiteralStep::Unget(i32::from(b'8'))
        );
        assert_eq!(oct.value, 0o77);

        // Unicode 4-digit: "u03b1" -> U+03B1 (not clamped to 255).
        let mut uni = LiteralDecoder::new();
        assert_eq!(uni.step(i32::from(b'u')), LiteralStep::Continue);
        assert_eq!(uni.step(i32::from(b'0')), LiteralStep::Continue);
        assert_eq!(uni.step(i32::from(b'3')), LiteralStep::Continue);
        assert_eq!(uni.step(i32::from(b'b')), LiteralStep::Continue);
        assert_eq!(uni.step(i32::from(b'1')), LiteralStep::Done);
        assert_eq!(uni.value, 0x03b1);
    }

    #[test]
    fn literal_decoder_keeps_every_base_letter_in_effect() {
        let decode = |keys: &str| {
            let mut decoder = LiteralDecoder::new();
            let mut last = LiteralStep::Continue;
            for key in keys.bytes() {
                assert_eq!(last, LiteralStep::Continue, "{keys}");
                last = decoder.step(i32::from(key));
            }
            (last, decoder.value)
        };
        let unget = |key: u8| LiteralStep::Unget(i32::from(key));
        // A hexadecimal letter ends a code of two digits, without its limit of 255.
        assert_eq!(decode("U1F44Dx"), (LiteralStep::Done, 0x1f44d));
        assert_eq!(decode("u100X"), (LiteralStep::Done, 0x100));
        assert_eq!(decode("12x"), (LiteralStep::Done, 12));
        // An octal letter changes nothing in a Unicode code.
        assert_eq!(decode("u100o"), (LiteralStep::Continue, 0x100));
        assert_eq!(decode("u6o12f"), (LiteralStep::Done, 0x612f));
        assert_eq!(decode("ou1F44"), (LiteralStep::Done, 0x1f44));
        assert_eq!(decode("U1F44Dog"), (unget(b'g'), 0x1f44d));
        // The last Unicode letter gives the limit.
        assert_eq!(decode("U1F44Du"), (LiteralStep::Done, 0x1f44d));
        assert_eq!(decode("u123U45"), (LiteralStep::Continue, 0x12345));
        // Without one the value stays in a byte.
        assert_eq!(decode("o777"), (LiteralStep::Done, 255));
        assert_eq!(decode("xo8"), (LiteralStep::Continue, 8));
    }
}
