//! The bytes of the key a prompt waits for.

/// `K_IGNORE` = `TERMCAP2KEY(KS_EXTRA, KE_IGNORE)`.
const K_IGNORE: i32 = -13821;
/// `K_LEFTMOUSE` = `TERMCAP2KEY(KS_EXTRA, KE_LEFTMOUSE)`.
const K_LEFTMOUSE: i32 = -11517;
/// `K_ZERO` = `TERMCAP2KEY(KS_ZERO, KE_FILLER)`.
const K_ZERO: i32 = -22783;
/// Bytes of a special key: `K_SPECIAL` and two more.
const SPECIAL_KEY_BYTES: usize = 3;
/// More bytes than one read can give: owing more makes no difference.
const MAXIMUM_OWED: usize = 4 * crate::input::os::CAPACITY;
/// Bytes of the buffer that stay free for the code of one more key and a NUL.
const SPARE_BYTES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpecialKey {
    Modifier(i32),
    Skip,
    Key(i32),
}

/// Decodes a 3-byte K_SPECIAL sequence (`[128, second, third]`).
fn decode_special_key(second: u8, third: u8, is_mouse: impl Fn(i32) -> bool) -> SpecialKey {
    if second == 252 {
        return SpecialKey::Modifier(i32::from(third));
    }
    let key = match second {
        254 => 128,
        255 => K_ZERO,
        _ => -(i32::from(second) + (i32::from(third) << 8)),
    };
    if key == K_IGNORE || (is_mouse(key) && key != K_LEFTMOUSE) {
        SpecialKey::Skip
    } else {
        SpecialKey::Key(key)
    }
}

/// What the bytes read so far are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keystroke {
    /// No whole key yet: more bytes are needed.
    Incomplete,
    /// A modifier for the key that follows; it is removed.
    Modifier(i32),
    Key(i32),
}

/// The buffer of `get_keystroke()`.
///
/// nvim counts only the bytes of the latest read, not those that were left from an earlier one, but
/// looks at the start of the buffer, where the earlier ones are. So a skipped key can take more
/// bytes than count. nvim's length is negative then and the next bytes go before its buffer, where
/// nothing reads them; here they are `owed` and dropped from that read.
pub(super) struct KeystrokeBuffer {
    /// All of the buffer. The bytes after `length` were read before and may be looked at again.
    bytes: Vec<u8>,
    /// How many bytes count.
    length: usize,
    /// How many bytes of the next read are dropped; `length` is 0 unless this is 0.
    owed: usize,
}

impl KeystrokeBuffer {
    pub(super) fn new() -> Self {
        Self {
            bytes: vec![0; 150],
            length: 0,
            owed: 0,
        }
    }

    /// Nothing was typed yet: the next read waits for as long as it takes.
    pub(super) fn is_empty(&self) -> bool {
        self.length == 0 && self.owed == 0
    }

    /// How many bytes the next read may give: escaping makes up to three of each.
    pub(super) fn make_room(&mut self) -> usize {
        let room = |buffer: &Self| {
            (buffer.bytes.len() + buffer.owed).saturating_sub(SPARE_BYTES + buffer.length) / 3
        };
        if room(self) < 10 {
            self.bytes.resize(self.bytes.len() + 100, 0);
        }
        room(self)
    }

    /// Adds the bytes of one read.
    pub(super) fn append(&mut self, read: &[u8]) {
        // With the NUL that nvim writes after them.
        let kept = read.iter().copied().chain([0]).skip(self.owed);
        for (slot, byte) in self.bytes[self.length..].iter_mut().zip(kept) {
            *slot = byte;
        }
        self.length = read.len().min(self.bytes.len());
        self.owed = 0;
    }

    /// The key at the start of the buffer. A modifier and a key to skip are removed.
    pub(super) fn next(&mut self, is_mouse: impl Fn(i32) -> bool) -> Keystroke {
        if self.is_empty() {
            return Keystroke::Incomplete;
        }
        if self.bytes[0] == 128 {
            return match decode_special_key(self.bytes[1], self.bytes[2], is_mouse) {
                SpecialKey::Modifier(mask) => {
                    self.remove_special_key();
                    Keystroke::Modifier(mask)
                }
                SpecialKey::Skip => {
                    self.remove_special_key();
                    Keystroke::Incomplete
                }
                SpecialKey::Key(key) => Keystroke::Key(key),
            };
        }
        if crate::utf8::lead_length(self.bytes[0]) > self.length {
            return Keystroke::Incomplete;
        }
        Keystroke::Key(crate::utf8::decode_with_length_slice(&self.bytes[..self.length]).1)
    }

    fn remove_special_key(&mut self) {
        if let Some(rest) = self.length.checked_sub(SPECIAL_KEY_BYTES) {
            self.bytes
                .copy_within(SPECIAL_KEY_BYTES..SPECIAL_KEY_BYTES + rest, 0);
            self.length = rest;
        } else {
            // The skipped key stays at the start: it is skipped again after every read that gives
            // nothing.
            self.owed = (self.owed + SPECIAL_KEY_BYTES - self.length).min(MAXIMUM_OWED);
            self.length = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        K_IGNORE, K_LEFTMOUSE, K_ZERO, Keystroke, KeystrokeBuffer, SpecialKey, decode_special_key,
    };

    /// A mouse wheel key, which prompts skip.
    const WHEEL: [u8; 3] = [128, 253, 75];
    const WHEEL_KEY: i32 = -(253 + (75 << 8));

    fn next(buffer: &mut KeystrokeBuffer) -> Keystroke {
        buffer.next(|key| key == WHEEL_KEY || key == K_LEFTMOUSE)
    }

    fn after_two_wheels_then(read: &[u8]) -> KeystrokeBuffer {
        let mut buffer = KeystrokeBuffer::new();
        buffer.append(&[WHEEL, WHEEL].concat());
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        buffer.append(read);
        buffer
    }

    #[test]
    fn special_keys_are_modifiers_skipped_or_keys() {
        let key = |code: i32| [((-code) & 0xff) as u8, ((-code) >> 8) as u8];
        let decode =
            |[second, third]: [u8; 2], mouse: bool| decode_special_key(second, third, |_| mouse);
        assert_eq!(decode([252, 4], false), SpecialKey::Modifier(4));
        assert_eq!(decode([254, 88], false), SpecialKey::Key(128));
        assert_eq!(decode([255, 88], false), SpecialKey::Key(K_ZERO));
        assert_eq!(decode(key(K_IGNORE), false), SpecialKey::Skip);
        assert_eq!(decode(key(K_LEFTMOUSE), true), SpecialKey::Key(K_LEFTMOUSE));
        assert_eq!(decode(*b"ku", true), SpecialKey::Skip);
    }

    #[test]
    fn a_key_after_skipped_ones_is_found() {
        let mut buffer = KeystrokeBuffer::new();
        buffer.append(&[&WHEEL[..], b"j"].concat());
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        assert_eq!(next(&mut buffer), Keystroke::Key(i32::from(b'j')));
        // Also when nothing more comes after the first of two.
        let mut buffer = KeystrokeBuffer::new();
        buffer.append(&[WHEEL, WHEEL].concat());
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        assert!(!buffer.is_empty());
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        assert!(buffer.is_empty());
    }

    #[test]
    fn a_short_read_after_a_skipped_key_owes_bytes() {
        let mut buffer = after_two_wheels_then(b"j");
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        assert_eq!((buffer.length, buffer.owed), (0, 2));
        // The first bytes of the next read are dropped, but all of them count.
        buffer.append(&[128, b'k', b'd']);
        assert_eq!((buffer.length, buffer.owed), (3, 0));
        assert_eq!(next(&mut buffer), Keystroke::Key(i32::from(b'd')));
    }

    #[test]
    fn owed_bytes_grow_while_nothing_is_typed_and_a_whole_key_pays_them() {
        let mut buffer = after_two_wheels_then(b"j");
        for owed in [2, 5, 8] {
            assert_eq!(next(&mut buffer), Keystroke::Incomplete);
            assert_eq!((buffer.length, buffer.owed), (0, owed));
        }
        buffer.append(&[128, b'k', b'd']);
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        assert!(buffer.is_empty());
        buffer.append(b"j");
        assert_eq!(next(&mut buffer), Keystroke::Key(i32::from(b'j')));
        for _ in 0..40_000 {
            buffer.remove_special_key();
        }
        assert_eq!(buffer.owed, super::MAXIMUM_OWED);
        assert!(buffer.make_room() >= crate::input::os::CAPACITY);
    }

    #[test]
    fn a_character_waits_for_its_last_byte() {
        let mut buffer = KeystrokeBuffer::new();
        buffer.append("é".as_bytes().split_at(1).0);
        assert_eq!(next(&mut buffer), Keystroke::Incomplete);
        buffer = KeystrokeBuffer::new();
        buffer.append("é".as_bytes());
        assert_eq!(next(&mut buffer), Keystroke::Key(0xe9));
    }

    #[test]
    fn the_buffer_grows_when_little_room_is_left() {
        let mut buffer = KeystrokeBuffer::new();
        assert_eq!(buffer.make_room(), 48);
        buffer.append(&[b'x'; 144]);
        assert_eq!(buffer.make_room(), 33);
    }
}
