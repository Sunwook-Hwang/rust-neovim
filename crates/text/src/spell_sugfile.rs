//! Builder and writer of the suggestion (.sug) file: the sound-folded word tree and the
//! word-number table. Everything lives in Native-visible structures.
use crate::spell_dictionary as dictionary;
use crate::spell_file_read as file_read;
use crate::spell_language::same_file;
use crate::spell_models::{Slang, SpellInfo};
use crate::spell_phonetic as phonetic;
use crate::spell_sugtable as sugtable;
use crate::spell_wordtree as wordtree;
use crate::spell_write as write;
use crate::upcalls::{
    reovim_upcall_l2_undo_global_ptr, reovim_upcall_l2s_ml_get_buf as ml_get_buf,
    reovim_upcall_l2s_ml_get_buf_len as ml_get_buf_len,
    reovim_upcall_l3_spell_sugfile_show as reovim_spell_sugfile_show,
    reovim_upcall_l3_verbose_enter as verbose_enter,
    reovim_upcall_l3_verbose_leave as verbose_leave,
    reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use core::ffi::CStr;
use core::ptr;
use reovim_base::upcalls::emsg_cstr as emsg;

const MAXWLEN: usize = 254;
const OK: i32 = 1;
const FAIL: i32 = 0;
const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;

pub fn say(spin: &SpellInfo, text: &CStr) {
    // SAFETY: Global verbose level pointer is initialized and `text` is a valid `CStr`.
    unsafe {
        let verbose = spin.verbose;
        if verbose || *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 2 {
            if !verbose {
                verbose_enter();
            }
            reovim_spell_sugfile_show(text.as_ptr().cast());
            if !verbose {
                verbose_leave();
            }
        }
    }
}
/// Build the sound-folded trie of every word in `slang`.
fn fill_tree(spin: &mut SpellInfo, slang: &mut Slang) -> i32 {
    let mut arridx = [0i32; MAXWLEN];
    let mut curi = [0i32; MAXWLEN];
    let mut tword = [0u8; MAXWLEN];
    let mut tsalword = [0u8; MAXWLEN];
    let mut words_done = 0u32;
    let mut wordcount = [0i32; MAXWLEN];

    // The trie gets the soundfolded words; the word number is kept in the flags and
    // region fields, and every word gets its own node.
    let root = Some(spin.arena.alloc_node());
    spin.foldroot = root;
    spin.sugtree = true;

    // Go through the whole case-folded tree, soundfold each word and put it in the trie.
    if slang.sl_ftrie.is_empty() {
        return FAIL;
    }
    let fbyts_len = slang.sl_ftrie.len();
    curi[0] = 1;
    let mut depth = 0isize;
    // SAFETY: Main-thread read of `got_int` global slot 20.
    while depth >= 0 && !unsafe { *reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() } {
        let d = depth as usize;
        if curi[d] > i32::from(slang.sl_ftrie.byts[arridx[d] as usize]) {
            // Done all bytes at this node, go up one level.
            slang.sl_ftrie.idxs[arridx[d] as usize] = wordcount[d];
            if d > 0 {
                wordcount[d - 1] += wordcount[d];
            }
            depth -= 1;
            // SAFETY: Periodic breakcheck upcall on the main editor thread.
            unsafe {
                line_breakcheck();
            }
        } else {
            // Do one more byte at this node.
            let mut n = arridx[d] + curi[d];
            curi[d] += 1;
            let c = slang.sl_ftrie.byts[n as usize];
            if c == 0 {
                // Sound-fold the word.
                tword[d] = 0;
                phonetic::fold(slang, &tword[..d], true, &mut tsalword);
                let sal_len = tsalword
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(tsalword.len());
                // The word count is stored in the flags and region fields.
                if wordtree::add_word_slice(
                    spin,
                    &tsalword[..sal_len],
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
                spin.arena.blocks_cnt = 0;
                // Skip over any other NUL bytes (same word with different flags).
                while n + 1 < fbyts_len && slang.sl_ftrie.byts[n as usize + 1] == 0 {
                    n += 1;
                    curi[d] += 1;
                }
            } else {
                // Normal char, go one level deeper.
                tword[d] = c;
                depth += 1;
                let d = depth as usize;
                arridx[d] = slang.sl_ftrie.idxs[n as usize];
                curi[d] = 1;
                wordcount[d] = 0;
            }
        }
    }
    // SAFETY: Static NUL-terminated format string with integer argument.
    unsafe {
        crate::spell_affix::smsg_fmt(
            0,
            c"Total number of words: %d".as_ptr().cast(),
            &[crate::spell_affix::FormatArg::Unsigned(u64::from(
                words_done,
            ))],
        );
    }
    OK
}
fn write_file(spin: &mut SpellInfo, fname: &CStr) {
    let mut msg = b"Writing suggestion file ".to_vec();
    msg.extend_from_slice(fname.to_bytes());
    msg.extend_from_slice(b"...\0");
    if let Ok(msg_cstr) = CStr::from_bytes_until_nul(&msg) {
        say(spin, msg_cstr);
    }

    let mut enc = write::SpellEncoder::new();
    // <SUGHEADER>: <fileID> <versionnr> <timestamp>
    enc.put_slice(VIMSUGMAGIC);
    enc.put_u8(VIMSUGVERSION as u8);
    // The time must match the one in the .spl file.
    enc.put_be(spin.sugtime as u64, 8);

    // <SUGWORDTREE>
    spin.memtot = 0;
    let root = spin.foldroot.and_then(|r| spin.arena.node(r).sibling);
    // Clear the index and wnode fields, count the nodes, then write them.
    sugtable::clear(&mut spin.arena, root);
    let nodecount = write::put_node_safe(None, &mut spin.arena, root, 0, 0, false);
    enc.put_be(nodecount as u64, 4);
    spin.memtot += nodecount + nodecount * 4;
    write::put_node_safe(Some(&mut enc), &mut spin.arena, root, 0, 0, false);

    // <SUGTABLE>: <sugwcount> <sugline> ...
    let buf = spin.spellbuf;
    // SAFETY: `buf` is null or a live spell suggestion buffer opened by `sugtable::make_table`.
    let wcount = unsafe {
        if buf.is_null() {
            0
        } else {
            *buf.cast::<u8>().add(8).cast::<i32>()
        }
    };
    enc.put_be(wcount as u64, 4);
    for lnum in 1..=wcount {
        // <sugline>: <sugnr> ... NUL
        // SAFETY: `buf` is a live buffer with at least `wcount` lines; `ml_get_buf` returns a NUL-terminated line.
        let line_slice = unsafe {
            let len = ml_get_buf_len(buf, lnum) + 1;
            let line = ml_get_buf(buf, lnum).cast_const();
            spin.memtot += len;
            core::slice::from_raw_parts(line, len as usize)
        };
        enc.put_slice(line_slice);
    }
    // Trailing sentinel byte.
    enc.put_u8(0);

    match write::write_bytes_to_cfile(fname, &enc.into_bytes()) {
        Ok(()) => {
            let mem_msg = format!("Estimated runtime memory use: {} bytes\0", spin.memtot);
            if let Ok(mem_cstr) = CStr::from_bytes_until_nul(mem_msg.as_bytes()) {
                say(spin, mem_cstr);
            }
        }
        Err(write::SpellFileWriteError::OpenFailed) => {
            // SAFETY: Static format string and valid `CStr` filename.
            unsafe {
                crate::spell_affix::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(fname.as_ptr().cast())],
                );
            }
        }
        Err(write::SpellFileWriteError::WriteFailed) => {
            // SAFETY: Static NUL-terminated C string passed to `emsg`.
            unsafe {
                emsg(c"E80: Error while writing".as_ptr().cast());
            }
        }
    }
}
/// Build the .sug file that goes with the spell file `wfname`.
pub fn make(spin: &mut SpellInfo, wfname: &CStr) {
    // Use the loaded language when there is one, otherwise read the .spl file back to
    // get the compressed tree of case-folded words.
    let mut free_slang = false;
    let mut slang_ptr = dictionary::first_lang_get();
    // SAFETY: Walks live `first_lang` linked list and optionally loads `.spl` via `reovim_spell_file_load`.
    unsafe {
        while !slang_ptr.is_null() {
            if same_file(wfname.as_ptr().cast(), (*slang_ptr).fname_ptr()) {
                break;
            }
            slang_ptr = (*slang_ptr).sl_next;
        }
        if slang_ptr.is_null() {
            say(spin, c"Reading back spell file...");
            slang_ptr = file_read::reovim_spell_file_load(
                wfname.as_ptr().cast_mut().cast(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
            );
            if slang_ptr.is_null() {
                return;
            }
            free_slang = true;
        }
    }

    // Clear the info in "spin" that is used.
    spin.arena.clear();
    spin.compress_cnt = 0; // don't compress
    spin.foldwcount = 0;

    // Go through the trie of good words, soundfold each word and add it to the
    // soundfold trie; then make the table that maps a soundfolded word to the words.
    say(spin, c"Performing soundfolding...");
    // SAFETY: `slang_ptr` is non-null and live for the duration of `make`.
    let slang = unsafe { &mut *slang_ptr };
    if fill_tree(spin, slang) != FAIL && sugtable::make_table(spin) != FAIL {
        let buf = spin.spellbuf;
        // SAFETY: `buf` is null or a live suggestion buffer opened by `make_table`.
        let word_count = unsafe {
            if buf.is_null() {
                0
            } else {
                *buf.cast::<u8>().add(8).cast::<i32>()
            }
        };
        // SAFETY: Static format string with integer argument.
        unsafe {
            crate::spell_affix::smsg_fmt(
                0,
                c"Number of words after soundfolding: %d".as_ptr().cast(),
                &[crate::spell_affix::FormatArg::Unsigned(word_count as u64)],
            );
        }

        // Compress the soundfold trie.
        say(spin, c"Compressing word tree...");
        let foldroot = spin.foldroot;
        wordtree::compress(spin, foldroot, c"case-folded");

        // Write the .sug file: the name is the .spl name with "pl" replaced by "ug".
        let mut fname = wfname.to_bytes().to_vec();
        if fname.len() >= 2 {
            let len = fname.len();
            fname[len - 2] = b'u';
            fname[len - 1] = b'g';
        }
        fname.push(0);
        if let Ok(sug_cstr) = CStr::from_bytes_until_nul(&fname) {
            write_file(spin, sug_cstr);
        }
    }

    if free_slang {
        // SAFETY: `slang_ptr` was freshly loaded by `reovim_spell_file_load` above.
        unsafe {
            dictionary::free(slang_ptr);
        }
    }
    spin.arena.clear();
    // SAFETY: `spin.spellbuf` is null or the suggestion buffer opened by `make_table`.
    unsafe {
        dictionary::close_buffer(spin.spellbuf);
    }
}
