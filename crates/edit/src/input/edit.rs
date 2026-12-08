//! Replace-stack ownership, replay text and literal input use the Rust input kernels.
use crate::{decoration::ApiString, value::mbyte::Position};
use core::{cell::RefCell, ffi::c_void, ptr};
pub(crate) const PROMPT_TEXT_OFFSET: usize = 11176;
pub(crate) const PROMPT_START_OFFSET: usize = 11224;
pub(crate) const BYTE_LIMIT: usize = 21;
pub(crate) const ZERO_KEY: i32 = -22783;
pub(crate) mod edit_hf {
    use super::cursor;
    use crate::decoration::ApiString;
    #[inline(always)]
    pub(crate) fn last() -> *mut ApiString {
        super::retired::last_insert.get().cast()
    }
    #[inline(always)]
    pub(crate) fn skip() -> *mut i32 {
        super::retired::last_insert_skip.get().cast()
    }
    #[inline(always)]
    pub(crate) fn cindent() -> *mut bool {
        super::retired::can_cindent.get().cast()
    }
    #[inline(always)]
    pub(crate) fn need_undo() -> *const bool {
        super::retired::ins_need_undo.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn keycodes() -> [i32; 3] {
        [128, 254, 88]
    }
    pub(crate) use crate::storage::change::reovim_change_insert_bytes as insert_bytes;
    pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd as show_command;
    #[inline(always)]
    pub(crate) unsafe fn decrement() -> i32 {
        unsafe { crate::storage::memline::reovim_ml_decrement(cursor()) }
    }
}

macro_rules! export {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Input state, buffer offsets and ownership obey the Native insert-mode contract.
 pub unsafe fn $name($($arg:$typ),*)->$ret{unsafe{$body}}
 };
}
use crate::value::cindent::cursor;
// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
#[allow(unused_imports)]
pub(crate) use crate::value::mbyte::retired::pack_unicode_property;
pub use crate::value::mbyte::retired::reovim_input_unicode_property;

unsafe fn buffer() -> *mut u8 {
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
enum LiteralMode {
    Decimal,
    Hex,
    Octal,
    Unicode4,
    Unicode8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiteralStep {
    Continue,
    Done,
    Unget(i32),
}

struct LiteralDecoder {
    mode: LiteralMode,
    value: i32,
    count: usize,
}

impl LiteralDecoder {
    const fn new() -> Self {
        Self {
            mode: LiteralMode::Decimal,
            value: 0,
            count: 0,
        }
    }

    fn step(&mut self, nc: i32) -> LiteralStep {
        match nc {
            120 | 88 => self.mode = LiteralMode::Hex,
            111 | 79 => self.mode = LiteralMode::Octal,
            117 => self.mode = LiteralMode::Unicode4,
            85 => self.mode = LiteralMode::Unicode8,
            _ => {
                let digit = match self.mode {
                    LiteralMode::Hex | LiteralMode::Unicode4 | LiteralMode::Unicode8 => match nc {
                        48..=57 => nc - 48,
                        65..=70 => nc - 65 + 10,
                        97..=102 => nc - 97 + 10,
                        _ => return LiteralStep::Unget(nc),
                    },
                    LiteralMode::Octal => {
                        if !(48..=55).contains(&nc) {
                            return LiteralStep::Unget(nc);
                        }
                        nc - 48
                    }
                    LiteralMode::Decimal => {
                        if !(48..=57).contains(&nc) {
                            return LiteralStep::Unget(nc);
                        }
                        nc - 48
                    }
                };
                let radix = match self.mode {
                    LiteralMode::Hex | LiteralMode::Unicode4 | LiteralMode::Unicode8 => 16,
                    LiteralMode::Octal => 8,
                    LiteralMode::Decimal => 10,
                };
                self.value = self.value.wrapping_mul(radix).wrapping_add(digit);
                self.count += 1;
            }
        }
        let is_unicode = matches!(self.mode, LiteralMode::Unicode4 | LiteralMode::Unicode8);
        if self.value > 255 && !is_unicode {
            self.value = 255;
        }
        let limit = match self.mode {
            LiteralMode::Hex => 2,
            LiteralMode::Unicode4 => 4,
            LiteralMode::Unicode8 => 8,
            LiteralMode::Decimal | LiteralMode::Octal => 3,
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
export!(reovim_mb_replace_pop_ins,()->(),h,{
    let popped = REPLACE_STACK.with_borrow_mut(|stack| {
        stack.pop_last_cluster(|buf| {
            crate::value::mbyte::reovim_utf_head_off(buf.as_ptr(), buf.as_ptr().add(buf.len() - 1))
                as usize
        })
    });
    edit_hf::insert_bytes(popped.as_ptr().cast_mut(), popped.len());
});
export!(reovim_replace_pop_ins,()->(),h,{let mode=crate::input::state::state_hf::mode().cast_mut();let old=*mode;*mode=1;while reovim_replace_pop_if_nul()>0{reovim_mb_replace_pop_ins();edit_hf::decrement();}*mode=old;});
export!(reovim_free_last_insert,()->(),h,{crate::input::free((*edit_hf::last()).data.cast());*edit_hf::last()=ApiString{data:ptr::null_mut(),size:0};});
export!(reovim_get_last_insert,()->ApiString,h,{let last=*edit_hf::last();if last.data.is_null(){ApiString{data:ptr::null_mut(),size:0}}else{ApiString{data:last.data.add(*edit_hf::skip() as usize),size:last.size-*edit_hf::skip() as usize}}});
export!(reovim_get_last_insert_save,()->*mut u8,h,{let insert=reovim_get_last_insert();if insert.data.is_null(){return ptr::null_mut();}let copy=crate::allocation::reovim_xmemdupz(insert.data.cast(),insert.size).cast::<u8>();if insert.size>0&&*copy.add(insert.size-1)==27{*copy.add(insert.size-1)=0;}copy});
export!(reovim_set_last_insert,(character:i32)->(),h,{crate::allocation::reovim_xfree((*edit_hf::last()).data.cast());(*edit_hf::last()).data=crate::allocation::reovim_xmalloc(BYTE_LIMIT*3+5).cast();let mut p=(*edit_hf::last()).data;if character<32||character==127{*p=22;p=p.add(1);}
let keycodes=edit_hf::keycodes();if (0..128).contains(&character)&&character!=keycodes[0]{*p=character as u8;p=p.add(1);}else{p=crate::text_unicode::reovim_text_add_keychar(character,p,keycodes[0],keycodes[1],keycodes[2]);}*p=27;p=p.add(1);*p=0;(*edit_hf::last()).size=p.offset_from((*edit_hf::last()).data) as usize;*edit_hf::skip()=0;});
export!(reovim_get_can_cindent,()->bool,h,{*edit_hf::cindent()});
export!(reovim_set_can_cindent,(value:bool)->(),h,{*edit_hf::cindent()=value});
export!(reovim_ins_need_undo_get,()->bool,h,{*edit_hf::need_undo()});
export!(reovim_buf_prompt_text,(buf:*const c_void)->*mut u8,h,{let text=*buf.cast::<u8>().add(PROMPT_TEXT_OFFSET).cast::<*mut u8>();if text.is_null(){c"% ".as_ptr().cast_mut().cast()}else{text}});
export!(reovim_prompt_text,()->*mut u8,h,{reovim_buf_prompt_text(buffer().cast())});
export!(reovim_prompt_curpos_editable,()->bool,h,{let p=&*buffer().add(PROMPT_START_OFFSET).cast::<Position>();let c=&*cursor();c.line>p.line||(c.line==p.line&&c.col>=p.col)});
export!(reovim_truncate_spaces,(text:*mut u8,length:usize)->(),h,{let mut index=(length as i32).wrapping_sub(1);while index>=0&&matches!(*text.add(index as usize),b' '|b'\t'){if *crate::input::state::state_hf::mode()&0x100!=0{reovim_replace_join(0);}index-=1;}*text.add((index+1)as usize)=0;});
export!(reovim_redo_literal,(character:i32)->(),h,{if (48..=57).contains(&character){let text=[b'0',b'0'+(character/10) as u8,b'0'+(character%10) as u8,0];super::buffer::reovim_AppendToRedobuff(text.as_ptr());}else{super::buffer::reovim_AppendCharToRedobuff(character);}});
export!(reovim_get_literal,(no_simplify:bool)->i32,h,{
    let interrupted=crate::input::state::state_hf::interrupted().cast_mut();
    if *interrupted{return 3;}
    *crate::input::buffer::buffer_hf::no_mapping()+=1;
    let mut decoder = LiteralDecoder::new();
    let mut nc;
    loop {
        nc = super::buffer::reovim_plain_vgetc();
        if !no_simplify {
            let mut m = reovim_base::editor_globals::mod_mask();
            nc = super::buffer::reovim_merge_modifiers(nc, &raw mut m);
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
    *crate::input::buffer::buffer_hf::no_mapping() -= 1;
    if nc != 0 {
        super::buffer::reovim_vungetc(nc);
        reovim_base::editor_globals::set_mod_mask(0);
    }
    *interrupted = false;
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
    use super::{LiteralDecoder, LiteralStep, ReplaceStack};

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
}
