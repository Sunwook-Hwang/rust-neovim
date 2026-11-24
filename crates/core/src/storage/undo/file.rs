//! Persistent undo file controllers compose the Rust record and tree kernels.
use super::{codec, io, metadata, retired, *};
use crate::storage::memline::lifecycle::LifecycleHost;
unsafe fn message(kind: i32, name: *const u8, verbose: bool) {
    unsafe {
        if verbose {
            retired::verbose_enter();
        }
        retired::reovim_undo_native_file_message(kind, name, ptr::null(), 0, 0);
        if verbose {
            retired::verbose_leave();
        }
    }
}
/// # Safety
/// Error strings are terminated and host messages use Native ownership.
pub(crate) unsafe fn reovim_undo_corruption(tag: *const u8, name: *const u8) {
    unsafe {
        retired::reovim_undo_native_file_message(14, name, tag, 0, 0);
    }
}
/// # Safety
/// Buffer and digest are live. File services preserve Native FILE/descriptor contracts.
pub(crate) unsafe fn reovim_undo_write_file(
    name: *const u8,
    force: bool,
    b: *mut c_void,
    hash: *mut u8,
) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let _l: &LifecycleHost = &*(&raw const retired::reovim_storage_lifecycle_host).cast();
        let a = u.allocation();
        let filename = if name.is_null() {
            metadata::file_name(*field::<*mut u8>(b, retired::B_FFNAME), false)
        } else {
            name.cast_mut()
        };
        if filename.is_null() {
            if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0 {
                message(0, filename, true);
            }
            return;
        }
        // A labeled scope keeps the original single cleanup boundary and ordering.
        'write: {
            let original = *field::<*mut u8>(b, retired::B_FFNAME);
            let mut perm = if original.is_null() {
                0o600
            } else {
                retired::os_getperm(original)
            };
            if perm < 0 {
                perm = 0o600;
            }
            perm &= 0o666;
            if crate::filesystem::reovim_os_path_exists(filename) {
                if name.is_null() || !force {
                    let fd = retired::os_open(filename, retired::READ_FLAGS, 0);
                    if fd < 0 {
                        if !name.is_null()
                            || *(&raw const crate::startup::globals_retired::p_verbose)
                                .cast::<i64>()
                                > 0
                        {
                            message(1, filename, name.is_null());
                        }
                        break 'write;
                    }
                    let mut magic = [0u8; 9];
                    let len =
                        retired::reovim_undo_native_descriptor_read(fd, magic.as_mut_ptr(), 9);
                    retired::close(fd);
                    if len < 9 || magic != *b"Vim\x9fUnDo\xe5" {
                        if !name.is_null()
                            || *(&raw const crate::startup::globals_retired::p_verbose)
                                .cast::<i64>()
                                > 0
                        {
                            message(2, filename, name.is_null());
                        }
                        break 'write;
                    }
                }
                retired::os_remove(filename);
            }
            if *field::<i32>(b, B_U_NUMHEAD) == 0 && (*field::<*mut u8>(b, B_U_LINE_PTR)).is_null()
            {
                if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0 {
                    message(3, filename, false);
                }
                break 'write;
            }
            let fd = retired::os_open(filename, retired::WRITE_FLAGS, perm);
            if fd < 0 {
                message(4, filename, false);
                break 'write;
            }
            retired::os_setperm(filename, perm);
            if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0 {
                message(5, filename, true);
            }
            retired::reovim_undo_native_file_group(
                *field::<*mut u8>(b, retired::B_FFNAME),
                filename,
                fd,
                perm,
            );
            let fp = retired::fdopen(fd, c"w".as_ptr().cast());
            if fp.is_null() {
                message(4, filename, false);
                retired::close(fd);
                retired::os_remove(filename);
                break 'write;
            }
            reovim_undo_sync(true, u);
            let mut info = io::BufferInfo {
                buffer: b,
                stream: fp,
            };
            let mut write_ok = false;
            'encode: {
                if !codec::serialize_buffer(&mut info, hash) {
                    break 'encode;
                }
                retired::lastmark += 1;
                let mark = retired::lastmark;
                let mut header = *field::<*mut Header>(b, B_U_OLDHEAD);
                while !header.is_null() {
                    if (*header).walk != mark {
                        (*header).walk = mark;
                        if !codec::serialize_header(&mut info, header) {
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
                write_ok = io::write_number(&mut info, 0xe7aa, 2);
                let sync = *field::<i32>(b, retired::B_P_FS);
                if (if sync >= 0 {
                    sync != 0
                } else {
                    *(&raw const crate::startup::globals_retired::p_fs).cast::<i32>() != 0
                }) && retired::fflush(fp) == 0
                    && retired::os_fsync(fd) != 0
                {
                    write_ok = false;
                }
            }
            retired::fclose(fp);
            if !write_ok {
                message(6, filename, false);
            }
            let original = *field::<*mut u8>(b, retired::B_FFNAME);
            if !original.is_null() {
                retired::reovim_undo_native_file_acl(original, filename);
            }
        }
        if filename.cast_const() != name {
            allocation::reovim_xfree(filename.cast(), a);
        }
    }
}
/// # Safety
/// Digest contains 32 bytes; optional filenames and file services obey Native contracts.
pub(crate) unsafe fn reovim_undo_read_file(name: *mut u8, hash: *const u8, original: *const u8) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let a = u.allocation();
        let filename = if name.is_null() {
            metadata::file_name(*field::<*mut u8>(current(u), retired::B_FFNAME), true)
        } else {
            name
        };
        if filename.is_null() {
            return;
        }
        if name.is_null() && !retired::reovim_undo_native_owner_matches(original, filename) {
            if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0 {
                message(7, filename, true);
            }
            // Preserve the Native early return, including its allocated-name ownership.
            return;
        }
        if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0 {
            message(8, filename, true);
        }
        let fp = retired::os_fopen(filename, c"r".as_ptr().cast());
        let mut table: *mut *mut Header = ptr::null_mut();
        let mut line = ptr::null_mut();
        let mut read_headers = 0i32;
        let mut accepted = false;
        'read: {
            if fp.is_null() {
                if !name.is_null()
                    || *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0
                {
                    message(9, filename, false);
                }
                break 'read;
            }
            let mut info = io::BufferInfo {
                buffer: current(u),
                stream: fp,
            };
            let mut magic = [0u8; 9];
            if retired::fread(magic.as_mut_ptr().cast(), 9, 1, fp) != 1
                || magic != *b"Vim\x9fUnDo\xe5"
            {
                message(10, filename, false);
                break 'read;
            }
            if retired::get2c(fp) != 3 {
                message(11, filename, false);
                break 'read;
            }
            let mut digest = [0u8; 32];
            if !io::read(&mut info, digest.as_mut_ptr(), 32) {
                reovim_undo_corruption(c"hash".as_ptr().cast(), filename);
                break 'read;
            }
            let count = io::read_number(&mut info, 0) as i32;
            if core::slice::from_raw_parts(hash, 32) != digest
                || count != (*state(current(u), u)).count
            {
                if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 0
                    || !name.is_null()
                {
                    message(12, filename, name.is_null());
                }
                break 'read;
            }
            let len = io::read_number(&mut info, 0) as i32;
            if len < 0 {
                break 'read;
            }
            if len > 0 {
                line = io::read_string(&mut info, len as usize);
            }
            let line_number = io::read_number(&mut info, 0) as i32;
            let column = io::read_number(&mut info, 0) as i32;
            if line_number < 0 || column < 0 {
                reovim_undo_corruption(c"line lnum/col".as_ptr().cast(), filename);
                break 'read;
            }
            let mut sequence = [0i32; 6];
            for n in &mut sequence {
                *n = io::read_number(&mut info, 0) as i32;
            }
            let [old, new, cur, heads, last, current_sequence] = sequence;
            let time = io::read_number(&mut info, 3);
            let mut saved = 0;
            loop {
                let len = io::read_number(&mut info, 2) as i32;
                if len == 0 || len == -1 {
                    break;
                }
                let kind = io::read_number(&mut info, 2) as i32;
                if kind == 1 {
                    saved = io::read_number(&mut info, 0) as i32;
                } else {
                    for _ in 0..len {
                        io::read_number(&mut info, 2);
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
            let mut marker = io::read_number(&mut info, 1) as i32;
            while marker == 0x5fd0 {
                if read_headers >= heads {
                    reovim_undo_corruption(c"num_head too small".as_ptr().cast(), filename);
                    break 'read;
                }
                let header = codec::unserialize_header(&mut info, filename);
                if header.is_null() {
                    break 'read;
                }
                *table.add(read_headers as usize) = header;
                read_headers += 1;
                marker = io::read_number(&mut info, 1) as i32;
            }
            if read_headers != heads {
                reovim_undo_corruption(c"num_head".as_ptr().cast(), filename);
                break 'read;
            }
            if marker != 0xe7aa {
                reovim_undo_corruption(c"end marker".as_ptr().cast(), filename);
                break 'read;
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
                    reovim_undo_corruption(c"duplicate uh_seq".as_ptr().cast(), filename);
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
                    }
                }
                for (slot, sequence) in indices.iter_mut().zip([old, new, cur]) {
                    if sequence > 0 && *slot < 0 && (*header).sequence == sequence {
                        assert!(i <= i16::MAX as usize);
                        *slot = i as i16;
                    }
                }
            }
            reovim_undo_block_free(current(u), u);
            let b = current(u);
            for (offset, index) in [B_U_OLDHEAD, B_U_NEWHEAD, B_U_CURHEAD]
                .into_iter()
                .zip(indices)
            {
                *field::<*mut Header>(b, offset) = if index < 0 {
                    ptr::null_mut()
                } else {
                    *table.add(index as usize)
                };
            }
            *field::<*mut u8>(b, B_U_LINE_PTR) = line;
            *field::<i32>(b, B_U_LINE_LNUM) = line_number;
            *field::<i32>(b, B_U_LINE_COLNR) = column;
            *field::<i32>(b, B_U_NUMHEAD) = heads;
            *field::<i32>(b, retired::B_U_SEQ_LAST) = last;
            *field::<i32>(b, retired::B_U_SEQ_CUR) = current_sequence;
            *field::<i64>(b, retired::B_U_TIME_CUR) = time;
            *field::<i32>(b, B_U_SAVE_NR_LAST) = saved;
            *field::<i32>(b, B_U_SAVE_NR_CUR) = saved;
            *field::<bool>(b, B_U_SYNCED) = true;
            allocation::reovim_xfree(table.cast(), a);
            table = ptr::null_mut();
            if !name.is_null() {
                message(13, filename, false);
            }
            accepted = true;
        }
        if !accepted {
            allocation::reovim_xfree(line.cast(), a);
            if !table.is_null() {
                for i in 0..read_headers as usize {
                    let p = *table.add(i);
                    if !p.is_null() {
                        reovim_undo_free_header_data(p, u);
                    }
                }
                allocation::reovim_xfree(table.cast(), a);
            }
        }
        if !fp.is_null() {
            retired::fclose(fp);
        }
        if filename != name {
            allocation::reovim_xfree(filename.cast(), a);
        }
    }
}
