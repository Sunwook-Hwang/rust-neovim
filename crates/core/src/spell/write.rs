//! Writer of the compiled spell (.spl) file: sections, then the three word trees.
use super::affix::{FromTo, strlen};
use super::sugtable;
use super::wordfile::WordFileHost;
use super::wordtree::{self, Node, at};
use crate::{garray::GArray, hashtab::HashTable};
use core::{ffi::c_void, ptr};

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

#[repr(C)]
pub struct WriteHost {
    pub words: *const WordFileHost,
    pub isw: *const bool,
    pub isu: *const bool,
    pub fold: *const u8,
    pub add: usize,
    pub memtot: usize,
    pub sugtime: usize,
}
unsafe extern "C" {
    fn fputc(c: i32, fd: *mut c_void) -> i32;
    fn fwrite(p: *const c_void, size: usize, count: usize, fd: *mut c_void) -> usize;
    fn fclose(fd: *mut c_void) -> i32;
    fn time(out: *mut i64) -> i64;
    fn qsort(
        base: *mut c_void,
        count: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}
/// Write the low `len` bytes of `nr`, most significant byte first.
pub(super) unsafe fn put_bytes(fd: *mut c_void, nr: u64, len: usize) {
    unsafe {
        for i in (0..len).rev() {
            fputc((nr >> (i * 8)) as u8 as i32, fd);
        }
    }
}
unsafe fn put_str(fd: *mut c_void, s: *const u8, len: usize) -> usize {
    unsafe { fwrite(s.cast(), len, 1, fd) }
}
unsafe fn prefcond(fd: *mut c_void, gap: *mut GArray, fwv: *mut usize) -> i32 {
    unsafe {
        if !fd.is_null() {
            put_bytes(fd, (*gap).len as u64, 2);
        }
        let mut totlen = 2 + (*gap).len as usize;
        for i in 0..(*gap).len as usize {
            let p = *(*gap).data.cast::<*mut u8>().add(i);
            if !p.is_null() {
                let len = strlen(p);
                if !fd.is_null() {
                    fputc(len as i32, fd);
                    *fwv &= put_str(fd, p, len);
                }
                totlen += len;
            } else if !fd.is_null() {
                fputc(0, fd);
            }
        }
        totlen as i32
    }
}
unsafe fn index(np: *mut Node) -> *mut i32 {
    np.cast()
}
/// Number the nodes of a tree and, with a file, write them. Returns the next free index.
pub(super) unsafe fn put_node(
    _h: &WriteHost,
    fd: *mut c_void,
    node: *mut Node,
    idx: i32,
    regionmask: i32,
    prefixtree: bool,
) -> i32 {
    unsafe {
        if node.is_null() {
            return 0;
        }
        // Store the index where this node is written.
        *index(node) = idx;

        let mut siblingcount = 0;
        let mut np = node;
        while !np.is_null() {
            siblingcount += 1;
            np = (*np).sibling;
        }
        if !fd.is_null() {
            fputc(siblingcount, fd);
        }

        // Write each sibling byte and optionally extra info.
        let mut np = node;
        while !np.is_null() {
            if (*np).byte == 0 {
                if !fd.is_null() {
                    // For a NUL byte (end of word) write the flags etc.
                    if prefixtree {
                        // Special flags, affixID and the prefix condition number.
                        if (*np).flags == PFX_FLAGS {
                            fputc(BY_NOFLAGS, fd);
                        } else {
                            fputc(BY_FLAGS, fd);
                            fputc(i32::from((*np).flags), fd);
                        }
                        fputc(i32::from((*np).affix), fd);
                        put_bytes(fd, (*np).region as u16 as u64, 2);
                    } else {
                        let mut flags = i32::from((*np).flags);
                        if regionmask != 0 && i32::from((*np).region) != regionmask {
                            flags |= WF_REGION;
                        }
                        if (*np).affix != 0 {
                            flags |= WF_AFX;
                        }
                        if flags == 0 {
                            fputc(BY_NOFLAGS, fd);
                        } else {
                            if (*np).flags >= 0x100 {
                                fputc(BY_FLAGS2, fd);
                                fputc(flags, fd);
                                fputc(((flags as u32) >> 8) as i32, fd);
                            } else {
                                fputc(BY_FLAGS, fd);
                                fputc(flags, fd);
                            }
                            if flags & WF_REGION != 0 {
                                fputc(i32::from((*np).region), fd);
                            }
                            if flags & WF_AFX != 0 {
                                fputc(i32::from((*np).affix), fd);
                            }
                        }
                    }
                }
            } else {
                let child = (*np).child;
                if *index(child) != 0 && (*child).next != node {
                    // The child is written elsewhere, write the reference.
                    if !fd.is_null() {
                        fputc(BY_INDEX, fd);
                        put_bytes(fd, *index(child) as u64, 3);
                    }
                } else if (*child).next.is_null() {
                    // We will write the child below and give it an index.
                    (*child).next = node;
                }
                if !fd.is_null() && fputc(i32::from((*np).byte), fd) == EOF {
                    crate::message::emsg(c"E80: Error while writing".as_ptr().cast());
                    return 0;
                }
            }
            np = (*np).sibling;
        }

        // Space used in the array when reading: one for each sibling and the count.
        let mut newindex = idx + siblingcount + 1;

        // Recursively dump the children of each sibling.
        let mut np = node;
        while !np.is_null() {
            if (*np).byte != 0 && (*(*np).child).next == node {
                newindex = put_node(_h, fd, (*np).child, newindex, regionmask, prefixtree);
            }
            np = (*np).sibling;
        }
        newindex
    }
}
#[allow(clippy::too_many_lines)]
pub(super) unsafe fn write(h: &WriteHost, spin: *mut c_void, fname: *const u8) -> i32 {
    unsafe {
        let w = &*h.words;
        let a = &*w.affix;
        let t = &*a.tree;
        let mut retval = OK;
        let ptr_at = |offset: usize| *at::<*mut u8>(spin, offset);
        let int_at = |offset: usize| *at::<i32>(spin, offset);
        let section = |fd: *mut c_void, id: i32, flags: i32| {
            fputc(id, fd);
            fputc(flags, fd);
        };

        let fd = crate::filesystem::reovim_os_fopen(fname, c"w".as_ptr().cast());
        if fd.is_null() {
            crate::message::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(fname)],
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
            let info = ptr_at(a.info);
            if !info.is_null() {
                section(fd, SN_INFO, 0);
                let len = strlen(info);
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, info, len);
            }

            let region_count = int_at(w.region_count);
            let regionmask = if region_count > 1 {
                section(fd, SN_REGION, SNF_REQUIRED);
                let len = region_count as usize * 2;
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, at(spin, w.region_name), len);
                (1 << region_count) - 1
            } else {
                0
            };

            // The character flags and case-folded characters for 128-255.
            if int_at(a.ascii) == 0 && int_at(h.add) == 0 {
                let mut folchars = [0u8; 128 * 8];
                section(fd, SN_CHARFLAGS, SNF_REQUIRED);
                let mut len = 0usize;
                for i in 128..256 {
                    len += crate::unicode::reovim_utf_char2bytes(
                        i32::from(*h.fold.add(i)),
                        folchars.as_mut_ptr().add(len),
                    ) as usize;
                }
                put_bytes(fd, (1 + 128 + 2 + len) as u64, 4);
                fputc(128, fd);
                for i in 128..256 {
                    let mut flags = 0;
                    if *h.isw.add(i) {
                        flags |= CF_WORD;
                    }
                    if *h.isu.add(i) {
                        flags |= CF_UPPER;
                    }
                    fputc(flags, fd);
                }
                put_bytes(fd, len as u64, 2);
                fwv &= put_str(fd, folchars.as_ptr(), len);
            }

            let midword = ptr_at(a.midword);
            if !midword.is_null() {
                section(fd, SN_MIDWORD, SNF_REQUIRED);
                let len = strlen(midword);
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, midword, len);
            }

            let conds: *mut GArray = at(spin, a.prefcond);
            if (*conds).len > 0 {
                section(fd, SN_PREFCOND, SNF_REQUIRED);
                let len = prefcond(ptr::null_mut(), conds, &mut fwv);
                put_bytes(fd, len as u64, 4);
                prefcond(fd, conds, &mut fwv);
            }

            // SN_REP, SN_SAL and SN_REPSAL share one layout. SAL items are not written when
            // SOFO items are present.
            let sofofr = ptr_at(a.sofofr);
            let sofoto = ptr_at(a.sofoto);
            let sofo = !sofofr.is_null() && !sofoto.is_null();
            let sal: *mut GArray = at(spin, a.sal);
            for round in 1..=3 {
                let gap: *mut GArray = match round {
                    1 => at(spin, a.rep),
                    2 if sofo => continue,
                    2 => sal,
                    _ => at(spin, a.repsal),
                };
                if (*gap).len <= 0 {
                    continue;
                }
                let count = (*gap).len as usize;
                let items = (*gap).data.cast::<FromTo>();
                // Sort the REP/REPSAL items; SAL items keep the order of the .aff file.
                if round != 2 {
                    qsort(
                        items.cast(),
                        count,
                        core::mem::size_of::<FromTo>(),
                        wordtree::reovim_spell_tree_rep_compare,
                    );
                }
                let id = match round {
                    1 => SN_REP,
                    2 => SN_SAL,
                    _ => SN_REPSAL,
                };
                section(fd, id, 0);
                let mut len = 2usize;
                for i in 0..count {
                    len += 1 + strlen((*items.add(i)).from);
                    len += 1 + strlen((*items.add(i)).to);
                }
                if round == 2 {
                    len += 1;
                }
                put_bytes(fd, len as u64, 4);
                if round == 2 {
                    let mut flags = 0;
                    if int_at(a.followup) != 0 {
                        flags |= SAL_F0LLOWUP;
                    }
                    if int_at(a.collapse) != 0 {
                        flags |= SAL_COLLAPSE;
                    }
                    if int_at(a.rem_accents) != 0 {
                        flags |= SAL_REM_ACCENTS;
                    }
                    fputc(flags, fd);
                }
                put_bytes(fd, count as u64, 2);
                for i in 0..count {
                    for p in [(*items.add(i)).from, (*items.add(i)).to] {
                        let l = strlen(p);
                        fputc(l as i32, fd);
                        if l > 0 {
                            fwv &= put_str(fd, p, l);
                        }
                    }
                }
            }

            if sofo {
                section(fd, SN_SOFO, 0);
                let from = strlen(sofofr);
                let to = strlen(sofoto);
                put_bytes(fd, (from + to + 4) as u64, 4);
                put_bytes(fd, from as u64, 2);
                fwv &= put_str(fd, sofofr, from);
                put_bytes(fd, to as u64, 2);
                fwv &= put_str(fd, sofoto, to);
            }

            // Common words, first the total length and then the words.
            let common: *mut HashTable = at(spin, a.commonwords);
            if (*common).used > 0 {
                section(fd, SN_WORDS, 0);
                for round in 1..=2 {
                    let mut todo = (*common).used;
                    let mut len = 0usize;
                    let mut hi = (*common).array;
                    while todo > 0 {
                        if !super::affix::empty(t, hi) {
                            let l = strlen((*hi).key) + 1;
                            len += l;
                            if round == 2 {
                                fwv &= put_str(fd, (*hi).key, l);
                            }
                            todo -= 1;
                        }
                        hi = hi.add(1);
                    }
                    if round == 1 {
                        put_bytes(fd, len as u64, 4);
                    }
                }
            }

            let map: *mut GArray = at(spin, a.map);
            if (*map).len > 0 {
                section(fd, SN_MAP, 0);
                let len = (*map).len as usize;
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, (*map).data, len);
            }

            // The time must be the same as in the .sug file, to see that they belong together.
            if int_at(a.nosugfile) == 0 && ((*sal).len > 0 || sofo) {
                section(fd, SN_SUGFILE, 0);
                put_bytes(fd, 8, 4);
                let now = time(ptr::null_mut());
                *at::<i64>(spin, h.sugtime) = now;
                put_bytes(fd, now as u64, 8);
            }
            if int_at(a.nosplitsugs) != 0 {
                section(fd, SN_NOSPLITSUGS, 0);
                put_bytes(fd, 0, 4);
            }
            if int_at(a.nocompoundsugs) != 0 {
                section(fd, SN_NOCOMPOUNDSUGS, 0);
                put_bytes(fd, 0, 4);
            }

            let compflags = ptr_at(a.compflags);
            if !compflags.is_null() {
                section(fd, SN_COMPOUND, 0);
                let pats: *mut GArray = at(spin, a.comppat);
                let count = (*pats).len as usize;
                let pat = |i: usize| *(*pats).data.cast::<*mut u8>().add(i);
                let mut len = strlen(compflags);
                for i in 0..count {
                    len += strlen(pat(i)) + 1;
                }
                put_bytes(fd, (len + 7) as u64, 4);
                fputc(int_at(a.compmax), fd);
                fputc(int_at(a.compminlen), fd);
                fputc(int_at(a.compsylmax), fd);
                fputc(0, fd); // for Vim 7.0b compatibility
                fputc(int_at(a.compoptions), fd);
                put_bytes(fd, count as u64, 2);
                for i in 0..count {
                    let p = pat(i);
                    fputc(strlen(p) as i32, fd);
                    fwv &= put_str(fd, p, strlen(p));
                }
                fwv &= put_str(fd, compflags, strlen(compflags));
            }

            if *at::<u8>(spin, a.nobreak) != 0 {
                section(fd, SN_NOBREAK, 0);
                put_bytes(fd, 0, 4);
            }
            let syllable = ptr_at(a.syllable);
            if !syllable.is_null() {
                section(fd, SN_SYLLABLE, 0);
                let len = strlen(syllable);
                put_bytes(fd, len as u64, 4);
                fwv &= put_str(fd, syllable, len);
            }
            fputc(SN_END, fd);

            // <LWORDTREE> <KWORDTREE> <PREFIXTREE>
            let memtot: *mut i32 = at(spin, h.memtot);
            *memtot = 0;
            for root in [t.foldroot, t.keeproot, a.prefroot] {
                let prefixtree = root == a.prefroot;
                let tree = (**at::<*mut Node>(spin, root)).sibling;
                // Clear the index and wnode fields in the tree.
                sugtable::reovim_spell_sug_clear_node(tree);
                // Count the number of nodes; the indexes it leaves behind are needed for
                // the references written below.
                let nodecount = put_node(h, ptr::null_mut(), tree, 0, regionmask, prefixtree);
                put_bytes(fd, nodecount as u64, 4);
                *memtot += nodecount + nodecount * 4;
                // Write the nodes.
                put_node(h, fd, tree, 0, regionmask, prefixtree);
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
            crate::message::emsg(c"E80: Error while writing".as_ptr().cast());
        }
        retval
    }
}

/// # Safety
/// `gap` is the prefix-condition array; `fd` is NULL or a writable stream.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_write_prefcond(
    fd: *mut c_void,
    gap: *mut GArray,
    fwv: *mut usize,
) -> i32 {
    unsafe { prefcond(fd, gap, fwv) }
}
/// # Safety
/// `node` is NULL or a live word-tree node; `fd` is NULL or a writable stream.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_write_node(
    fd: *mut c_void,
    node: *mut Node,
    idx: i32,
    regionmask: i32,
    prefixtree: bool,
    host: *const WriteHost,
) -> i32 {
    unsafe { put_node(&*host, fd, node, idx, regionmask, prefixtree) }
}
/// # Safety
/// `spin` is a live `spellinfo_T` with its three trees built.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_write_file(
    spin: *mut c_void,
    fname: *const u8,
    host: *const WriteHost,
) -> i32 {
    unsafe { write(&*host, spin, fname) }
}
