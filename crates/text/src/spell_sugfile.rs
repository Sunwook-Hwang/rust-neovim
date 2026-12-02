//! Builder and writer of the suggestion (.sug) file: the sound-folded word tree and the
//! word-number table. Everything lives in Native-visible structures.
use crate::spell_affix::strlen;
use crate::spell_dictionary as dictionary;
use crate::spell_dictionary::first_lang;
use crate::spell_file_read as file_read;
use crate::spell_models::Slang;
use crate::spell_phonetic as phonetic;
use crate::spell_sugtable::{self as sugtable, OFF_SI_SPELLBUF};
use crate::spell_wordtree::{
    self as wordtree, Block, Node, OFF_SI_BLOCKS, OFF_SI_BLOCKS_CNT, OFF_SI_COMPRESS_CNT,
    OFF_SI_FIRST_FREE, OFF_SI_FOLDROOT, OFF_SI_FOLDWCOUNT, OFF_SI_FREE_COUNT, OFF_SI_SUGTREE,
    OFF_SI_VERBOSE, at,
};
use crate::spell_write::{self as write, OFF_SI_MEMTOT, OFF_SI_SUGTIME};
use crate::upcalls::{
    reovim_upcall_l3_emsg as emsg, reovim_upcall_l3_got_int_ptr as got_int_ptr,
    reovim_upcall_l3_line_breakcheck as line_breakcheck, reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_p_verbose_ptr as p_verbose_ptr, reovim_upcall_l3_semsg_str as semsg_str,
    reovim_upcall_l3_smsg_u as smsg_u, reovim_upcall_l3_spell_language_same_file as same_file,
    reovim_upcall_l3_spell_sugfile_line as reovim_spell_sugfile_line,
    reovim_upcall_l3_spell_sugfile_line_count as reovim_spell_sugfile_line_count,
    reovim_upcall_l3_spell_sugfile_show as reovim_spell_sugfile_show,
    reovim_upcall_l3_verbose_enter as verbose_enter,
    reovim_upcall_l3_verbose_leave as verbose_leave,
};
use core::{ffi::c_void, mem, ptr};
use reovim_base::libc_ext::{fclose, fputc, fwrite};

const MAXWLEN: usize = 254;
const MAXPATHL: usize = 4096;
const OK: i32 = 1;
const FAIL: i32 = 0;
const EOF: i32 = -1;
const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;

pub unsafe fn say(spin: *const c_void, text: *const u8) {
    unsafe {
        let verbose = *at::<i32>(spin.cast_mut(), OFF_SI_VERBOSE) != 0;
        if verbose || *p_verbose_ptr() > 2 {
            if !verbose {
                verbose_enter();
            }
            reovim_spell_sugfile_show(text);
            if !verbose {
                verbose_leave();
            }
        }
    }
}
/// Build the sound-folded trie of every word in `slang`.
unsafe fn fill_tree(spin: *mut c_void, slang: *mut Slang) -> i32 {
    unsafe {
        let mut arridx = [0i32; MAXWLEN];
        let mut curi = [0i32; MAXWLEN];
        let mut tword = [0u8; MAXWLEN];
        let mut tsalword = [0u8; MAXWLEN];
        let mut words_done = 0u32;
        let mut wordcount = [0i32; MAXWLEN];

        // The trie gets the soundfolded words; the word number is kept in the flags and
        // region fields, and every word gets its own node.
        let root: *mut Node = wordtree::room(spin, mem::size_of::<Node>(), true).cast();
        *at::<*mut Node>(spin, OFF_SI_FOLDROOT) = root;
        *at::<i32>(spin, OFF_SI_SUGTREE) = 1;

        // Go through the whole case-folded tree, soundfold each word and put it in the trie.
        let byts = (*slang).sl_fbyts;
        let idxs = (*slang).sl_fidxs;
        if byts.is_null() || idxs.is_null() {
            return FAIL;
        }
        curi[0] = 1;
        let mut depth = 0isize;
        while depth >= 0 && !*got_int_ptr() {
            let d = depth as usize;
            if curi[d] > i32::from(*byts.add(arridx[d] as usize)) {
                // Done all bytes at this node, go up one level.
                *idxs.add(arridx[d] as usize) = wordcount[d];
                if d > 0 {
                    wordcount[d - 1] += wordcount[d];
                }
                depth -= 1;
                line_breakcheck();
            } else {
                // Do one more byte at this node.
                let mut n = arridx[d] + curi[d];
                curi[d] += 1;
                let c = *byts.add(n as usize);
                if c == 0 {
                    // Sound-fold the word.
                    tword[d] = 0;
                    phonetic::reovim_spell_phonetic_fold(
                        slang,
                        tword.as_mut_ptr(),
                        true,
                        tsalword.as_mut_ptr(),
                    );
                    // The word count is stored in the flags and region fields.
                    if wordtree::add_word(
                        spin,
                        tsalword.as_ptr(),
                        root,
                        (words_done >> 16) as i32,
                        (words_done & 0xffff) as i32,
                        0,
                    ) == FAIL
                    {
                        return FAIL;
                    }
                    words_done += 1;
                    wordcount[d] += 1;
                    // Reset the block count each time to avoid compression kicking in.
                    *at::<i32>(spin, OFF_SI_BLOCKS_CNT) = 0;
                    // Skip over any other NUL bytes (same word with different flags).
                    while n + 1 < (*slang).sl_fbyts_len && *byts.add(n as usize + 1) == 0 {
                        n += 1;
                        curi[d] += 1;
                    }
                } else {
                    // Normal char, go one level deeper.
                    tword[d] = c;
                    depth += 1;
                    let d = depth as usize;
                    arridx[d] = *idxs.add(n as usize);
                    curi[d] = 1;
                    wordcount[d] = 0;
                }
            }
        }
        smsg_u(
            c"Total number of words: %d".as_ptr().cast(),
            u64::from(words_done),
        );
        OK
    }
}
unsafe fn write_file(spin: *mut c_void, fname: *const u8) {
    unsafe {
        let fd = os_fopen(fname, c"w".as_ptr().cast());
        if fd.is_null() {
            semsg_str(c"E484: Can't open file %s".as_ptr().cast(), fname);
            return;
        }
        let mut msg = b"Writing suggestion file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        say(spin, msg.as_ptr());

        'body: {
            // <SUGHEADER>: <fileID> <versionnr> <timestamp>
            if fwrite(VIMSUGMAGIC.as_ptr().cast(), VIMSUGMAGIC.len(), 1, fd) != 1 {
                emsg(c"E80: Error while writing".as_ptr().cast());
                break 'body;
            }
            fputc(VIMSUGVERSION, fd);
            // The time must match the one in the .spl file.
            write::put_bytes(fd, *at::<i64>(spin, OFF_SI_SUGTIME) as u64, 8);

            // <SUGWORDTREE>
            let memtot: *mut i32 = at(spin, OFF_SI_MEMTOT);
            *memtot = 0;
            let root = (**at::<*mut Node>(spin, OFF_SI_FOLDROOT)).sibling;
            // Clear the index and wnode fields, count the nodes, then write them.
            sugtable::clear(root);
            let nodecount = write::put_node(ptr::null_mut(), root, 0, 0, false);
            write::put_bytes(fd, nodecount as u64, 4);
            *memtot += nodecount + nodecount * 4;
            write::put_node(fd, root, 0, 0, false);

            // <SUGTABLE>: <sugwcount> <sugline> ...
            let buf = *at::<*mut c_void>(spin, OFF_SI_SPELLBUF);
            let wcount = reovim_spell_sugfile_line_count(buf);
            write::put_bytes(fd, wcount as u64, 4);
            for lnum in 1..=wcount {
                // <sugline>: <sugnr> ... NUL
                let mut len = 0i32;
                let line = reovim_spell_sugfile_line(buf, lnum, &mut len);
                len += 1;
                if fwrite(line.cast(), len as usize, 1, fd) == 0 {
                    emsg(c"E80: Error while writing".as_ptr().cast());
                    break 'body;
                }
                *memtot += len;
            }

            // Write another byte to check for errors.
            if fputc(0, fd) == EOF {
                emsg(c"E80: Error while writing".as_ptr().cast());
            }
            let mem_msg = format!("Estimated runtime memory use: {} bytes\0", *memtot);
            say(spin, mem_msg.as_ptr());
        }
        fclose(fd);
    }
}
/// Build the .sug file that goes with the spell file `wfname`.
pub unsafe fn make(spin: *mut c_void, wfname: *const u8) {
    unsafe {
        // Use the loaded language when there is one, otherwise read the .spl file back to
        // get the compressed tree of case-folded words.
        let mut free_slang = false;
        let mut slang = first_lang;
        while !slang.is_null() {
            if same_file(wfname, (*slang).sl_fname) {
                break;
            }
            slang = (*slang).sl_next;
        }
        if slang.is_null() {
            say(spin, c"Reading back spell file...".as_ptr().cast());
            slang = file_read::reovim_spell_file_load(
                wfname.cast_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
            );
            if slang.is_null() {
                return;
            }
            free_slang = true;
        }

        // Clear the info in "spin" that is used.
        *at::<*mut Block>(spin, OFF_SI_BLOCKS) = ptr::null_mut();
        *at::<i32>(spin, OFF_SI_BLOCKS_CNT) = 0;
        *at::<i32>(spin, OFF_SI_COMPRESS_CNT) = 0; // don't compress
        *at::<i32>(spin, OFF_SI_FREE_COUNT) = 0;
        *at::<*mut Node>(spin, OFF_SI_FIRST_FREE) = ptr::null_mut();
        *at::<i32>(spin, OFF_SI_FOLDWCOUNT) = 0;

        // Go through the trie of good words, soundfold each word and add it to the
        // soundfold trie; then make the table that maps a soundfolded word to the words.
        say(spin, c"Performing soundfolding...".as_ptr().cast());
        if fill_tree(spin, slang) != FAIL && sugtable::make_table(spin) != FAIL {
            let buf = *at::<*mut c_void>(spin, OFF_SI_SPELLBUF);
            smsg_u(
                c"Number of words after soundfolding: %d".as_ptr().cast(),
                reovim_spell_sugfile_line_count(buf) as u64,
            );

            // Compress the soundfold trie.
            say(spin, c"Compressing word tree...".as_ptr().cast());
            wordtree::compress(
                spin,
                *at::<*mut Node>(spin, OFF_SI_FOLDROOT),
                c"case-folded".as_ptr().cast(),
            );

            // Write the .sug file: the name is the .spl name with "pl" replaced by "ug".
            let mut fname = [0u8; MAXPATHL];
            let len = strlen(wfname).min(MAXPATHL - 1);
            ptr::copy_nonoverlapping(wfname, fname.as_mut_ptr(), len);
            fname[len - 2] = b'u';
            fname[len - 1] = b'g';
            write_file(spin, fname.as_ptr());
        }

        if free_slang {
            dictionary::reovim_spell_dictionary_free(slang);
        }
        wordtree::reovim_spell_tree_free_blocks(*at::<*mut Block>(spin, OFF_SI_BLOCKS));
        dictionary::reovim_spell_dictionary_close(*at::<*mut c_void>(spin, OFF_SI_SPELLBUF));
    }
}

/// # Safety
/// Arguments satisfy the pinned Native suggestion-file builder contract.
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_make(spin: *mut c_void, wfname: *const u8) {
    unsafe { make(spin, wfname) }
}
/// # Safety
/// `slang` is a loaded language and `spin` a live `spellinfo_T`.
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_fill_tree(
    spin: *mut c_void,
    slang: *mut Slang,
) -> i32 {
    unsafe { fill_tree(spin, slang) }
}
/// # Safety
/// `spin` holds the sound-folded tree and the word-number table.
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_write(spin: *mut c_void, fname: *const u8) {
    unsafe { write_file(spin, fname) }
}
/// # Safety
/// `spin` is a live `spellinfo_T` and `text` a NUL-terminated message.
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_say(spin: *const c_void, text: *const u8) {
    unsafe { say(spin, text) }
}
