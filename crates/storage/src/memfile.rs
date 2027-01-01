//! What the memfile of a buffer needs the editor for: writing it out, closing it, giving memory back.
//! The file itself is [`reovim_base::memfile`].
use crate::{
    memline::{lines, name_pages, with_buf_line},
    upcalls::{
        reovim_upcall_l2_mf_full_name_save as full_name_save,
        reovim_upcall_l2s_storage_open_file as ml_open_file,
        reovim_upcall_l5i_os_breakcheck as os_breakcheck,
        reovim_upcall_l5i_os_char_avail as os_char_avail,
    },
};
pub use reovim_base::memfile::*;
use reovim_base::{
    buffer_store::BufferNumber,
    editor_globals::{got_int, set_got_int},
    typed_refs::{LiveBuffer, LiveBufferMut, buf},
};
use std::{ffi::CString, fs::File};

/// `name` with its full path.
pub fn swap_names(name: CString) -> SwapNames {
    let full = full_name_save(&name, false);
    SwapNames::new(name, full)
}

/// Closes the swap file but keeps its names and all blocks.
pub fn close_descriptor(file: &mut MemFile) -> Result<(), SwapError> {
    reovim_base::async_flush::cancel(&reovim_base::async_flush::FlushKey::Swap(
        file.id().as_u64(),
    ));
    file.take_descriptor().map_or(Ok(()), close_swap)
}

/// Frees all blocks; `delete` also removes the swap file.
pub fn close(mut file: MemFile, delete: bool) -> Result<(), SwapError> {
    let closed = close_descriptor(&mut file);
    if delete {
        file.remove_file();
    }
    closed
}

/// Closes `file` and tells whether that worked, which dropping it does not.
#[cfg(unix)]
fn close_swap(file: File) -> Result<(), SwapError> {
    use std::os::fd::IntoRawFd;
    if crate::upcalls::reovim_upcall_l2_fs_uv_close(file.into_raw_fd()) < 0 {
        return Err(SwapError::Close);
    }
    Ok(())
}
#[cfg(not(unix))]
fn close_swap(file: File) -> Result<(), SwapError> {
    drop(file);
    Ok(())
}

/// Flushes `file` to the device.
#[cfg(unix)]
fn full_fsync(file: &File) -> bool {
    use std::os::fd::AsRawFd;
    crate::upcalls::reovim_upcall_l2_mf_os_fsync(file.as_raw_fd()) == 0
}
#[cfg(not(unix))]
fn full_fsync(file: &File) -> bool {
    file.sync_all().is_ok()
}

/// Flushes a duplicated swap descriptor on a worker thread, ignoring unsyncable-fd statuses.
#[cfg(unix)]
fn swap_async_fsync(file: &File) -> bool {
    use std::os::fd::AsRawFd;
    let status = crate::upcalls::reovim_upcall_l2_mf_os_fsync(file.as_raw_fd());
    status == 0 || crate::filesystem_buffered::is_ignorable_fsync_error(status)
}

/// Hands a typing/idle swap `fsync` to the shared worker pool (coalesced per [`MemFileId`]).
/// Falls back to synchronous [`full_fsync`] if cloning fails or the editor is draining for exit.
fn schedule_swap_sync(id: MemFileId, file: &File) -> bool {
    #[cfg(unix)]
    if let Ok(cloned) = file.try_clone() {
        let key = reovim_base::async_flush::FlushKey::Swap(id.as_u64());
        if reovim_base::async_flush::submit(
            key,
            cloned,
            swap_async_fsync,
            Box::new(|| {
                if !reovim_base::editor_globals::exiting() {
                    SwapError::Write.report();
                }
            }),
        ) {
            return true;
        }
    }
    #[cfg(not(unix))]
    let _ = id;
    full_fsync(file)
}

/// Orders the writes to `file` before any later write without a full device flush (APFS
/// `F_BARRIERFSYNC`). Falls back to [`full_fsync`] where the barrier is missing or refused.
fn barrier_fsync(file: &File) -> bool {
    #[cfg(target_os = "macos")]
    {
        use reovim_base::libc_ext::{DescriptorCommand, control_descriptor};
        use std::os::fd::AsRawFd;
        if control_descriptor(file.as_raw_fd(), DescriptorCommand::WriteBarrier) != -1 {
            return true;
        }
    }
    full_fsync(file)
}

/// Whether the main loop is already processing events.
fn main_loop_is_recursive() -> bool {
    reovim_base::editor_globals::running_polls() != 0
}

/// Whether [`sync`] goes on after a write, which is reported when it failed: not after a second failure or
/// CTRL-C, and with 2 in `flags` not when a character was typed.
fn goes_on(written: Result<(), SwapError>, flags: i32, ok: &mut bool) -> bool {
    if let Err(error) = written {
        error.report();
        if !core::mem::replace(ok, false) {
            return false;
        }
    }
    if flags & 2 == 0 {
        if !main_loop_is_recursive() {
            os_breakcheck();
        }
    } else if os_char_avail() {
        return false;
    }
    !got_int()
}

/// Writes the changed blocks of `buf` to its swap file and returns whether that worked.
///
/// The swap file must be good for recovery at any time. So blocks that are not in it yet come first: a
/// hard end or a typed key among them leaves the text as it was. Then follow the blocks that take the
/// place of what they were, and the blocks that name all others.
///
/// `flags`: 1 also negative blocks, 2 stop when a character was typed, 4 fsync (with
/// [`MFS_BARRIER`] only a barrier), 8 only block 0.
pub fn sync(buf: &mut LiveBufferMut<'_>, flags: i32) -> bool {
    let lines = lines(buf);
    let Some(is_empty) = lines.with_file(|file| {
        if !file.is_open() {
            file.set_dirty(Dirty::No);
            return None;
        }
        Some(!file.has_blocks())
    }) else {
        return false;
    };
    let Some(is_empty) = is_empty else {
        return false;
    };
    let interrupted = got_int();
    set_got_int(false);
    let mut ok = true;
    let mut complete = true;
    let (mut in_place, mut pointers) = (Vec::new(), Vec::new());
    let mut again = true;
    while again && ok && complete {
        again = false;
        in_place.clear();
        pointers.clear();
        let mut next = 0;
        // Each block is written in a borrow of its own: the calls behind it can reach the editor.
        while complete
            && let Some(Some(written)) = lines.with_file(|file| {
                loop {
                    let id = file.next_to_sync(&mut next, flags, ok)?;
                    let later = if file.block(id).is_pointer() {
                        &mut pointers
                    } else if file.is_on_disk(id) {
                        &mut in_place
                    } else {
                        return Some(file.write(id));
                    };
                    later.push(file.block(id).number());
                }
            })
        {
            // A negative block goes to the end when it gets its page, and the last one takes its place,
            // which was passed.
            again = flags & 1 != 0;
            complete = goes_on(written, flags, &mut ok);
        }
    }
    let mut in_place = in_place.into_iter();
    let write = |number| {
        let written = lines.with_file(|file| {
            let id = file.find(number)?;
            file.block(id).is_dirty().then(|| file.write(id))
        });
        written.flatten()
    };
    while complete && let Some(written) = in_place.find_map(write) {
        complete = goes_on(written, flags, &mut ok);
    }
    if ok && complete && flags & 8 == 0 {
        let written = lines.with_text_tree(|tree| {
            // `:preserve` makes the changed blocks safe before the tree needs them.
            let flushed = flags & (1 | 4 | MFS_BARRIER) != 5
                || !tree.has_translations()
                || tree.descriptor().is_some_and(full_fsync);
            write_pointers(tree, pointers).map(|()| flushed)
        });
        ok = match written {
            Some(Err(error)) => {
                error.report();
                false
            }
            Some(Ok(flushed)) => flushed,
            None => true,
        };
    }
    ok = lines
        .with_file(|file| {
            if is_empty || !ok {
                file.set_dirty(Dirty::No);
            }
            if flags & 4 == 0 {
                return ok;
            }
            let key = reovim_base::async_flush::FlushKey::Swap(file.id().as_u64());
            let synced = file.descriptor().is_some_and(|descriptor| {
                if flags & MFS_BARRIER != 0 {
                    reovim_base::async_flush::clear_pending(&key);
                    barrier_fsync(descriptor)
                } else if flags & MFS_ASYNC != 0 {
                    if ok {
                        schedule_swap_sync(file.id(), descriptor)
                    } else {
                        false
                    }
                } else {
                    reovim_base::async_flush::clear_pending(&key);
                    full_fsync(descriptor)
                }
            });
            ok && synced
        })
        .unwrap_or(false);
    set_got_int(got_int() | interrupted);
    ok
}

/// Writes the pointer blocks `changed` and those that do not know yet which page a block got.
///
/// They come after all blocks that they name, the root last, and only when every one of those was
/// written, so no pointer block names a page which nobody wrote. Until then a block that was changed for
/// the first time is named as the one in the original file, with the old text. Lines that moved from a page
/// to another one are not found between the write of that page and the one here. Nothing stops this:
/// there is one pointer block for more than a hundred others.
pub(crate) fn write_pointers(
    tree: &mut TextTree<'_>,
    mut changed: Vec<BlockNr>,
) -> Result<(), SwapError> {
    if tree.has_translations() {
        name_pages(tree);
        changed = tree
            .pointer_blocks()
            .map(|id| tree.block(id).number())
            .collect();
    }
    changed.sort_unstable_by_key(|number| core::cmp::Reverse(number.0));
    for number in changed {
        if let Some(id) = tree.find(number)
            && tree.block(id).is_dirty()
        {
            tree.write(id)?;
        }
    }
    Ok(())
}

/// Closes and removes the swap file of `buf`; its blocks stay in memory. `getlines` first loads all
/// lines.
pub fn close_file(buf: &mut LiveBufferMut<'_>, getlines: bool) {
    if !has_open_file(buf) {
        return;
    }
    if getlines {
        for line in 1..=buf.read(buf::LINES) {
            with_buf_line(buf.as_ref(), line, |_| {});
        }
    }
    let closed = lines(buf).with_file(|file| {
        if !file.is_open() {
            return Ok(());
        }
        let closed = close_descriptor(file);
        file.remove_file();
        file.clear_names();
        closed
    });
    if let Some(Err(error)) = closed {
        error.report();
    }
}

fn has_open_file(buf: &LiveBufferMut<'_>) -> bool {
    lines(buf).with_file(|file| file.is_open()).unwrap_or(false)
}

/// Frees the memory of all blocks that are not in use, writing the changed ones to their swap file.
/// Returns whether there were any. The allocator calls it when it runs out of memory.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn mf_release_all() -> bool {
    let mut released = false;
    let mut current = BufferNumber::of_opt(reovim_base::live_state::buffers().next());
    while let Some(mut buf) = current.get_mut() {
        released |= release_blocks(&mut buf);
        // The rest has to wait for the next call if this buffer was wiped out.
        current = BufferNumber::of_opt(current.get().and_then(LiveBuffer::next));
    }
    released
}

fn release_blocks(buf: &mut LiveBufferMut<'_>) -> bool {
    let lines = lines(buf);
    if !lines.is_open() {
        return false;
    }
    if !has_open_file(buf) && buf.read(buf::MAY_SWAP) {
        let number = BufferNumber::of(buf.as_ref());
        ml_open_file(buf);
        // The prompt about another swap file can wipe the buffer out.
        if !number.is_live() {
            return false;
        }
    }
    if !has_open_file(buf) {
        return false;
    }
    let mut released = false;
    let mut place = 0;
    while let Some(Some(result)) = lines.with_file(|file| file.release(place)) {
        match result {
            Ok(true) => released = true,
            Ok(false) => place += 1,
            Err(error) => {
                error.report();
                place += 1;
            }
        }
    }
    if let Some(Err(error)) = lines.with_text_tree(|tree| write_pointers(tree, Vec::new())) {
        error.report();
    }
    released
}
