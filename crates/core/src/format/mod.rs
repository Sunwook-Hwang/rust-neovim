//! C-style text formatting, and the format tables that live in `reovim-base`.
pub mod output;
pub mod printf;
pub use reovim_base::format::*;

/// The bytes of the first character of `text`, with the characters that combine with it, and the
/// screen cells they take. `text` is not empty.
fn first_cluster(text: &[u8]) -> (usize, usize) {
    if text[0] < 0x80 && text.get(1).is_none_or(|byte| *byte < 0x80) {
        return (1, 1);
    }
    let bytes = crate::grapheme::cluster_len_slice::<false>(
        text,
        reovim_base::live_state::arabic_shaping(),
        |a, b, state| crate::utf8proc::grapheme_break_stateful(a, b, Some(state)),
    );
    let cells = match crate::utf8::decode_bounded_slice(text) {
        _ if text[0] < 0x80 => 1,
        None | Some((1, _)) => 4,
        Some((length, character)) => crate::value::mbyte::with_width_table(|table| {
            crate::unicode::decoded_cells_with(
                character,
                table,
                crate::utf8proc::unicode_property_bits,
                || crate::utf8::decode_with_length_slice(&text[length..]).1 == 0xfe0f,
            )
        }),
    };
    (bytes, cells as usize)
}
