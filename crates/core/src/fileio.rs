//! Buffer file input, filesystem utilities and binary stream formats.
pub(crate) use reovim_storage::fileio_encoding;
mod encoding {
    use reovim_storage::fileio_encoding::canonical;

    fn build_enc_cmd(enc: &[u8]) -> Vec<u8> {
        let mut cmd = Vec::with_capacity(8 + enc.len());
        cmd.extend_from_slice(b"e ++enc=");
        cmd.extend_from_slice(enc);
        cmd
    }

    pub(super) fn prep_exarg(
        e: &mut crate::value::abi_types::Exarg,
        buf: reovim_base::typed_refs::LiveBuffer<'_>,
    ) {
        use reovim_base::typed_refs::buf as bf;
        let enc_bytes = buf.read_cstr_bytes(bf::FILEENCODING);
        let format = buf
            .read_cstr_bytes(bf::FORMAT)
            .first()
            .copied()
            .unwrap_or(0);
        let built = build_enc_cmd(&enc_bytes);
        e.set_line(built, 0, None);
        e.force_enc = 8;
        e.bad_char = buf.read(bf::BAD_CHAR);
        e.force_ff = i32::from(format);
        e.force_bin = if buf.read(bf::BINARY) != 0 { 1 } else { 2 };
        e.read_edit = 0;
        e.forceit = 0;
    }

    /// Converts an explicit `++ff=` character (`'u'`, `'m'`, `'d'`) to the fileformat index.
    #[inline]
    fn forced_fileformat_index(force_ff: i32) -> i32 {
        if force_ff == i32::from(b'u') {
            0
        } else if force_ff == i32::from(b'm') {
            2
        } else {
            1
        }
    }

    /// Sets 'fileformat' and 'binary' of the current buffer as `e` or the options want them.
    pub fn reovim_fileio_set_options(set: bool, e: Option<&crate::value::abi_types::Exarg>) {
        use crate::options::{
            reovim_default_fileformat, reovim_set_fileformat, reovim_set_options_bin,
        };
        if set {
            if let Some(e) = e.filter(|e| e.force_ff != 0) {
                reovim_set_fileformat(forced_fileformat_index(e.force_ff), 2);
            } else if reovim_base::option_values::FILEFORMATS.first_byte() != 0 {
                reovim_set_fileformat(reovim_default_fileformat(), 2);
            }
        }
        if let Some(e) = e
            && e.force_bin != 0
            && let Some(mut cur) = reovim_base::live_state::current_buffer_mut()
        {
            let old = cur.read(reovim_base::typed_refs::buf::BINARY);
            let new = i32::from(e.force_bin == 1);
            cur.write(reovim_base::typed_refs::buf::BINARY, new);
            reovim_set_options_bin(old, new, 2);
        }
    }

    /// Sets the option `id` to the encoding that `++enc` gave to `e`, if any.
    pub(super) fn reovim_fileio_set_encoding(e: &crate::value::abi_types::Exarg, id: i32) {
        use crate::options::{GivenValue, set_direct};
        let Some(name) = e.forced_encoding() else {
            return;
        };
        let name = canonical(name.to_bytes());
        set_direct(id, GivenValue::Text(&name), 2, 0);
    }

    #[cfg(test)]
    mod tests {
        use super::{build_enc_cmd, forced_fileformat_index};

        #[test]
        fn build_enc_cmd_prefixes_encoding() {
            assert_eq!(build_enc_cmd(b"utf-8"), b"e ++enc=utf-8");
            assert_eq!(build_enc_cmd(b""), b"e ++enc=");
        }

        #[test]
        fn forced_fileformat_index_maps_unix_mac_dos() {
            assert_eq!(forced_fileformat_index(i32::from(b'u')), 0);
            assert_eq!(forced_fileformat_index(i32::from(b'd')), 1);
            assert_eq!(forced_fileformat_index(i32::from(b'm')), 2);
        }
    }
}
pub(crate) mod messages;
pub(crate) mod names;
pub use names::modname_bytes;
#[cfg(windows)]
pub(crate) use names::reovim_fileio_forward_slash;
pub use reovim_storage::fileio_patterns as patterns;
pub mod read;
mod read_finish;
use reovim_storage::fileio_read_lines as read_lines;
mod read_report;
use reovim_storage::fileio_read_stream as read_stream;
pub(crate) mod read_support;
mod reload;
pub use reload::reload as reload_buffer;
pub mod retired;
pub use reovim_storage::fileio_stdio as stdio;
pub use retired::rename;
pub mod timestamps;
pub(crate) mod upcall_exports;

extern "C" fn reovim_fileio_time_differs(
    sec: i64,
    ns: i64,
    mtime: i64,
    mtime_ns: i64,
    slop: u64,
) -> bool {
    ns != mtime_ns || sec.abs_diff(mtime) > slop
}

/// Pure Safe Rust metadata writer storing file mtime, size, and mode onto a live buffer.
pub fn store_buffer_metadata(
    buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    time: i64,
    nsec: i64,
    length: u64,
    permissions: u64,
) {
    use reovim_base::typed_refs::buf as bf;
    buf.write(bf::MTIME, time);
    buf.write(bf::MTIME_NS, nsec);
    buf.write(bf::ORIG_SIZE, length);
    buf.write(bf::ORIG_MODE, permissions as i32);
}
