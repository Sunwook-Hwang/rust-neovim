//! Steel runtime images appended to this binary by `scripts/embed_steel_runtime_images.py`.
//!
//! Layout after the executable's own bytes: each image starts on a 16 KiB boundary, then an
//! index of `ENTRY_LEN` entries (name, NUL-padded to 16 bytes; offset; length), then the
//! footer (`FOOTER_MAGIC`, index offset, entry count, length of the binary without them).
//! Offsets count from the file start.
//! The data lies outside every segment, so the loader never maps it; startup reads it through
//! its own descriptor and maps only the windows it decodes.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::OnceLock;

const FOOTER_MAGIC: &[u8; 8] = b"RVIMEMB1";
const FOOTER_LEN: u64 = 32;
const ENTRY_LEN: u64 = 32;
const NAME_LEN: usize = 16;
const MAX_ENTRIES: u64 = 16;
/// Images start on this boundary so a window maps at its own offset (arm64 macOS pages).
const ALIGN: u64 = 16 * 1024;

struct Embedded {
    exe: File,
    entries: Vec<([u8; NAME_LEN], u64, u64)>,
}

fn index() -> Option<&'static Embedded> {
    static INDEX: OnceLock<Option<Embedded>> = OnceLock::new();
    INDEX.get_or_init(read_index).as_ref()
}

fn read_index() -> Option<Embedded> {
    let exe = File::open(std::env::current_exe().ok()?).ok()?;
    let file_len = exe.metadata().ok()?.len();
    let mut footer = [0u8; FOOTER_LEN as usize];
    exe.read_exact_at(&mut footer, file_len.checked_sub(FOOTER_LEN)?)
        .ok()?;
    if &footer[..8] != FOOTER_MAGIC {
        return None;
    }
    let index_off = u64::from_le_bytes(footer[8..16].try_into().ok()?);
    let count = u64::from_le_bytes(footer[16..24].try_into().ok()?);
    if count > MAX_ENTRIES || index_off.checked_add(count * ENTRY_LEN + FOOTER_LEN)? != file_len {
        return None;
    }
    let mut raw = vec![0u8; (count * ENTRY_LEN) as usize];
    exe.read_exact_at(&mut raw, index_off).ok()?;
    let entries = raw
        .as_chunks::<{ ENTRY_LEN as usize }>()
        .0
        .iter()
        .map(|e| {
            let name: [u8; NAME_LEN] = e[..NAME_LEN].try_into().ok()?;
            let off = u64::from_le_bytes(e[16..24].try_into().ok()?);
            let len = u64::from_le_bytes(e[24..32].try_into().ok()?);
            (off % ALIGN == 0 && off.checked_add(len)? <= index_off).then_some((name, off, len))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Embedded { exe, entries })
}

/// The binary's own descriptor, offset and length of the image `name` (`"prelude.image"`).
pub(super) fn image(name: &str) -> Option<(File, u64, u64)> {
    let embedded = index()?;
    let (_, off, len) = embedded.entries.iter().find(|(n, ..)| {
        let end = n.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        &n[..end] == name.as_bytes()
    })?;
    Some((embedded.exe.try_clone().ok()?, *off, *len))
}
