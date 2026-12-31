//! Writes the undo steps of a buffer to its undo file, and reads them back.
use super::{codec, io, metadata, retired, *};
use reovim_base::heap_text::c_string;
use reovim_base::text_file::path_of;
use std::{ffi::CString, fs::File, io::Read};

/// Sanitizes file permissions for an undofile, defaulting to `0o600` on error and masking to `0o666`.
#[inline]
fn sanitize_undo_perm(perm: i32) -> i32 {
    let base = if perm < 0 { 0o600 } else { perm };
    base & 0o666
}

/// Resolves whether to `fsync` the undofile from buffer-local (`>= 0`) or global `'fsync'`.
#[inline]
fn should_fsync(buf_fsync: i32, global_fsync: i32) -> bool {
    if buf_fsync >= 0 {
        buf_fsync != 0
    } else {
        global_fsync != 0
    }
}

/// Reads the TLV extra-fields section of a buffer undofile header and returns `save_nr_last`.
fn read_buffer_extra_fields(stream: &mut io::UndoReader) -> i32 {
    let mut saved = 0;
    loop {
        let len = stream.read_i32(io::NumberWidth::U8);
        if len == 0 || len == -1 {
            break;
        }
        let kind = stream.read_i32(io::NumberWidth::U8);
        if kind == 1 {
            saved = stream.read_i32(io::NumberWidth::U32);
        } else {
            for _ in 0..len {
                stream.read_i32(io::NumberWidth::U8);
            }
        }
    }
    saved
}

/// Sequence numbers read from one serialized `Header` (`[next, previous, alternate, alternate_previous]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeaderSeqEntry {
    seq: i32,
    links: [i32; 4],
}

/// Shows every step of the undo tree of `buf` to `visit`, until that returns false. The steps are not
/// borrowed while `visit` runs.
fn visit_steps(buf: LiveBuffer<'_>, mut visit: impl FnMut(UndoStepId) -> bool) -> bool {
    let mark = retired::next_lastmark();
    let mut at = buf.read(buf::U_OLDHEAD);
    while let Some(step) = at {
        let first_time = steps::with_step_mut(at, |header| {
            core::mem::replace(&mut header.walk, mark) != mark
        });
        if first_time == Some(true) && !visit(step) {
            return false;
        }
        at = with_steps(|steps| steps.walk_on(steps.get(at)?, mark));
    }
    true
}

/// Finds out the old sizes that the notes of `step` about marks have left open.
fn count_step(buf: LiveBuffer<'_>, step: UndoStepId) {
    let notes = steps::with_step_mut(Some(step), |header| core::mem::take(&mut header.extmarks));
    if let Some(mut notes) = notes {
        extmark::count_old_sizes(buf, &mut notes);
        steps::with_step_mut(Some(step), |header| header.extmarks = notes);
    }
}

/// Finds out every old size that the undo tree of `buf` has left open.
pub(super) fn count_all_old_sizes(buf: LiveBuffer<'_>) {
    visit_steps(buf, |step| {
        count_step(buf, step);
        true
    });
}

/// Whether the headers are the tree nvim writes: each one is reached exactly once from the oldest,
/// over `previous` (the change after it) and `alternate` (another change from the same text), its
/// `next` and `alternate_previous` name the header it was reached from.
/// Every walk over the headers relies on this to end, and freeing them to free each of them once.
///
/// Something may follow `new` only while there is a `cur`, a change that was undone: `:undo!` leaves
/// the change before the forgotten one as `new`, and another change that follows it as `cur`. The next
/// change gets its place from `cur` then, and without one from `new`.
fn headers_form_tree(links: &[[Option<usize>; 4]], [old, new, cur]: [Option<usize>; 3]) -> bool {
    let Some(oldest) = old else {
        return links.is_empty();
    };
    let mut reached = 0;
    let mut pending = vec![(oldest, [None, None])];
    while let Some((index, parents)) = pending.pop() {
        let [next, previous, alternate, alternate_previous] = links[index];
        // Each header has one place, so a second visit fails here.
        if [next, alternate_previous] != parents {
            return false;
        }
        reached += 1;
        pending.extend(previous.map(|child| (child, [Some(index), None])));
        pending.extend(alternate.map(|child| (child, [next, Some(index)])));
    }
    let is_leaf = |index: usize| links[index][1].is_none();
    reached == links.len() && new.is_some_and(|index| cur.is_some() || is_leaf(index))
}

/// Validates unique header sequence numbers and resolves each header's 4 link indices plus the
/// `[old, new, cur]` root indices. Preserves Native's allocation-free small-tree path (`< 32`)
/// and linear expected time `HashMap` path (`>= 32`).
type ResolvedHeaderLinks = (Vec<[Option<usize>; 4]>, [Option<usize>; 3]);

fn resolve_header_links(
    entries: &[HeaderSeqEntry],
    roots: [i32; 3],
) -> Result<ResolvedHeaderLinks, &'static CStr> {
    let heads = entries.len();
    let sequences = if heads >= 32 {
        let mut map = std::collections::HashMap::<i32, (usize, bool)>::with_capacity(heads);
        for (index, entry) in entries.iter().enumerate() {
            map.entry(entry.seq)
                .and_modify(|slot| slot.1 = true)
                .or_insert((index, false));
        }
        Some(map)
    } else {
        None
    };

    let mut resolved_links = vec![[None; 4]; heads];
    let mut root_indices = [None; 3];

    for (i, entry) in entries.iter().enumerate() {
        let duplicate = if let Some(map) = &sequences {
            map[&entry.seq].1
        } else {
            entries
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && other.seq == entry.seq)
        };
        if duplicate {
            return Err(c"duplicate uh_seq");
        }
        for (slot, &seq) in resolved_links[i].iter_mut().zip(entry.links.iter()) {
            *slot = if let Some(map) = &sequences {
                map.get(&seq)
                    .map(|&(index, _)| index)
                    .filter(|&index| index != i)
            } else {
                entries
                    .iter()
                    .enumerate()
                    .find_map(|(j, other)| (j != i && other.seq == seq).then_some(j))
            };
        }
        for (slot, root_seq) in root_indices.iter_mut().zip(roots) {
            if root_seq > 0 && slot.is_none() && entry.seq == root_seq {
                *slot = Some(i);
            }
        }
    }

    if !headers_form_tree(&resolved_links, root_indices) {
        return Err(c"header links");
    }
    Ok((resolved_links, root_indices))
}

/// What reading or writing an undo file tells the user, with the undo file's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoFileMessage<'a> {
    CannotWriteInUndodir,
    CannotReadExisting(&'a CStr),
    NotAnUndoFile(&'a CStr),
    SkippingEmptyWrite,
    CannotOpenForWrite(&'a CStr),
    WritingFile(&'a CStr),
    WriteError(&'a CStr),
    OwnerDiffers(&'a CStr),
    ReadingFile(&'a CStr),
    CannotOpenForRead(&'a CStr),
    ReadNotUndoFile(&'a CStr),
    IncompatibleFile(&'a CStr),
    ContentsChanged,
    FinishedReading(&'a CStr),
    /// `tag` names the damaged part.
    Corrupted {
        tag: &'a CStr,
        name: &'a CStr,
    },
}
use UndoFileMessage as Message;

fn message(message: Message<'_>, verbose: bool) {
    if !verbose {
        return retired::file_message(message);
    }
    retired::verbose_enter();
    retired::file_message(message);
    retired::verbose_leave();
}

/// Reports `E825: Corrupted undo file`, with `tag` naming the damaged part.
pub fn reovim_undo_corruption(tag: &CStr, name: &CStr) {
    retired::file_message(Message::Corrupted { tag, name });
}

/// Whether the new undo file can take the place of the one at `filename`: it is one that we wrote.
fn is_undo_file(mut existing: &File) -> bool {
    let mut magic = [0u8; 9];
    existing.read_exact(&mut magic).is_ok() && magic == io::MAGIC
}

/// Makes the undo file, which must not be there yet: no link at its place is followed.
fn create(filename: &CStr, perm: i32) -> std::io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, perm.cast_unsigned());
    #[cfg(not(unix))]
    let _ = perm;
    options.open(path_of(filename))
}

/// Gives the undo file the group of the text file.
fn take_group(original: &CStr, filename: &CStr, file: &File, perm: i32) {
    #[cfg(unix)]
    retired::file_group(
        original,
        filename,
        std::os::fd::AsRawFd::as_raw_fd(file),
        perm,
    );
    #[cfg(not(unix))]
    let _ = (original, filename, file, perm);
}

fn sync(file: &File) -> bool {
    #[cfg(unix)]
    return retired::os_fsync(std::os::fd::AsRawFd::as_raw_fd(file)) == 0;
    #[cfg(not(unix))]
    file.sync_all().is_ok()
}

/// Offloads the undo file's `fsync` to the shared background worker pool using a cloned
/// `FD_CLOEXEC` descriptor, coalesced per undo path. Falls back to synchronous [`sync`] if cloning
/// fails or the editor is already draining for exit.
fn schedule_sync(file: &File, filename: &CStr) -> bool {
    #[cfg(unix)]
    if let Ok(cloned) = file.try_clone() {
        let key = reovim_base::async_flush::FlushKey::Undo(filename.to_bytes().to_vec());
        let owned_name = filename.to_owned();
        if reovim_base::async_flush::submit(
            key,
            cloned,
            sync,
            Box::new(move || {
                if !reovim_base::editor_globals::exiting() {
                    message(Message::WriteError(&owned_name), false);
                }
            }),
        ) {
            return true;
        }
    }
    #[cfg(not(unix))]
    let _ = filename;
    sync(file)
}

/// Writes all of the undo tree of `buf`; false when that failed.
fn write_tree(file: File, filename: &CStr, buf: LiveBuffer<'_>, hash: &[u8; 32]) -> bool {
    let mut info = io::UndoWriter::new(file);
    if !codec::serialize_buffer(&mut info, buf, hash) {
        return false;
    }
    let written = visit_steps(buf, |step| {
        count_step(buf, step);
        with_steps(|steps| {
            steps
                .get(Some(step))
                .is_some_and(|header| codec::serialize_header(&mut info, steps, header))
        })
    });
    if !written {
        return false;
    }
    if !info.write_number(io::END_MAGIC, 2) {
        return false;
    }
    let Some(file) = info.flushed() else {
        return false;
    };
    if should_fsync(buf.read(buf::FSYNC), reovim_base::live_state::fsync()) {
        return schedule_sync(file, filename);
    }
    true
}

/// `:wundo {name}`, or with no name what 'undofile' writes next to the file: `hash` is that of the
/// text on disk.
pub fn reovim_undo_write_file(
    given: Option<&CStr>,
    force: bool,
    buf: LiveBuffer<'_>,
    hash: &[u8; 32],
) {
    let original = buf.read_cstr(buf::FULL_NAME);
    let chosen = match given {
        Some(_) => None,
        None => original
            .as_deref()
            .and_then(|original| metadata::file_name(original, false)),
    };
    let verbose = || reovim_base::live_state::verbose() > 0;
    let Some(filename) = given.or(chosen.as_deref()) else {
        if verbose() {
            message(Message::CannotWriteInUndodir, true);
        }
        return;
    };
    let perm = sanitize_undo_perm(original.as_deref().map_or(0o600, retired::os_getperm));
    if retired::os_path_exists(filename) {
        if given.is_none() || !force {
            let refused = match File::open(path_of(filename)) {
                Err(_) => Some(Message::CannotReadExisting(filename)),
                Ok(existing) if !is_undo_file(&existing) => Some(Message::NotAnUndoFile(filename)),
                Ok(_) => None,
            };
            if let Some(refused) = refused {
                if given.is_some() || verbose() {
                    message(refused, given.is_none());
                }
                return;
            }
        }
        retired::os_remove(filename);
    }
    if buf.read(buf::U_NUMHEAD) == 0 && buf.read_cstr(buf::U_LINE_PTR).is_none() {
        if verbose() {
            message(Message::SkippingEmptyWrite, false);
        }
        return;
    }
    let Ok(file) = create(filename, perm) else {
        message(Message::CannotOpenForWrite(filename), false);
        return;
    };
    retired::os_setperm(filename, perm);
    if verbose() {
        message(Message::WritingFile(filename), true);
    }
    if let Some(original) = &original {
        take_group(original, filename, &file, perm);
    }
    undo_sync(true);
    if !write_tree(file, filename, buf, hash) {
        message(Message::WriteError(filename), false);
    }
    if let Some(original) = &original {
        retired::file_acl(original, filename);
    }
}

/// What an undo file says about its buffer, and the steps in it.
struct ReadTree {
    line: Option<CString>,
    line_number: i32,
    column: i32,
    last: i32,
    current: i32,
    time: i64,
    saved: i32,
    steps: Vec<codec::ReadStep>,
    links: Vec<[Option<usize>; 4]>,
    roots: [Option<usize>; 3],
}

/// Reads the undo file `filename` for a buffer with `line_count` lines whose text has the digest
/// `hash`. `None` when it is not for that text or is damaged; the user knows then, but that a changed
/// text is no news when the file was not `asked` for.
fn read_tree(
    file: File,
    filename: &CStr,
    hash: &[u8; 32],
    line_count: i32,
    asked: bool,
) -> Option<ReadTree> {
    let damaged = |tag| {
        reovim_undo_corruption(tag, filename);
        None
    };
    let mut info = io::UndoReader::new(file);
    let mut magic = [0u8; 9];
    if !info.read_exact_or_zero(&mut magic) || magic != io::MAGIC {
        message(Message::ReadNotUndoFile(filename), false);
        return None;
    }
    if info.read_i32(io::NumberWidth::U16) != i32::from(io::VERSION) {
        message(Message::IncompatibleFile(filename), false);
        return None;
    }
    let mut digest = [0u8; 32];
    if !info.read_exact_or_zero(&mut digest) {
        return damaged(c"hash");
    }
    let count = info.read_i32(io::NumberWidth::U32);
    if *hash != digest || count != line_count {
        if reovim_base::live_state::verbose() > 0 || asked {
            message(Message::ContentsChanged, !asked);
        }
        return None;
    }
    let len = info.read_i32(io::NumberWidth::U32);
    if len < 0 {
        return None;
    }
    let line = if len > 0 {
        info.read_text(len as usize).map(c_string)
    } else {
        None
    };
    let line_number = info.read_i32(io::NumberWidth::U32);
    let column = info.read_i32(io::NumberWidth::U32);
    if line_number < 0 || column < 0 {
        return damaged(c"line lnum/col");
    }
    let [old, new, cur, heads, last, current] =
        [(); 6].map(|()| info.read_i32(io::NumberWidth::U32));
    let time = info.read_number(io::NumberWidth::I64Time);
    let saved = read_buffer_extra_fields(&mut info);
    let mut steps = Vec::with_capacity(heads.clamp(0, 65_536) as usize);
    let mut marker = info.read_i32(io::NumberWidth::U16);
    while marker == io::HEADER_MAGIC {
        if steps.len() as i32 >= heads {
            return damaged(c"num_head too small");
        }
        steps.push(codec::unserialize_header(&mut info, filename)?);
        marker = info.read_i32(io::NumberWidth::U16);
    }
    if steps.len() as i32 != heads {
        return damaged(c"num_head");
    }
    if marker != io::END_MAGIC as i32 {
        return damaged(c"end marker");
    }
    let entries: Vec<HeaderSeqEntry> = steps
        .iter()
        .map(|step| HeaderSeqEntry {
            seq: step.header.sequence,
            links: step.neighbours,
        })
        .collect();
    match resolve_header_links(&entries, [old, new, cur]) {
        Ok((links, roots)) => Some(ReadTree {
            line,
            line_number,
            column,
            last,
            current,
            time,
            saved,
            steps,
            links,
            roots,
        }),
        Err(tag) => damaged(tag),
    }
}

/// Makes `read` the undo tree of `buf` in place of the one that it has.
fn take_tree(buf: &mut LiveBufferMut<'_>, read: ReadTree) {
    undo_block_free(buf);
    let count = read.steps.len() as i32;
    let roots = steps::with_steps_mut(|steps| {
        let ids: Vec<UndoStepId> = read
            .steps
            .into_iter()
            .map(|step| steps.insert(step.header))
            .collect();
        let id_of = |index: Option<usize>| index.map(|index| ids[index]);
        for (&id, links) in ids.iter().zip(read.links) {
            if let Some(header) = steps.get_mut(Some(id)) {
                [
                    header.next,
                    header.previous,
                    header.alternate,
                    header.alternate_previous,
                ] = links.map(id_of);
            }
        }
        read.roots.map(id_of)
    });
    for (head, step) in [buf::U_OLDHEAD, buf::U_NEWHEAD, buf::U_CURHEAD]
        .into_iter()
        .zip(roots)
    {
        buf.write(head, step);
    }
    let line = read.line.map(|line| OptionText::copy_of(line.to_bytes()));
    buf.set_text(buf::U_LINE_PTR, line);
    buf.write(buf::U_LINE_LNUM, read.line_number);
    buf.write(buf::U_LINE_COLNR, read.column);
    buf.write(buf::U_NUMHEAD, count);
    buf.write(buf::U_SEQ_LAST, read.last);
    buf.write(buf::U_SEQ_CUR, read.current);
    buf.write(buf::U_TIME_CUR, read.time);
    buf.write(buf::U_SAVE_NR_LAST, read.saved);
    buf.write(buf::U_SAVE_NR_CUR, read.saved);
    buf.write(buf::UNDO_SYNCED, true);
}

/// `:rundo {name}`, or with no name what 'undofile' reads for the current buffer, whose file is
/// `original`: `hash` is the digest of the text.
pub fn read_undo_file(given: Option<&CStr>, hash: &[u8; 32], original: Option<&CStr>) {
    let verbose = || reovim_base::live_state::verbose() > 0;
    let full = current_live_mut().read_cstr(buf::FULL_NAME);
    let chosen = match given {
        Some(_) => None,
        None => full
            .as_deref()
            .and_then(|full| metadata::file_name(full, true)),
    };
    let Some(filename) = given.or(chosen.as_deref()) else {
        return;
    };
    if given.is_none() && original.is_some_and(|text| !retired::owner_matches(text, filename)) {
        if verbose() {
            message(Message::OwnerDiffers(filename), true);
        }
        return;
    }
    if verbose() {
        message(Message::ReadingFile(filename), true);
    }
    let Ok(file) = File::open(path_of(filename)) else {
        if given.is_some() || verbose() {
            message(Message::CannotOpenForRead(filename), false);
        }
        return;
    };
    let line_count = current_live_mut().as_ref().line_count();
    let Some(tree) = read_tree(file, filename, hash, line_count, given.is_some()) else {
        return;
    };
    take_tree(&mut current_live_mut(), tree);
    if given.is_some() {
        message(Message::FinishedReading(filename), false);
    }
}

/// Reads the undo file of the current buffer for the text and the name of `buf`.
pub fn read_for(buf: LiveBuffer<'_>) {
    let name = buf.read_cstr(buf::FNAME);
    read_undo_file(None, &metadata::text_hash(buf), name.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_perm_and_fsync_rules() {
        assert_eq!(sanitize_undo_perm(-1), 0o600);
        assert_eq!(sanitize_undo_perm(0o755), 0o644);
        assert!(should_fsync(1, 0));
        assert!(!should_fsync(0, 1));
        assert!(should_fsync(-1, 1));
        assert!(!should_fsync(-1, 0));
    }

    #[test]
    fn resolve_header_links_small_and_large_trees() {
        let entries = vec![
            HeaderSeqEntry {
                seq: 1,
                links: [0, 2, 0, 0],
            },
            HeaderSeqEntry {
                seq: 2,
                links: [1, 0, 0, 0],
            },
        ];
        let (links, roots) = resolve_header_links(&entries, [1, 2, 0]).unwrap();
        assert_eq!(links[0], [None, Some(1), None, None]);
        assert_eq!(links[1], [Some(0), None, None, None]);
        assert_eq!(roots, [Some(0), Some(1), None]);

        // Duplicate sequence detection
        let dup = vec![
            HeaderSeqEntry {
                seq: 5,
                links: [0; 4],
            },
            HeaderSeqEntry {
                seq: 5,
                links: [0; 4],
            },
        ];
        assert_eq!(resolve_header_links(&dup, [0; 3]), Err(c"duplicate uh_seq"));

        // Large tree (>= 32) exercises HashMap path and self-link exclusion
        let large: Vec<HeaderSeqEntry> = (1..=40)
            .map(|seq| HeaderSeqEntry {
                seq,
                links: [seq - 1, if seq < 40 { seq + 1 } else { 0 }, seq, 0],
            })
            .collect();
        let (links, roots) = resolve_header_links(&large, [1, 40, 20]).unwrap();
        assert_eq!(links[0], [None, Some(1), None, None]);
        assert_eq!(links[39], [Some(38), None, None, None]);
        assert_eq!(roots, [Some(0), Some(39), Some(19)]);
    }

    #[test]
    fn resolve_header_links_exceeds_i16_max_without_panicking() {
        let count = i16::MAX as usize + 100;
        let last_seq = count as i32;
        let entries: Vec<HeaderSeqEntry> = (1..=count as i32)
            .map(|seq| HeaderSeqEntry {
                seq,
                links: [seq - 1, if seq < last_seq { seq + 1 } else { 0 }, 0, 0],
            })
            .collect();
        let (links, roots) = resolve_header_links(&entries, [1, last_seq, last_seq]).unwrap();
        assert_eq!(roots, [Some(0), Some(count - 1), Some(count - 1)]);
        assert_eq!(links[count - 1], [Some(count - 2), None, None, None]);
    }

    #[test]
    fn only_a_tree_of_headers_is_accepted() {
        // 1 - 2 - 4 with 3 as another change from the text before 2.
        let tree = [
            (1, [0, 2, 0, 0]),
            (2, [1, 4, 3, 0]),
            (3, [1, 0, 0, 2]),
            (4, [2, 0, 0, 0]),
        ];
        let resolve = |tree: &[(i32, [i32; 4])], roots| {
            let entries: Vec<_> = tree
                .iter()
                .map(|&(seq, links)| HeaderSeqEntry { seq, links })
                .collect();
            resolve_header_links(&entries, roots).map(|_| ())
        };
        assert_eq!(resolve(&tree, [1, 4, 0]), Ok(()));
        assert_eq!(resolve(&tree, [1, 3, 2]), Ok(()));
        // `:undo!` of another change from the text before 2 left this.
        assert_eq!(resolve(&tree, [1, 1, 2]), Ok(()));
        assert_eq!(resolve(&[], [0; 3]), Ok(()));
        for roots in [[0, 4, 0], [2, 4, 0], [1, 0, 0], [1, 2, 0]] {
            assert_eq!(resolve(&tree, roots), Err(c"header links"));
        }
        for (header, link) in (0..4).flat_map(|header| (0..4).map(move |link| (header, link))) {
            for seq in (0..=5).filter(|&seq| seq != tree[header].0) {
                let mut damaged = tree;
                damaged[header].1[link] = seq;
                let same = seq % 5 == tree[header].1[link];
                let result = resolve(&damaged, [1, 4, 0]);
                assert_eq!(result.is_ok(), same, "{header} {link} {seq}");
            }
        }
    }
}
