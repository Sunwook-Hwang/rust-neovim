//! How keys are written as bytes: the escapes of the stuff, redo and typeahead text, and what
//! redo, macro recording, 'showcmd' and paste read from them. Functions of the bytes alone.
use crate::unicode::char2bytes_slice;
use crate::utf8::{decode_with_length_slice, lead_length};

/// Gives `write` the bytes that stand for `character` in the stuff and redo text.
pub fn encoded_character(character: i32, mut write: impl FnMut(&[u8])) {
    if (1..128).contains(&character) {
        return write(&[character as u8]);
    }
    if character < 0 {
        return encoded_key(character, write);
    }
    let mut bytes = [0u8; 7];
    let length = char2bytes_slice(character, &mut bytes);
    for &byte in &bytes[..length] {
        encoded_key(i32::from(byte), &mut write);
    }
}

/// Gives `write` the bytes that stand for one byte or one negative key code.
pub fn encoded_key(key: i32, mut write: impl FnMut(&[u8])) {
    let (text, length) = encode_buffer_byte(key);
    write(&text[..length]);
}

/// Encode a negative Neovim special key code into its 3-byte `[K_SPECIAL, low, high]` form.
#[inline]
pub fn encode_special_key(key: i32) -> [u8; 3] {
    let neg = key.wrapping_neg() as u32;
    [128, neg as u8, (neg >> 8) as u8]
}

/// Encode one byte or negative special key code into the 1- or 3-byte stuff/redo representation.
fn encode_buffer_byte(character: i32) -> ([u8; 3], usize) {
    if character == 128 {
        ([128, 254, 88], 3)
    } else if character == 0 {
        ([128, 255, 88], 3)
    } else if character < 0 {
        (encode_special_key(character), 3)
    } else {
        ([character as u8, 0, 0], 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StuffChunk<'a> {
    Slice(&'a [u8]),
    Char(i32),
}

/// chunker for `AppendToRedobuffLit`: emits printable ASCII runs as slices and
/// escapes control bytes / trailing `0` or `^` at NUL boundary with Ctrl-V (`22`) / `"048"`.
pub fn emit_redo_lit_chunks(bytes: &[u8], ends_at_nul: bool, mut emit: impl FnMut(StuffChunk<'_>)) {
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && (32..127).contains(&bytes[i]) {
            i += 1;
        }
        if i == bytes.len() && ends_at_nul && i > start && matches!(bytes[i - 1], b'0' | b'^') {
            i -= 1;
        }
        if i > start {
            emit(StuffChunk::Slice(&bytes[start..i]));
        }
        if i >= bytes.len() {
            break;
        }
        let (step, character) = decode_with_length_slice(&bytes[i..]);
        i = (i + step.max(1)).min(bytes.len());
        let at_nul = i == bytes.len() && ends_at_nul;
        if character < 32 || character == 127 || (at_nul && matches!(character, 48 | 94)) {
            emit(StuffChunk::Char(22));
        }
        if at_nul && character == 48 {
            emit(StuffChunk::Slice(b"048"));
        } else {
            emit(StuffChunk::Char(character));
        }
    }
}

/// chunker for `stuff_special`: preserves 3-byte K_SPECIAL sequences and
/// replaces CR/LF/ESC with space when `redo` is false.
pub fn emit_stuff_special_chunks(bytes: &[u8], redo: bool, mut emit: impl FnMut(StuffChunk<'_>)) {
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 128 && i + 2 < bytes.len() {
            emit(StuffChunk::Slice(&bytes[i..i + 3]));
            i += 3;
        } else {
            let (step, mut character) = decode_with_length_slice(&bytes[i..]);
            i = (i + step.max(1)).min(bytes.len());
            if !redo && matches!(character, 13 | 10 | 27) {
                character = 32;
            }
            emit(StuffChunk::Char(character));
        }
    }
}

/// chunker for `stuffescaped`: emits printable ASCII runs (plus K_SPECIAL when
/// `!literal`) and escapes non-tab control characters / DEL with Ctrl-V (`22`) when `literal`.
pub fn emit_stuff_escaped_chunks(
    bytes: &[u8],
    literal: bool,
    mut emit: impl FnMut(StuffChunk<'_>),
) {
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && ((32..127).contains(&bytes[i]) || (bytes[i] == 128 && !literal)) {
            i += 1;
        }
        if i > start {
            emit(StuffChunk::Slice(&bytes[start..i]));
        }
        if i < bytes.len() {
            let (step, character) = decode_with_length_slice(&bytes[i..]);
            i = (i + step.max(1)).min(bytes.len());
            if literal && ((character < 32 && character != 9) || character == 127) {
                emit(StuffChunk::Char(22));
            }
            emit(StuffChunk::Char(character));
        }
    }
}

/// Decode one key/UTF-8 character from a redo byte slice, advancing `pos`.
pub fn read_redo_step(bytes: &[u8], pos: &mut usize) -> i32 {
    let mut character = i32::from(bytes.get(*pos).copied().unwrap_or(0));
    if character == 0 {
        return 0;
    }
    let length = if character != 128 || bytes.get(*pos + 1).copied() == Some(254) {
        lead_length(character as u8)
    } else {
        1
    };
    let mut decoded = [0u8; 7];
    for index in 0..length {
        if character == 128 {
            let second = i32::from(bytes.get(*pos + 1).copied().unwrap_or(0));
            let third = i32::from(bytes.get(*pos + 2).copied().unwrap_or(0));
            character = if second == 254 {
                128
            } else {
                -(second + (third << 8))
            };
            *pos += 2;
        }
        *pos += 1;
        decoded[index] = character as u8;
        if index == length - 1 {
            if length != 1 {
                character = decode_with_length_slice(&decoded[..length]).1;
            }
            break;
        }
        character = i32::from(bytes.get(*pos).copied().unwrap_or(0));
        if character == 0 {
            break;
        }
    }
    character
}

/// The bytes of a key that is not complete yet.
pub struct RecordingState {
    pub bytes: [u8; 22],
    pub previous: i32,
    pub length: usize,
    pub special: u32,
    pub multibyte: u32,
}
impl RecordingState {
    pub const EMPTY: Self = Self {
        bytes: [0; 22],
        previous: 0,
        length: 0,
        special: 0,
        multibyte: 0,
    };
}

/// Feed one input byte into `RecordingState`, returning `true` when a complete key/character
/// (including `K_SPECIAL` 3-byte sequences, `KS_MODIFIER` prefixes, and multibyte UTF-8) finishes.
pub fn recording_byte(state: &mut RecordingState, byte: u8) -> bool {
    let mut character = i32::from(byte);
    state.bytes[state.length] = byte;
    state.length += 1;
    let special = state.special > 0;
    let multibyte = state.multibyte > 0;
    if special {
        state.special -= 1;
    } else if character == 128 {
        state.special = 2;
    }
    if state.special > 0 {
        state.previous = character;
        return false;
    }
    if multibyte {
        state.multibyte -= 1;
    } else {
        if special {
            if state.previous == 252 {
                state.previous = character;
                return false;
            }
            character = if state.previous == 254 {
                128
            } else {
                -(state.previous + (character << 8))
            };
        }
        state.multibyte = if (0..=255).contains(&character) {
            lead_length(character as u8) as u32 - 1
        } else {
            0
        };
    }
    state.previous = character;
    state.multibyte == 0
}

/// Merge `MOD_MASK_CTRL` (bit `4`) into ASCII `character`, clearing the Ctrl bit when folded.
pub fn merge_ctrl_modifiers(character: i32, modifiers: &mut i32) -> i32 {
    let mut result = character;
    if *modifiers & 4 != 0 {
        if (64..=127).contains(&result) {
            result &= 31;
            if result == 0 {
                result = -(255 + (88 << 8));
            }
        } else if result == 54 {
            result = 30;
        }
        if result != character {
            *modifiers &= !4;
        }
    }
    result
}

/// Decode the 2nd and 3rd bytes following `K_SPECIAL` (`128`) into a Neovim key code.
pub fn decode_special_key_pair(second: i32, third: i32, zero_key: i32) -> i32 {
    match second {
        254 => 128,
        255 => zero_key,
        _ => -(second | (third << 8)),
    }
}

/// Trim trailing `last_recorded` bytes and an optional trailing `Ctrl-O` (when `restart_edit`)
/// from a recorded macro buffer, returning the new byte length.
pub fn trimmed_recorded_len(bytes: &[u8], last_recorded: usize, restart_edit: bool) -> usize {
    let mut len = bytes.len();
    if len >= last_recorded {
        len -= last_recorded;
    }
    if len > 0 && restart_edit && bytes[len - 1] == 15 {
        len -= 1;
    }
    len
}

/// Escape NUL (`0`) and unescaped `K_SPECIAL` (`128`, when not followed by `KS_EXTRA` `253`)
/// bytes in-place inside `buf`, which must have capacity at least `length * 3 + 1`.
pub fn fix_input_bytes(buf: &mut [u8], length: usize) -> usize {
    let mut pos = 0usize;
    let mut len = length;
    while pos < len {
        let remaining = len - pos - 1;
        let b = buf[pos];
        if b == 0 || (b == 128 && (remaining < 2 || buf[pos + 1] != 253)) {
            buf.copy_within(pos + 1..len, pos + 3);
            buf[pos] = 128;
            buf[pos + 1] = if b == 0 { 255 } else { 254 };
            buf[pos + 2] = 88;
            pos += 3;
            len += 2;
        } else {
            pos += 1;
        }
    }
    buf[len] = 0;
    len
}

/// Extract the leading key from typeahead bytes, folding a `K_SPECIAL + KS_MODIFIER + Ctrl`
/// prefix into its control-key byte when present.
pub fn typebuf_leading_key(bytes: &[u8]) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    let key = i32::from(bytes[0]);
    if bytes.len() > 3 && key == 128 && bytes[1] == 252 && bytes[2] & 4 != 0 {
        i32::from(bytes[3] & 0x1f)
    } else {
        key
    }
}

/// Validate `getchar()`/`getcharstr()` `"cursor"` option values (`"hide"`, `"keep"`, `"msg"`).
pub fn parse_getchar_cursor_option(text: &[u8]) -> Option<u8> {
    match text {
        b"hide" | b"keep" | b"msg" => Some(text[0]),
        _ => None,
    }
}

/// chunker for `reovim_paste_store`: yields contiguous literal byte runs and
/// individual special/newline bytes (folding CRLF into LF when `crlf` is set).
pub fn emit_paste_chunks(bytes: &[u8], crlf: bool, mut emit: impl FnMut(StuffChunk<'_>)) {
    let mut offset = 0usize;
    while offset < bytes.len() {
        let start = offset;
        while offset < bytes.len()
            && !matches!(bytes[offset], 128 | 0 | 10)
            && !(crlf && bytes[offset] == 13)
        {
            offset += 1;
        }
        if offset > start {
            emit(StuffChunk::Slice(&bytes[start..offset]));
        }
        if offset < bytes.len() {
            let mut character = i32::from(bytes[offset]);
            offset += 1;
            if crlf && character == 13 {
                if offset < bytes.len() && bytes[offset] == 10 {
                    offset += 1;
                }
                character = 10;
            }
            emit(StuffChunk::Char(character));
        }
    }
}

/// decoder for `reovim_add_byte_to_showcmd`: strips leading `KS_MODIFIER`
/// (`[128, 252, mods]`), unescapes multibyte UTF-8 if present, folds Ctrl into ASCII, and
/// emits the modifier/character/trailing bytes for `:set showcmd`.
pub fn decode_showcmd_sequence(bytes: &[u8], mut emit: impl FnMut(i32)) {
    let cstr_len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut rest = &bytes[..cstr_len];
    let mut modifiers = 0i32;
    if rest.len() >= 3 && rest[0] == 128 && rest[1] == 252 && rest[2] != 0 {
        modifiers = i32::from(rest[2]);
        rest = &rest[3..];
    }
    let mut character = 0i32;
    if !rest.is_empty() {
        if let Some((consumed, decoded, used)) =
            crate::text_unicode::mb_unescape_slice(rest, 128, 254, 88)
        {
            character = decode_with_length_slice(&decoded[..used]).1;
            rest = &rest[consumed..];
        } else {
            character = i32::from(rest[0]);
            rest = &rest[1..];
        }
        if character <= 127 {
            let mut remaining = modifiers;
            let merged = merge_ctrl_modifiers(character, &mut remaining);
            if remaining == 0 {
                modifiers = 0;
                character = merged;
            }
        }
    }
    if modifiers != 0 {
        emit(128);
        emit(252);
        emit(modifiers);
    }
    if character != 0 {
        emit(character);
    }
    for &b in rest {
        emit(i32::from(b));
    }
}

/// encoder for `:map <Cmd>...<CR>` key payloads (`reovim_getcmdkeycmd`).
pub fn push_cmdkey_bytes(out: &mut Vec<u8>, modifiers: i32, character: i32) {
    if modifiers != 0 {
        out.extend_from_slice(&[128, 252, modifiers as u8]);
    }
    if character < 0 {
        out.extend_from_slice(&encode_special_key(character));
    } else {
        out.push(character as u8);
    }
}

/// Encode a `getchar()`/`getcharstr()` key and optional modifier mask into a NUL-terminated byte array.
pub fn encode_getchar_result(number: i32, mod_mask: i32) -> ([u8; 10], usize) {
    let mut bytes = [0u8; 10];
    let mut length = 0usize;
    if mod_mask != 0 {
        bytes[..3].copy_from_slice(&[128, 252, mod_mask as u8]);
        length = 3;
    }
    if number < 0 {
        bytes[length..length + 3].copy_from_slice(&encode_special_key(number));
        length += 3;
    } else {
        length += char2bytes_slice(number, &mut bytes[length..]);
    }
    (bytes, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_byte_ascii_and_utf8_sequences() {
        let mut st = RecordingState::EMPTY;
        assert!(recording_byte(&mut st, b'a'));
        assert_eq!(&st.bytes[..st.length], b"a");

        st.length = 0;
        // 3-byte UTF-8 '한' = [0xED, 0x95, 0x9C]
        assert!(!recording_byte(&mut st, 0xED));
        assert!(!recording_byte(&mut st, 0x95));
        assert!(recording_byte(&mut st, 0x9C));
        assert_eq!(&st.bytes[..st.length], &[0xED, 0x95, 0x9C]);
    }

    #[test]
    fn recording_byte_special_and_modifier_sequences() {
        let mut st = RecordingState::EMPTY;
        // K_SPECIAL (128), KS_MODIFIER (252), modmask (4), then 'a'
        assert!(!recording_byte(&mut st, 128));
        assert!(!recording_byte(&mut st, 252));
        assert!(!recording_byte(&mut st, 4));
        assert!(recording_byte(&mut st, b'a'));
        assert_eq!(&st.bytes[..st.length], &[128, 252, 4, b'a']);

        // K_SPECIAL (128), KS_SPECIAL (254), KE_FILLER (88) -> literal 0x80 (1-byte lead)
        st.length = 0;
        assert!(!recording_byte(&mut st, 128));
        assert!(!recording_byte(&mut st, 254));
        assert!(recording_byte(&mut st, 88));
        assert_eq!(st.previous, 128);
    }

    #[test]
    fn merge_ctrl_modifiers_folds_and_clears_ctrl_bit() {
        let mut mods = 4;
        assert_eq!(merge_ctrl_modifiers(i32::from(b'a'), &mut mods), 1);
        assert_eq!(mods, 0);

        let mut mods = 4 | 8;
        assert_eq!(
            merge_ctrl_modifiers(i32::from(b'@'), &mut mods),
            -(255 + (88 << 8))
        );
        assert_eq!(mods, 8);

        let mut mods = 4;
        assert_eq!(merge_ctrl_modifiers(i32::from(b'6'), &mut mods), 30);
        assert_eq!(mods, 0);

        // Non-foldable character leaves Ctrl bit intact
        let mut mods = 4;
        assert_eq!(
            merge_ctrl_modifiers(i32::from(b'1'), &mut mods),
            i32::from(b'1')
        );
        assert_eq!(mods, 4);
    }

    #[test]
    fn decode_special_key_pair_cases() {
        assert_eq!(decode_special_key_pair(254, 88, -999), 128);
        assert_eq!(decode_special_key_pair(255, 88, -999), -999);
        assert_eq!(
            decode_special_key_pair(b'k' as i32, b'u' as i32, -999),
            -((b'k' as i32) | ((b'u' as i32) << 8))
        );
    }

    #[test]
    fn parse_getchar_cursor_option_cases() {
        assert_eq!(parse_getchar_cursor_option(b"hide"), Some(b'h'));
        assert_eq!(parse_getchar_cursor_option(b"keep"), Some(b'k'));
        assert_eq!(parse_getchar_cursor_option(b"msg"), Some(b'm'));
        assert_eq!(parse_getchar_cursor_option(b""), None);
        assert_eq!(parse_getchar_cursor_option(b"show"), None);
    }

    #[test]
    fn encode_buffer_byte_handles_ascii_nul_csi_and_specials() {
        assert_eq!(encode_buffer_byte(i32::from(b'x')), ([b'x', 0, 0], 1));
        assert_eq!(encode_buffer_byte(0), ([128, 255, 88], 3));
        assert_eq!(encode_buffer_byte(128), ([128, 254, 88], 3));
        let key = -((b'k' as i32) | ((b'u' as i32) << 8));
        assert_eq!(encode_buffer_byte(key), ([128, b'k', b'u'], 3));
    }

    #[test]
    fn fix_input_bytes_escapes_nul_and_non_extra_kspecial() {
        let mut buf = [0u8; 32];
        // Input: [b'a', 0, 128, 253, 9, 128, b'b']
        // - 0 -> [128, 255, 88]
        // - 128, 253, 9 -> preserved (KS_EXTRA)
        // - 128, b'b' -> [128, 254, 88, b'b']
        let src = [b'a', 0, 128, 253, 9, 128, b'b'];
        buf[..src.len()].copy_from_slice(&src);
        let new_len = fix_input_bytes(&mut buf, src.len());
        assert_eq!(
            &buf[..new_len],
            &[b'a', 128, 255, 88, 128, 253, 9, 128, 254, 88, b'b']
        );
        assert_eq!(buf[new_len], 0);
    }

    #[test]
    fn typebuf_leading_key_and_trimmed_recorded() {
        assert_eq!(typebuf_leading_key(b"x"), i32::from(b'x'));
        // K_SPECIAL + KS_MODIFIER + Ctrl(4) + 'n' -> Ctrl-N (14)
        assert_eq!(typebuf_leading_key(&[128, 252, 4, b'n']), 14);
        // Too short to fold
        assert_eq!(typebuf_leading_key(&[128, 252, 4]), 128);

        assert_eq!(trimmed_recorded_len(b"abc\x0fxy", 2, true), 3);
        assert_eq!(trimmed_recorded_len(b"abc\x0fxy", 2, false), 4);
    }

    #[test]
    fn redo_lit_stuff_special_and_stuff_escaped_chunkers() {
        let fmt_chunk = |chunk: StuffChunk<'_>| match chunk {
            StuffChunk::Slice(s) => format!("S:{}", String::from_utf8_lossy(s)),
            StuffChunk::Char(c) => format!("C:{c}"),
        };

        let mut redo_events: Vec<String> = Vec::new();
        emit_redo_lit_chunks(b"ab\x01c0", true, |ch| {
            redo_events.push(fmt_chunk(ch));
        });
        assert_eq!(
            redo_events,
            vec!["S:ab", "C:22", "C:1", "S:c", "C:22", "S:048"]
        );

        let mut redo_not_nul: Vec<String> = Vec::new();
        emit_redo_lit_chunks(b"abc0", false, |ch| {
            redo_not_nul.push(fmt_chunk(ch));
        });
        assert_eq!(redo_not_nul, vec!["S:abc0"]);

        let mut special_events: Vec<String> = Vec::new();
        emit_stuff_special_chunks(
            &[128, 253, 9, b'\r', b'\n', 27, b'x'],
            false,
            |ch| match ch {
                StuffChunk::Slice(s) => special_events.push(format!("S:{s:?}")),
                StuffChunk::Char(c) => special_events.push(format!("C:{c}")),
            },
        );
        assert_eq!(
            special_events,
            vec!["S:[128, 253, 9]", "C:32", "C:32", "C:32", "C:120"]
        );

        let mut esc_events: Vec<String> = Vec::new();
        emit_stuff_escaped_chunks(b"hi\t\x01\x7f", true, |ch| {
            esc_events.push(fmt_chunk(ch));
        });
        assert_eq!(
            esc_events,
            vec!["S:hi", "C:9", "C:22", "C:1", "C:22", "C:127"]
        );
    }

    #[test]
    fn push_cmdkey_bytes_encodes_plain_modified_and_special_keys() {
        let mut out = Vec::new();
        push_cmdkey_bytes(&mut out, 0, b'a' as i32);
        push_cmdkey_bytes(&mut out, 4, b'x' as i32);
        push_cmdkey_bytes(&mut out, 0, -((0x01 << 8) | 0x23));
        push_cmdkey_bytes(&mut out, 0, 0);
        assert_eq!(out, vec![b'a', 128, 252, 4, b'x', 128, 0x23, 0x01, 0]);
    }

    #[test]
    fn emit_paste_chunks_splits_specials_and_folds_crlf() {
        let mut events: Vec<String> = Vec::new();
        emit_paste_chunks(b"hi\r\nthere\x00\x80!", true, |chunk| match chunk {
            StuffChunk::Slice(s) => events.push(format!("S:{}", String::from_utf8_lossy(s))),
            StuffChunk::Char(c) => events.push(format!("C:{c}")),
        });
        assert_eq!(
            events,
            vec!["S:hi", "C:10", "S:there", "C:0", "C:128", "S:!"]
        );

        let mut raw_cr: Vec<String> = Vec::new();
        emit_paste_chunks(b"a\r\nb", false, |chunk| match chunk {
            StuffChunk::Slice(s) => raw_cr.push(format!("S:{}", String::from_utf8_lossy(s))),
            StuffChunk::Char(c) => raw_cr.push(format!("C:{c}")),
        });
        assert_eq!(raw_cr, vec!["S:a\r", "C:10", "S:b"]);
    }

    #[test]
    fn decode_showcmd_sequence_handles_modifiers_utf8_and_ctrl_fold() {
        let mut out = Vec::new();
        // K_SPECIAL + KS_MODIFIER + Ctrl(4) + 'a' -> folded Ctrl-A (1) with no modifier prefix
        decode_showcmd_sequence(&[128, 252, 4, b'a'], |ch| out.push(ch));
        assert_eq!(out, vec![1]);

        // K_SPECIAL + KS_MODIFIER + Alt(8) + 'x' -> modifier prefix preserved
        out.clear();
        decode_showcmd_sequence(&[128, 252, 8, b'x'], |ch| out.push(ch));
        assert_eq!(out, vec![128, 252, 8, b'x' as i32]);

        // 3-byte UTF-8 '한' = [0xED, 0x95, 0x9C]
        out.clear();
        decode_showcmd_sequence(&[0xED, 0x95, 0x9C], |ch| out.push(ch));
        assert_eq!(out, vec!['한' as i32]);
    }

    #[test]
    fn encode_special_key_and_getchar_result_cases() {
        let key = -((0x12 << 8) | 0x34);
        assert_eq!(encode_special_key(key), [128, 0x34, 0x12]);

        let (buf, len) = encode_getchar_result(b'a' as i32, 4);
        assert_eq!(len, 4);
        assert_eq!(&buf[..=len], &[128, 252, 4, b'a', 0]);

        let (buf, len) = encode_getchar_result(key, 0);
        assert_eq!(len, 3);
        assert_eq!(&buf[..=len], &[128, 0x34, 0x12, 0]);
    }

    #[test]
    fn read_redo_step_decodes_ascii_special_and_utf8() {
        // 'a', literal 0x80 ([128, 254, 88]), special key, and 3-byte UTF-8 '한'
        let key = -((b'k' as i32) | ((b'u' as i32) << 8));
        let mut bytes = Vec::from(&b"a"[..]);
        bytes.extend_from_slice(&[128, 254, 88]);
        bytes.extend_from_slice(&encode_special_key(key));
        bytes.extend_from_slice("한".as_bytes());

        let mut pos = 0;
        assert_eq!(read_redo_step(&bytes, &mut pos), i32::from(b'a'));
        assert_eq!(read_redo_step(&bytes, &mut pos), 128);
        assert_eq!(read_redo_step(&bytes, &mut pos), key);
        assert_eq!(read_redo_step(&bytes, &mut pos), '한' as i32);
        assert_eq!(read_redo_step(&bytes, &mut pos), 0);
    }
}
