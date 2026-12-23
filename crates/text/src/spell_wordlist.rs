//! Adding a word to, or removing it from, a 'spellfile' word list (`zg`, `zw`, `zug`,
//! `:spellgood` and friends), and choosing the default 'spellfile' name.
use crate::spell_builder as builder;
use crate::spell_dictionary as dictionary;
use crate::spell_window::SpellBlock;
use crate::upcalls::{
    reovim_upcall_l3_directory_exists as directory_exists,
    reovim_upcall_l3_get_xdg_home as get_xdg_home, reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_os_mkdir_recurse as os_mkdir_recurse,
    reovim_upcall_l3_spell_wordlist_changed as reovim_spell_wordlist_changed,
    reovim_upcall_l3_spell_wordlist_find_buffer as reovim_spell_wordlist_find_buffer,
    reovim_upcall_l3_spell_wordlist_message as reovim_spell_wordlist_message,
    reovim_upcall_l3_spell_wordlist_reload as reovim_spell_wordlist_reload,
    reovim_upcall_l3_spell_wordlist_set as reovim_spell_wordlist_set,
    reovim_upcall_l3_tempname as tempname, reovim_upcall_l3_vim_fgets as vim_fgets,
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
};
use core::{ffi::CStr, ffi::c_void, ptr};
use reovim_base::allocation;
use reovim_base::libc_ext::{fclose, fputc, fseek, ftell, fwrite};
use reovim_base::paths::{is_pathsep, path_tail_with_sep_cstr as path_tail_with_sep};
use reovim_base::text::copy_option_part_cstr as copy_option_part;
use reovim_base::typed_refs::{SynBlockTag, synblock, win};

const OFF_B_P_SPF: usize = 1096;
const SPELL_ADD_BAD: i32 = 1;
const SPELL_ADD_RARE: i32 = 2;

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

/// Splits a 'spelllang' value into its first language without the region, including any
/// directory, and the length of that directory part (0 without a path separator).
fn first_language(spelllang: &[u8]) -> (&[u8], usize) {
    let end = spelllang
        .iter()
        .position(|b| b",._".contains(b))
        .unwrap_or(spelllang.len());
    let language = &spelllang[..end];
    let tail = language
        .iter()
        .rposition(|&b| is_pathsep(i32::from(b)))
        .map_or(0, |sep| sep + 1);
    (language, tail)
}

/// Initialize 'spellfile' for the current buffer from the first 'spelllang' name.
///
/// The name comes from the window's own syntax block only: after `:ownsyntax` the buffer has
/// a different 'spelllang' string.
fn init_spellfile() {
    let Some(syntax) = reovim_base::live_state::current_window()
        .and_then(|win| win.read_linked::<SynBlockTag>(win::SYNTAX))
    else {
        return;
    };
    let spelllang = syntax.read_cstr_bytes(synblock::SPELL_LANGUAGE);
    let block = SpellBlock::current();
    let Some(loaded) = block.languages().first() else {
        return;
    };
    if spelllang.is_empty() {
        return;
    }
    let (language, tail) = first_language(spelllang);
    let mut buf: Vec<u8>;
    if tail == 0 {
        // Use the "site/spell" directory below the data home; create it when needed.
        // SAFETY: `get_xdg_home` returns an owned NUL-terminated string, freed once here;
        // `buf` is NUL-terminated and `failed` receives null or an owned string.
        unsafe {
            let home = get_xdg_home(1);
            buf = CStr::from_ptr(home.cast()).to_bytes().to_vec();
            allocation::xfree(home.cast());
            buf.extend_from_slice(b"/site/spell");
            buf.truncate(MAXPATHL - 1);
            buf.push(0);
            let mut failed: *mut u8 = ptr::null_mut();
            if os_mkdir_recurse(buf.as_ptr(), 0o755, &mut failed) != 0 {
                allocation::xfree(failed.cast());
                return;
            }
        }
        buf.pop();
    } else {
        // Use the directory that is part of the 'spelllang' value.
        if language.len() >= MAXPATHL {
            return;
        }
        buf = language.to_vec();
    }

    // Append the language name, the encoding and ".add".
    buf.push(b'/');
    buf.extend_from_slice(&language[tail..]);
    buf.truncate(MAXPATHL - 1);
    let ascii = loaded.slang().fname_cstr().is_some_and(|fname| {
        let mut parts = fname.to_bytes().rsplit(|&b| is_pathsep(i32::from(b)));
        parts
            .next()
            .is_some_and(|tail| tail.windows(7).any(|w| w == b".ascii."))
    });
    buf.push(b'.');
    buf.extend_from_slice(if ascii {
        b"ascii"
    } else {
        crate::spell_characters::encoding_bytes()
    });
    buf.extend_from_slice(b".add");
    buf.truncate(MAXPATHL - 1);
    buf.push(0);
    // SAFETY: `buf` is a NUL-terminated option value that the host copies.
    unsafe {
        reovim_spell_wordlist_set(buf.as_ptr());
    }
}
/// Add `word` to 'spellfile' entry `idx` (0 for the internal word list), or comment
/// it out when `undo`; then rebuild the matching .spl file.
pub(crate) fn add_word(word_bytes: &[u8], what: i32, idx: i32, undo: bool) {
    if !crate::spell_wordtree::valid_word_bytes(word_bytes) {
        // SAFETY: Emits illegal-word message on the main editor thread.
        unsafe {
            reovim_spell_wordlist_message(M_ILLEGAL, ptr::null(), ptr::null(), 0, 0);
        }
        return;
    }
    let word_z: Vec<u8> = word_bytes.iter().copied().chain(Some(0)).collect();
    let word = word_z.as_ptr();
    let len = word_bytes.len() as i32;
    // SAFETY: `word_z` is NUL-terminated for all FFI upcalls on the main editor thread.
    unsafe {
        let get_spellfile = || -> *mut u8 {
            let syn =
                crate::spell_characters::syntax(reovim_base::live_state::current_window_ptr());
            *syn.cast::<u8>().add(OFF_B_P_SPF).cast::<*mut u8>()
        };
        let mut buffer: *mut c_void = ptr::null_mut();
        let mut new_spf = false;
        let mut fnamebuf = vec![0u8; MAXPATHL];
        if idx == 0 {
            // use internal wordlist
            if !dictionary::has_int_wordlist() {
                let tmp = tempname();
                if tmp.is_null() {
                    return;
                }
                dictionary::set_int_wordlist(CStr::from_ptr(tmp.cast()).to_bytes());
                allocation::xfree(tmp.cast());
            }
            let Some(wl) = dictionary::clone_int_wordlist() else {
                return;
            };
            let copy_len = wl.len().min(fnamebuf.len());
            fnamebuf[..copy_len].copy_from_slice(&wl[..copy_len]);
            if let Some(last) = fnamebuf.last_mut() {
                *last = 0;
            }
        } else {
            // If 'spellfile' isn't set figure out a good default value.
            if *get_spellfile() == 0 {
                init_spellfile();
                new_spf = true;
            }
            if *get_spellfile() == 0 {
                reovim_spell_wordlist_message(M_NOTSET, ptr::null(), ptr::null(), 0, 0);
                return;
            }
            let mut spf = get_spellfile();
            let mut i = 1;
            while *spf != 0 {
                copy_option_part(
                    &mut spf,
                    fnamebuf.as_mut_ptr(),
                    MAXPATHL,
                    c",".as_ptr().cast_mut().cast(),
                );
                if i == idx {
                    break;
                }
                if *spf == 0 {
                    reovim_spell_wordlist_message(M_NO_ENTRY, ptr::null(), ptr::null(), 0, idx);
                    return;
                }
                i += 1;
            }
            // Check that the user isn't editing the .add file somewhere.
            buffer = reovim_spell_wordlist_find_buffer(fnamebuf.as_mut_ptr());
            if !buffer.is_null() && reovim_spell_wordlist_changed(buffer) {
                reovim_spell_wordlist_message(M_BUFLOADED, ptr::null(), ptr::null(), 0, 0);
                return;
            }
        }
        let fname = fnamebuf.as_mut_ptr();

        // Whether the list file was opened; the original tests its (closed) handle.
        let mut opened = false;
        if what == SPELL_ADD_BAD || undo {
            // When the word appears as good word we need to remove that one, since its flags
            // sort before the one with WF_BANNED.
            let mut fd = os_fopen(fname, c"r".as_ptr().cast());
            if !fd.is_null() {
                opened = true;
                let mut line = [0u8; MAXWLEN * 2];
                let mut fpos_next: core::ffi::c_long = 0;
                while !vim_fgets(line.as_mut_ptr(), (MAXWLEN * 2) as i32, fd) {
                    let fpos = fpos_next;
                    fpos_next = core::ffi::c_long::from(ftell(fd) as i32);
                    if fpos_next < 0 {
                        break; // should never happen
                    }
                    let n = len as usize;
                    let word_bytes = core::slice::from_raw_parts(word, n);
                    if matches_wordlist_entry(&line, word_bytes) {
                        // Found duplicate word. Remove it by writing a '#' at the start of
                        // the line. Mixing reading and writing doesn't work for all systems,
                        // close the file first.
                        fclose(fd);
                        fd = os_fopen(fname, c"r+".as_ptr().cast());
                        if fd.is_null() {
                            opened = false;
                            break;
                        }
                        if fseek(fd, fpos, SEEK_SET) == 0 {
                            fputc(i32::from(b'#'), fd);
                            if undo {
                                reovim_spell_wordlist_message(M_REMOVED, fname, word, len, 0);
                            }
                        }
                        if fseek(fd, fpos_next, SEEK_SET) != 0 {
                            reovim_spell_wordlist_message(M_SEEK, ptr::null(), ptr::null(), 0, 0);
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
            let mut fd = os_fopen(fname, c"a".as_ptr().cast());
            if fd.is_null() && new_spf {
                // We just initialized the 'spellfile' option and can't open the file. We may
                // need to create the "spell" directory first. We already checked the runtime
                // directory is writable in init_spellfile().
                if !directory_exists(fname) {
                    let p = path_tail_with_sep(fname);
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
                        fd = os_fopen(fname, c"a".as_ptr().cast());
                    }
                }
            }
            opened = !fd.is_null();
            if fd.is_null() {
                reovim_spell_wordlist_message(M_NOTOPEN, fname, ptr::null(), 0, 0);
            } else {
                let text = CStr::from_ptr(word.cast()).to_bytes();
                let text = &text[..text.len().min(len as usize)];
                let suffix: &[u8] = if what == SPELL_ADD_BAD {
                    b"/!\n"
                } else if what == SPELL_ADD_RARE {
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
                reovim_spell_wordlist_message(M_ADDED, fname, word, len, 0);
            }
        }

        if opened {
            // Update the .add.spl file.
            let fname_cstr = core::ffi::CStr::from_ptr(fname.cast());
            builder::build(&[fname_cstr], false, true, true);
            // If the .add file is edited somewhere, reload it.
            if !buffer.is_null() {
                reovim_spell_wordlist_reload(buffer);
            }
            redraw_all_later(35);
        }
    }
}
/// Pure Safe Rust check for whether a spell `.add` wordlist `line` starts with `word`
/// followed by a flag separator (`'/'`) or control/newline delimiter (`< b' '`).
pub fn matches_wordlist_entry(line: &[u8], word: &[u8]) -> bool {
    line.starts_with(word)
        && line
            .get(word.len())
            .is_some_and(|&next| next == b'/' || next < b' ')
}

/// # Safety
/// `word` holds at least `len` readable bytes.
pub unsafe extern "C-unwind" fn reovim_spell_wordlist_add(
    word: *mut u8,
    len: i32,
    what: i32,
    idx: i32,
    undo: bool,
) {
    // SAFETY: Caller guarantees `word[..len]` is readable.
    let bytes = unsafe { core::slice::from_raw_parts(word, len.max(0) as usize) };
    add_word(bytes, what, idx, undo);
}

#[cfg(test)]
mod spell_wordlist_safe_tests {
    use super::first_language;

    #[test]
    fn first_language_drops_region_encoding_and_later_languages() {
        assert_eq!(first_language(b"en"), (&b"en"[..], 0));
        assert_eq!(first_language(b"en_us,de"), (&b"en"[..], 0));
        assert_eq!(first_language(b"en,de_19"), (&b"en"[..], 0));
        assert_eq!(first_language(b""), (&b""[..], 0));
        assert_eq!(first_language(b"/dir/lg.utf-8.spl"), (&b"/dir/lg"[..], 5));
        assert_eq!(first_language(b"/dir.d/lg.spl"), (&b"/dir"[..], 1));
    }
}
