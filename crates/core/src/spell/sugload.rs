//! Loader of the suggestion (.sug) files that go with the languages of the current window.
use super::models::Slang;
use super::sugtable::{self, SugTableHost};
use core::{ffi::c_void, ptr};

const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;
const M_NOT_SUG: i32 = 1;
const M_OLD: i32 = 2;
const M_NEWER: i32 = 3;
const M_MISMATCH: i32 = 4;
const M_READ_ERROR: i32 = 5;

#[repr(C)]
pub struct SugLoadHost {
    pub table: *const SugTableHost,
}
unsafe extern "C" {
    fn getc(fd: *mut c_void) -> i32;
    fn fclose(fd: *mut c_void) -> i32;
    fn strrchr(s: *const u8, c: i32) -> *mut u8;
}
/// Read one .sug file into `slang`; returns the message kind of the failure, if any.
unsafe fn read(h: &SugLoadHost, slang: *mut Slang, fd: *mut c_void) -> Option<i32> {
    unsafe {
        // <SUGHEADER>: <fileID> <versionnr> <timestamp>
        let mut magic = [0u8; 6];
        for b in &mut magic {
            *b = getc(fd) as u8;
        }
        if magic != *VIMSUGMAGIC {
            return Some(M_NOT_SUG);
        }
        let c = getc(fd);
        if c < VIMSUGVERSION {
            return Some(M_OLD);
        } else if c > VIMSUGVERSION {
            return Some(M_NEWER);
        }
        // The timestamp must match the one in the .spl file.
        if super::file_read::get8ctime(fd) != (*slang).sl_sugtime {
            return Some(M_MISMATCH);
        }
        // <SUGWORDTREE>: <wordtree>
        let read_host = (*(*(*h.table).affix).tree).read;
        let dict = (*(*read_host).language).dictionary;
        if super::file_read::reovim_spell_file_tree(
            fd,
            &mut (*slang).sl_sbyts,
            &mut (*slang).sl_sbyts_len,
            &mut (*slang).sl_sidxs,
            false,
            0,
            read_host,
        ) != 0
        {
            return Some(M_READ_ERROR);
        }
        // <SUGTABLE>: <sugwcount> <sugline> ...
        // The table is kept in a buffer without a swap file: it is rarely used and large.
        (*slang).sl_sugbuf = super::dictionary::reovim_spell_dictionary_open(dict);
        let wcount = super::file_read::get4c(fd);
        if wcount < 0 {
            return Some(M_READ_ERROR);
        }
        // Read all the wordnr lists into the buffer, one NUL-terminated list per line.
        let mut line: Vec<u8> = Vec::with_capacity(100);
        for wordnr in 0..wcount {
            line.clear();
            loop {
                let c = getc(fd);
                if c < 0 {
                    return Some(M_READ_ERROR);
                }
                line.push(c as u8);
                if c == 0 {
                    break;
                }
            }
            if ((*h.table).append)(
                (*slang).sl_sugbuf,
                wordnr,
                line.as_mut_ptr(),
                line.len() as i32,
            ) {
                return Some(M_READ_ERROR);
            }
        }
        // Count the words in the trees, needed to turn a word number into a word.
        let table = &*h.table;
        sugtable::count_words(
            table,
            (*slang).sl_fbyts,
            (*slang).sl_fbyts_len,
            (*slang).sl_fidxs,
        );
        sugtable::count_words(
            table,
            (*slang).sl_sbyts,
            (*slang).sl_sbyts_len,
            (*slang).sl_sidxs,
        );
        None
    }
}
unsafe fn load(h: &SugLoadHost) {
    unsafe {
        let dict = (*(*(*(*(*h.table).affix).tree).read).language).dictionary;
        let chars = &*(*dict).characters;
        let syn = super::characters::syntax(chars, *chars.window);
        let langp = &*syn
            .cast::<u8>()
            .add(chars.offsets[3])
            .cast::<crate::garray::GArray>();
        // Do this for all languages that support sound folding.
        for lpi in 0..langp.len {
            let slang = (*langp
                .data
                .cast::<super::models::Language>()
                .add(lpi as usize))
            .lp_slang;
            if (*slang).sl_sugtime == 0 || (*slang).sl_sugloaded {
                continue;
            }
            // Change ".spl" to ".sug" and open the file. When the file isn't found silently
            // skip it. Do set "sl_sugloaded" so that we don't try again and again.
            (*slang).sl_sugloaded = true;
            let dotp = strrchr((*slang).sl_fname, i32::from(b'.'));
            if dotp.is_null()
                || crate::paths::native_paths().fnamecmp(dotp, c".spl".as_ptr().cast()) != 0
            {
                continue;
            }
            ptr::copy_nonoverlapping(c".sug".as_ptr().cast(), dotp, 5);
            let fd = crate::filesystem::reovim_os_fopen((*slang).sl_fname, c"r".as_ptr().cast());
            if !fd.is_null() {
                if let Some(kind) = read(h, slang, fd) {
                    let fmt = match kind {
                        M_NOT_SUG => c"E778: This does not look like a .sug file: %s",
                        M_OLD => c"E779: Old .sug file, needs to be updated: %s",
                        M_NEWER => c"E780: .sug file is for newer version of Vim: %s",
                        M_MISMATCH => c"E781: .sug file doesn't match .spl file: %s",
                        _ => c"E782: Error while reading .sug file: %s",
                    };
                    crate::message::semsg_fmt(
                        fmt.as_ptr().cast(),
                        &[crate::message::FormatArg::Str((*slang).sl_fname)],
                    );
                    if kind == M_READ_ERROR {
                        super::dictionary::reovim_spell_dictionary_suggestion_clear(slang, dict);
                    }
                }
                fclose(fd);
            }
            ptr::copy_nonoverlapping(c".spl".as_ptr().cast(), dotp, 5);
        }
    }
}
/// # Safety
/// Host is the Native suggestion loader Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugload_files(host: *const SugLoadHost) {
    unsafe { load(&*host) }
}
