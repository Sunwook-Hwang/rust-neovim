//! Adding a word to, or removing it from, a 'spellfile' word list (`zg`, `zw`, `zug`,
//! `:spellgood` and friends), and choosing the default 'spellfile' name.
use super::builder::{self, BuilderHost};
use core::{ffi::CStr, ffi::c_void, ptr};

const MAXWLEN: usize = 254;
const MAXPATHL: usize = 4096;
const SEEK_SET: i32 = 0;

const M_ILLEGAL: i32 = 1;
const M_NOTSET: i32 = 2;
const M_NO_ENTRY: i32 = 3;
const M_BUFLOADED: i32 = 4;
const M_REMOVED: i32 = 5;
const M_SEEK: i32 = 6;
const M_NOTOPEN: i32 = 7;
const M_ADDED: i32 = 8;

#[repr(C)]
pub struct WordListHost {
    pub builder: *const BuilderHost,
    /// `(kind, fname, word, len, number)`
    pub message: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i32, i32),
    pub int_wordlist: *mut *mut u8,
    pub find_buffer: unsafe extern "C" fn(*mut u8) -> *mut c_void,
    pub buffer_changed: unsafe extern "C" fn(*mut c_void) -> bool,
    pub buffer_reload: unsafe extern "C-unwind" fn(*mut c_void),
    pub set_spellfile: unsafe extern "C-unwind" fn(*const u8),
    pub add_bad: i32,
    pub add_rare: i32,
}
unsafe extern "C" {
    fn ftell(fd: *mut c_void) -> core::ffi::c_long;
    fn fseek(fd: *mut c_void, offset: core::ffi::c_long, whence: i32) -> i32;
    fn fputc(c: i32, fd: *mut c_void) -> i32;
    fn fwrite(p: *const c_void, size: usize, count: usize, fd: *mut c_void) -> usize;
    fn fclose(fd: *mut c_void) -> i32;
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
}
unsafe fn lang_host(h: &WordListHost) -> &super::language::LanguageHost {
    unsafe { &*(*(*(*(*(*(*(*h.builder).sugfile).write).words).affix).tree).read).language }
}
/// Initialize 'spellfile' for the current buffer from the first 'spelllang' name.
unsafe fn init_spellfile(h: &WordListHost) {
    unsafe {
        let lang = lang_host(h);
        let dict = &*lang.dictionary;
        let chars = &*dict.characters;
        let win_syn = super::characters::syntax(chars, *chars.window);
        let buf_syn_offset = dict.offsets[1] - chars.offsets[3];
        let buffer_lang = *(*chars.buffer)
            .cast::<u8>()
            .add(buf_syn_offset + chars.offsets[2])
            .cast::<*mut u8>();
        let window_lang = *win_syn.cast::<u8>().add(chars.offsets[2]).cast::<*mut u8>();
        let langp = &*win_syn
            .cast::<u8>()
            .add(chars.offsets[3])
            .cast::<crate::garray::GArray>();
        if *window_lang == 0 || langp.len == 0 {
            return;
        }
        // Find the end of the language name. Exclude the region. If there is a path
        // separator remember the start of the tail.
        let mut aspath = false;
        let mut lstart = buffer_lang;
        let mut lend = window_lang;
        while *lend != 0 && !b",._".contains(&*lend) {
            if crate::paths::is_pathsep(i32::from(*lend)) {
                aspath = true;
                lstart = lend.add(1);
            }
            lend = lend.add(1);
        }

        let mut buf: Vec<u8>;
        if !aspath {
            // Use the "site/spell" directory below the data home; create it when needed.
            let home = crate::environment::reovim_get_xdg_home(1);
            buf = CStr::from_ptr(home.cast()).to_bytes().to_vec();
            crate::allocation::xfree(home.cast());
            buf.extend_from_slice(b"/site/spell");
            buf.truncate(MAXPATHL - 1);
            buf.push(0);
            let mut failed: *mut u8 = ptr::null_mut();
            if crate::filesystem::operations::reovim_os_mkdir_recurse(
                buf.as_ptr(),
                0o755,
                &mut failed,
                ptr::null_mut(),
                crate::paths::native_paths().separator_byte(),
            ) != 0
            {
                crate::allocation::xfree(failed.cast());
                return;
            }
            buf.pop();
        } else {
            // Use the directory that is part of the 'spelllang' value.
            let len = (lend as usize).wrapping_sub(buffer_lang as usize);
            if len >= MAXPATHL {
                return;
            }
            buf = core::slice::from_raw_parts(buffer_lang, len).to_vec();
        }

        // Append the language name, the encoding and ".add".
        let name =
            core::slice::from_raw_parts(lstart, (lend as usize).wrapping_sub(lstart as usize));
        buf.push(b'/');
        buf.extend_from_slice(name);
        buf.truncate(MAXPATHL - 1);
        let fname = (*(*langp.data.cast::<super::models::Language>()).lp_slang).sl_fname;
        let ascii = !fname.is_null()
            && CStr::from_ptr(crate::paths::path_tail(fname).cast())
                .to_bytes()
                .windows(7)
                .any(|w| w == b".ascii.");
        buf.push(b'.');
        buf.extend_from_slice(if ascii {
            b"ascii"
        } else {
            CStr::from_ptr(super::characters::encoding(chars).cast()).to_bytes()
        });
        buf.extend_from_slice(b".add");
        buf.truncate(MAXPATHL - 1);
        buf.push(0);
        (h.set_spellfile)(buf.as_ptr());
    }
}
/// Add `word[len]` to 'spellfile' entry `idx` (0 for the internal word list), or comment
/// it out when `undo`; then rebuild the matching .spl file.
unsafe fn add_word(h: &WordListHost, word: *mut u8, len: i32, what: i32, idx: i32, undo: bool) {
    unsafe {
        if !super::wordtree::valid_word(word, word.add(len as usize)) {
            (h.message)(M_ILLEGAL, ptr::null(), ptr::null(), 0, 0);
            return;
        }
        let lang = lang_host(h);
        let chars = &*(*lang.dictionary).characters;
        let get_spellfile = || -> *mut u8 {
            let syn = super::characters::syntax(chars, *chars.window);
            *syn.cast::<u8>().add(lang.offsets[3]).cast::<*mut u8>()
        };
        let mut buffer: *mut c_void = ptr::null_mut();
        let mut new_spf = false;
        let mut fnamebuf = vec![0u8; MAXPATHL];
        let mut fname: *mut u8;
        if idx == 0 {
            // use internal wordlist
            if (*h.int_wordlist).is_null() {
                *h.int_wordlist = crate::filesystem::tempdir::tempname();
                if (*h.int_wordlist).is_null() {
                    return;
                }
            }
            fname = *h.int_wordlist;
        } else {
            // If 'spellfile' isn't set figure out a good default value.
            if *get_spellfile() == 0 {
                init_spellfile(h);
                new_spf = true;
            }
            if *get_spellfile() == 0 {
                (h.message)(M_NOTSET, ptr::null(), ptr::null(), 0, 0);
                return;
            }
            let mut spf = get_spellfile();
            let mut i = 1;
            while *spf != 0 {
                crate::options::reovim_copy_option_part(
                    &mut spf,
                    fnamebuf.as_mut_ptr(),
                    MAXPATHL,
                    c",".as_ptr().cast_mut().cast(),
                    chars.options,
                );
                if i == idx {
                    break;
                }
                if *spf == 0 {
                    (h.message)(M_NO_ENTRY, ptr::null(), ptr::null(), 0, idx);
                    return;
                }
                i += 1;
            }
            // Check that the user isn't editing the .add file somewhere.
            buffer = (h.find_buffer)(fnamebuf.as_mut_ptr());
            if !buffer.is_null() && (h.buffer_changed)(buffer) {
                (h.message)(M_BUFLOADED, ptr::null(), ptr::null(), 0, 0);
                return;
            }
            fname = fnamebuf.as_mut_ptr();
        }

        // Whether the list file was opened; the original tests its (closed) handle.
        let mut opened = false;
        if what == h.add_bad || undo {
            // When the word appears as good word we need to remove that one, since its flags
            // sort before the one with WF_BANNED.
            let mut fd = crate::filesystem::reovim_os_fopen(fname, c"r".as_ptr().cast());
            if !fd.is_null() {
                opened = true;
                let mut line = [0u8; MAXWLEN * 2];
                let mut fpos_next: core::ffi::c_long = 0;
                while !crate::fileio::vim_fgets(line.as_mut_ptr(), (MAXWLEN * 2) as i32, fd) {
                    let fpos = fpos_next;
                    fpos_next = core::ffi::c_long::from(ftell(fd) as i32);
                    if fpos_next < 0 {
                        break; // should never happen
                    }
                    let n = len as usize;
                    if strncmp(word.cast(), line.as_ptr().cast(), n) == 0
                        && (line[n] == b'/' || line[n] < b' ')
                    {
                        // Found duplicate word. Remove it by writing a '#' at the start of
                        // the line. Mixing reading and writing doesn't work for all systems,
                        // close the file first.
                        fclose(fd);
                        fd = crate::filesystem::reovim_os_fopen(fname, c"r+".as_ptr().cast());
                        if fd.is_null() {
                            opened = false;
                            break;
                        }
                        if fseek(fd, fpos, SEEK_SET) == 0 {
                            fputc(i32::from(b'#'), fd);
                            if undo {
                                (h.message)(M_REMOVED, fname, word, len, 0);
                            }
                        }
                        if fseek(fd, fpos_next, SEEK_SET) != 0 {
                            (h.message)(M_SEEK, ptr::null(), ptr::null(), 0, 0);
                            break;
                        }
                    }
                }
                if !fd.is_null() {
                    fclose(fd);
                }
            }
        }

        if !undo {
            let mut fd = crate::filesystem::reovim_os_fopen(fname, c"a".as_ptr().cast());
            if fd.is_null() && new_spf {
                // We just initialized the 'spellfile' option and can't open the file. We may
                // need to create the "spell" directory first. We already checked the runtime
                // directory is writable in init_spellfile().
                if !crate::paths::native_paths().directory_exists(fname) {
                    let p = crate::paths::path_tail_with_sep(fname);
                    if p != fname {
                        let c = *p;
                        // The directory doesn't exist. Try creating it and opening the file
                        // again.
                        *p = 0;
                        #[cfg(unix)]
                        {
                            use std::ffi::OsStr;
                            use std::os::unix::ffi::OsStrExt;
                            use std::os::unix::fs::DirBuilderExt;
                            let path = OsStr::from_bytes(CStr::from_ptr(fname.cast()).to_bytes());
                            let _ = std::fs::DirBuilder::new().mode(0o755).create(path);
                        }
                        #[cfg(not(unix))]
                        {
                            let path = CStr::from_ptr(fname.cast()).to_string_lossy();
                            let _ = std::fs::create_dir(path.as_ref());
                        }
                        *p = c;
                        fd = crate::filesystem::reovim_os_fopen(fname, c"a".as_ptr().cast());
                    }
                }
            }
            opened = !fd.is_null();
            if fd.is_null() {
                (h.message)(M_NOTOPEN, fname, ptr::null(), 0, 0);
            } else {
                let text = CStr::from_ptr(word.cast()).to_bytes();
                let text = &text[..text.len().min(len as usize)];
                let suffix: &[u8] = if what == h.add_bad {
                    b"/!\n"
                } else if what == h.add_rare {
                    b"/?\n"
                } else {
                    b"\n"
                };
                for part in [text, suffix] {
                    if !part.is_empty() {
                        fwrite(part.as_ptr().cast(), 1, part.len(), fd);
                    }
                }
                fclose(fd);
                (h.message)(M_ADDED, fname, word, len, 0);
            }
        }

        if opened {
            // Update the .add.spl file.
            builder::build(&*h.builder, 1, &mut fname, false, true, true);
            // If the .add file is edited somewhere, reload it.
            if !buffer.is_null() {
                (h.buffer_reload)(buffer);
            }
            crate::screen::reovim_redraw_all_later(35, lang.screen);
        }
    }
}
/// # Safety
/// `word` holds at least `len` bytes and is NUL-terminated; Host is the Native word-list Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_wordlist_add(
    word: *mut u8,
    len: i32,
    what: i32,
    idx: i32,
    undo: bool,
    host: *const WordListHost,
) {
    unsafe { add_word(&*host, word, len, what, idx, undo) }
}
/// # Safety
/// Host is the Native word-list Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_wordlist_init_spellfile(host: *const WordListHost) {
    unsafe { init_spellfile(&*host) }
}
