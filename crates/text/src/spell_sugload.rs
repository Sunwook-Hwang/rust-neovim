//! Loader of the suggestion (.sug) files that go with the languages of the current window.
use crate::spell_dictionary as dictionary;
use crate::spell_file_read::{self as file_read, Reader};
use crate::spell_models::SpellTrie;
use crate::spell_sugtable as sugtable;
use crate::spell_window::SpellBlock;
use crate::upcalls::reovim_upcall_l3_spell_sugtable_append as reovim_spell_sugtable_append;
use core::ffi::CStr;
use reovim_base::arena::BufferId;
use reovim_base::live_state;
use reovim_base::text_file::LineReader;

const VIMSUGMAGIC: &[u8; 6] = b"VIMsug";
const VIMSUGVERSION: i32 = 1;
const M_NOT_SUG: i32 = 1;
const M_OLD: i32 = 2;
const M_NEWER: i32 = 3;
const M_MISMATCH: i32 = 4;
const M_READ_ERROR: i32 = 5;

/// RAII owner for a newly opened suggestion scratch buffer until it is committed to a `Slang`.
struct SugBufGuard(Option<BufferId>);

impl SugBufGuard {
    fn open() -> Self {
        Self(Some(dictionary::open_buffer()))
    }
    fn id(&self) -> Option<BufferId> {
        self.0
    }
    fn into_id(mut self) -> Option<BufferId> {
        self.0.take()
    }
}

impl Drop for SugBufGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            dictionary::close_buffer(id);
        }
    }
}

/// Read one .sug file into local structures without holding any `Slang` store borrow.
fn read(
    sugtime: i64,
    ftrie: &mut SpellTrie,
    r: &mut Reader,
) -> Result<(SpellTrie, SugBufGuard), i32> {
    // <SUGHEADER>: <fileID> <versionnr> <timestamp>
    let mut magic = [0u8; 6];
    for b in &mut magic {
        *b = r.byte() as u8;
    }
    if magic != *VIMSUGMAGIC {
        return Err(M_NOT_SUG);
    }
    let c = r.byte();
    if c < VIMSUGVERSION {
        return Err(M_OLD);
    } else if c > VIMSUGVERSION {
        return Err(M_NEWER);
    }
    // The timestamp must match the one in the .spl file.
    if r.get8ctime() != sugtime {
        return Err(M_MISMATCH);
    }
    // <SUGWORDTREE>: <wordtree>
    let mut strie = SpellTrie::default();
    if file_read::read_tree(r, &mut strie, false, 0) != 0 {
        return Err(M_READ_ERROR);
    }
    // <SUGTABLE>: <sugwcount> <sugline> ...
    // The table is kept in a buffer without a swap file: it is rarely used and large.
    let sugbuf = SugBufGuard::open();
    let wcount = r.get4c();
    if wcount < 0 {
        return Err(M_READ_ERROR);
    }
    // Read all the wordnr lists into the buffer, one NUL-terminated list per line.
    let mut line: Vec<u8> = Vec::with_capacity(100);
    for wordnr in 0..wcount {
        let Some(list) = r.nul_terminated() else {
            return Err(M_READ_ERROR);
        };
        line.clear();
        line.extend_from_slice(list);
        let appended = sugbuf
            .id()
            .and_then(dictionary::live_buffer_mut)
            .is_some_and(|mut buf| reovim_spell_sugtable_append(&mut buf, wordnr, &line));
        if !appended {
            return Err(M_READ_ERROR);
        }
    }
    // Count the words in the trees, needed to turn a word number into a word.
    // A damaged .spl file shows here first: only suggestions walk its whole tree.
    let counted = [ftrie, &mut strie]
        .into_iter()
        .all(|tree| sugtable::count_words(&tree.byts, &mut tree.idxs));
    if counted {
        Ok((strie, sugbuf))
    } else {
        Err(M_READ_ERROR)
    }
}

/// Build the NUL-terminated `.sug` path matching a `.spl` filename, or `None` if `fname`
/// does not end in `.spl` (case-insensitively when `ignore_case` is set).
fn sug_path_for_spl(fname: &[u8], ignore_case: bool) -> Option<Vec<u8>> {
    let dot_idx = fname.iter().rposition(|&b| b == b'.')?;
    let ext = &fname[dot_idx..];
    let matches = if ignore_case {
        ext.eq_ignore_ascii_case(b".spl")
    } else {
        ext == b".spl"
    };
    if !matches {
        return None;
    }
    let mut sug_fname = Vec::with_capacity(dot_idx + 5);
    sug_fname.extend_from_slice(&fname[..dot_idx]);
    sug_fname.extend_from_slice(b".sug\0");
    Some(sug_fname)
}

pub fn load() {
    let ignore_case = live_state::file_ignore_case();
    // Do this for all languages that support sound folding. The list is read again for each of
    // them: loading one polls events.
    for index in 0.. {
        let Some(slang) = SpellBlock::current()
            .languages()
            .get(index)
            .map(|lp| lp.lp_slang)
        else {
            break;
        };
        // Short borrow 1: mark loaded and snapshot inputs so no `STORE` borrow is held across
        // file I/O, error messages, or `sugtable::count_words` (`fast_breakcheck`).
        let Some((sug_fname, sugtime)) = slang
            .change(|slang| {
                if slang.sl_sugtime == 0 || slang.sl_sugloaded {
                    return None;
                }
                // Change ".spl" to ".sug" and open the file. When the file isn't found silently
                // skip it. Do set "sl_sugloaded" so that we don't try again and again.
                slang.sl_sugloaded = true;
                let sug_fname = sug_path_for_spl(slang.fname_bytes(), ignore_case)?;
                Some((sug_fname, slang.sl_sugtime))
            })
            .flatten()
        else {
            continue;
        };

        let Ok(sug_cstr) = CStr::from_bytes_until_nul(&sug_fname) else {
            continue;
        };
        let Some(mut fd) = LineReader::open(sug_cstr) else {
            continue;
        };
        let mut reader = Reader::read_all(&mut fd);
        drop(fd);
        let Some(mut ftrie) = slang.read(|slang| slang.sl_ftrie.clone()) else {
            continue;
        };

        match read(sugtime, &mut ftrie, &mut reader) {
            Ok((strie, sugbuf)) => {
                // Short borrow 2: commit loaded suggestion tree, buffer, and word counts.
                // If `slang` was unloaded meanwhile, `sugbuf` drops outside `STORE`.
                let mut sugbuf = Some(sugbuf);
                slang.change(|slang| {
                    if let Some(buf) = sugbuf.take() {
                        slang.sl_strie = strie;
                        slang.sl_sugbuf = buf.into_id();
                        slang.sl_ftrie.idxs = ftrie.idxs;
                    }
                });
            }
            Err(kind) => {
                let fmt: &[u8] = match kind {
                    M_NOT_SUG => b"E778: This does not look like a .sug file: %s",
                    M_OLD => b"E779: Old .sug file, needs to be updated: %s",
                    M_NEWER => b"E780: .sug file is for newer version of Vim: %s",
                    M_MISMATCH => b"E781: .sug file doesn't match .spl file: %s",
                    _ => b"E782: Error while reading .sug file: %s",
                };
                crate::spell_affix::semsg_fmt(
                    fmt,
                    &[crate::spell_affix::FormatArg::Bytes(
                        &sug_fname[..sug_fname.len() - 1],
                    )],
                );
                if kind == M_READ_ERROR {
                    slang.change(dictionary::clear_suggestion);
                }
            }
        }
    }
}
pub use load as reovim_spell_sugload_files;

#[cfg(test)]
mod tests {
    use super::sug_path_for_spl;

    #[test]
    fn sug_path_for_spl_replaces_extension_respecting_case_sensitivity() {
        assert_eq!(
            sug_path_for_spl(b"/tmp/en.utf-8.spl", false).as_deref(),
            Some(&b"/tmp/en.utf-8.sug\0"[..])
        );
        assert_eq!(sug_path_for_spl(b"/tmp/en.utf-8.SPL", false), None);
        assert_eq!(
            sug_path_for_spl(b"/tmp/en.utf-8.SPL", true).as_deref(),
            Some(&b"/tmp/en.utf-8.sug\0"[..])
        );
        assert_eq!(sug_path_for_spl(b"/tmp/en.utf-8.add", true), None);
        assert_eq!(sug_path_for_spl(b"/tmp/en_utf8", true), None);
    }
}
