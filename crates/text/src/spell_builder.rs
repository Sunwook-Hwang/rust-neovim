//! The spell file builder behind `:mkspell` and the word-list rebuild after `zg`: picks the
//! output name, reads every input, compresses the trees and writes the .spl and .sug files.
use crate::spell_affix::{self as affix, AffFile, strlen};
use crate::spell_characters as characters;
use crate::spell_commands::reload_one;
use crate::spell_models::SpellInfo;
use crate::spell_sugfile as sugfile;
use crate::spell_wordfile as wordfile;
use crate::spell_wordtree as wordtree;
use crate::spell_write as write;
use crate::upcalls::{
    reovim_upcall_l3_os_isdir as os_isdir, reovim_upcall_l3_os_path_exists as os_path_exists,
    reovim_upcall_l3_smsg_bytes as smsg_bytes_raw,
    reovim_upcall_l3_spell_builder_conv_reset as reovim_spell_builder_conv_reset,
};
use core::ffi::CStr;
use reovim_base::paths::path_tail_cstr as path_tail;
use reovim_base::upcalls::emsg_cstr as emsg;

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
pub fn build(fnames: &[&CStr], ascii: bool, over_write: bool, added_word: bool) {
    let fcount = fnames.len();
    let mut spin = SpellInfo::new(!added_word, ascii);

    // default: fnames[0] is output file, following are input files
    // When "fcount" is 1 there is only one file.
    let first_in = if fcount == 1 { 0 } else { 1 };
    let mut incount = fcount as isize - 1;
    let mut wfname = vec![0u8];
    // SAFETY: Global encoding pointer and `path_tail` / `emsg` / filesystem upcalls run on the main thread.
    unsafe {
        if fcount >= 1 {
            let out = fnames[0].to_bytes();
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
                spin.ascii = true;
            }
            // Check for .add.spl.
            if contains(tail, b".add.") {
                spin.add = true;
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
        } else if incount > MAXREGIONS as isize {
            crate::spell_affix::semsg_fmt(
                c"E754: Only up to %d regions supported".as_ptr().cast(),
                &[crate::spell_affix::FormatArg::Unsigned(MAXREGIONS as u64)],
            );
        } else {
            let incount = incount as usize;
            // Check for overwriting before doing things that may take a lot of time.
            if !over_write && os_path_exists(wf) {
                emsg(c"E13: File exists (add ! to override)".as_ptr().cast());
                return;
            }
            if os_isdir(wf) {
                crate::spell_affix::semsg_fmt(
                    c"E17: \"%s\" is a directory".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(wf)],
                );
                return;
            }

            // Init the aff and dic pointers. Get the region names if there are more than 2
            // arguments.
            let mut afile: Vec<Option<Box<AffFile>>> = (0..incount).map(|_| None).collect();
            for i in 0..incount {
                if incount > 1 {
                    let input_cstr = fnames[first_in + i];
                    let input = input_cstr.to_bytes();
                    let len = input.len();
                    if strlen(path_tail(input_cstr.as_ptr().cast())) < 5 || input[len - 3] != b'_' {
                        crate::spell_affix::semsg_fmt(
                            c"E755: Invalid region in %s".as_ptr().cast(),
                            &[crate::spell_affix::FormatArg::Str(
                                input_cstr.as_ptr().cast(),
                            )],
                        );
                        return;
                    }
                    spin.region_name[i * 2] = input[len - 2].to_ascii_lowercase();
                    spin.region_name[i * 2 + 1] = input[len - 1].to_ascii_lowercase();
                }
            }
            spin.region_count = incount as i32;

            spin.foldroot = Some(spin.arena.alloc_node());
            spin.keeproot = Some(spin.arena.alloc_node());
            spin.prefroot = Some(spin.arena.alloc_node());

            // When not producing a .add.spl file clear the character table when we encounter
            // one in the .aff file. This means we dump the current one in the .spl file if
            // the .aff file doesn't define one. That's better than guessing the contents, the
            // table will match a previously loaded spell file.
            if !spin.add {
                spin.clear_chartab = true;
            }

            // Read all the .aff and .dic files. Text is converted to 'encoding'. Words are
            // stored in the case-folded and keep-case trees.
            let mut error = false;
            for (i, slot) in afile.iter_mut().enumerate().take(incount) {
                if error {
                    break;
                }
                spin.conv_slot.conv_kind = 0;
                spin.region = 1 << i;
                let input_cstr = fnames[first_in + i];
                let input = input_cstr.to_bytes();
                let fname = name(&[input, b".aff"]);
                if os_path_exists(fname.as_ptr()) {
                    // Read the .aff file. Will init "spin->si_conv" based on the "SET" line.
                    let aff_cstr = CStr::from_bytes_until_nul(&fname)
                        .expect("name() always terminates with NUL");
                    *slot = affix::read(&mut spin, aff_cstr);
                    if let Some(aff) = slot.as_deref() {
                        // Read the .dic file and store the words in the trees.
                        let fname = name(&[input, b".dic"]);
                        let fname_cstr = CStr::from_bytes_until_nul(&fname)
                            .expect("name() always terminates with NUL");
                        if wordfile::read_dic(&mut spin, fname_cstr, aff) == FAIL {
                            error = true;
                        }
                    } else {
                        error = true;
                    }
                } else if wordfile::read_words(&mut spin, input_cstr) == FAIL {
                    // No .aff file, try reading the file as a word list. Store the words in
                    // the trees.
                    error = true;
                }
                // Free any conversion stuff.
                reovim_spell_builder_conv_reset(spin.conv_slot.as_spin_ptr());
            }

            if spin.compflags.is_some() && spin.nobreak {
                {
                    let b: &[u8] = b"Warning: both compounding and NOBREAK specified";
                    smsg_bytes_raw(b.as_ptr(), b.len());
                };
            }

            if !error && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                // Combine tails in the tree.
                sugfile::say(&spin, c"Compressing word tree...");
                for (root, label) in [
                    (spin.foldroot, c"case-folded"),
                    (spin.keeproot, c"keep-case"),
                    (spin.prefroot, c"prefixes"),
                ] {
                    wordtree::compress(&mut spin, root, label);
                }
            }

            if !error && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                // Write the info in the spell file.
                let wf_cstr = CStr::from_ptr(wf.cast());
                let mut msg = b"Writing spell file ".to_vec();
                msg.extend_from_slice(wf_cstr.to_bytes());
                msg.extend_from_slice(b"...\0");
                if let Ok(msg_cstr) = CStr::from_bytes_until_nul(&msg) {
                    sugfile::say(&spin, msg_cstr);
                }
                error = write::write(&mut spin, wf_cstr) == FAIL;
                sugfile::say(&spin, c"Done!");
                let mem_msg = format!("Estimated runtime memory use: {} bytes\0", spin.memtot);
                if let Ok(mem_cstr) = CStr::from_bytes_until_nul(mem_msg.as_bytes()) {
                    sugfile::say(&spin, mem_cstr);
                }
                // If the file is loaded need to reload it.
                if !error {
                    reload_one(wf_cstr, added_word);
                }
            }

            // Drop the .aff file structures (frees compiled regexes and enc strings).
            drop(afile);
            // Free all the wordtree nodes/strings at once.
            spin.arena.clear();

            // If there is soundfolding info and no NOSUGFILE item create the .sug file with
            // the soundfolded word trie.
            if spin.sugtime != 0
                && !error
                && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
            {
                let wf_cstr = CStr::from_ptr(wf.cast());
                sugfile::make(&mut spin, wf_cstr);
            }
        }
    }
}
