//! Writer of the compiled spell (.spl) file: sections, then the three word trees.
use crate::spell_characters::spelltab;
use crate::spell_models::SpellInfo;
use crate::spell_sugtable as sugtable;
use crate::spell_wordtree::{self as wordtree, NodeId, WordTreeArena};
use crate::upcalls::reovim_upcall_l3_os_fopen as os_fopen;
use core::ffi::CStr;
use reovim_base::libc_ext::{fclose, fwrite};
use reovim_base::upcalls::emsg_cstr as emsg;
use std::time::{SystemTime, UNIX_EPOCH};

const OK: i32 = 1;
const FAIL: i32 = 0;
const EOF: i32 = -1;
const VIMSPELLMAGIC: &[u8; 8] = b"VIMspell";
const VIMSPELLVERSION: u8 = 50;
const SN_REGION: u8 = 0;
const SN_CHARFLAGS: u8 = 1;
const SN_MIDWORD: u8 = 2;
const SN_PREFCOND: u8 = 3;
const SN_REP: u8 = 4;
const SN_SAL: u8 = 5;
const SN_SOFO: u8 = 6;
const SN_MAP: u8 = 7;
const SN_COMPOUND: u8 = 8;
const SN_SYLLABLE: u8 = 9;
const SN_NOBREAK: u8 = 10;
const SN_SUGFILE: u8 = 11;
const SN_REPSAL: u8 = 12;
const SN_WORDS: u8 = 13;
const SN_NOSPLITSUGS: u8 = 14;
const SN_INFO: u8 = 15;
const SN_NOCOMPOUNDSUGS: u8 = 16;
const SN_END: u8 = 255;
const SNF_REQUIRED: u8 = 1;
const CF_WORD: u8 = 0x01;
const CF_UPPER: u8 = 0x02;
const SAL_F0LLOWUP: u8 = 1;
const SAL_COLLAPSE: u8 = 2;
const SAL_REM_ACCENTS: u8 = 4;
const BY_NOFLAGS: u8 = 0;
const BY_INDEX: u8 = 1;
const BY_FLAGS: u8 = 2;
const BY_FLAGS2: u8 = 3;
const WF_REGION: i32 = 0x01;
const WF_AFX: i32 = 0x20;
const PFX_FLAGS: u16 = 0xff00;

/// Error returned when writing a compiled `.spl` or `.sug` file to disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpellFileWriteError {
    OpenFailed,
    WriteFailed,
}

/// Pure Safe Rust binary encoder for `.spl` and `.sug` files.
#[derive(Default)]
pub(crate) struct SpellEncoder {
    buf: Vec<u8>,
}

impl SpellEncoder {
    pub(crate) fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub(crate) fn put_u8(&mut self, byte: u8) {
        self.buf.push(byte);
    }

    /// Append the low `len` bytes of `nr`, most significant byte first.
    pub(crate) fn put_be(&mut self, nr: u64, len: usize) {
        for i in (0..len).rev() {
            self.buf.push((nr >> (i * 8)) as u8);
        }
    }

    pub(crate) fn put_slice(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Append a section header (`id`, `flags`, 4-byte BE length) followed by `payload`.
    pub(crate) fn put_section(&mut self, id: u8, flags: u8, payload: &[u8]) {
        self.put_u8(id);
        self.put_u8(flags);
        self.put_be(payload.len() as u64, 4);
        self.put_slice(payload);
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Write `data` to `fname` via `os_fopen(..., "w")`, `fwrite`, and `fclose` (single FFI boundary).
pub(crate) fn write_bytes_to_cfile(fname: &CStr, data: &[u8]) -> Result<(), SpellFileWriteError> {
    // SAFETY: `fname` and the mode literal are valid NUL-terminated C strings; `data` is readable.
    unsafe {
        let fd = os_fopen(fname.as_ptr().cast(), c"w".as_ptr().cast());
        if fd.is_null() {
            return Err(SpellFileWriteError::OpenFailed);
        }
        let wrote_ok = if data.is_empty() {
            true
        } else {
            fwrite(data.as_ptr().cast(), data.len(), 1, fd) == 1
        };
        let closed_ok = fclose(fd) != EOF;
        if wrote_ok && closed_ok {
            Ok(())
        } else {
            Err(SpellFileWriteError::WriteFailed)
        }
    }
}

/// Pure Safe Rust encoder for the `SN_PREFCOND` section payload.
pub(crate) fn encode_prefcond_payload(conds: &[Option<Vec<u8>>]) -> Vec<u8> {
    let mut enc = SpellEncoder::new();
    enc.put_be(conds.len() as u64, 2);
    for cond in conds {
        if let Some(bytes) = cond {
            enc.put_u8(bytes.len() as u8);
            enc.put_slice(bytes);
        } else {
            enc.put_u8(0);
        }
    }
    enc.into_bytes()
}

/// Pure Safe Rust encoder for the `SN_CHARFLAGS` section payload (entries 128..256).
pub(crate) fn encode_charflags_payload(
    fold: &[u8; 256],
    word: &[bool; 256],
    upper: &[bool; 256],
) -> Vec<u8> {
    let mut folchars = Vec::with_capacity(256);
    let mut utf8_tmp = [0u8; 4];
    for &fold_byte in &fold[128..256] {
        let encoded = char::from(fold_byte).encode_utf8(&mut utf8_tmp);
        folchars.extend_from_slice(encoded.as_bytes());
    }
    let mut enc = SpellEncoder::new();
    enc.put_u8(128);
    for i in 128..256 {
        let mut flags = 0u8;
        if word[i] {
            flags |= CF_WORD;
        }
        if upper[i] {
            flags |= CF_UPPER;
        }
        enc.put_u8(flags);
    }
    enc.put_be(folchars.len() as u64, 2);
    enc.put_slice(&folchars);
    enc.into_bytes()
}

/// Pure Safe Rust tree numbering pass and optional serialization pass.
/// When `out` is `None`, numbers all nodes and marks primary parent edges (`next`);
/// when `out` is `Some`, encodes the numbered tree into `out`. Returns the next free index.
pub(crate) fn put_node_safe(
    mut out: Option<&mut SpellEncoder>,
    arena: &mut WordTreeArena,
    node: Option<NodeId>,
    idx: i32,
    regionmask: i32,
    prefixtree: bool,
) -> i32 {
    let Some(node_id) = node else {
        return 0;
    };
    // Store the index where this node is written.
    arena.node_mut(node_id).index = idx;

    let mut siblingcount = 0i32;
    let mut cur = Some(node_id);
    while let Some(np) = cur {
        siblingcount += 1;
        cur = arena.node(np).sibling;
    }
    if let Some(enc) = out.as_deref_mut() {
        enc.put_u8(siblingcount as u8);
    }

    // Write each sibling byte and optionally extra info.
    let mut cur = Some(node_id);
    while let Some(np) = cur {
        let n = *arena.node(np);
        if n.byte == 0 {
            if let Some(enc) = out.as_deref_mut() {
                // For a NUL byte (end of word) write the flags etc.
                if prefixtree {
                    // Special flags, affixID and the prefix condition number.
                    if n.flags == PFX_FLAGS {
                        enc.put_u8(BY_NOFLAGS);
                    } else {
                        enc.put_u8(BY_FLAGS);
                        enc.put_u8(n.flags as u8);
                    }
                    enc.put_u8(n.affix);
                    enc.put_be(u64::from(n.region as u16), 2);
                } else {
                    let mut flags = i32::from(n.flags);
                    if regionmask != 0 && i32::from(n.region) != regionmask {
                        flags |= WF_REGION;
                    }
                    if n.affix != 0 {
                        flags |= WF_AFX;
                    }
                    if flags == 0 {
                        enc.put_u8(BY_NOFLAGS);
                    } else {
                        if n.flags >= 0x100 {
                            enc.put_u8(BY_FLAGS2);
                            enc.put_u8(flags as u8);
                            enc.put_u8(((flags as u32) >> 8) as u8);
                        } else {
                            enc.put_u8(BY_FLAGS);
                            enc.put_u8(flags as u8);
                        }
                        if flags & WF_REGION != 0 {
                            enc.put_u8(n.region as u8);
                        }
                        if flags & WF_AFX != 0 {
                            enc.put_u8(n.affix);
                        }
                    }
                }
            }
        } else if let Some(child) = n.child {
            let child_index = arena.node(child).index;
            let child_next = arena.node(child).next;
            if child_index != 0 && child_next != Some(node_id) {
                // The child is written elsewhere, write the reference.
                if let Some(enc) = out.as_deref_mut() {
                    enc.put_u8(BY_INDEX);
                    enc.put_be(child_index as u64, 3);
                }
            } else if child_next.is_none() {
                // We will write the child below and give it an index.
                arena.node_mut(child).next = Some(node_id);
            }
            if let Some(enc) = out.as_deref_mut() {
                enc.put_u8(n.byte);
            }
        }
        cur = n.sibling;
    }

    // Space used in the array when reading: one for each sibling and the count.
    let mut newindex = idx + siblingcount + 1;

    // Recursively dump the children of each sibling.
    let mut cur = Some(node_id);
    while let Some(np) = cur {
        let n = *arena.node(np);
        if n.byte != 0
            && let Some(child) = n.child
            && arena.node(child).next == Some(node_id)
        {
            newindex = put_node_safe(
                out.as_deref_mut(),
                arena,
                Some(child),
                newindex,
                regionmask,
                prefixtree,
            );
        }
        cur = n.sibling;
    }
    newindex
}

/// Pure Safe Rust encoder for an entire compiled `.spl` file.
#[allow(clippy::too_many_lines)]
pub(crate) fn encode_spell_file(
    spin: &mut SpellInfo,
    charflags: Option<(&[u8; 256], &[bool; 256], &[bool; 256])>,
    now_secs: i64,
) -> Vec<u8> {
    let mut enc = SpellEncoder::new();

    // <HEADER>: <fileID> <versionnr>
    enc.put_slice(VIMSPELLMAGIC);
    enc.put_u8(VIMSPELLVERSION);

    // <SECTIONS>: <section> ... <sectionend>
    if let Some(info) = spin.info.as_deref() {
        enc.put_section(SN_INFO, 0, info);
    }

    let region_count = spin.region_count;
    let regionmask = if region_count > 1 {
        let len = region_count as usize * 2;
        enc.put_section(SN_REGION, SNF_REQUIRED, &spin.region_name[..len]);
        (1 << region_count) - 1
    } else {
        0
    };

    // The character flags and case-folded characters for 128-255.
    if let Some((fold, word, upper)) = charflags {
        let payload = encode_charflags_payload(fold, word, upper);
        enc.put_section(SN_CHARFLAGS, SNF_REQUIRED, &payload);
    }

    if let Some(midword) = spin.midword.as_deref() {
        enc.put_section(SN_MIDWORD, SNF_REQUIRED, midword);
    }

    if !spin.prefcond.is_empty() {
        let payload = encode_prefcond_payload(&spin.prefcond);
        enc.put_section(SN_PREFCOND, SNF_REQUIRED, &payload);
    }

    // SN_REP, SN_SAL and SN_REPSAL share one layout. SAL items are not written when
    // SOFO items are present.
    let sofo = spin.sofofr.is_some() && spin.sofoto.is_some();
    let followup = spin.followup;
    let collapse = spin.collapse;
    let rem_accents = spin.rem_accents;
    for round in 1..=3 {
        let entries = match round {
            1 => &mut spin.rep,
            2 if sofo => continue,
            2 => &mut spin.sal,
            _ => &mut spin.repsal,
        };
        if entries.is_empty() {
            continue;
        }
        // Sort the REP/REPSAL items; SAL items keep the order of the .aff file.
        if round != 2 {
            entries.sort_by(|a, b| wordtree::cmp_rep_key_bytes(&a.from, &b.from));
        }
        let id = match round {
            1 => SN_REP,
            2 => SN_SAL,
            _ => SN_REPSAL,
        };
        let mut payload = SpellEncoder::new();
        if round == 2 {
            let mut flags = 0u8;
            if followup {
                flags |= SAL_F0LLOWUP;
            }
            if collapse {
                flags |= SAL_COLLAPSE;
            }
            if rem_accents {
                flags |= SAL_REM_ACCENTS;
            }
            payload.put_u8(flags);
        }
        payload.put_be(entries.len() as u64, 2);
        for entry in entries.iter() {
            for s in [&entry.from, &entry.to] {
                payload.put_u8(s.len() as u8);
                payload.put_slice(s);
            }
        }
        enc.put_section(id, 0, &payload.into_bytes());
    }

    if let (Some(sofofr), Some(sofoto)) = (spin.sofofr.as_deref(), spin.sofoto.as_deref()) {
        let mut payload = SpellEncoder::new();
        payload.put_be(sofofr.len() as u64, 2);
        payload.put_slice(sofofr);
        payload.put_be(sofoto.len() as u64, 2);
        payload.put_slice(sofoto);
        enc.put_section(SN_SOFO, 0, &payload.into_bytes());
    }

    // Common words, first the total length and then the words.
    if !spin.commonwords.is_empty() {
        let mut payload = SpellEncoder::new();
        for word in &spin.commonwords {
            payload.put_slice(word);
            payload.put_u8(0);
        }
        enc.put_section(SN_WORDS, 0, &payload.into_bytes());
    }

    if !spin.map.is_empty() {
        enc.put_section(SN_MAP, 0, &spin.map);
    }

    // The time must be the same as in the .sug file, to see that they belong together.
    if !spin.nosugfile && (!spin.sal.is_empty() || sofo) {
        spin.sugtime = now_secs;
        let mut payload = SpellEncoder::new();
        payload.put_be(now_secs as u64, 8);
        enc.put_section(SN_SUGFILE, 0, &payload.into_bytes());
    }
    if spin.nosplitsugs {
        enc.put_section(SN_NOSPLITSUGS, 0, &[]);
    }
    if spin.nocompoundsugs {
        enc.put_section(SN_NOCOMPOUNDSUGS, 0, &[]);
    }

    if let Some(compflags) = spin.compflags.as_deref() {
        let mut payload = SpellEncoder::new();
        payload.put_u8(spin.compmax as u8);
        payload.put_u8(spin.compminlen as u8);
        payload.put_u8(spin.compsylmax as u8);
        payload.put_u8(0); // for Vim 7.0b compatibility
        payload.put_u8(spin.compoptions as u8);
        payload.put_be(spin.comppat.len() as u64, 2);
        for pat in &spin.comppat {
            payload.put_u8(pat.len() as u8);
            payload.put_slice(pat);
        }
        payload.put_slice(compflags);
        enc.put_section(SN_COMPOUND, 0, &payload.into_bytes());
    }

    if spin.nobreak {
        enc.put_section(SN_NOBREAK, 0, &[]);
    }
    if let Some(syllable) = spin.syllable.as_deref() {
        enc.put_section(SN_SYLLABLE, 0, syllable);
    }
    enc.put_u8(SN_END);

    // <LWORDTREE> <KWORDTREE> <PREFIXTREE>
    spin.memtot = 0;
    for (root, prefixtree) in [
        (spin.foldroot, false),
        (spin.keeproot, false),
        (spin.prefroot, true),
    ] {
        let tree = root.and_then(|r| spin.arena.node(r).sibling);
        // Clear the index and wnode fields in the tree.
        sugtable::clear(&mut spin.arena, tree);
        // Count the number of nodes; the indexes it leaves behind are needed for
        // the references written below.
        let nodecount = put_node_safe(None, &mut spin.arena, tree, 0, regionmask, prefixtree);
        enc.put_be(nodecount as u64, 4);
        spin.memtot += nodecount + nodecount * 4;
        // Write the nodes.
        put_node_safe(
            Some(&mut enc),
            &mut spin.arena,
            tree,
            0,
            regionmask,
            prefixtree,
        );
    }

    // Trailing sentinel byte (matching Vim's final EOF check byte).
    enc.put_u8(0);
    enc.into_bytes()
}

pub fn write(spin: &mut SpellInfo, fname: &CStr) -> i32 {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let data = if !spin.ascii && !spin.add {
        // SAFETY: `spelltab` is a process-lifetime global read on the main thread.
        let tab = unsafe { &*spelltab.get() };
        encode_spell_file(spin, Some((&tab.fold, &tab.word, &tab.upper)), now_secs)
    } else {
        encode_spell_file(spin, None, now_secs)
    };
    match write_bytes_to_cfile(fname, &data) {
        Ok(()) => OK,
        Err(SpellFileWriteError::OpenFailed) => {
            // SAFETY: Format literal and `fname` are valid NUL-terminated C strings.
            unsafe {
                crate::spell_affix::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(fname.as_ptr().cast())],
                );
            }
            FAIL
        }
        Err(SpellFileWriteError::WriteFailed) => {
            // SAFETY: Error message literal is a valid NUL-terminated C string.
            unsafe {
                emsg(c"E80: Error while writing".as_ptr().cast());
            }
            FAIL
        }
    }
}

#[cfg(test)]
mod spell_write_safe_tests {
    use super::{
        SN_END, SN_INFO, SN_NOSPLITSUGS, SpellEncoder, VIMSPELLMAGIC, VIMSPELLVERSION,
        encode_charflags_payload, encode_prefcond_payload, encode_spell_file, put_node_safe,
    };
    use crate::spell_models::SpellInfo;
    use crate::spell_wordtree::WordTreeArena;

    #[test]
    fn spell_encoder_sections_and_prefcond_encode_big_endian() {
        let mut enc = SpellEncoder::new();
        enc.put_be(0x0102_0304, 4);
        enc.put_section(SN_INFO, 0, b"hi");
        assert_eq!(
            enc.into_bytes(),
            vec![0x01, 0x02, 0x03, 0x04, SN_INFO, 0, 0, 0, 0, 2, b'h', b'i']
        );

        let pref = encode_prefcond_payload(&[Some(b"ab".to_vec()), None, Some(b"z".to_vec())]);
        assert_eq!(pref, vec![0, 3, 2, b'a', b'b', 0, 1, b'z']);
    }

    #[test]
    fn encode_charflags_payload_encodes_latin1_fold_utf8_and_flags() {
        let mut fold = [0u8; 256];
        let mut word = [false; 256];
        let mut upper = [false; 256];
        for (i, slot) in fold.iter_mut().enumerate() {
            *slot = i as u8;
        }
        word[128] = true;
        upper[129] = true;
        word[130] = true;
        upper[130] = true;

        let payload = encode_charflags_payload(&fold, &word, &upper);
        // 1 byte count (128) + 128 flag bytes + 2 byte fold len (256) + 256 UTF-8 bytes
        assert_eq!(payload[0], 128);
        assert_eq!(payload[1], 0x01);
        assert_eq!(payload[2], 0x02);
        assert_eq!(payload[3], 0x03);
        assert_eq!(payload[129..131], [0x01, 0x00]); // 256 in BE
        assert_eq!(&payload[131..133], [0xC2, 0x80]); // U+0080 in UTF-8
        assert_eq!(payload.len(), 1 + 128 + 2 + 256);
    }

    #[test]
    fn encode_spell_file_emits_header_sections_and_word_trees() {
        let mut spin = SpellInfo::new(false, true);
        spin.info = Some(b"demo".to_vec());
        spin.nosplitsugs = true;
        let bytes = encode_spell_file(&mut spin, None, 1_700_000_000);
        assert_eq!(&bytes[..8], VIMSPELLMAGIC);
        assert_eq!(bytes[8], VIMSPELLVERSION);
        // SN_INFO ("demo") + SN_NOSPLITSUGS (empty) + SN_END + 3 * 4-byte zero node counts + trailing 0
        let expected_tail = [
            SN_INFO,
            0,
            0,
            0,
            0,
            4,
            b'd',
            b'e',
            b'm',
            b'o',
            SN_NOSPLITSUGS,
            0,
            0,
            0,
            0,
            0,
            SN_END,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        assert_eq!(&bytes[9..], &expected_tail);

        // Verify put_node_safe counts and encodes a simple 2-byte word ("hi\0")
        let mut arena = WordTreeArena::new();
        let nul = arena.alloc_node();
        let i_node = arena.alloc_node();
        arena.node_mut(i_node).byte = b'i';
        let h_node = arena.alloc_node();
        arena.node_mut(h_node).byte = b'h';
        arena.node_mut(i_node).child = Some(nul);
        arena.node_mut(h_node).child = Some(i_node);
        let count = put_node_safe(None, &mut arena, Some(h_node), 0, 0, false);
        assert_eq!(count, 6); // 3 levels * (1 count + 1 sibling)
        let mut tree_enc = SpellEncoder::new();
        let written_count =
            put_node_safe(Some(&mut tree_enc), &mut arena, Some(h_node), 0, 0, false);
        assert_eq!(written_count, 6);
        assert_eq!(tree_enc.into_bytes(), vec![1, b'h', 1, b'i', 1, 0]);
    }
}
