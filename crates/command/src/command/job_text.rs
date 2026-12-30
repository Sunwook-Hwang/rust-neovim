//! Text of the `jobstart()` call that `:terminal` makes.

/// `text` for the inside of a double-quoted Vim string.
pub fn escape(text: &[u8]) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(text.len());
    for &byte in text {
        if matches!(byte, b'"' | b'\\') {
            escaped.push(b'\\');
        }
        escaped.push(byte);
    }
    escaped
}

/// `words` as the items of a Vim list, cut like Nvim cuts them: a word and the whole list each
/// have a buffer of 512 bytes.
pub fn quote_words(words: &[Vec<u8>]) -> Vec<u8> {
    const LIMIT: usize = 511;
    let mut list = Vec::new();
    for word in words {
        let mut item = [b",\"".as_slice(), &escape(word), b"\""].concat();
        item.truncate(LIMIT);
        list.extend_from_slice(&item);
        list.truncate(LIMIT);
    }
    list.split_off(list.len().min(1))
}
