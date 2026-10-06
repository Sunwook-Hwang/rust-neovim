//! Unique swap selection owns collision checks and SwapExists choice transitions.
use super::{discovery, lifecycle, report, *};
use crate::{allocation, storage::updates::Vector};
use core::{ffi::CStr, mem::MaybeUninit};
#[repr(C)]
pub struct SelectionHost {
    pub report: *const report::ReportHost,
    pub recovery: *const bool,
    pub help: usize,
    pub dummy_flag: i32,
    pub recovered_flag: i32,
    pub same_directory_flag: u8,
    pub short_messages: *const *mut u8,
    pub attention_flag: u8,
    pub action: *mut i32,
    pub actions: [i32; 4],
    pub verbose: *const i64,
    pub interrupt: *mut bool,
    pub name_buffer: *mut u8,
    pub message_capacity: usize,
    pub link_exists: unsafe extern "C" fn(*const u8) -> bool,
    pub expand: unsafe extern "C" fn(*const u8, *mut u8, usize),
    pub has_event: unsafe extern "C" fn(*mut u8, *mut c_void) -> bool,
    pub is_directory: unsafe extern "C" fn(*const u8) -> bool,
    pub make_directory: unsafe extern "C-unwind" fn(*const u8),
    pub home_name: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub flush_input: unsafe extern "C" fn(),
    pub dialog_tail: unsafe extern "C-unwind" fn(*mut c_void, *const u8),
    pub dialog: unsafe extern "C-unwind" fn(*const u8, bool) -> i32,
    pub reset_scroll: unsafe extern "C" fn(),
    pub multiline: unsafe extern "C-unwind" fn(*mut c_void),
    pub message: unsafe extern "C-unwind" fn(i32),
    pub remove: unsafe extern "C" fn(*const u8) -> i32,
}
/// # Safety
/// Buffer, option cursor and output flag follow findswapname's Native lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_select_swap(
    buffer: *mut c_void,
    parts: *mut *mut u8,
    old: *mut u8,
    found_directory: *mut bool,
    host: *const SelectionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let r = &*h.report;
        let d = &*r.discovery;
        let l = &*d.lifecycle;
        let m = &*l.lines;
        let a = (*m.memfile).allocation;
        let buffer_name = *field::<*mut u8>(buffer, d.buffer_name);
        let directory_len = string_len(*parts) + 1;
        let directory = allocation::reovim_xmalloc(directory_len, a).cast::<u8>();
        (d.option_part)(parts, directory, directory_len, c",".as_ptr().cast());
        let mut name = discovery::reovim_storage_make_swap(buffer_name, directory, r.discovery);
        loop {
            if name.is_null() {
                break;
            }
            let length = string_len(name);
            if length == 0 {
                allocation::reovim_xfree(name.cast(), a);
                name = ptr::null_mut();
                break;
            }
            if !(h.link_exists)(name) {
                break;
            }
            if !old.is_null() && (l.name_compare)(name, old) == 0 {
                break;
            }
            if *name.add(length - 2) == b'w'
                && *name.add(length - 1) == b'p'
                && !*h.recovery
                && !buffer_name.is_null()
                && !*field::<bool>(buffer, h.help)
                && *field::<i32>(buffer, l.flags) & h.dummy_flag == 0
            {
                let fd = (d.open)(name, d.read_flags, 0);
                let mut differ = false;
                if fd >= 0 {
                    let mut block = MaybeUninit::<ZeroBlock>::uninit();
                    if (d.read)(fd, block.as_mut_ptr().cast(), mem::size_of::<ZeroBlock>())
                        == mem::size_of::<ZeroBlock>() as isize
                    {
                        let z = block.as_ptr();
                        *r.process_running =
                            lifecycle::reovim_storage_process_running(z, name, d.lifecycle);
                        let full = *field::<*mut u8>(buffer, l.full_name);
                        let compare = if (*z).filename[898] & h.same_directory_flag != 0 {
                            (l.name_compare)(
                                (l.path_tail)(full),
                                (l.path_tail)((*z).filename.as_ptr()),
                            ) != 0
                                || !(l.same_directory)(name, full)
                        } else {
                            true
                        };
                        if compare {
                            (h.expand)((*z).filename.as_ptr(), h.name_buffer, l.path_capacity);
                            differ = lifecycle::reovim_storage_compare_inode(
                                full,
                                h.name_buffer,
                                reovim_ml_bytes_to_long((*z).inode.as_ptr()),
                                d.lifecycle,
                            );
                        }
                    }
                    (d.close)(fd);
                }
                if !differ
                    && *field::<i32>(*m.current, l.flags) & h.recovered_flag == 0
                    && !CStr::from_ptr((*h.short_messages).cast())
                        .to_bytes()
                        .contains(&h.attention_flag)
                {
                    let mut choice = 0;
                    if (l.exists)(*field::<*mut u8>(buffer, d.buffer_name))
                        && lifecycle::reovim_storage_swap_unchanged(name, d.lifecycle)
                    {
                        choice = 4;
                        if *h.verbose > 0 {
                            (h.message)(0);
                        }
                    }
                    if choice == 0
                        && *h.action != h.actions[0]
                        && (h.has_event)(buffer_name, buffer)
                    {
                        choice = discovery::reovim_storage_swap_exists(buffer, name, r.discovery);
                    }
                    if choice == 0 && *h.action == h.actions[1] {
                        choice = 1;
                    }
                    *r.process_running = 0;
                    if choice == 0 {
                        *l.no_wait += 1;
                        let mut message = Vector::<u8> {
                            size: 0,
                            capacity: h.message_capacity,
                            items: allocation::reovim_xmalloc(h.message_capacity, a).cast(),
                        };
                        let display = (h.home_name)(name);
                        report::reovim_storage_attention(
                            buffer,
                            name,
                            display,
                            ptr::addr_of_mut!(message).cast(),
                            h.report,
                        );
                        *h.interrupt = false;
                        (h.flush_input)();
                        if *h.action != h.actions[0] {
                            (h.dialog_tail)(ptr::addr_of_mut!(message).cast(), display);
                            choice = (h.dialog)(message.items, *r.process_running != 0);
                            if *r.process_running != 0 && choice >= 4 {
                                choice += 1;
                            }
                            (h.reset_scroll)();
                        } else {
                            (h.multiline)(ptr::addr_of_mut!(message).cast());
                        }
                        *l.no_wait -= 1;
                        allocation::reovim_xfree(message.items.cast(), a);
                        allocation::reovim_xfree(display.cast(), a);
                    }
                    match choice {
                        1 => *field::<i32>(buffer, l.readonly) = 1,
                        3 => *h.action = h.actions[2],
                        4 => {
                            (h.remove)(name);
                        }
                        5 => *h.action = h.actions[3],
                        6 => {
                            *h.action = h.actions[3];
                            *h.interrupt = true;
                        }
                        0 => {
                            (h.message)(1);
                            if *l.silent == 0 {
                                *l.need_wait = true;
                            }
                        }
                        _ => {}
                    }
                    if choice != 0 && !(l.exists)(name) {
                        break;
                    }
                }
            }
            if *name.add(length - 1) == b'a' {
                if *name.add(length - 2) == b'a' {
                    (h.message)(2);
                    allocation::reovim_xfree(name.cast(), a);
                    name = ptr::null_mut();
                    break;
                }
                *name.add(length - 2) -= 1;
                *name.add(length - 1) = b'z' + 1;
            }
            *name.add(length - 1) -= 1;
        }
        if (h.is_directory)(directory) {
            *found_directory = true;
        } else if !*found_directory && **parts == 0 {
            (h.make_directory)(directory);
        }
        allocation::reovim_xfree(directory.cast(), a);
        name
    }
}
