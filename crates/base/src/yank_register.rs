//! A register owns its text. The layout is that of `yankreg_T` and `String` of Neovim 0.12.6,
//! because the exported functions of `register.c` hand out pointers to them.
//!
//! Costs: replacing all lines, reading a line, and dropping the last one do not depend on the lines
//! that stay. `append_lines` moves the array at most once (16 bytes a line, never the text), and
//! `RegisterLine::push` copies the pushed text and at most once the line. Nothing inserts or
//! deletes in the middle of a register.
use crate::allocation::{xfree, xrealloc};
use crate::change_list::ExtraFields;
use crate::heap_text::{HeapText, SizedText};
use core::{ffi::CStr, mem::ManuallyDrop, ptr, slice};

/// An `xmalloc` allocation that nothing else frees, or none.
#[repr(transparent)]
struct Allocation<T>(*mut T);

impl<T> Allocation<T> {
    const NONE: Self = Self(ptr::null_mut());
}

impl<T> Drop for Allocation<T> {
    fn drop(&mut self) {
        // SAFETY: the allocation is owned; what lies in it was dropped or needs no drop.
        unsafe { xfree(self.0.cast()) };
    }
}

/// One line of a register: `size` bytes and a NUL, allocated with `xmalloc`; or no text at all.
#[repr(C)]
pub struct RegisterLine {
    data: Allocation<u8>,
    size: usize,
}

impl RegisterLine {
    pub const EMPTY: Self = Self {
        data: Allocation::NONE,
        size: 0,
    };

    pub fn new(text: &[u8]) -> Self {
        let mut line = Self::EMPTY;
        line.push(text);
        line
    }

    /// Takes over a text that the editor allocated.
    ///
    /// # Safety
    /// `data` is null and `size` 0, or `data` is an `xmalloc` allocation that nothing else frees,
    /// with `size` bytes and a NUL.
    pub unsafe fn from_raw(data: *mut u8, size: usize) -> Self {
        Self {
            data: Allocation(data),
            size,
        }
    }

    /// The text and its NUL; nothing at all when there is no text.
    fn with_nul(&self) -> &[u8] {
        if self.data.0.is_null() {
            return &[];
        }
        // SAFETY: a line with text owns `size` bytes and the NUL after them.
        unsafe { slice::from_raw_parts(self.data.0, self.size + 1) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.with_nul()[..self.size]
    }

    /// The text up to its first NUL.
    pub fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_until_nul(self.with_nul()).unwrap_or(c"")
    }

    /// Gives the allocation to C code, which frees it with `xfree`.
    pub fn into_raw(self) -> *mut u8 {
        ManuallyDrop::new(self).data.0
    }

    /// Adds `text` at the end. The line grows in place when the allocator can do that.
    pub fn push(&mut self, text: &[u8]) {
        self.push_parts(&[text]);
    }

    /// Adds the `parts` at the end; the line grows once.
    pub fn push_parts(&mut self, parts: &[&[u8]]) {
        let size = self.size + parts.iter().map(|part| part.len()).sum::<usize>();
        // SAFETY: the allocation is owned and gets room for the old text, the parts and a NUL; no
        // part can lie in it, because `self` is borrowed exclusively.
        unsafe {
            self.data.0 = xrealloc(self.data.0.cast(), size + 1).cast();
            let mut end = self.data.0.add(self.size);
            for part in parts {
                ptr::copy_nonoverlapping(part.as_ptr(), end, part.len());
                end = end.add(part.len());
            }
            *end = 0;
        }
        self.size = size;
    }
}

impl Clone for RegisterLine {
    fn clone(&self) -> Self {
        if self.data.0.is_null() {
            Self::EMPTY
        } else {
            Self::new(self.as_bytes())
        }
    }
}

impl From<HeapText> for RegisterLine {
    fn from(text: HeapText) -> Self {
        let size = text.count_bytes();
        Self {
            data: Allocation(text.into_raw()),
            size,
        }
    }
}

impl From<Option<HeapText>> for RegisterLine {
    fn from(text: Option<HeapText>) -> Self {
        text.map_or(Self::EMPTY, Self::from)
    }
}

impl From<SizedText> for RegisterLine {
    fn from(text: SizedText) -> Self {
        let (text, size) = text.into_parts();
        Self {
            data: Allocation(text.into_raw()),
            size,
        }
    }
}

/// A register. One that was never written, or was cleared, has no lines (`y_array == NULL`); that
/// is not the same as a register with zero lines, which still has a type.
#[repr(C)]
pub struct YankRegister {
    lines: Allocation<RegisterLine>,
    count: usize,
    /// 0 characters, 1 lines, 2 a block, -1 not known yet.
    pub motion: i32,
    /// The width of a block minus one.
    pub width: i32,
    pub timestamp: u64,
    /// What a ShaDa file held for this register that this version does not know.
    extra: Option<ExtraFields>,
}

impl YankRegister {
    pub const EMPTY: Self = Self {
        lines: Allocation::NONE,
        count: 0,
        motion: 0,
        width: 0,
        timestamp: 0,
        extra: None,
    };

    pub fn new(
        motion: i32,
        width: i32,
        timestamp: u64,
        lines: impl IntoIterator<Item = RegisterLine, IntoIter: ExactSizeIterator>,
    ) -> Self {
        let mut register = Self {
            lines: Allocation::NONE,
            count: 0,
            motion,
            width,
            timestamp,
            extra: None,
        };
        register.append_lines(lines);
        register
    }

    /// Whether something was written to it, be it no line at all.
    pub fn is_set(&self) -> bool {
        !self.lines.0.is_null()
    }

    /// Whether it holds no text (`reg_empty`).
    pub fn is_empty(&self) -> bool {
        match self.lines() {
            [] => true,
            [line] => self.motion == 0 && line.size == 0,
            _ => false,
        }
    }

    pub fn lines(&self) -> &[RegisterLine] {
        if self.lines.0.is_null() {
            return &[];
        }
        // SAFETY: a register that is set owns `count` initialized lines.
        unsafe { slice::from_raw_parts(self.lines.0, self.count) }
    }

    pub fn lines_mut(&mut self) -> &mut [RegisterLine] {
        if self.lines.0.is_null() {
            return &mut [];
        }
        // SAFETY: as in `lines`; `self` is borrowed exclusively.
        unsafe { slice::from_raw_parts_mut(self.lines.0, self.count) }
    }

    /// Adds `lines` at the end; the register is set afterwards.
    pub fn append_lines(
        &mut self,
        lines: impl IntoIterator<Item = RegisterLine, IntoIter: ExactSizeIterator>,
    ) {
        let lines = lines.into_iter();
        let added = lines.len();
        // SAFETY: the array is owned and gets room for the lines that are there and `added` more;
        // `take` keeps an iterator that gives too many out of what lies behind it. `count` only
        // grows after a line was written.
        unsafe {
            let size = (self.count + added) * core::mem::size_of::<RegisterLine>();
            self.lines.0 = xrealloc(self.lines.0.cast(), size).cast();
            for line in lines.take(added) {
                self.lines.0.add(self.count).write(line);
                self.count += 1;
            }
        }
    }

    /// Replaces the text; the type and the time stay.
    pub fn set_lines(
        &mut self,
        lines: impl IntoIterator<Item = RegisterLine, IntoIter: ExactSizeIterator>,
    ) {
        self.clear();
        self.append_lines(lines);
    }

    /// Takes the lines out; the register is not set afterwards.
    pub fn take_lines(&mut self) -> Vec<RegisterLine> {
        let lines = self
            .lines_mut()
            .iter_mut()
            .map(|line| core::mem::replace(line, RegisterLine::EMPTY))
            .collect();
        self.clear();
        lines
    }

    /// Drops the last line. A register whose only line goes is still set.
    pub fn pop_line(&mut self) {
        if let Some(last) = self.lines_mut().last_mut() {
            *last = RegisterLine::EMPTY;
            self.count -= 1;
        }
    }

    /// Frees the text and the ShaDa data (`free_register`).
    pub fn clear(&mut self) {
        self.extra = None;
        self.free_lines();
    }

    fn free_lines(&mut self) {
        for line in self.lines_mut() {
            *line = RegisterLine::EMPTY;
        }
        self.lines = Allocation::NONE;
        self.count = 0;
    }

    pub fn extra(&self) -> Option<&ExtraFields> {
        self.extra.as_ref()
    }

    pub fn set_extra(&mut self, extra: Option<ExtraFields>) {
        self.extra = extra;
    }
}

/// A copy has its own text and no ShaDa data: that stays with the register it was read for.
impl Clone for YankRegister {
    fn clone(&self) -> Self {
        let mut copy = Self {
            lines: Allocation::NONE,
            count: 0,
            extra: None,
            motion: self.motion,
            width: self.width,
            timestamp: self.timestamp,
        };
        if !self.lines().is_empty() {
            copy.append_lines(self.lines().iter().cloned());
        }
        copy
    }
}

impl Drop for YankRegister {
    fn drop(&mut self) {
        self.free_lines();
    }
}

#[cfg(test)]
mod tests {
    use super::{RegisterLine, YankRegister};

    fn texts(register: &YankRegister) -> Vec<&[u8]> {
        register
            .lines()
            .iter()
            .map(RegisterLine::as_bytes)
            .collect()
    }

    #[test]
    fn layout_is_that_of_yankreg_t() {
        assert_eq!(core::mem::size_of::<RegisterLine>(), 16);
        assert_eq!(core::mem::size_of::<YankRegister>(), 40);
    }

    #[test]
    fn a_line_grows_and_keeps_its_nuls() {
        let mut line = RegisterLine::new(b"one");
        line.push(b" t\0wo");
        assert_eq!(line.as_bytes(), b"one t\0wo");
        assert_eq!(line.as_c_str(), c"one t");
        assert_eq!(RegisterLine::EMPTY.as_bytes(), b"");
        assert_eq!(RegisterLine::EMPTY.as_c_str(), c"");
        assert_eq!(RegisterLine::new(b"").as_c_str(), c"");
    }

    #[test]
    fn lines_are_appended_replaced_and_dropped() {
        let mut register = YankRegister::EMPTY;
        assert!(!register.is_set() && register.is_empty());
        register.append_lines(vec![RegisterLine::new(b"a"), RegisterLine::new(b"b")]);
        register.append_lines(vec![RegisterLine::new(b"c")]);
        assert_eq!(texts(&register), [b"a", b"b", b"c"]);
        register.pop_line();
        register.lines_mut()[1].push(b"!");
        assert_eq!(texts(&register), [&b"a"[..], b"b!"]);
        register.set_lines(vec![RegisterLine::new(b"")]);
        assert!(register.is_set() && register.is_empty());
        register.motion = 1;
        assert!(!register.is_empty());
        register.pop_line();
        register.pop_line();
        assert!(register.is_set() && register.is_empty());
        register.clear();
        assert!(!register.is_set());
    }

    #[test]
    fn a_copy_has_its_own_text() {
        let mut register = YankRegister::EMPTY;
        register.motion = 2;
        register.width = 3;
        register.set_lines(vec![RegisterLine::new(b"text")]);
        let copy = register.clone();
        register.lines_mut()[0].push(b"!");
        assert_eq!(texts(&copy), [b"text"]);
        assert_eq!((copy.motion, copy.width), (2, 3));
        assert!(!YankRegister::EMPTY.clone().is_set());
    }

    #[test]
    fn takes_owned_heap_and_sized_text() {
        use crate::heap_text::{HeapText, SizedText};

        let line = RegisterLine::from(HeapText::copy_of(b"hello"));
        assert_eq!(line.as_bytes(), b"hello");
        assert_eq!(line.as_c_str(), c"hello");

        let none = RegisterLine::from(None::<HeapText>);
        assert_eq!(none.as_bytes(), b"");
        let some_empty = RegisterLine::from(Some(HeapText::copy_of(b"")));
        assert_eq!(some_empty.as_bytes(), b"");
        assert_eq!(some_empty.as_c_str(), c"");

        let sized = RegisterLine::from(SizedText::copy_of(b"a\0b"));
        assert_eq!(sized.as_bytes(), b"a\0b");
        assert_eq!(sized.as_c_str(), c"a");
    }
}
