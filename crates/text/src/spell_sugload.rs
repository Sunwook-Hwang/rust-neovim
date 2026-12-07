//! Loader of the suggestion (.sug) files that go with the languages of the current window.
use crate::spell_characters::{self as characters, OFF_B_LANGP};
use crate::spell_dictionary as dictionary;
use crate::spell_file_read::{self as file_read, Reader};
use crate::spell_models::{Language, Slang};
use crate::spell_sugtable as sugtable;
use crate::upcalls::{
    reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_spell_sugtable_append as reovim_spell_sugtable_append,
};
use core::ptr;
use reovim_base::upcalls::path_fnamecmp as fnamecmp;
use reovim_base::{garray::GArray, libc_ext::fclose};

const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;
const M_NOT_SUG: i32 = 1;
const M_OLD: i32 = 2;
const M_NEWER: i32 = 3;
const M_MISMATCH: i32 = 4;
const M_READ_ERROR: i32 = 5;

/// Read one .sug file into `slang`; returns the message kind of the failure, if any.
unsafe fn read(slang: *mut Slang, r: &mut Reader) -> Option<i32> {
    unsafe {
        // <SUGHEADER>: <fileID> <versionnr> <timestamp>
        let mut magic = [0u8; 6];
        for b in &mut magic {
            *b = r.byte() as u8;
        }
        if magic != *VIMSUGMAGIC {
            return Some(M_NOT_SUG);
        }
        let c = r.byte();
        if c < VIMSUGVERSION {
            return Some(M_OLD);
        } else if c > VIMSUGVERSION {
            return Some(M_NEWER);
        }
        // The timestamp must match the one in the .spl file.
        if r.get8ctime() != (*slang).sl_sugtime {
            return Some(M_MISMATCH);
        }
        // <SUGWORDTREE>: <wordtree>
        if file_read::tree(
            r,
            &mut (*slang).sl_sbyts,
            &mut (*slang).sl_sbyts_len,
            &mut (*slang).sl_sidxs,
            false,
            0,
        ) != 0
        {
            return Some(M_READ_ERROR);
        }
        // <SUGTABLE>: <sugwcount> <sugline> ...
        // The table is kept in a buffer without a swap file: it is rarely used and large.
        (*slang).sl_sugbuf = dictionary::reovim_spell_dictionary_open();
        let wcount = r.get4c();
        if wcount < 0 {
            return Some(M_READ_ERROR);
        }
        // Read all the wordnr lists into the buffer, one NUL-terminated list per line.
        let mut line: Vec<u8> = Vec::with_capacity(100);
        for wordnr in 0..wcount {
            let Some(list) = r.nul_terminated() else {
                return Some(M_READ_ERROR);
            };
            line.clear();
            line.extend_from_slice(list);
            if reovim_spell_sugtable_append(
                (*slang).sl_sugbuf,
                wordnr,
                line.as_mut_ptr(),
                line.len() as i32,
            ) {
                return Some(M_READ_ERROR);
            }
        }
        // Count the words in the trees, needed to turn a word number into a word.
        sugtable::count_words((*slang).sl_fbyts, (*slang).sl_fbyts_len, (*slang).sl_fidxs);
        sugtable::count_words((*slang).sl_sbyts, (*slang).sl_sbyts_len, (*slang).sl_sidxs);
        None
    }
}
pub unsafe fn load() {
    unsafe {
        let syn = characters::syntax(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        );
        let langp = &*syn.cast::<u8>().add(OFF_B_LANGP).cast::<GArray>();
        // Do this for all languages that support sound folding.
        for lpi in 0..langp.len {
            let slang = (*langp.data.cast::<Language>().add(lpi as usize)).lp_slang;
            if (*slang).sl_sugtime == 0 || (*slang).sl_sugloaded {
                continue;
            }
            // Change ".spl" to ".sug" and open the file. When the file isn't found silently
            // skip it. Do set "sl_sugloaded" so that we don't try again and again.
            (*slang).sl_sugloaded = true;
            let fname_bytes = core::ffi::CStr::from_ptr((*slang).sl_fname.cast()).to_bytes();
            let Some(dot_idx) = fname_bytes.iter().rposition(|&b| b == b'.') else {
                continue;
            };
            let dotp = (*slang).sl_fname.add(dot_idx);
            if fnamecmp(dotp, c".spl".as_ptr().cast()) != 0 {
                continue;
            }
            ptr::copy_nonoverlapping(c".sug".as_ptr().cast(), dotp, 5);
            let fd = os_fopen((*slang).sl_fname, c"r".as_ptr().cast());
            if !fd.is_null() {
                if let Some(kind) = read(slang, &mut Reader::read_all(fd)) {
                    let fmt = match kind {
                        M_NOT_SUG => c"E778: This does not look like a .sug file: %s",
                        M_OLD => c"E779: Old .sug file, needs to be updated: %s",
                        M_NEWER => c"E780: .sug file is for newer version of Vim: %s",
                        M_MISMATCH => c"E781: .sug file doesn't match .spl file: %s",
                        _ => c"E782: Error while reading .sug file: %s",
                    };
                    crate::spell_affix::semsg_fmt(
                        fmt.as_ptr().cast(),
                        &[crate::spell_affix::FormatArg::Str((*slang).sl_fname)],
                    );
                    if kind == M_READ_ERROR {
                        dictionary::reovim_spell_dictionary_suggestion_clear(slang);
                    }
                }
                fclose(fd);
            }
            ptr::copy_nonoverlapping(c".spl".as_ptr().cast(), dotp, 5);
        }
    }
}
/// # Safety
/// Current window and loaded languages satisfy the suggestion loader contract.
pub use load as reovim_spell_sugload_files;
