//! The spell file builder behind `:mkspell` and the word-list rebuild after `zg`: picks the
//! output name, reads every input, compresses the trees and writes the .spl and .sug files.
use super::affix::{self, AffFile, strlen};
use super::commands::{self, CommandHost};
use super::sugfile::{self, SugFileHost};
use super::wordfile;
use super::wordtree::{self, Block, Node, at};
use super::write;
use core::{ffi::CStr, ffi::c_void, mem, ptr};

const MAXPATHL: usize = 4096;
const MAXREGIONS: usize = 8;
const FAIL: i32 = 0;

const M_INVARG: i32 = 1;
const M_REGION_IN_NAME: i32 = 2;
const M_TOO_MANY_REGIONS: i32 = 3;
const M_EXISTS: i32 = 4;
const M_IS_DIR: i32 = 5;
const M_INVALID_REGION: i32 = 6;
const M_NOBREAK_WARNING: i32 = 7;
const M_COMPRESSING: i32 = 8;
const M_WRITING: i32 = 9;
const M_DONE: i32 = 10;
const M_MEMORY: i32 = 11;

#[repr(C)]
pub struct BuilderHost {
    pub sugfile: *const SugFileHost,
    pub command: *const CommandHost,
    pub spin_size: usize,
    pub init: unsafe extern "C" fn(*mut c_void),
    pub finish: unsafe extern "C" fn(*mut c_void),
    pub conv_none: unsafe extern "C" fn(*mut c_void),
    pub conv_reset: unsafe extern "C" fn(*mut c_void),
    /// `(kind, spin, text)`
    pub message: unsafe extern "C-unwind" fn(i32, *mut c_void, *const u8),
    pub enc: unsafe extern "C" fn() -> *const u8,
    pub tail: unsafe extern "C" fn(*const u8) -> *const u8,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub isdir: unsafe extern "C" fn(*const u8) -> bool,
}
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
pub(super) unsafe fn build(
    h: &BuilderHost,
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
    added_word: bool,
) {
    unsafe {
        let sug = &*h.sugfile;
        let w = &*sug.write;
        let words = &*w.words;
        let aff = &*words.affix;
        let t = &*aff.tree;
        let arg = |i: usize| CStr::from_ptr((*fnames.add(i)).cast()).to_bytes();

        let mut storage = vec![0u64; h.spin_size.div_ceil(8)];
        let spin: *mut c_void = storage.as_mut_ptr().cast();
        *at::<i32>(spin, t.verbose_flag) = i32::from(!added_word);
        *at::<i32>(spin, aff.ascii) = i32::from(ascii);
        *at::<i32>(spin, aff.followup) = 1;
        *at::<i32>(spin, aff.rem_accents) = 1;
        (h.init)(spin);
        // start compound ID at first maximum
        *at::<i32>(spin, aff.newcompid) = 127;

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
                CStr::from_ptr((h.enc)().cast()).to_bytes()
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
            let tail = CStr::from_ptr((h.tail)(wfname.as_ptr()).cast()).to_bytes();
            // Check for .ascii.spl.
            if contains(tail, b".ascii.") {
                *at::<i32>(spin, aff.ascii) = 1;
            }
            // Check for .add.spl.
            if contains(tail, b".add.") {
                *at::<i32>(spin, w.add) = 1;
            }
        }
        let wf = wfname.as_ptr();

        if incount <= 0 {
            (h.message)(M_INVARG, spin, ptr::null()); // need at least output and input names
        } else if CStr::from_ptr((h.tail)(wf).cast())
            .to_bytes()
            .contains(&b'_')
        {
            (h.message)(M_REGION_IN_NAME, spin, ptr::null());
        } else if incount > MAXREGIONS as i32 {
            (h.message)(M_TOO_MANY_REGIONS, spin, ptr::null());
        } else {
            let incount = incount as usize;
            // Check for overwriting before doing things that may take a lot of time.
            if !over_write && (h.exists)(wf) {
                (h.message)(M_EXISTS, spin, ptr::null());
                return;
            }
            if (h.isdir)(wf) {
                (h.message)(M_IS_DIR, spin, wf);
                return;
            }

            // Init the aff and dic pointers. Get the region names if there are more than 2
            // arguments.
            let mut afile: [*mut AffFile; MAXREGIONS] = [ptr::null_mut(); MAXREGIONS];
            let region_name: *mut u8 = at(spin, words.region_name);
            for i in 0..incount {
                if incount > 1 {
                    let input = arg(first_in + i);
                    let len = input.len();
                    if strlen((h.tail)(input.as_ptr())) < 5 || input[len - 3] != b'_' {
                        (h.message)(M_INVALID_REGION, spin, input.as_ptr());
                        return;
                    }
                    *region_name.add(i * 2) = input[len - 2].to_ascii_lowercase();
                    *region_name.add(i * 2 + 1) = input[len - 1].to_ascii_lowercase();
                }
            }
            *at::<i32>(spin, words.region_count) = incount as i32;

            for root in [t.foldroot, t.keeproot, aff.prefroot] {
                *at::<*mut Node>(spin, root) =
                    wordtree::room(t, spin, mem::size_of::<Node>(), true).cast();
            }

            // When not producing a .add.spl file clear the character table when we encounter
            // one in the .aff file. This means we dump the current one in the .spl file if
            // the .aff file doesn't define one. That's better than guessing the contents, the
            // table will match a previously loaded spell file.
            if *at::<i32>(spin, w.add) == 0 {
                *at::<i32>(spin, aff.clear_chartab) = 1;
            }

            // Read all the .aff and .dic files. Text is converted to 'encoding'. Words are
            // stored in the case-folded and keep-case trees.
            let mut error = false;
            for (i, slot) in afile.iter_mut().enumerate().take(incount) {
                if error {
                    break;
                }
                (h.conv_none)(spin);
                *at::<i32>(spin, words.region) = 1 << i;
                let input = arg(first_in + i);
                let fname = name(&[input, b".aff"]);
                if (h.exists)(fname.as_ptr()) {
                    // Read the .aff file. Will init "spin->si_conv" based on the "SET" line.
                    *slot = affix::read(aff, spin, fname.as_ptr());
                    if slot.is_null() {
                        error = true;
                    } else {
                        // Read the .dic file and store the words in the trees.
                        let fname = name(&[input, b".dic"]);
                        if wordfile::read_dic(words, spin, fname.as_ptr(), *slot) == FAIL {
                            error = true;
                        }
                    }
                } else if wordfile::read_words(words, spin, input.as_ptr()) == FAIL {
                    // No .aff file, try reading the file as a word list. Store the words in
                    // the trees.
                    error = true;
                }
                // Free any conversion stuff.
                (h.conv_reset)(spin);
            }

            if !(*at::<*mut u8>(spin, aff.compflags)).is_null() && *at::<u8>(spin, aff.nobreak) != 0
            {
                (h.message)(M_NOBREAK_WARNING, spin, ptr::null());
            }

            if !error && !*t.got_int {
                // Combine tails in the tree.
                (h.message)(M_COMPRESSING, spin, ptr::null());
                for (root, label) in [
                    (t.foldroot, c"case-folded"),
                    (t.keeproot, c"keep-case"),
                    (aff.prefroot, c"prefixes"),
                ] {
                    wordtree::compress(
                        t,
                        spin,
                        *at::<*mut Node>(spin, root),
                        label.as_ptr().cast(),
                    );
                }
            }

            if !error && !*t.got_int {
                // Write the info in the spell file.
                (h.message)(M_WRITING, spin, wf);
                error = write::write(w, spin, wf) == FAIL;
                (h.message)(M_DONE, spin, ptr::null());
                (h.message)(M_MEMORY, spin, ptr::null());
                // If the file is loaded need to reload it.
                if !error {
                    commands::reload_one(&*h.command, wf, added_word);
                }
            }

            // Free the allocated memory.
            (h.finish)(spin);
            // Free the .aff file structures.
            for slot in afile.iter().take(incount) {
                if !slot.is_null() {
                    affix::free_aff(aff, *slot);
                }
            }
            // Free all the bits and pieces at once.
            wordtree::reovim_spell_tree_free_blocks(*at::<*mut Block>(spin, t.blocks), t);

            // If there is soundfolding info and no NOSUGFILE item create the .sug file with
            // the soundfolded word trie.
            if *at::<i64>(spin, w.sugtime) != 0 && !error && !*t.got_int {
                sugfile::make(sug, spin, wf);
            }
        }
    }
}
/// # Safety
/// `fnames` holds `fcount` NUL-terminated names and Host is the Native builder Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_build(
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
    added_word: bool,
    host: *const BuilderHost,
) {
    unsafe { build(&*host, fcount, fnames, ascii, over_write, added_word) }
}
