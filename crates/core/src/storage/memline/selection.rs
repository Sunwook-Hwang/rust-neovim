//! Unique swap selection owns collision checks and SwapExists choice transitions.
use super::{
    discovery::{self, SwapExistsChoice},
    lifecycle, native, report, *,
};
use crate::allocation;
use core::ffi::CStr;
use reovim_base::typed_refs::{LiveBufferMut, buf};

/// `BF_DUMMY`, `BF_RECOVERED`, `B0_SAME_DIR`
const DUMMY_FLAG: i32 = 128;
const RECOVERED_FLAG: i32 = 1;
const SAME_DIRECTORY_FLAG: u8 = 4;
/// `SHM_ATTENTION`
const ATTENTION_FLAG: u8 = b'A';
/// `{SEA_NONE, SEA_READONLY, SEA_RECOVER, SEA_QUIT}`
const ACTIONS: [i32; 4] = [0, 4, 3, 2];

#[inline]
fn is_swp_extension(name: &[u8]) -> bool {
    name.ends_with(b"wp")
}

/// Decrements the trailing two letters of a swapfile extension (`.swp` -> `.swo`,
/// `.swa` -> `.svz`), returning `false` when `.saa` is exhausted.
fn decrement_swap_extension(name: &mut [u8]) -> bool {
    let len = name.len();
    if len < 2 {
        return false;
    }
    if name[len - 1] == b'a' {
        if name[len - 2] == b'a' {
            return false;
        }
        name[len - 2] -= 1;
        name[len - 1] = b'z';
    } else {
        name[len - 1] -= 1;
    }
    true
}

pub fn select_swap(
    buf_mut: &mut LiveBufferMut<'_>,
    parts: &mut *mut u8,
    old: Option<&CStr>,
    found_directory: &mut bool,
) -> *mut u8 {
    let buffer_name = buf_mut.read(buf::FNAME);
    // SAFETY: `buf_mut` is a live `buf_T`, `*parts` is a valid `'directory'` option cursor.
    unsafe {
        let parts_bytes = core::ffi::CStr::from_ptr((*parts).cast()).to_bytes();
        let mut directory_buf = vec![0u8; parts_bytes.len() + 1];
        let (_len, mut consumed) =
            reovim_base::text::copy_option_part_bytes(parts_bytes, b",", &mut directory_buf);
        consumed += reovim_base::text::skip_to_option_part_offset(&parts_bytes[consumed..]);
        *parts = (*parts).add(consumed);
        let directory = directory_buf.as_mut_ptr();
        let mut name = discovery::reovim_storage_make_swap(buffer_name, directory);
        loop {
            if name.is_null() {
                break;
            }
            let length = string_len(name);
            if length == 0 {
                allocation::reovim_xfree(name.cast());
                name = ptr::null_mut();
                break;
            }
            if !native::link_exists(CStr::from_ptr(name.cast())) {
                break;
            }
            if let Some(old_cstr) = old
                && super::native::path_fnamecmp(name, old_cstr.as_ptr().cast()) == 0
            {
                break;
            }
            let name_bytes = core::slice::from_raw_parts(name, length);
            if is_swp_extension(name_bytes)
                && !*crate::startup::globals_retired::recoverymode
                    .get()
                    .cast_const()
                    .cast::<bool>()
                && !buffer_name.is_null()
                && !buf_mut.read(buf::HELP)
                && buf_mut.read(buf::FLAGS) & DUMMY_FLAG == 0
            {
                let fd = native::os_open(name, 0i32, 0);
                let mut differ = false;
                if fd >= 0 {
                    let mut block = super::empty_zero_block();
                    if native::read_eintr(fd, (&raw mut block).cast(), mem::size_of::<ZeroBlock>())
                        == mem::size_of::<ZeroBlock>() as isize
                    {
                        native::set_proc_running(lifecycle::reovim_storage_process_running(
                            &block,
                            Some(CStr::from_ptr(name.cast())),
                        ));
                        let full = buf_mut.read(buf::FULL_NAME);
                        let compare = if block.filename[898] & SAME_DIRECTORY_FLAG != 0 {
                            super::native::path_fnamecmp(
                                crate::paths::retired::entry_path_tail(full),
                                crate::paths::retired::entry_path_tail(block.filename.as_ptr()),
                            ) != 0
                                || !super::native::same_directory(name, full)
                        } else {
                            true
                        };
                        if compare {
                            let mut expanded = vec![0u8; lifecycle::PATH_CAPACITY];
                            native::expand(
                                CStr::from_ptr(block.filename.as_ptr().cast()),
                                &mut expanded,
                            );
                            differ = lifecycle::reovim_storage_compare_inode(
                                (!full.is_null()).then(|| CStr::from_ptr(full.cast())),
                                Some(CStr::from_ptr(expanded.as_ptr().cast())),
                                reovim_ml_bytes_to_long(block.inode.as_ptr()),
                            );
                        }
                    }
                    native::close(fd);
                }
                let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
                if !differ
                    && cur_buf.read(buf::FLAGS) & RECOVERED_FLAG == 0
                    && !CStr::from_ptr(
                        (*crate::startup::globals_retired::p_shm
                            .get()
                            .cast_const()
                            .cast::<*mut u8>())
                        .cast(),
                    )
                    .to_bytes()
                    .contains(&ATTENTION_FLAG)
                {
                    let mut choice = SwapExistsChoice::None;
                    if crate::filesystem::reovim_os_path_exists(
                        buf_mut.read(buf::FNAME).cast_const(),
                    ) && lifecycle::reovim_storage_swap_unchanged(CStr::from_ptr(name.cast()))
                    {
                        choice = SwapExistsChoice::Delete;
                        if *crate::startup::globals_retired::p_verbose
                            .get()
                            .cast_const()
                            .cast::<i64>()
                            > 0
                        {
                            native::selection_message(native::SelectionNotice::DeletingUnused);
                        }
                    }
                    if choice == SwapExistsChoice::None
                        && reovim_base::editor_globals::swap_exists_action() != ACTIONS[0]
                        && native::has_swap_event(
                            CStr::from_ptr(buffer_name.cast()),
                            buf_mut.as_ref(),
                        )
                    {
                        choice = discovery::reovim_storage_swap_exists(
                            buf_mut.as_ref(),
                            core::ffi::CStr::from_ptr(name.cast()),
                        );
                    }
                    if choice == SwapExistsChoice::None
                        && reovim_base::editor_globals::swap_exists_action() == ACTIONS[1]
                    {
                        choice = SwapExistsChoice::OpenReadOnly;
                    }
                    native::set_proc_running(0);
                    if choice == SwapExistsChoice::None {
                        *lifecycle::no_wait() += 1;
                        let mut message = Vec::with_capacity(native::IOSIZE);
                        let display = native::home_name(CStr::from_ptr(name.cast()));
                        report::attention(
                            buf_mut.as_ref(),
                            CStr::from_ptr(name.cast()),
                            (!display.is_null()).then(|| CStr::from_ptr(display.cast())),
                            &mut message,
                        );
                        *crate::startup::globals_retired::got_int
                            .get()
                            .cast::<bool>() = false;
                        native::flush_input();
                        if reovim_base::editor_globals::swap_exists_action() != ACTIONS[0] {
                            let display_bytes = if display.is_null() {
                                &[][..]
                            } else {
                                CStr::from_ptr(display.cast()).to_bytes()
                            };
                            report::append_dialog_tail(&mut message, display_bytes);
                            message.push(0);
                            let running = native::proc_running() != 0;
                            let raw_choice = native::swap_dialog(
                                CStr::from_ptr(message.as_ptr().cast()),
                                running,
                            );
                            choice = SwapExistsChoice::from_dialog_result(raw_choice, running);
                            native::msg_reset_scroll();
                        } else {
                            native::swap_multiline(&message);
                        }
                        *lifecycle::no_wait() -= 1;
                        allocation::reovim_xfree(display.cast());
                    }
                    match choice {
                        SwapExistsChoice::OpenReadOnly => buf_mut.write(buf::READONLY, 1),
                        SwapExistsChoice::EditAnyway => {}
                        SwapExistsChoice::Recover => {
                            reovim_base::editor_globals::set_swap_exists_action(ACTIONS[2]);
                        }
                        SwapExistsChoice::Delete => {
                            native::os_remove(name);
                        }
                        SwapExistsChoice::Quit => {
                            reovim_base::editor_globals::set_swap_exists_action(ACTIONS[3]);
                        }
                        SwapExistsChoice::Abort => {
                            reovim_base::editor_globals::set_swap_exists_action(ACTIONS[3]);
                            *crate::startup::globals_retired::got_int
                                .get()
                                .cast::<bool>() = true;
                        }
                        SwapExistsChoice::None => {
                            native::selection_message(native::SelectionNotice::Newline);
                            if reovim_base::editor_globals::msg_silent() == 0 {
                                *lifecycle::need_wait() = true;
                            }
                        }
                    }
                    if choice != SwapExistsChoice::None
                        && !crate::filesystem::reovim_os_path_exists(name)
                    {
                        break;
                    }
                }
            }
            let name_mut = core::slice::from_raw_parts_mut(name, length);
            if !decrement_swap_extension(name_mut) {
                native::selection_message(native::SelectionNotice::TooManySwapFiles);
                allocation::reovim_xfree(name.cast());
                name = ptr::null_mut();
                break;
            }
        }
        if native::os_isdir(directory) {
            *found_directory = true;
        } else if !*found_directory && **parts == 0 {
            native::make_directory(CStr::from_ptr(directory.cast()));
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swp_extension_check_handles_short_and_normal_names() {
        assert!(!is_swp_extension(b""));
        assert!(!is_swp_extension(b"p"));
        assert!(is_swp_extension(b".foo.swp"));
        assert!(!is_swp_extension(b".foo.swo"));
    }

    #[test]
    fn decrement_swap_extension_steps_and_exhausts_at_saa() {
        let mut s = *b".foo.swp";
        assert!(decrement_swap_extension(&mut s));
        assert_eq!(&s, b".foo.swo");

        let mut borrow_wrap = *b".foo.swa";
        assert!(decrement_swap_extension(&mut borrow_wrap));
        assert_eq!(&borrow_wrap, b".foo.svz");

        let mut exhausted = *b".foo.saa";
        assert!(!decrement_swap_extension(&mut exhausted));
        assert_eq!(&exhausted, b".foo.saa");
    }
}
