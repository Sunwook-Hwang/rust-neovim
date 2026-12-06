//! Unique swap selection owns collision checks and SwapExists choice transitions.
use super::{discovery, lifecycle, native, report, *};
use crate::{allocation, storage::updates::Vector};
use core::{ffi::CStr, mem::MaybeUninit};

/// `offsetof(buf_T, b_help)`
const BUF_HELP: usize = 11170;
/// `BF_DUMMY`, `BF_RECOVERED`, `B0_SAME_DIR`
const DUMMY_FLAG: i32 = 128;
const RECOVERED_FLAG: i32 = 1;
const SAME_DIRECTORY_FLAG: u8 = 4;
/// `SHM_ATTENTION`
const ATTENTION_FLAG: u8 = b'A';
/// `{SEA_NONE, SEA_READONLY, SEA_RECOVER, SEA_QUIT}`
const ACTIONS: [i32; 4] = [0, 4, 3, 2];

/// # Safety
/// Buffer, option cursor and output flag follow findswapname's Native lifetime contracts.
pub unsafe fn select_swap(
    buffer: *mut c_void,
    parts: *mut *mut u8,
    old: *mut u8,
    found_directory: *mut bool,
) -> *mut u8 {
    unsafe {
        let buffer_name = *field::<*mut u8>(buffer, native::BUF_FNAME);
        let directory_len = string_len(*parts) + 1;
        let directory = allocation::reovim_xmalloc(directory_len).cast::<u8>();
        native::copy_option_part(parts, directory, directory_len, c",".as_ptr().cast());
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
            if !native::link_exists(name) {
                break;
            }
            if !old.is_null() && super::native::path_fnamecmp(name, old) == 0 {
                break;
            }
            if *name.add(length - 2) == b'w'
                && *name.add(length - 1) == b'p'
                && !*crate::startup::globals_retired::recoverymode
                    .get()
                    .cast_const()
                    .cast::<bool>()
                && !buffer_name.is_null()
                && !*field::<bool>(buffer, BUF_HELP)
                && *field::<i32>(buffer, lifecycle::B_FLAGS) & DUMMY_FLAG == 0
            {
                let fd = native::os_open(name, 0i32, 0);
                let mut differ = false;
                if fd >= 0 {
                    let mut block = MaybeUninit::<ZeroBlock>::uninit();
                    if native::read_eintr(
                        fd,
                        block.as_mut_ptr().cast(),
                        mem::size_of::<ZeroBlock>(),
                    ) == mem::size_of::<ZeroBlock>() as isize
                    {
                        let z = block.as_ptr();
                        *native::PROC_RUNNING.get() =
                            lifecycle::reovim_storage_process_running(z, name);
                        let full = *field::<*mut u8>(buffer, lifecycle::B_FFNAME);
                        let compare = if (*z).filename[898] & SAME_DIRECTORY_FLAG != 0 {
                            super::native::path_fnamecmp(
                                crate::paths::retired::entry_path_tail(full),
                                crate::paths::retired::entry_path_tail((*z).filename.as_ptr()),
                            ) != 0
                                || !super::native::same_directory(name, full)
                        } else {
                            true
                        };
                        if compare {
                            let name_buffer = native::NameBuff.get().cast::<u8>();
                            native::expand(
                                (*z).filename.as_ptr(),
                                name_buffer,
                                lifecycle::PATH_CAPACITY,
                            );
                            differ = lifecycle::reovim_storage_compare_inode(
                                full,
                                name_buffer,
                                reovim_ml_bytes_to_long((*z).inode.as_ptr()),
                            );
                        }
                    }
                    native::close(fd);
                }
                if !differ
                    && *field::<i32>(*super::current(), lifecycle::B_FLAGS) & RECOVERED_FLAG == 0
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
                    let mut choice = 0;
                    if crate::filesystem::reovim_os_path_exists(*field::<*mut u8>(
                        buffer,
                        native::BUF_FNAME,
                    )) && lifecycle::reovim_storage_swap_unchanged(name)
                    {
                        choice = 4;
                        if *crate::startup::globals_retired::p_verbose
                            .get()
                            .cast_const()
                            .cast::<i64>()
                            > 0
                        {
                            native::selection_message(0);
                        }
                    }
                    if choice == 0
                        && *crate::startup::globals_retired::swap_exists_action
                            .get()
                            .cast_const()
                            .cast::<i32>()
                            != ACTIONS[0]
                        && native::has_swap_event(buffer_name, buffer)
                    {
                        choice = discovery::reovim_storage_swap_exists(buffer, name);
                    }
                    if choice == 0
                        && *crate::startup::globals_retired::swap_exists_action
                            .get()
                            .cast_const()
                            .cast::<i32>()
                            == ACTIONS[1]
                    {
                        choice = 1;
                    }
                    *native::PROC_RUNNING.get() = 0;
                    if choice == 0 {
                        *lifecycle::no_wait() += 1;
                        let mut message = Vector::<u8> {
                            size: 0,
                            capacity: native::IOSIZE,
                            items: allocation::reovim_xmalloc(native::IOSIZE).cast(),
                        };
                        let display = native::home_name(name);
                        report::attention(buffer, name, display, ptr::addr_of_mut!(message).cast());
                        *crate::startup::globals_retired::got_int
                            .get()
                            .cast::<bool>() = false;
                        native::flush_input();
                        if *crate::startup::globals_retired::swap_exists_action
                            .get()
                            .cast_const()
                            .cast::<i32>()
                            != ACTIONS[0]
                        {
                            native::dialog_tail(ptr::addr_of_mut!(message).cast(), display);
                            choice = native::swap_dialog(
                                message.items,
                                *native::PROC_RUNNING.get() != 0,
                            );
                            if *native::PROC_RUNNING.get() != 0 && choice >= 4 {
                                choice += 1;
                            }
                            native::msg_reset_scroll();
                        } else {
                            native::swap_multiline(ptr::addr_of_mut!(message).cast());
                        }
                        *lifecycle::no_wait() -= 1;
                        allocation::reovim_xfree(message.items.cast());
                        allocation::reovim_xfree(display.cast());
                    }
                    match choice {
                        1 => *field::<i32>(buffer, lifecycle::B_P_RO) = 1,
                        3 => {
                            *crate::startup::globals_retired::swap_exists_action
                                .get()
                                .cast::<i32>() = ACTIONS[2]
                        }
                        4 => {
                            native::os_remove(name);
                        }
                        5 => {
                            *crate::startup::globals_retired::swap_exists_action
                                .get()
                                .cast::<i32>() = ACTIONS[3]
                        }
                        6 => {
                            *crate::startup::globals_retired::swap_exists_action
                                .get()
                                .cast::<i32>() = ACTIONS[3];
                            *crate::startup::globals_retired::got_int
                                .get()
                                .cast::<bool>() = true;
                        }
                        0 => {
                            native::selection_message(1);
                            if *lifecycle::silent() == 0 {
                                *lifecycle::need_wait() = true;
                            }
                        }
                        _ => {}
                    }
                    if choice != 0 && !crate::filesystem::reovim_os_path_exists(name) {
                        break;
                    }
                }
            }
            if *name.add(length - 1) == b'a' {
                if *name.add(length - 2) == b'a' {
                    native::selection_message(2);
                    allocation::reovim_xfree(name.cast());
                    name = ptr::null_mut();
                    break;
                }
                *name.add(length - 2) -= 1;
                *name.add(length - 1) = b'z' + 1;
            }
            *name.add(length - 1) -= 1;
        }
        if native::os_isdir(directory) {
            *found_directory = true;
        } else if !*found_directory && **parts == 0 {
            native::make_directory(directory);
        }
        allocation::reovim_xfree(directory.cast());
        name
    }
}
