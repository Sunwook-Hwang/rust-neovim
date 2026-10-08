//! Persistent undo file controllers compose the Rust record and tree kernels.
use super::{codec, debug, io, metadata, *};
#[repr(C)]
pub struct FileHost {
    pub metadata: *const metadata::MetadataHost,
    pub codec: *const codec::CodecHost,
    pub debug: *const debug::DebugHost,
    pub verbose: *const i64,
    pub last_mark: *mut i32,
    pub full_name: usize,
    pub fsync_option: usize,
    pub global_fsync: *const i32,
    pub read_flags: i32,
    pub write_flags: i32,
    pub open: unsafe extern "C" fn(*const u8, i32, i32) -> i32,
    pub descriptor_read: unsafe extern "C" fn(i32, *mut u8, usize) -> isize,
    pub descriptor_close: unsafe extern "C" fn(i32) -> i32,
    pub remove: unsafe extern "C" fn(*const u8) -> i32,
    pub permission: unsafe extern "C" fn(*const u8) -> i32,
    pub set_permission: unsafe extern "C" fn(*const u8, i32) -> i32,
    pub group: unsafe extern "C" fn(*const u8, *const u8, i32, i32),
    pub acl: unsafe extern "C" fn(*const u8, *const u8),
    pub owner_matches: unsafe extern "C" fn(*const u8, *const u8) -> bool,
    pub fdopen: unsafe extern "C" fn(i32, *const u8) -> *mut c_void,
    pub fopen: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    pub fclose: unsafe extern "C" fn(*mut c_void) -> i32,
    pub flush: unsafe extern "C" fn(*mut c_void) -> i32,
    pub fsync: unsafe extern "C" fn(i32) -> i32,
    pub verbose_enter: unsafe extern "C" fn(),
    pub verbose_leave: unsafe extern "C" fn(),
    pub message: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i64, i64),
}
unsafe fn message(h: &FileHost, kind: i32, name: *const u8, verbose: bool) {
    unsafe {
        if verbose {
            (h.verbose_enter)();
        }
        (h.message)(kind, name, ptr::null(), 0, 0);
        if verbose {
            (h.verbose_leave)();
        }
    }
}
/// # Safety
/// Error strings are terminated and host messages use Native ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_corruption(
    tag: *const u8,
    name: *const u8,
    host: *const FileHost,
) {
    unsafe {
        ((*host).message)(14, name, tag, 0, 0);
    }
}
/// # Safety
/// Buffer and digest are live. File services preserve Native FILE/descriptor contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_write_file(
    name: *const u8,
    force: bool,
    b: *mut c_void,
    hash: *mut u8,
    host: *const FileHost,
) {
    unsafe {
        let h = &*host;
        let meta = &*h.metadata;
        let u = &*meta.undo;
        let l = &*meta.lifecycle;
        let c = &*h.codec;
        let a = u.allocation;
        let filename = if name.is_null() {
            metadata::reovim_undo_file_name(*field::<*mut u8>(b, h.full_name), false, h.metadata)
        } else {
            name.cast_mut()
        };
        if filename.is_null() {
            if *h.verbose > 0 {
                message(h, 0, filename, true);
            }
            return;
        }
        // A labeled scope keeps the original single cleanup boundary and ordering.
        'write: {
            let original = *field::<*mut u8>(b, h.full_name);
            let mut perm = if original.is_null() {
                0o600
            } else {
                (h.permission)(original)
            };
            if perm < 0 {
                perm = 0o600;
            }
            perm &= 0o666;
            if (l.exists)(filename) {
                if name.is_null() || !force {
                    let fd = (h.open)(filename, h.read_flags, 0);
                    if fd < 0 {
                        if !name.is_null() || *h.verbose > 0 {
                            message(h, 1, filename, name.is_null());
                        }
                        break 'write;
                    }
                    let mut magic = [0u8; 9];
                    let len = (h.descriptor_read)(fd, magic.as_mut_ptr(), 9);
                    (h.descriptor_close)(fd);
                    if len < 9 || magic != *b"Vim\x9fUnDo\xe5" {
                        if !name.is_null() || *h.verbose > 0 {
                            message(h, 2, filename, name.is_null());
                        }
                        break 'write;
                    }
                }
                (h.remove)(filename);
            }
            if *field::<i32>(b, u.count) == 0 && (*field::<*mut u8>(b, u.saved_line)).is_null() {
                if *h.verbose > 0 {
                    message(h, 3, filename, false);
                }
                break 'write;
            }
            let fd = (h.open)(filename, h.write_flags, perm);
            if fd < 0 {
                message(h, 4, filename, false);
                break 'write;
            }
            (h.set_permission)(filename, perm);
            if *h.verbose > 0 {
                message(h, 5, filename, true);
            }
            if !h.debug.is_null() {
                debug::reovim_undo_check(false, h.debug);
            }
            (h.group)(*field::<*mut u8>(b, h.full_name), filename, fd, perm);
            let fp = (h.fdopen)(fd, c"w".as_ptr().cast());
            if fp.is_null() {
                message(h, 4, filename, false);
                (h.descriptor_close)(fd);
                (h.remove)(filename);
                break 'write;
            }
            reovim_undo_sync(true, meta.undo);
            let mut info = io::BufferInfo {
                buffer: b,
                stream: fp,
            };
            let mut write_ok = false;
            'encode: {
                if !codec::reovim_undo_serialize_buffer(&mut info, hash, h.codec) {
                    break 'encode;
                }
                *h.last_mark += 1;
                let mark = *h.last_mark;
                let mut header = *field::<*mut Header>(b, u.oldest);
                let mut written = 0;
                while !header.is_null() {
                    if (*header).walk != mark {
                        (*header).walk = mark;
                        written += 1;
                        if !codec::reovim_undo_serialize_header(&mut info, header, h.codec) {
                            break 'encode;
                        }
                    }
                    header = if !(*header).previous.pointer.is_null()
                        && (*(*header).previous.pointer).walk != mark
                    {
                        (*header).previous.pointer
                    } else if !(*header).alternate.pointer.is_null()
                        && (*(*header).alternate.pointer).walk != mark
                    {
                        (*header).alternate.pointer
                    } else if !(*header).next.pointer.is_null()
                        && (*header).alternate_previous.pointer.is_null()
                        && (*(*header).next.pointer).walk != mark
                    {
                        (*header).next.pointer
                    } else if !(*header).alternate_previous.pointer.is_null() {
                        (*header).alternate_previous.pointer
                    } else {
                        (*header).next.pointer
                    };
                }
                write_ok = io::reovim_undo_write_number(&mut info, 0xe7aa, 2, c.io);
                if !h.debug.is_null() && written != *field::<i32>(b, u.count) {
                    (h.message)(
                        15,
                        ptr::null(),
                        ptr::null(),
                        i64::from(written),
                        i64::from(*field::<i32>(b, u.count)),
                    );
                }
                let sync = *field::<i32>(b, h.fsync_option);
                if (if sync >= 0 {
                    sync != 0
                } else {
                    *h.global_fsync != 0
                }) && (h.flush)(fp) == 0
                    && (h.fsync)(fd) != 0
                {
                    write_ok = false;
                }
            }
            (h.fclose)(fp);
            if !write_ok {
                message(h, 6, filename, false);
            }
            let original = *field::<*mut u8>(b, h.full_name);
            if !original.is_null() {
                (h.acl)(original, filename);
            }
        }
        if filename.cast_const() != name {
            allocation::reovim_xfree(filename.cast(), a);
        }
    }
}
/// # Safety
/// Digest contains 32 bytes; optional filenames and file services obey Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_read_file(
    name: *mut u8,
    hash: *const u8,
    original: *const u8,
    host: *const FileHost,
) {
    unsafe {
        let h = &*host;
        let meta = &*h.metadata;
        let u = &*meta.undo;
        let c = &*h.codec;
        let io = &*c.io;
        let a = u.allocation;
        let filename = if name.is_null() {
            metadata::reovim_undo_file_name(
                *field::<*mut u8>(current(u), h.full_name),
                true,
                h.metadata,
            )
        } else {
            name
        };
        if filename.is_null() {
            return;
        }
        if name.is_null() && !(h.owner_matches)(original, filename) {
            if *h.verbose > 0 {
                message(h, 7, filename, true);
            }
            // Preserve the Native early return, including its allocated-name ownership.
            return;
        }
        if *h.verbose > 0 {
            message(h, 8, filename, true);
        }
        let fp = (h.fopen)(filename, c"r".as_ptr().cast());
        let mut table: *mut *mut Header = ptr::null_mut();
        let mut line = ptr::null_mut();
        let mut read_headers = 0i32;
        let mut used: *mut i32 = ptr::null_mut();
        let mut accepted = false;
        'read: {
            if fp.is_null() {
                if !name.is_null() || *h.verbose > 0 {
                    message(h, 9, filename, false);
                }
                break 'read;
            }
            let mut info = io::BufferInfo {
                buffer: current(u),
                stream: fp,
            };
            let mut magic = [0u8; 9];
            if (io.read)(magic.as_mut_ptr().cast(), 9, 1, fp) != 1 || magic != *b"Vim\x9fUnDo\xe5" {
                message(h, 10, filename, false);
                break 'read;
            }
            if (io.short)(fp) != 3 {
                message(h, 11, filename, false);
                break 'read;
            }
            let mut digest = [0u8; 32];
            if !io::reovim_undo_read(&mut info, digest.as_mut_ptr(), 32, c.io) {
                reovim_undo_corruption(c"hash".as_ptr().cast(), filename, host);
                break 'read;
            }
            let count = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
            if core::slice::from_raw_parts(hash, 32) != digest
                || count != (*state(current(u), u)).count
            {
                if *h.verbose > 0 || !name.is_null() {
                    message(h, 12, filename, name.is_null());
                }
                break 'read;
            }
            let len = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
            if len < 0 {
                break 'read;
            }
            if len > 0 {
                line = io::reovim_undo_read_string(&mut info, len as usize, c.io);
            }
            let line_number = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
            let column = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
            if line_number < 0 || column < 0 {
                reovim_undo_corruption(c"line lnum/col".as_ptr().cast(), filename, host);
                break 'read;
            }
            let mut sequence = [0i32; 6];
            for n in &mut sequence {
                *n = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
            }
            let [old, new, cur, heads, last, current_sequence] = sequence;
            let time = io::reovim_undo_read_number(&mut info, 3, c.io);
            let mut saved = 0;
            loop {
                let len = io::reovim_undo_read_number(&mut info, 2, c.io) as i32;
                if len == 0 || len == -1 {
                    break;
                }
                let kind = io::reovim_undo_read_number(&mut info, 2, c.io) as i32;
                if kind == 1 {
                    saved = io::reovim_undo_read_number(&mut info, 0, c.io) as i32;
                } else {
                    for _ in 0..len {
                        io::reovim_undo_read_number(&mut info, 2, c.io);
                    }
                }
            }
            if heads > 0 && (heads as usize) < usize::MAX / core::mem::size_of::<*mut Header>() {
                table = allocation::reovim_xmalloc(
                    heads as usize * core::mem::size_of::<*mut Header>(),
                    a,
                )
                .cast();
            }
            let mut marker = io::reovim_undo_read_number(&mut info, 1, c.io) as i32;
            while marker == 0x5fd0 {
                if read_headers >= heads {
                    reovim_undo_corruption(c"num_head too small".as_ptr().cast(), filename, host);
                    break 'read;
                }
                let header = codec::reovim_undo_unserialize_header(&mut info, filename, h.codec);
                if header.is_null() {
                    break 'read;
                }
                *table.add(read_headers as usize) = header;
                read_headers += 1;
                marker = io::reovim_undo_read_number(&mut info, 1, c.io) as i32;
            }
            if read_headers != heads {
                reovim_undo_corruption(c"num_head".as_ptr().cast(), filename, host);
                break 'read;
            }
            if marker != 0xe7aa {
                reovim_undo_corruption(c"end marker".as_ptr().cast(), filename, host);
                break 'read;
            }
            if !h.debug.is_null() {
                let amount = heads as usize * core::mem::size_of::<i32>() + 1;
                used = allocation::reovim_xmalloc(amount, a).cast();
                ptr::write_bytes(used.cast::<u8>(), 0, amount);
            }
            // Keep the allocation-free small-tree path. Larger histories resolve
            // sequence links in linear expected time, retaining first-match order.
            let sequences = if heads >= 32 {
                let mut map =
                    std::collections::HashMap::<i32, (usize, bool)>::with_capacity(heads as usize);
                for index in 0..heads as usize {
                    let header = *table.add(index);
                    if !header.is_null() {
                        map.entry((*header).sequence)
                            .and_modify(|entry| entry.1 = true)
                            .or_insert((index, false));
                    }
                }
                Some(map)
            } else {
                None
            };
            let mut indices = [-1i16; 3];
            for i in 0..heads as usize {
                let header = *table.add(i);
                if header.is_null() {
                    continue;
                }
                let duplicate = if let Some(map) = &sequences {
                    map[&(*header).sequence].1
                } else {
                    (0..heads as usize).any(|j| {
                        let other = *table.add(j);
                        !other.is_null() && i != j && (*header).sequence == (*other).sequence
                    })
                };
                if duplicate {
                    reovim_undo_corruption(c"duplicate uh_seq".as_ptr().cast(), filename, host);
                    break 'read;
                }
                for link in [
                    ptr::addr_of_mut!((*header).next),
                    ptr::addr_of_mut!((*header).previous),
                    ptr::addr_of_mut!((*header).alternate),
                    ptr::addr_of_mut!((*header).alternate_previous),
                ] {
                    let sequence = (*link).sequence;
                    (*link).pointer = ptr::null_mut();
                    let index = if let Some(map) = &sequences {
                        map.get(&sequence)
                            .map(|&(index, _)| index)
                            .filter(|&index| index != i)
                    } else {
                        (0..heads as usize).find(|&j| {
                            let other = *table.add(j);
                            !other.is_null() && i != j && (*other).sequence == sequence
                        })
                    };
                    if let Some(j) = index {
                        (*link).pointer = *table.add(j);
                        if !used.is_null() {
                            *used.add(j) += 1;
                        }
                    }
                }
                for (slot, sequence) in indices.iter_mut().zip([old, new, cur]) {
                    if sequence > 0 && *slot < 0 && (*header).sequence == sequence {
                        assert!(i <= i16::MAX as usize);
                        *slot = i as i16;
                        if !used.is_null() {
                            *used.add(i) += 1;
                        }
                    }
                }
            }
            reovim_undo_block_free(current(u), meta.undo);
            let b = current(u);
            for (offset, index) in [u.oldest, u.newest, u.current].into_iter().zip(indices) {
                *field::<*mut Header>(b, offset) = if index < 0 {
                    ptr::null_mut()
                } else {
                    *table.add(index as usize)
                };
            }
            *field::<*mut u8>(b, u.saved_line) = line;
            *field::<i32>(b, u.saved_number) = line_number;
            *field::<i32>(b, u.saved_column) = column;
            *field::<i32>(b, u.count) = heads;
            *field::<i32>(b, meta.sequence_last) = last;
            *field::<i32>(b, meta.sequence_current) = current_sequence;
            *field::<i64>(b, meta.time_current) = time;
            *field::<i32>(b, u.save_last) = saved;
            *field::<i32>(b, u.save_current) = saved;
            *field::<bool>(b, u.synced) = true;
            allocation::reovim_xfree(table.cast(), a);
            table = ptr::null_mut();
            if !used.is_null() {
                for i in 0..heads as usize {
                    if *used.add(i) == 0 {
                        (h.message)(16, ptr::null(), ptr::null(), i as i64, 0);
                    }
                }
                allocation::reovim_xfree(used.cast(), a);
                used = ptr::null_mut();
                debug::reovim_undo_check(true, h.debug);
            }
            if !name.is_null() {
                message(h, 13, filename, false);
            }
            accepted = true;
        }
        if !accepted {
            allocation::reovim_xfree(line.cast(), a);
            if !table.is_null() {
                for i in 0..read_headers as usize {
                    let p = *table.add(i);
                    if !p.is_null() {
                        reovim_undo_free_header_data(p, meta.undo);
                    }
                }
                allocation::reovim_xfree(table.cast(), a);
            }
            // Native leaks its debug-use table on corrupt-file failure; keep this behavior for now.
            let _ = used;
        }
        if !fp.is_null() {
            (h.fclose)(fp);
        }
        if filename != name {
            allocation::reovim_xfree(filename.cast(), a);
        }
    }
}
