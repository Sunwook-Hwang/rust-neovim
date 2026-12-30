//! What a buffer counts about the text deleted in it, for the listeners of `nvim_buf_attach()`.

/// nvim counts the deleted bytes twice, and each count starts again at its own times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletedText {
    /// `deleted_bytes` of nvim, for `on_lines`, with the characters of the same text
    Lines,
    /// `deleted_bytes2` of nvim, for `on_bytes`
    Extmarks,
}

/// The bytes of deleted text since a count started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletedBytes {
    Settled(usize),
    /// Lines of a large file were replaced while nobody listened. nvim counts the old line once more
    /// if the new one does not fit in its place; these bytes are still missing here, and only the
    /// store of the file can tell them.
    Open(usize),
}

/// The counts of one buffer. They lie in the buffer from `update_need_codepoints` up to
/// `flush_count`, but only the methods here know how.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DeletedCounts {
    utf_sizes_wanted: bool,
    open: [bool; 2],
    bytes: [usize; 2],
    codepoints: usize,
    codeunits: usize,
}

const _: () = assert!(size_of::<DeletedCounts>() == 40);

impl DeletedCounts {
    pub(crate) const NONE: Self = Self {
        utf_sizes_wanted: false,
        open: [false; 2],
        bytes: [0; 2],
        codepoints: 0,
        codeunits: 0,
    };

    #[inline]
    pub fn bytes(&self, text: DeletedText) -> DeletedBytes {
        let bytes = self.bytes[text as usize];
        if self.open[text as usize] {
            DeletedBytes::Open(bytes)
        } else {
            DeletedBytes::Settled(bytes)
        }
    }

    /// The codepoints and UTF-16 units of [`DeletedText::Lines`].
    pub fn utf_sizes(&self) -> (usize, usize) {
        (self.codepoints, self.codeunits)
    }

    /// Whether a listener wants [`Self::utf_sizes`], so that [`Self::add`] needs them.
    #[inline]
    pub fn utf_sizes_wanted(&self) -> bool {
        self.utf_sizes_wanted
    }

    pub fn want_utf_sizes(&mut self) {
        self.utf_sizes_wanted = true;
    }

    /// Adds deleted text to both counts, with its (codepoints, UTF-16 units) if they are wanted.
    #[inline]
    pub fn add(&mut self, bytes: usize, utf_sizes: Option<(usize, usize)>) {
        for count in &mut self.bytes {
            *count = count.wrapping_add(bytes);
        }
        if let Some((codepoints, codeunits)) = utf_sizes {
            self.codepoints += codepoints;
            self.codeunits += codeunits;
        }
    }

    /// Leaves both counts open. True for each that was settled before.
    #[inline]
    pub fn leave_open(&mut self) -> [bool; 2] {
        std::mem::replace(&mut self.open, [true; 2]).map(|open| !open)
    }

    /// Starts the count again.
    #[inline]
    pub fn restart(&mut self, text: DeletedText) {
        self.bytes[text as usize] = 0;
        self.open[text as usize] = false;
        if text == DeletedText::Lines {
            (self.codepoints, self.codeunits) = (0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DeletedBytes::*, DeletedText::*, *};

    #[test]
    fn each_count_opens_and_restarts_alone() {
        let mut counts = DeletedCounts::default();
        counts.add(5, None);
        assert_eq!(
            (counts.bytes(Lines), counts.bytes(Extmarks)),
            (Settled(5), Settled(5))
        );
        assert_eq!(counts.leave_open(), [true, true]);
        counts.add(2, None);
        assert_eq!(
            (counts.bytes(Lines), counts.bytes(Extmarks)),
            (Open(7), Open(7))
        );
        counts.restart(Extmarks);
        assert_eq!(
            (counts.bytes(Lines), counts.bytes(Extmarks)),
            (Open(7), Settled(0))
        );
        assert_eq!(counts.leave_open(), [false, true]);
        assert_eq!(counts.bytes(Extmarks), Open(0));
    }

    #[test]
    fn characters_belong_to_the_deleted_lines() {
        let mut counts = DeletedCounts::default();
        assert!(!counts.utf_sizes_wanted());
        counts.want_utf_sizes();
        counts.add(4, Some((2, 3)));
        counts.restart(Extmarks);
        assert_eq!(counts.utf_sizes(), (2, 3));
        counts.restart(Lines);
        assert_eq!(counts.utf_sizes(), (0, 0));
        assert!(counts.utf_sizes_wanted());
    }
}
