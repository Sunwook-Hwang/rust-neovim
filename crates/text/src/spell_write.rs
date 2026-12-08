//! Writer of the compiled spell (.spl) file: sections, then the three word trees.
use crate::spell_characters::spelltab;
use crate::spell_models::SpellInfo;
use crate::spell_sugtable as sugtable;
use crate::spell_wordtree::{self as wordtree, NodeId, WordTreeArena};
use crate::upcalls::reovim_upcall_l3_os_fopen as os_fopen;
use core::{ffi::c_void, ptr};
use reovim_base::unicode;
use reovim_base::upcalls::emsg_cstr as emsg;

const OK: i32 = 1;
const FAIL: i32 = 0;
const EOF: i32 = -1;
const VIMSPELLMAGIC: &[u8; 8] = b"VIMspell";
const VIMSPELLVERSION: i32 = 50;
const SN_REGION: i32 = 0;
const SN_CHARFLAGS: i32 = 1;
const SN_MIDWORD: i32 = 2;
const SN_PREFCOND: i32 = 3;
const SN_REP: i32 = 4;
const SN_SAL: i32 = 5;
const SN_SOFO: i32 = 6;
const SN_MAP: i32 = 7;
const SN_COMPOUND: i32 = 8;
const SN_SYLLABLE: i32 = 9;
const SN_NOBREAK: i32 = 10;
const SN_SUGFILE: i32 = 11;
const SN_REPSAL: i32 = 12;
const SN_WORDS: i32 = 13;
const SN_NOSPLITSUGS: i32 = 14;
const SN_INFO: i32 = 15;
const SN_NOCOMPOUNDSUGS: i32 = 16;
const SN_END: i32 = 255;
const SNF_REQUIRED: i32 = 1;
const CF_WORD: i32 = 0x01;
const CF_UPPER: i32 = 0x02;
const SAL_F0LLOWUP: i32 = 1;
const SAL_COLLAPSE: i32 = 2;
const SAL_REM_ACCENTS: i32 = 4;
const BY_NOFLAGS: i32 = 0;
const BY_INDEX: i32 = 1;
const BY_FLAGS: i32 = 2;
const BY_FLAGS2: i32 = 3;
const WF_REGION: i32 = 0x01;
const WF_AFX: i32 = 0x20;
const PFX_FLAGS: u16 = 0xff00;

use reovim_base::libc_ext::{fclose, fputc, fwrite, time};
/// Write the low `len` bytes of `nr`, most significant byte first.
pub unsafe fn put_bytes(fd: *mut c_void, nr: u64, len: usize) {
    // SAFETY: Caller passes a valid `FILE*` stream.
    unsafe {
        for i in (0..len).rev() {
            fputc((nr >> (i * 8)) as u8 as i32, fd);
        }
    }
}
unsafe fn put_str(fd: *mut c_void, s: *const u8, len: usize) -> usize {
    // SAFETY: Caller passes a valid `FILE*` and a readable `len`-byte buffer.
    unsafe { fwrite(s.cast(), len, 1, fd) }
}
unsafe fn prefcond(fd: *mut c_void, conds: &[Option<Vec<u8>>], fwv: &mut usize) -> i32 {
    // SAFETY: `fd` is either null (size-calculation pass) or a valid `FILE*`.
    unsafe {
        if !fd.is_null() {
            put_bytes(fd, conds.len() as u64, 2);
        }
        let mut totlen = 2 + conds.len();
        for cond in conds {
            if let Some(bytes) = cond {
                let len = bytes.len();
                if !fd.is_null() {
                    fputc(len as i32, fd);
                    if len > 0 {
                        *fwv &= put_str(fd, bytes.as_ptr(), len);
                    }
                }
                totlen += len;
            } else if !fd.is_null() {
                fputc(0, fd);
            }
        }
        totlen as i32
    }
}
/// Number the nodes of a tree and, with a file, write them. Returns the next free index.
pub unsafe fn put_node(
    fd: *mut c_void,
    arena: &mut WordTreeArena,
    node: Option<NodeId>,
    idx: i32,
    regionmask: i32,
    prefixtree: bool,
) -> i32 {
    let Some(node_id) = node else {
        return 0;
    };
    // SAFETY: `fd` is either null (counting pass) or a valid `FILE*` stream.
    unsafe {
        // Store the index where this node is written.
        arena.node_mut(node_id).index = idx;

        let mut siblingcount = 0;
        let mut cur = Some(node_id);
        while let Some(np) = cur {
            siblingcount += 1;
            cur = arena.node(np).sibling;
        }
        if !fd.is_null() {
            fputc(siblingcount, fd);
        }

        // Write each sibling byte and optionally extra info.
        let mut cur = Some(node_id);
        while let Some(np) = cur {
            let n = *arena.node(np);
            if n.byte == 0 {
                if !fd.is_null() {
                    // For a NUL byte (end of word) write the flags etc.
                    if prefixtree {
                        // Special flags, affixID and the prefix condition number.
                        if n.flags == PFX_FLAGS {
                            fputc(BY_NOFLAGS, fd);
                        } else {
                            fputc(BY_FLAGS, fd);
                            fputc(i32::from(n.flags), fd);
                        }
                        fputc(i32::from(n.affix), fd);
                        put_bytes(fd, n.region as u16 as u64, 2);
                    } else {
                        let mut flags = i32::from(n.flags);
                        if regionmask != 0 && i32::from(n.region) != regionmask {
                            flags |= WF_REGION;
                        }
                        if n.affix != 0 {
                            flags |= WF_AFX;
                        }
                        if flags == 0 {
                            fputc(BY_NOFLAGS, fd);
                        } else {
                            if n.flags >= 0x100 {
                                fputc(BY_FLAGS2, fd);
                                fputc(flags, fd);
                                fputc(((flags as u32) >> 8) as i32, fd);
                            } else {
                                fputc(BY_FLAGS, fd);
                                fputc(flags, fd);
                            }
                            if flags & WF_REGION != 0 {
                                fputc(i32::from(n.region), fd);
                            }
                            if flags & WF_AFX != 0 {
                                fputc(i32::from(n.affix), fd);
                            }
                        }
                    }
                }
            } else if let Some(child) = n.child {
                let child_index = arena.node(child).index;
                let child_next = arena.node(child).next;
                if child_index != 0 && child_next != Some(node_id) {
                    // The child is written elsewhere, write the reference.
                    if !fd.is_null() {
                        fputc(BY_INDEX, fd);
                        put_bytes(fd, child_index as u64, 3);
                    }
                } else if child_next.is_none() {
                    // We will write the child below and give it an index.
                    arena.node_mut(child).next = Some(node_id);
                }
                if !fd.is_null() && fputc(i32::from(n.byte), fd) == EOF {
                    emsg(c"E80: Error while writing".as_ptr().cast());
                    return 0;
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
                newindex = put_node(fd, arena, Some(child), newindex, regionmask, prefixtree);
            }
            cur = n.sibling;
        }
        newindex
    }
}
#[allow(clippy::too_many_lines)]
pub unsafe fn write(spin: &mut SpellInfo, fname: *const u8) -> i32 {
    // SAFETY: Caller guarantees `fname` is NUL-terminated and `spin` holds built word trees.
    unsafe {
        let mut retval = OK;
        let section = |fd: *mut c_void, id: i32, flags: i32| {
            fputc(id, fd);
            fputc(flags, fd);
        };

        let fd = os_fopen(fname, c"w".as_ptr().cast());
        if fd.is_null() {
            crate::spell_affix::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::spell_affix::FormatArg::Str(fname)],
            );
            return FAIL;
        }

        // <HEADER>: <fileID> <versionnr>
        let mut fwv = fwrite(VIMSPELLMAGIC.as_ptr().cast(), VIMSPELLMAGIC.len(), 1, fd);
        'body: {
            if fwv != 1 {
                // Catch the first write error, don't try writing more.
                break 'body;
            }
            fputc(VIMSPELLVERSION, fd);

            // <SECTIONS>: <section> ... <sectionend>
            if let Some(info) = spin.info.as_deref() {
                section(fd, SN_INFO, 0);
                put_bytes(fd, info.len() as u64, 4);
                fwv &= put_str(fd, info.as_ptr(), info.len());
            }

            let region_count = spin.region_count;
            let regionmask = if region_count > 1 {
                section(fd, SN_REGION, SNF_REQUIRED);
                let len = region_count as usize * 2;
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, spin.region_name.as_ptr(), len);
                (1 << region_count) - 1
            } else {
                0
            };

            // The character flags and case-folded characters for 128-255.
            if !spin.ascii && !spin.add {
                let mut folchars = [0u8; 128 * 8];
                section(fd, SN_CHARFLAGS, SNF_REQUIRED);
                let mut len = 0usize;
                for &fold_byte in &(&*spelltab.get()).fold[128..256] {
                    len += unicode::reovim_utf_char2bytes(
                        i32::from(fold_byte),
                        folchars.as_mut_ptr().add(len),
                    ) as usize;
                }
                put_bytes(fd, (1 + 128 + 2 + len) as u64, 4);
                fputc(128, fd);
                for i in 128..256 {
                    let mut flags = 0;
                    if (*spelltab.get()).word[i] {
                        flags |= CF_WORD;
                    }
                    if (*spelltab.get()).upper[i] {
                        flags |= CF_UPPER;
                    }
                    fputc(flags, fd);
                }
                put_bytes(fd, len as u64, 2);
                fwv &= put_str(fd, folchars.as_ptr(), len);
            }

            if let Some(midword) = spin.midword.as_deref() {
                section(fd, SN_MIDWORD, SNF_REQUIRED);
                put_bytes(fd, midword.len() as u64, 4);
                fwv &= put_str(fd, midword.as_ptr(), midword.len());
            }

            if !spin.prefcond.is_empty() {
                section(fd, SN_PREFCOND, SNF_REQUIRED);
                let len = prefcond(ptr::null_mut(), &spin.prefcond, &mut fwv);
                put_bytes(fd, len as u64, 4);
                prefcond(fd, &spin.prefcond, &mut fwv);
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
                section(fd, id, 0);
                let mut len = 2usize;
                for entry in entries.iter() {
                    len += 1 + entry.from.len();
                    len += 1 + entry.to.len();
                }
                if round == 2 {
                    len += 1;
                }
                put_bytes(fd, len as u64, 4);
                if round == 2 {
                    let mut flags = 0;
                    if followup {
                        flags |= SAL_F0LLOWUP;
                    }
                    if collapse {
                        flags |= SAL_COLLAPSE;
                    }
                    if rem_accents {
                        flags |= SAL_REM_ACCENTS;
                    }
                    fputc(flags, fd);
                }
                put_bytes(fd, entries.len() as u64, 2);
                for entry in entries.iter() {
                    for s in [&entry.from, &entry.to] {
                        fputc(s.len() as i32, fd);
                        if !s.is_empty() {
                            fwv &= put_str(fd, s.as_ptr(), s.len());
                        }
                    }
                }
            }

            if let (Some(sofofr), Some(sofoto)) = (spin.sofofr.as_deref(), spin.sofoto.as_deref()) {
                section(fd, SN_SOFO, 0);
                put_bytes(fd, (sofofr.len() + sofoto.len() + 4) as u64, 4);
                put_bytes(fd, sofofr.len() as u64, 2);
                fwv &= put_str(fd, sofofr.as_ptr(), sofofr.len());
                put_bytes(fd, sofoto.len() as u64, 2);
                fwv &= put_str(fd, sofoto.as_ptr(), sofoto.len());
            }

            // Common words, first the total length and then the words.
            if !spin.commonwords.is_empty() {
                section(fd, SN_WORDS, 0);
                let totlen: usize = spin.commonwords.iter().map(|w| w.len() + 1).sum();
                put_bytes(fd, totlen as u64, 4);
                for word in &spin.commonwords {
                    if !word.is_empty() {
                        fwv &= put_str(fd, word.as_ptr(), word.len());
                    }
                    if fputc(0, fd) == EOF {
                        fwv = 0;
                    }
                }
            }

            if !spin.map.is_empty() {
                section(fd, SN_MAP, 0);
                put_bytes(fd, spin.map.len() as u64, 4);
                fwv &= put_str(fd, spin.map.as_ptr(), spin.map.len());
            }

            // The time must be the same as in the .sug file, to see that they belong together.
            if !spin.nosugfile && (!spin.sal.is_empty() || sofo) {
                section(fd, SN_SUGFILE, 0);
                put_bytes(fd, 8, 4);
                let now = time(ptr::null_mut());
                spin.sugtime = now;
                put_bytes(fd, now as u64, 8);
            }
            if spin.nosplitsugs {
                section(fd, SN_NOSPLITSUGS, 0);
                put_bytes(fd, 0, 4);
            }
            if spin.nocompoundsugs {
                section(fd, SN_NOCOMPOUNDSUGS, 0);
                put_bytes(fd, 0, 4);
            }

            if let Some(compflags) = spin.compflags.as_deref() {
                section(fd, SN_COMPOUND, 0);
                let count = spin.comppat.len();
                let mut len = compflags.len();
                for pat in &spin.comppat {
                    len += pat.len() + 1;
                }
                put_bytes(fd, (len + 7) as u64, 4);
                fputc(spin.compmax, fd);
                fputc(spin.compminlen, fd);
                fputc(spin.compsylmax, fd);
                fputc(0, fd); // for Vim 7.0b compatibility
                fputc(spin.compoptions, fd);
                put_bytes(fd, count as u64, 2);
                for pat in &spin.comppat {
                    fputc(pat.len() as i32, fd);
                    if !pat.is_empty() {
                        fwv &= put_str(fd, pat.as_ptr(), pat.len());
                    }
                }
                if !compflags.is_empty() {
                    fwv &= put_str(fd, compflags.as_ptr(), compflags.len());
                }
            }

            if spin.nobreak {
                section(fd, SN_NOBREAK, 0);
                put_bytes(fd, 0, 4);
            }
            if let Some(syllable) = spin.syllable.as_deref() {
                section(fd, SN_SYLLABLE, 0);
                put_bytes(fd, syllable.len() as u64, 4);
                fwv &= put_str(fd, syllable.as_ptr(), syllable.len());
            }
            fputc(SN_END, fd);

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
                let nodecount = put_node(
                    ptr::null_mut(),
                    &mut spin.arena,
                    tree,
                    0,
                    regionmask,
                    prefixtree,
                );
                put_bytes(fd, nodecount as u64, 4);
                spin.memtot += nodecount + nodecount * 4;
                // Write the nodes.
                put_node(fd, &mut spin.arena, tree, 0, regionmask, prefixtree);
            }

            // Write another byte to check for errors (file system full).
            if fputc(0, fd) == EOF {
                retval = FAIL;
            }
        }
        if fclose(fd) == EOF {
            retval = FAIL;
        }
        if fwv != 1 {
            retval = FAIL;
        }
        if retval == FAIL {
            emsg(c"E80: Error while writing".as_ptr().cast());
        }
        retval
    }
}
