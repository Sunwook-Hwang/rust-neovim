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
    pub lang_count: unsafe extern "C" fn() -> i32,
    pub lang_at: unsafe extern "C" fn(i32) -> *mut Slang,
    pub is_spl: unsafe extern "C" fn(*const u8) -> bool,
    pub message: unsafe extern "C-unwind" fn(i32, *const u8),
    pub time: unsafe extern "C" fn(*mut c_void) -> i64,
    pub word: unsafe extern "C" fn(*mut c_void) -> i32,
    pub read_tree: unsafe extern "C-unwind" fn(*mut c_void, *mut Slang) -> i32,
    pub clear_sug: unsafe extern "C" fn(*mut Slang),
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
        if (h.time)(fd) != (*slang).sl_sugtime {
            return Some(M_MISMATCH);
        }
        // <SUGWORDTREE>: <wordtree>
        if (h.read_tree)(fd, slang) != 0 {
            return Some(M_READ_ERROR);
        }
        // <SUGTABLE>: <sugwcount> <sugline> ...
        // The table is kept in a buffer without a swap file: it is rarely used and large.
        (*slang).sl_sugbuf = ((*h.table).open_spellbuf)();
        let wcount = (h.word)(fd);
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
        let open = (*(*h.table).affix).open;
        // Do this for all languages that support sound folding.
        for lpi in 0..(h.lang_count)() {
            let slang = (h.lang_at)(lpi);
            if (*slang).sl_sugtime == 0 || (*slang).sl_sugloaded {
                continue;
            }
            // Change ".spl" to ".sug" and open the file. When the file isn't found silently
            // skip it. Do set "sl_sugloaded" so that we don't try again and again.
            (*slang).sl_sugloaded = true;
            let dotp = strrchr((*slang).sl_fname, i32::from(b'.'));
            if dotp.is_null() || !(h.is_spl)(dotp) {
                continue;
            }
            ptr::copy_nonoverlapping(c".sug".as_ptr().cast(), dotp, 5);
            let fd = open((*slang).sl_fname);
            if !fd.is_null() {
                if let Some(kind) = read(h, slang, fd) {
                    (h.message)(kind, (*slang).sl_fname);
                    if kind == M_READ_ERROR {
                        (h.clear_sug)(slang);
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
