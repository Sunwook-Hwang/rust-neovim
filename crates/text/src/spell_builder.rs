//! The spell file builder behind `:mkspell` and the word-list rebuild after `zg`: picks the
//! output name, reads every input, compresses the trees and writes the .spl and .sug files.
use crate::spell_affix::{
    self as affix, AffFile, OFF_SI_ASCII, OFF_SI_CLEAR_CHARTAB, OFF_SI_COMMONWORDS,
    OFF_SI_COMPFLAGS, OFF_SI_COMPPAT, OFF_SI_FOLLOWUP, OFF_SI_MAP, OFF_SI_NEWCOMPID,
    OFF_SI_NOBREAK, OFF_SI_PREFCOND, OFF_SI_PREFROOT, OFF_SI_REM_ACCENTS, OFF_SI_REP,
    OFF_SI_REPSAL, OFF_SI_SAL, strlen,
};
use crate::spell_characters as characters;
use crate::spell_commands::reload_one;
use crate::spell_sugfile as sugfile;
use crate::spell_wordfile::{
    self as wordfile, OFF_SI_REGION, OFF_SI_REGION_COUNT, OFF_SI_REGION_NAME,
};
use crate::spell_wordtree::{
    self as wordtree, Block, Node, OFF_SI_BLOCKS, OFF_SI_FOLDROOT, OFF_SI_KEEPROOT, OFF_SI_VERBOSE,
    at,
};
use crate::spell_write::{self as write, OFF_SI_ADD, OFF_SI_MEMTOT, OFF_SI_SUGTIME};
use crate::upcalls::{
    reovim_upcall_l3_emsg as emsg, reovim_upcall_l3_got_int_ptr as got_int_ptr,
    reovim_upcall_l3_os_isdir as os_isdir, reovim_upcall_l3_os_path_exists as os_path_exists,
    reovim_upcall_l3_path_tail as path_tail, reovim_upcall_l3_semsg_str as semsg_str,
    reovim_upcall_l3_semsg_u as semsg_u, reovim_upcall_l3_smsg_bytes as smsg_bytes_raw,
    reovim_upcall_l3_spell_builder_conv_none as reovim_spell_builder_conv_none,
    reovim_upcall_l3_spell_builder_conv_reset as reovim_spell_builder_conv_reset,
};
use core::{ffi::CStr, ffi::c_void, mem, ptr};
use reovim_base::{
    garray,
    hashtab::{self, HashHost},
    hashtab_retired::REOVIM_HASH_HOST,
};

#[inline]
fn hash_host() -> &'static HashHost {
    &REOVIM_HASH_HOST
}

const SPELLINFO_SIZE: usize = 736;

const MAXPATHL: usize = 4096;
const MAXREGIONS: usize = 8;
const FAIL: i32 = 0;

/// The bytes of `parts` joined into a NUL-terminated name of at most `MAXPATHL - 1` bytes.
fn name(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = parts.concat();
    out.truncate(MAXPATHL - 1);
    out.push(0);
    out
}
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}
pub unsafe fn build(
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
    added_word: bool,
) {
    unsafe {
        let arg = |i: usize| CStr::from_ptr((*fnames.add(i)).cast()).to_bytes();

        let mut storage = vec![0u64; SPELLINFO_SIZE.div_ceil(8)];
        let spin: *mut c_void = storage.as_mut_ptr().cast();
        *at::<i32>(spin, OFF_SI_VERBOSE) = i32::from(!added_word);
        *at::<i32>(spin, OFF_SI_ASCII) = i32::from(ascii);
        *at::<i32>(spin, OFF_SI_FOLLOWUP) = 1;
        *at::<i32>(spin, OFF_SI_REM_ACCENTS) = 1;
        let fromto_sz = mem::size_of::<affix::FromTo>() as i32;
        let ptr_sz = mem::size_of::<*mut u8>() as i32;
        garray::ga_init(at(spin, OFF_SI_REP), fromto_sz, 20);
        garray::ga_init(at(spin, OFF_SI_REPSAL), fromto_sz, 20);
        garray::ga_init(at(spin, OFF_SI_SAL), fromto_sz, 20);
        garray::ga_init(at(spin, OFF_SI_MAP), 1, 100);
        garray::ga_init(at(spin, OFF_SI_COMPPAT), ptr_sz, 20);
        garray::ga_init(at(spin, OFF_SI_PREFCOND), ptr_sz, 50);
        hashtab::reovim_hash_init(at(spin, OFF_SI_COMMONWORDS));
        // start compound ID at first maximum
        *at::<i32>(spin, OFF_SI_NEWCOMPID) = 127;

        // default: fnames[0] is output file, following are input files
        // When "fcount" is 1 there is only one file.
        let first_in = if fcount == 1 { 0 } else { 1 };
        let mut incount = fcount - 1;
        let mut wfname = vec![0u8];
        if fcount >= 1 {
            let out = arg(0);
            let enc: &[u8] = if ascii {
                b"ascii"
            } else {
                CStr::from_ptr(characters::encoding().cast()).to_bytes()
            };
            if fcount == 1 && out.len() > 4 && out.ends_with(b".add") {
                // For ":mkspell path/en.latin1.add" output file is "path/en.latin1.add.spl".
                incount = 1;
                wfname = name(&[out, b".spl"]);
            } else if fcount == 1 {
                // For ":mkspell path/vim" output file is "path/vim.latin1.spl".
                incount = 1;
                wfname = name(&[out, b".", enc, b".spl"]);
            } else if out.len() > 4 && out.ends_with(b".spl") {
                // Name ends in ".spl", use as the file name.
                wfname = name(&[out]);
            } else {
                // Name should be language, make the file name from it.
                wfname = name(&[out, b".", enc, b".spl"]);
            }
            let tail = CStr::from_ptr(path_tail(wfname.as_ptr()).cast()).to_bytes();
            // Check for .ascii.spl.
            if contains(tail, b".ascii.") {
                *at::<i32>(spin, OFF_SI_ASCII) = 1;
            }
            // Check for .add.spl.
            if contains(tail, b".add.") {
                *at::<i32>(spin, OFF_SI_ADD) = 1;
            }
        }
        let wf = wfname.as_ptr();

        if incount <= 0 {
            emsg(c"E474: Invalid argument".as_ptr().cast());
        } else if CStr::from_ptr(path_tail(wf).cast())
            .to_bytes()
            .contains(&b'_')
        {
            emsg(
                c"E751: Output file name must not have region name"
                    .as_ptr()
                    .cast(),
            );
        } else if incount > MAXREGIONS as i32 {
            semsg_u(
                c"E754: Only up to %d regions supported".as_ptr().cast(),
                MAXREGIONS as u64,
            );
        } else {
            let incount = incount as usize;
            // Check for overwriting before doing things that may take a lot of time.
            if !over_write && os_path_exists(wf) {
                emsg(c"E13: File exists (add ! to override)".as_ptr().cast());
                return;
            }
            if os_isdir(wf) {
                semsg_str(c"E17: \"%s\" is a directory".as_ptr().cast(), wf);
                return;
            }

            // Init the aff and dic pointers. Get the region names if there are more than 2
            // arguments.
            let mut afile: [*mut AffFile; MAXREGIONS] = [ptr::null_mut(); MAXREGIONS];
            let region_name: *mut u8 = at(spin, OFF_SI_REGION_NAME);
            for i in 0..incount {
                if incount > 1 {
                    let input = arg(first_in + i);
                    let len = input.len();
                    if strlen(path_tail(input.as_ptr())) < 5 || input[len - 3] != b'_' {
                        semsg_str(
                            c"E755: Invalid region in %s".as_ptr().cast(),
                            input.as_ptr(),
                        );
                        return;
                    }
                    *region_name.add(i * 2) = input[len - 2].to_ascii_lowercase();
                    *region_name.add(i * 2 + 1) = input[len - 1].to_ascii_lowercase();
                }
            }
            *at::<i32>(spin, OFF_SI_REGION_COUNT) = incount as i32;

            for root in [OFF_SI_FOLDROOT, OFF_SI_KEEPROOT, OFF_SI_PREFROOT] {
                *at::<*mut Node>(spin, root) =
                    wordtree::room(spin, mem::size_of::<Node>(), true).cast();
            }

            // When not producing a .add.spl file clear the character table when we encounter
            // one in the .aff file. This means we dump the current one in the .spl file if
            // the .aff file doesn't define one. That's better than guessing the contents, the
            // table will match a previously loaded spell file.
            if *at::<i32>(spin, OFF_SI_ADD) == 0 {
                *at::<i32>(spin, OFF_SI_CLEAR_CHARTAB) = 1;
            }

            // Read all the .aff and .dic files. Text is converted to 'encoding'. Words are
            // stored in the case-folded and keep-case trees.
            let mut error = false;
            for (i, slot) in afile.iter_mut().enumerate().take(incount) {
                if error {
                    break;
                }
                reovim_spell_builder_conv_none(spin);
                *at::<i32>(spin, OFF_SI_REGION) = 1 << i;
                let input = arg(first_in + i);
                let fname = name(&[input, b".aff"]);
                if os_path_exists(fname.as_ptr()) {
                    // Read the .aff file. Will init "spin->si_conv" based on the "SET" line.
                    *slot = affix::read(spin, fname.as_ptr());
                    if slot.is_null() {
                        error = true;
                    } else {
                        // Read the .dic file and store the words in the trees.
                        let fname = name(&[input, b".dic"]);
                        if wordfile::read_dic(spin, fname.as_ptr(), *slot) == FAIL {
                            error = true;
                        }
                    }
                } else if wordfile::read_words(spin, input.as_ptr()) == FAIL {
                    // No .aff file, try reading the file as a word list. Store the words in
                    // the trees.
                    error = true;
                }
                // Free any conversion stuff.
                reovim_spell_builder_conv_reset(spin);
            }

            if !(*at::<*mut u8>(spin, OFF_SI_COMPFLAGS)).is_null()
                && *at::<u8>(spin, OFF_SI_NOBREAK) != 0
            {
                {
                    let b: &[u8] = b"Warning: both compounding and NOBREAK specified";
                    smsg_bytes_raw(b.as_ptr(), b.len());
                };
            }

            if !error && !*got_int_ptr() {
                // Combine tails in the tree.
                sugfile::say(spin, c"Compressing word tree...".as_ptr().cast());
                for (root, label) in [
                    (OFF_SI_FOLDROOT, c"case-folded"),
                    (OFF_SI_KEEPROOT, c"keep-case"),
                    (OFF_SI_PREFROOT, c"prefixes"),
                ] {
                    wordtree::compress(spin, *at::<*mut Node>(spin, root), label.as_ptr().cast());
                }
            }

            if !error && !*got_int_ptr() {
                // Write the info in the spell file.
                let mut msg = b"Writing spell file ".to_vec();
                msg.extend_from_slice(CStr::from_ptr(wf.cast()).to_bytes());
                msg.extend_from_slice(b"...\0");
                sugfile::say(spin, msg.as_ptr());
                error = write::write(spin, wf) == FAIL;
                sugfile::say(spin, c"Done!".as_ptr().cast());
                let mem_msg = format!(
                    "Estimated runtime memory use: {} bytes\0",
                    *at::<i32>(spin, OFF_SI_MEMTOT)
                );
                sugfile::say(spin, mem_msg.as_ptr());
                // If the file is loaded need to reload it.
                if !error {
                    reload_one(wf, added_word);
                }
            }

            // Free the allocated memory.
            garray::ga_clear(at(spin, OFF_SI_REP));
            garray::ga_clear(at(spin, OFF_SI_REPSAL));
            garray::ga_clear(at(spin, OFF_SI_SAL));
            garray::ga_clear(at(spin, OFF_SI_MAP));
            garray::ga_clear(at(spin, OFF_SI_COMPPAT));
            garray::ga_clear(at(spin, OFF_SI_PREFCOND));
            hashtab::reovim_hash_clear_all(
                at(spin, OFF_SI_COMMONWORDS),
                0,
                hash_host() as *const _,
            );
            // Free the .aff file structures.
            for slot in afile.iter().take(incount) {
                if !slot.is_null() {
                    affix::free_aff(*slot);
                }
            }
            // Free all the bits and pieces at once.
            wordtree::reovim_spell_tree_free_blocks(*at::<*mut Block>(spin, OFF_SI_BLOCKS));

            // If there is soundfolding info and no NOSUGFILE item create the .sug file with
            // the soundfolded word trie.
            if *at::<i64>(spin, OFF_SI_SUGTIME) != 0 && !error && !*got_int_ptr() {
                sugfile::make(spin, wf);
            }
        }
    }
}
/// # Safety
/// `fnames` holds `fcount` NUL-terminated names.
pub unsafe extern "C-unwind" fn reovim_spell_build(
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
    added_word: bool,
) {
    unsafe { build(fcount, fnames, ascii, over_write, added_word) }
}
