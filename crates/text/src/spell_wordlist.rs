//! Adding a word to, or removing it from, a 'spellfile' word list (`zg`, `zw`, `zug`,
//! `:spellgood` and friends), and choosing the default 'spellfile' name.
use crate::spell_builder as builder;
use crate::spell_dictionary as dictionary;
use crate::spell_window::SpellBlock;
use crate::upcalls::{
    reovim_upcall_l3_data_home as data_home, reovim_upcall_l3_directory_exists as directory_exists,
    reovim_upcall_l3_home_replaced as home_replaced,
    reovim_upcall_l3_os_mkdir_recurse as os_mkdir_recurse, reovim_upcall_l3_smsg as smsg,
    reovim_upcall_l3_spell_wordlist_buffer as wordlist_buffer,
    reovim_upcall_l3_spell_wordlist_reload as wordlist_reload,
    reovim_upcall_l3_spell_wordlist_set as wordlist_set, reovim_upcall_l3_tempname as tempname,
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
};
use reovim_base::{
    paths::{HOST_PATH_FLAGS, is_pathsep, tail_sep_bytes},
    text::option_parts,
    text_file::{LineReader, path_of},
    typed_refs::{SynBlockTag, synblock, win},
    upcalls::semsg,
};
use std::{
    ffi::{CStr, CString},
    fs::{File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
};

const SPELL_ADD_BAD: i32 = 1;
const SPELL_ADD_RARE: i32 = 2;

const MAXWLEN: usize = 254;
const MAXPATHL: usize = 4096;
/// Formats the status message for adding or removing a word from a spellfile.
fn format_wordlist_word_msg(added: bool, word: &[u8], path: &[u8]) -> Vec<u8> {
    let verb = if added {
        b"' added to ".as_slice()
    } else {
        b"' removed from ".as_slice()
    };
    let mut out = Vec::with_capacity(6 + word.len() + verb.len() + path.len());
    out.extend_from_slice(b"Word '");
    out.extend_from_slice(word);
    out.extend_from_slice(verb);
    out.extend_from_slice(path);
    out
}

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
    let (language, tail) = first_language(&spelllang);
    let mut buf: Vec<u8>;
    if tail == 0 {
        // Use the "site/spell" directory below the data home; create it when needed.
        let Some(home) = data_home() else {
            return;
        };
        buf = home;
        buf.extend_from_slice(b"/site/spell");
        buf.truncate(MAXPATHL - 1);
        if !CString::new(buf.as_slice()).is_ok_and(|dir| os_mkdir_recurse(&dir, 0o755)) {
            return;
        }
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
    if ascii {
        buf.extend_from_slice(b"ascii");
    } else {
        buf.extend_from_slice(&crate::spell_characters::encoding_bytes());
    }
    buf.extend_from_slice(b".add");
    buf.truncate(MAXPATHL - 1);
    if let Ok(name) = CString::new(buf) {
        wordlist_set(&name);
    }
}
/// The file to change: entry `idx` of 'spellfile', the internal word list for 0. An error without a
/// message for a list that has no name.
struct WordList {
    name: CString,
    /// The number of the buffer that the file is loaded in.
    buffer: Option<i32>,
    /// 'spellfile' got its default value here.
    new_option: bool,
}

fn word_list(idx: i32) -> Option<WordList> {
    if idx == 0 {
        // use internal wordlist
        if !dictionary::has_int_wordlist() {
            dictionary::set_int_wordlist(tempname()?.to_bytes());
        }
        let list = dictionary::clone_int_wordlist()?;
        let name = list.split(|&b| b == 0).next().unwrap_or_default();
        return Some(WordList {
            name: CString::new(&name[..name.len().min(MAXPATHL - 1)]).ok()?,
            buffer: None,
            new_option: false,
        });
    }
    // If 'spellfile' isn't set figure out a good default value.
    let new_option = SpellBlock::current().spellfile().is_empty();
    if new_option {
        init_spellfile();
    }
    let block = SpellBlock::current();
    let spellfile = block.spellfile();
    if spellfile.is_empty() {
        semsg(b"E764: Option 'spellfile' is not set");
        return None;
    }
    let entry = usize::try_from(idx - 1)
        .ok()
        .and_then(|nr| option_parts(&spellfile).at_most(MAXPATHL - 1).nth(nr));
    let Some(entry) = entry else {
        semsg(format!("E765: 'spellfile' does not have {idx} entries").as_bytes());
        return None;
    };
    let name = CString::new(entry.into_owned()).ok()?;
    // Check that the user isn't editing the .add file somewhere.
    let buffer = match wordlist_buffer(&name) {
        Some((_, true)) => {
            semsg(b"E139: File is loaded in another buffer");
            return None;
        }
        found => found.map(|(buffer, _)| buffer),
    };
    Some(WordList {
        name,
        buffer,
        new_option,
    })
}

fn say_word(added: bool, word: &[u8], name: &CStr) {
    let word = word.split(|&b| b == 0).next().unwrap_or_default();
    smsg(&format_wordlist_word_msg(added, word, &home_replaced(name)));
}

/// Writes a '#' over the first byte of the line at `at` and reads on at `next`. `None` when the file
/// cannot be opened for writing, an error when it has no byte `next`.
fn comment_out(
    name: &CStr,
    at: u64,
    next: u64,
    say: impl FnOnce(),
) -> Option<io::Result<LineReader>> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path_of(name))
        .ok()?;
    if file.seek(SeekFrom::Start(at)).is_ok() {
        let _ = file.write_all(b"#");
        say();
    }
    Some(LineReader::at(file, next))
}

/// Comments out each line of the file with `word`. Returns whether the file could be opened, also for
/// writing when it had to be changed.
fn remove_word(name: &CStr, word: &[u8], undo: bool) -> bool {
    let Some(mut file) = LineReader::open(name) else {
        return false;
    };
    let mut line = [0u8; MAXWLEN * 2];
    loop {
        let at = file.position();
        if file.read_line(&mut line) {
            return true;
        }
        if !matches_wordlist_entry(&line, word) {
            continue;
        }
        let next = file.position();
        // Mixing reading and writing doesn't work for all systems, close the file first.
        drop(file);
        let say = || {
            if undo {
                say_word(false, word, name);
            }
        };
        file = match comment_out(name, at, next, say) {
            None => return false,
            Some(Ok(file)) => file,
            Some(Err(error)) => {
                semsg(&[b"Seek error in spellfile: ", error_text(&error).as_slice()].concat());
                return true;
            }
        };
    }
}

/// The text of `error` without the number that Rust adds.
fn error_text(error: &io::Error) -> Vec<u8> {
    let text = error.to_string();
    let end = text.rfind(" (os error").unwrap_or(text.len());
    text.as_bytes()[..end].to_vec()
}

fn open_to_append(name: &CStr) -> Option<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(path_of(name))
        .ok()
}

/// Makes the directory of the file `name` and opens the file again.
fn open_in_new_directory(name: &CStr) -> Option<File> {
    if directory_exists(name) {
        return None;
    }
    let bytes = name.to_bytes();
    let tail = tail_sep_bytes(bytes, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic());
    let directory = &bytes[..bytes.len() - tail.len()];
    if directory.is_empty() {
        return None;
    }
    let directory = CString::new(directory).ok()?;
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o755);
    let _ = builder.create(path_of(&directory));
    open_to_append(name)
}

/// Add `word` to 'spellfile' entry `idx` (0 for the internal word list), or comment
/// it out when `undo`; then rebuild the matching .spl file.
pub(crate) fn add_word(word: &[u8], what: i32, idx: i32, undo: bool) {
    if !crate::spell_wordtree::valid_word_bytes(word) {
        semsg(b"E1280: Illegal character in word");
        return;
    }
    let Some(list) = word_list(idx) else {
        return;
    };
    let name = list.name.as_c_str();
    // Whether the list file was opened; the original tests its (closed) handle.
    let mut opened = false;
    if what == SPELL_ADD_BAD || undo {
        // When the word appears as good word we need to remove that one, since its flags
        // sort before the one with WF_BANNED.
        opened = remove_word(name, word, undo);
    }

    if !undo {
        // When 'spellfile' was just set the "spell" directory can be missing. That the runtime
        // directory is writable was checked in init_spellfile().
        let file = open_to_append(name).or_else(|| {
            list.new_option
                .then(|| open_in_new_directory(name))
                .flatten()
        });
        opened = file.is_some();
        if let Some(mut file) = file {
            let text = word.split(|&b| b == 0).next().unwrap_or(word);
            let suffix: &[u8] = if what == SPELL_ADD_BAD {
                b"/!\n"
            } else if what == SPELL_ADD_RARE {
                b"/?\n"
            } else {
                b"\n"
            };
            let _ = file.write_all(&[text, suffix].concat());
            drop(file);
            say_word(true, word, name);
        } else {
            semsg(&[b"E484: Can't open file ", name.to_bytes()].concat());
        }
    }

    if opened {
        // Update the .add.spl file.
        builder::build(&[name], false, true, true);
        // If the .add file is edited somewhere, reload it.
        if let Some(buffer) = list.buffer {
            wordlist_reload(buffer);
        }
        redraw_all_later(35);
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
    use super::{first_language, format_wordlist_word_msg};

    #[test]
    fn first_language_drops_region_encoding_and_later_languages() {
        assert_eq!(first_language(b"en"), (&b"en"[..], 0));
        assert_eq!(first_language(b"en_us,de"), (&b"en"[..], 0));
        assert_eq!(first_language(b"en,de_19"), (&b"en"[..], 0));
        assert_eq!(first_language(b""), (&b""[..], 0));
        assert_eq!(first_language(b"/dir/lg.utf-8.spl"), (&b"/dir/lg"[..], 5));
        assert_eq!(first_language(b"/dir.d/lg.spl"), (&b"/dir"[..], 1));
    }

    #[test]
    fn formats_wordlist_add_and_remove_messages() {
        assert_eq!(
            format_wordlist_word_msg(true, b"reovim", b"~/.config/spell/en.add"),
            b"Word 'reovim' added to ~/.config/spell/en.add"
        );
        assert_eq!(
            format_wordlist_word_msg(false, b"typo", b"en.add"),
            b"Word 'typo' removed from en.add"
        );
    }
}
