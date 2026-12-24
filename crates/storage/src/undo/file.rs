//! Persistent undo file controllers compose the Rust record and tree kernels.
use super::{codec, io, metadata, retired, *};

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
fn read_buffer_extra_fields(stream: &mut io::BufferInfo) -> i32 {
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

/// Shows every header of the undo tree of `buf` to `visit`, until that returns false.
fn visit_headers(buf: LiveBuffer<'_>, mut visit: impl FnMut(&mut Header) -> bool) -> bool {
    let mark = retired::next_lastmark();
    let mut at = buf.read(buf::U_OLDHEAD).cast::<Header>();
    // SAFETY: the headers of a live buffer are linked by valid or null pointers, and nobody else
    // holds one of them on the main thread.
    unsafe {
        while let Some(header) = at.as_mut() {
            if header.walk != mark {
                header.walk = mark;
                if !visit(header) {
                    return false;
                }
            }
            let unseen = |link: *mut Header| link.as_ref().is_some_and(|to| to.walk != mark);
            at = if unseen(header.previous.pointer) {
                header.previous.pointer
            } else if unseen(header.alternate.pointer) {
                header.alternate.pointer
            } else if header.alternate_previous.pointer.is_null() {
                header.next.pointer
            } else {
                header.alternate_previous.pointer
            };
        }
    }
    true
}

/// Finds out every old size that the undo tree of `buf` has left open.
pub(super) fn count_all_old_sizes(buf: LiveBuffer<'_>) {
    visit_headers(buf, |header| {
        extmark::count_old_sizes(buf, &mut header.extmarks);
        true
    });
}

/// Whether the headers are the tree nvim writes: each one is reached exactly once from the oldest,
/// over `previous` (the change after it) and `alternate` (another change from the same text), its
/// `next` and `alternate_previous` name the header it was reached from, and nothing follows `new`.
/// Every walk over the headers relies on this to end, and freeing them to free each of them once.
fn headers_form_tree(links: &[[Option<usize>; 4]], [old, new, _]: [Option<usize>; 3]) -> bool {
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
    reached == links.len() && new.is_some_and(|index| links[index][1].is_none())
}

/// Validates unique header sequence numbers and resolves each header's 4 link indices plus the
/// `[old, new, cur]` root indices. Preserves Native's allocation-free small-tree path (`< 32`)
/// and linear expected time `HashMap` path (`>= 32`).
type ResolvedHeaderLinks = (Vec<[Option<usize>; 4]>, [Option<usize>; 3]);

fn resolve_header_links(
    entries: &[Option<HeaderSeqEntry>],
    roots: [i32; 3],
) -> Result<ResolvedHeaderLinks, &'static CStr> {
    let heads = entries.len();
    let sequences = if heads >= 32 {
        let mut map = std::collections::HashMap::<i32, (usize, bool)>::with_capacity(heads);
        for (index, entry) in entries.iter().enumerate() {
            if let Some(entry) = entry {
                map.entry(entry.seq)
                    .and_modify(|slot| slot.1 = true)
                    .or_insert((index, false));
            }
        }
        Some(map)
    } else {
        None
    };

    let mut resolved_links = vec![[None; 4]; heads];
    let mut root_indices = [None; 3];

    for (i, entry) in entries.iter().enumerate() {
        let Some(entry) = entry else {
            continue;
        };
        let duplicate = if let Some(map) = &sequences {
            map[&entry.seq].1
        } else {
            entries
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && matches!(other, Some(other) if other.seq == entry.seq))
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
                entries.iter().enumerate().find_map(|(j, other)| {
                    (j != i && matches!(other, Some(other) if other.seq == seq)).then_some(j)
                })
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
    // SAFETY: Entering and leaving verbose output is paired, on the main editor thread.
    unsafe {
        retired::verbose_enter();
        retired::file_message(message);
        retired::verbose_leave();
    }
}

/// Reports `E825: Corrupted undo file`, with `tag` naming the damaged part.
pub fn reovim_undo_corruption(tag: &CStr, name: &CStr) {
    retired::file_message(Message::Corrupted { tag, name });
}

/// The text at `text`, `None` when null.
///
/// # Safety
/// `text` is null or NUL-terminated, and stays unchanged while the result is used.
unsafe fn cstr_opt<'a>(text: *const u8) -> Option<&'a CStr> {
    // SAFETY: The caller's contract.
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text.cast()) })
}

/// # Safety
/// Buffer and digest are live. File services preserve Native FILE/descriptor contracts.
pub unsafe fn reovim_undo_write_file(name: *const u8, force: bool, b: *mut c_void, hash: *mut u8) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`, `hash` points to 32 readable bytes, and
    // `name` is null or NUL-terminated.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let original = cstr_opt(buf.read(buf::FULL_NAME).cast_const());
        let given = cstr_opt(name);
        let chosen = match given {
            Some(_) => None,
            None => original.and_then(|original| metadata::file_name(original, false)),
        };
        let Some(filename) = given.or(chosen.as_deref()) else {
            if reovim_base::live_state::verbose() > 0 {
                message(Message::CannotWriteInUndodir, true);
            }
            return;
        };
        // A labeled scope keeps the original single cleanup boundary and ordering.
        'write: {
            let perm = sanitize_undo_perm(original.map_or(0o600, retired::os_getperm));
            if retired::os_path_exists(filename) {
                if name.is_null() || !force {
                    let fd = retired::os_open(filename.as_ptr().cast(), retired::READ_FLAGS, 0);
                    if fd < 0 {
                        if !name.is_null() || reovim_base::live_state::verbose() > 0 {
                            message(Message::CannotReadExisting(filename), name.is_null());
                        }
                        break 'write;
                    }
                    let mut magic = [0u8; 9];
                    let len = crate::filesystem_descriptors::reovim_fileio_read_eintr(
                        fd,
                        magic.as_mut_ptr(),
                        9,
                        crate::filesystem_buffered::errno_ptr(),
                        4, // EINTR
                    );
                    retired::close(fd);
                    if len < 9 || magic != io::MAGIC {
                        if !name.is_null() || reovim_base::live_state::verbose() > 0 {
                            message(Message::NotAnUndoFile(filename), name.is_null());
                        }
                        break 'write;
                    }
                }
                retired::os_remove(filename);
            }
            if buf.read(buf::U_NUMHEAD) == 0 && buf.read(buf::U_LINE_PTR).is_null() {
                if reovim_base::live_state::verbose() > 0 {
                    message(Message::SkippingEmptyWrite, false);
                }
                break 'write;
            }
            let fd = retired::os_open(filename.as_ptr().cast(), retired::WRITE_FLAGS, perm);
            if fd < 0 {
                message(Message::CannotOpenForWrite(filename), false);
                break 'write;
            }
            retired::os_setperm(filename, perm);
            if reovim_base::live_state::verbose() > 0 {
                message(Message::WritingFile(filename), true);
            }
            if let Some(original) = original {
                retired::file_group(original, filename, fd, perm);
            }
            let fp = retired::fdopen(fd, c"w".as_ptr().cast());
            if fp.is_null() {
                message(Message::CannotOpenForWrite(filename), false);
                retired::close(fd);
                retired::os_remove(filename);
                break 'write;
            }
            undo_sync(true);
            let mut info = io::BufferInfo::new(b, fp);
            let hash_arr: &[u8; 32] = &*hash.cast::<[u8; 32]>();
            let mut write_ok = false;
            'encode: {
                if !codec::serialize_buffer(&mut info, buf, hash_arr) {
                    break 'encode;
                }
                let written = visit_headers(buf, |header| {
                    extmark::count_old_sizes(buf, &mut header.extmarks);
                    codec::serialize_header(&mut info, header)
                });
                if !written {
                    break 'encode;
                }
                write_ok = info.write_number(io::END_MAGIC, 2);
                if should_fsync(buf.read(buf::FSYNC), reovim_base::live_state::fsync())
                    && retired::fflush(fp) == 0
                    && retired::os_fsync(fd) != 0
                {
                    write_ok = false;
                }
            }
            retired::fclose(fp);
            if !write_ok {
                message(Message::WriteError(filename), false);
            }
            if let Some(original) = original {
                retired::file_acl(original, filename);
            }
        }
    }
}

/// # Safety
/// Digest contains 32 bytes; optional filenames and file services obey Native contracts.
pub unsafe fn reovim_undo_read_file(name: *mut u8, hash: *const u8, original: *const u8) {
    // SAFETY: Caller guarantees `hash` points to 32 readable bytes and `name`/`original` are
    // null or NUL-terminated.
    unsafe {
        let given = cstr_opt(name);
        let chosen = match given {
            Some(_) => None,
            None => cstr_opt(
                current_live_mut()
                    .as_ref()
                    .read(buf::FULL_NAME)
                    .cast_const(),
            )
            .and_then(|full| metadata::file_name(full, true)),
        };
        let Some(filename) = given.or(chosen.as_deref()) else {
            return;
        };
        if given.is_none()
            && cstr_opt(original).is_some_and(|text| !retired::owner_matches(text, filename))
        {
            if reovim_base::live_state::verbose() > 0 {
                message(Message::OwnerDiffers(filename), true);
            }
            return;
        }
        if reovim_base::live_state::verbose() > 0 {
            message(Message::ReadingFile(filename), true);
        }
        let fp = retired::os_fopen(filename.as_ptr().cast(), c"r".as_ptr().cast());
        let mut table: Vec<*mut Header> = Vec::new();
        let mut line = ptr::null_mut();
        let mut accepted = false;
        'read: {
            if fp.is_null() {
                if !name.is_null() || reovim_base::live_state::verbose() > 0 {
                    message(Message::CannotOpenForRead(filename), false);
                }
                break 'read;
            }
            let mut info = io::BufferInfo::new(current(), fp);
            let mut magic = [0u8; 9];
            if !info.read_exact_or_zero(&mut magic) || magic != io::MAGIC {
                message(Message::ReadNotUndoFile(filename), false);
                break 'read;
            }
            if info.read_i32(io::NumberWidth::U16) != i32::from(io::VERSION) {
                message(Message::IncompatibleFile(filename), false);
                break 'read;
            }
            let mut digest = [0u8; 32];
            if !info.read_exact_or_zero(&mut digest) {
                reovim_undo_corruption(c"hash", filename);
                break 'read;
            }
            let count = info.read_i32(io::NumberWidth::U32);
            if core::slice::from_raw_parts(hash, 32) != digest
                || count != current_live_mut().as_ref().line_count()
            {
                if reovim_base::live_state::verbose() > 0 || !name.is_null() {
                    message(Message::ContentsChanged, name.is_null());
                }
                break 'read;
            }
            let len = info.read_i32(io::NumberWidth::U32);
            if len < 0 {
                break 'read;
            }
            if len > 0 {
                line = info.read_string(len as usize);
            }
            let line_number = info.read_i32(io::NumberWidth::U32);
            let column = info.read_i32(io::NumberWidth::U32);
            if line_number < 0 || column < 0 {
                reovim_undo_corruption(c"line lnum/col", filename);
                break 'read;
            }
            let mut sequence = [0i32; 6];
            for n in &mut sequence {
                *n = info.read_i32(io::NumberWidth::U32);
            }
            let [old, new, cur, heads, last, current_sequence] = sequence;
            let time = info.read_number(io::NumberWidth::I64Time);
            let saved = read_buffer_extra_fields(&mut info);
            if heads > 0 {
                table.reserve((heads as usize).min(65_536));
            }
            let mut marker = info.read_i32(io::NumberWidth::U16);
            while marker == io::HEADER_MAGIC {
                if (table.len() as i32) >= heads {
                    reovim_undo_corruption(c"num_head too small", filename);
                    break 'read;
                }
                let header = codec::unserialize_header(&mut info, filename);
                if header.is_null() {
                    break 'read;
                }
                table.push(header);
                marker = info.read_i32(io::NumberWidth::U16);
            }
            if (table.len() as i32) != heads {
                reovim_undo_corruption(c"num_head", filename);
                break 'read;
            }
            if marker != io::END_MAGIC as i32 {
                reovim_undo_corruption(c"end marker", filename);
                break 'read;
            }
            let seq_entries: Vec<Option<HeaderSeqEntry>> = table
                .iter()
                .map(|&header| {
                    (!header.is_null()).then(|| HeaderSeqEntry {
                        seq: (*header).sequence,
                        links: [
                            (*header).next.sequence,
                            (*header).previous.sequence,
                            (*header).alternate.sequence,
                            (*header).alternate_previous.sequence,
                        ],
                    })
                })
                .collect();
            let (resolved_links, root_indices) =
                match resolve_header_links(&seq_entries, [old, new, cur]) {
                    Ok(res) => res,
                    Err(tag) => {
                        reovim_undo_corruption(tag, filename);
                        break 'read;
                    }
                };
            for (&header, links) in table.iter().zip(resolved_links.iter()) {
                if header.is_null() {
                    continue;
                }
                let target_ptrs = links.map(|opt| opt.map_or(ptr::null_mut(), |j| table[j]));
                (*header).next.pointer = target_ptrs[0];
                (*header).previous.pointer = target_ptrs[1];
                (*header).alternate.pointer = target_ptrs[2];
                (*header).alternate_previous.pointer = target_ptrs[3];
            }
            let mut buf = current_live_mut();
            undo_block_free(&mut buf);
            for (offset, index) in [buf::U_OLDHEAD, buf::U_NEWHEAD, buf::U_CURHEAD]
                .into_iter()
                .zip(root_indices)
            {
                buf.write(
                    offset,
                    index.map_or(ptr::null_mut(), |idx| table[idx].cast()),
                );
            }
            buf.write(buf::U_LINE_PTR, line);
            buf.write(buf::U_LINE_LNUM, line_number);
            buf.write(buf::U_LINE_COLNR, column);
            buf.write(buf::U_NUMHEAD, heads);
            buf.write(buf::U_SEQ_LAST, last);
            buf.write(buf::U_SEQ_CUR, current_sequence);
            buf.write(buf::U_TIME_CUR, time);
            buf.write(buf::U_SAVE_NR_LAST, saved);
            buf.write(buf::U_SAVE_NR_CUR, saved);
            buf.write(buf::UNDO_SYNCED, true);
            if !name.is_null() {
                message(Message::FinishedReading(filename), false);
            }
            accepted = true;
        }
        if !accepted {
            allocation::reovim_xfree(line.cast());
            for p in table {
                if !p.is_null() {
                    reovim_undo_free_header_data(p);
                }
            }
        }
        if !fp.is_null() {
            retired::fclose(fp);
        }
    }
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
            Some(HeaderSeqEntry {
                seq: 1,
                links: [0, 2, 0, 0],
            }),
            Some(HeaderSeqEntry {
                seq: 2,
                links: [1, 0, 0, 0],
            }),
        ];
        let (links, roots) = resolve_header_links(&entries, [1, 2, 0]).unwrap();
        assert_eq!(links[0], [None, Some(1), None, None]);
        assert_eq!(links[1], [Some(0), None, None, None]);
        assert_eq!(roots, [Some(0), Some(1), None]);

        // Duplicate sequence detection
        let dup = vec![
            Some(HeaderSeqEntry {
                seq: 5,
                links: [0; 4],
            }),
            Some(HeaderSeqEntry {
                seq: 5,
                links: [0; 4],
            }),
        ];
        assert_eq!(resolve_header_links(&dup, [0; 3]), Err(c"duplicate uh_seq"));

        // Large tree (>= 32) exercises HashMap path and self-link exclusion
        let large: Vec<Option<HeaderSeqEntry>> = (1..=40)
            .map(|seq| {
                Some(HeaderSeqEntry {
                    seq,
                    links: [seq - 1, if seq < 40 { seq + 1 } else { 0 }, seq, 0],
                })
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
        let entries: Vec<Option<HeaderSeqEntry>> = (1..=count as i32)
            .map(|seq| {
                Some(HeaderSeqEntry {
                    seq,
                    links: [seq - 1, if seq < last_seq { seq + 1 } else { 0 }, 0, 0],
                })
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
                .map(|&(seq, links)| Some(HeaderSeqEntry { seq, links }))
                .collect();
            resolve_header_links(&entries, roots).map(|_| ())
        };
        assert_eq!(resolve(&tree, [1, 4, 0]), Ok(()));
        assert_eq!(resolve(&tree, [1, 3, 2]), Ok(()));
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
