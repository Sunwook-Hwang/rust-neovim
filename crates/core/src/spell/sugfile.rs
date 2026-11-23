//! Builder and writer of the suggestion (.sug) file: the sound-folded word tree and the
//! word-number table. Everything lives in Native-visible structures.
use super::affix::strlen;
use super::models::Slang;
use super::sugtable::{self, SugTableHost};
use super::wordtree::{self, Block, Node, at};
use super::write::{self, WriteHost};
use core::{ffi::c_void, mem, ptr};

const MAXWLEN: usize = 254;
const MAXPATHL: usize = 4096;
const OK: i32 = 1;
const FAIL: i32 = 0;
const EOF: i32 = -1;
const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;

#[repr(C)]
pub struct SugFileHost {
    pub write: *const WriteHost,
    pub table: *const SugTableHost,
    pub line_count: unsafe extern "C" fn(*mut c_void) -> i32,
    pub line: unsafe extern "C" fn(*mut c_void, i32, *mut i32) -> *const u8,
    pub verbose_enter: unsafe extern "C" fn(),
    pub verbose_leave: unsafe extern "C" fn(),
    pub say: unsafe extern "C-unwind" fn(*const u8),
}
unsafe extern "C" {
    fn fputc(c: i32, fd: *mut c_void) -> i32;
    fn fwrite(p: *const c_void, size: usize, count: usize, fd: *mut c_void) -> usize;
    fn fclose(fd: *mut c_void) -> i32;
}
unsafe fn tree(h: &SugFileHost) -> &wordtree::WordTreeHost {
    unsafe { &*(*(*(*h.write).words).affix).tree }
}
pub(super) unsafe fn say(h: &SugFileHost, spin: *const c_void, text: *const u8) {
    unsafe {
        let t = tree(h);
        let verbose = *at::<i32>(spin.cast_mut(), t.verbose_flag) != 0;
        if verbose || *t.verbose > 2 {
            if !verbose {
                (h.verbose_enter)();
            }
            (h.say)(text);
            if !verbose {
                (h.verbose_leave)();
            }
        }
    }
}
/// Build the sound-folded trie of every word in `slang`.
unsafe fn fill_tree(h: &SugFileHost, spin: *mut c_void, slang: *mut Slang) -> i32 {
    unsafe {
        let t = tree(h);
        let dict = (*(*t.read).language).dictionary;
        let mut arridx = [0i32; MAXWLEN];
        let mut curi = [0i32; MAXWLEN];
        let mut tword = [0u8; MAXWLEN];
        let mut tsalword = [0u8; MAXWLEN];
        let mut words_done = 0u32;
        let mut wordcount = [0i32; MAXWLEN];

        // The trie gets the soundfolded words; the word number is kept in the flags and
        // region fields, and every word gets its own node.
        let root: *mut Node = wordtree::room(t, spin, mem::size_of::<Node>(), true).cast();
        *at::<*mut Node>(spin, t.foldroot) = root;
        *at::<i32>(spin, t.sugtree) = 1;

        // Go through the whole case-folded tree, soundfold each word and put it in the trie.
        let byts = (*slang).sl_fbyts;
        let idxs = (*slang).sl_fidxs;
        if byts.is_null() || idxs.is_null() {
            return FAIL;
        }
        curi[0] = 1;
        let mut depth = 0isize;
        while depth >= 0 && !*t.got_int {
            let d = depth as usize;
            if curi[d] > i32::from(*byts.add(arridx[d] as usize)) {
                // Done all bytes at this node, go up one level.
                *idxs.add(arridx[d] as usize) = wordcount[d];
                if d > 0 {
                    wordcount[d - 1] += wordcount[d];
                }
                depth -= 1;
                crate::input::os::reovim_line_breakcheck(crate::runtime::os_input_host());
            } else {
                // Do one more byte at this node.
                let mut n = arridx[d] + curi[d];
                curi[d] += 1;
                let c = *byts.add(n as usize);
                if c == 0 {
                    // Sound-fold the word.
                    tword[d] = 0;
                    super::phonetic::reovim_spell_phonetic_fold(
                        slang,
                        tword.as_mut_ptr(),
                        true,
                        tsalword.as_mut_ptr(),
                        dict,
                    );
                    // The word count is stored in the flags and region fields.
                    if wordtree::add_word(
                        t,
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
                    *at::<i32>(spin, t.blocks_cnt) = 0;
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
        crate::message::smsg_fmt(
            0,
            c"Total number of words: %d".as_ptr().cast(),
            &[crate::message::FormatArg::Unsigned(u64::from(words_done))],
        );
        OK
    }
}
unsafe fn write_file(h: &SugFileHost, spin: *mut c_void, fname: *const u8) {
    unsafe {
        let w = &*h.write;
        let t = tree(h);
        let fd = crate::filesystem::reovim_os_fopen(fname, c"w".as_ptr().cast());
        if fd.is_null() {
            crate::message::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(fname)],
            );
            return;
        }
        let mut msg = b"Writing suggestion file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        say(h, spin, msg.as_ptr());

        'body: {
            // <SUGHEADER>: <fileID> <versionnr> <timestamp>
            if fwrite(VIMSUGMAGIC.as_ptr().cast(), VIMSUGMAGIC.len(), 1, fd) != 1 {
                crate::message::emsg(c"E80: Error while writing".as_ptr().cast());
                break 'body;
            }
            fputc(VIMSUGVERSION, fd);
            // The time must match the one in the .spl file.
            write::put_bytes(fd, *at::<i64>(spin, w.sugtime) as u64, 8);

            // <SUGWORDTREE>
            let memtot: *mut i32 = at(spin, w.memtot);
            *memtot = 0;
            let root = (**at::<*mut Node>(spin, t.foldroot)).sibling;
            // Clear the index and wnode fields, count the nodes, then write them.
            sugtable::clear(root);
            let nodecount = write::put_node(w, ptr::null_mut(), root, 0, 0, false);
            write::put_bytes(fd, nodecount as u64, 4);
            *memtot += nodecount + nodecount * 4;
            write::put_node(w, fd, root, 0, 0, false);

            // <SUGTABLE>: <sugwcount> <sugline> ...
            let buf = *at::<*mut c_void>(spin, (*h.table).spellbuf);
            let wcount = (h.line_count)(buf);
            write::put_bytes(fd, wcount as u64, 4);
            for lnum in 1..=wcount {
                // <sugline>: <sugnr> ... NUL
                let mut len = 0i32;
                let line = (h.line)(buf, lnum, &mut len);
                len += 1;
                if fwrite(line.cast(), len as usize, 1, fd) == 0 {
                    crate::message::emsg(c"E80: Error while writing".as_ptr().cast());
                    break 'body;
                }
                *memtot += len;
            }

            // Write another byte to check for errors.
            if fputc(0, fd) == EOF {
                crate::message::emsg(c"E80: Error while writing".as_ptr().cast());
            }
            let mem_msg = format!("Estimated runtime memory use: {} bytes\0", *memtot);
            say(h, spin, mem_msg.as_ptr());
        }
        fclose(fd);
    }
}
/// Build the .sug file that goes with the spell file `wfname`.
pub(super) unsafe fn make(h: &SugFileHost, spin: *mut c_void, wfname: *const u8) {
    unsafe {
        let t = tree(h);
        let dict = (*(*t.read).language).dictionary;
        // Use the loaded language when there is one, otherwise read the .spl file back to
        // get the compressed tree of case-folded words.
        let mut free_slang = false;
        let mut slang = *(*dict).first_language;
        while !slang.is_null() {
            if super::language::same_file(wfname, (*slang).sl_fname) {
                break;
            }
            slang = (*slang).sl_next;
        }
        if slang.is_null() {
            say(h, spin, c"Reading back spell file...".as_ptr().cast());
            slang = super::file_read::reovim_spell_file_load(
                wfname.cast_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                t.read,
            );
            if slang.is_null() {
                return;
            }
            free_slang = true;
        }

        // Clear the info in "spin" that is used.
        *at::<*mut Block>(spin, t.blocks) = ptr::null_mut();
        *at::<i32>(spin, t.blocks_cnt) = 0;
        *at::<i32>(spin, t.compress_cnt) = 0; // don't compress
        *at::<i32>(spin, t.free_count) = 0;
        *at::<*mut Node>(spin, t.first_free) = ptr::null_mut();
        *at::<i32>(spin, t.foldwcount) = 0;

        // Go through the trie of good words, soundfold each word and add it to the
        // soundfold trie; then make the table that maps a soundfolded word to the words.
        say(h, spin, c"Performing soundfolding...".as_ptr().cast());
        if fill_tree(h, spin, slang) != FAIL && sugtable::make_table(&*h.table, spin) != FAIL {
            let buf = *at::<*mut c_void>(spin, (*h.table).spellbuf);
            crate::message::smsg_fmt(
                0,
                c"Number of words after soundfolding: %d".as_ptr().cast(),
                &[crate::message::FormatArg::Unsigned(
                    (h.line_count)(buf) as u64
                )],
            );

            // Compress the soundfold trie.
            say(h, spin, c"Compressing word tree...".as_ptr().cast());
            wordtree::compress(
                t,
                spin,
                *at::<*mut Node>(spin, t.foldroot),
                c"case-folded".as_ptr().cast(),
            );

            // Write the .sug file: the name is the .spl name with "pl" replaced by "ug".
            let mut fname = [0u8; MAXPATHL];
            let len = strlen(wfname).min(MAXPATHL - 1);
            ptr::copy_nonoverlapping(wfname, fname.as_mut_ptr(), len);
            fname[len - 2] = b'u';
            fname[len - 1] = b'g';
            write_file(h, spin, fname.as_ptr());
        }

        if free_slang {
            super::dictionary::reovim_spell_dictionary_free(slang, dict);
        }
        wordtree::reovim_spell_tree_free_blocks(*at::<*mut Block>(spin, t.blocks), t);
        super::dictionary::reovim_spell_dictionary_close(
            *at::<*mut c_void>(spin, (*h.table).spellbuf),
            dict,
        );
    }
}

/// # Safety
/// Arguments and Host satisfy the pinned Native suggestion-file builder contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_make(
    spin: *mut c_void,
    wfname: *const u8,
    host: *const SugFileHost,
) {
    unsafe { make(&*host, spin, wfname) }
}
/// # Safety
/// `slang` is a loaded language and `spin` a live `spellinfo_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_fill_tree(
    spin: *mut c_void,
    slang: *mut Slang,
    host: *const SugFileHost,
) -> i32 {
    unsafe { fill_tree(&*host, spin, slang) }
}
/// # Safety
/// `spin` holds the sound-folded tree and the word-number table.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_write(
    spin: *mut c_void,
    fname: *const u8,
    host: *const SugFileHost,
) {
    unsafe { write_file(&*host, spin, fname) }
}
/// # Safety
/// `spin` is a live `spellinfo_T` and `text` a NUL-terminated message.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugfile_say(
    spin: *const c_void,
    text: *const u8,
    host: *const SugFileHost,
) {
    unsafe { say(&*host, spin, text) }
}
