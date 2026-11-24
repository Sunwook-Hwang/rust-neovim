//! Directory enumeration and recursive deletion, preserving links and filter callbacks.
use super::{
    Request,
    operations::{
        Dirent, reovim_os_closedir, reovim_os_remove, reovim_os_rmdir, reovim_os_scandir,
        reovim_os_scandir_next,
    },
    reovim_os_isrealdir,
};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xstrdup},
    garray::{ArrayHost, GArray, reovim_ga_clear_strings, reovim_ga_grow, reovim_ga_init},
    text::{reovim_sort_strings, reovim_text_strlcat, reovim_text_strlcpy},
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
};

#[repr(C)]
pub(crate) struct DirectoryHost {
    arrays: *const ArrayHost,
    allocation: *const AllocationHost,
    name_buffer: *mut u8,
    capacity: usize,
    eof: i32,
    not_open: unsafe extern "C-unwind" fn(*const u8),
}
type Check = unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> i64;

impl DirectoryHost {
    #[unsafe(export_name = "reovim_fileio_readdir")]
    unsafe extern "C-unwind" fn read_dir(
        &self,
        gap: *mut GArray,
        path: *const u8,
        ctx: *mut c_void,
        check: Option<Check>,
    ) -> i32 {
        unsafe {
            reovim_ga_init(self.arrays, gap, size_of::<*mut u8>() as i32, 20);
            let mut request = MaybeUninit::<Request>::uninit();
            let dir = request.as_mut_ptr().cast();
            if !reovim_os_scandir(dir, path) {
                (self.not_open)(path);
                return 0;
            }
            let mut entry = MaybeUninit::<Dirent>::uninit();
            loop {
                let name = reovim_os_scandir_next(dir, entry.as_mut_ptr(), self.eof);
                if name.is_null() {
                    break;
                }
                if matches!(CStr::from_ptr(name.cast()).to_bytes(), b"." | b"..") {
                    continue;
                }
                if let Some(check) = check {
                    let result = check(ctx, name);
                    if result < 0 {
                        break;
                    }
                    if result == 0 {
                        continue;
                    }
                }
                reovim_ga_grow(self.arrays, gap, 1);
                (*gap)
                    .data
                    .cast::<*mut u8>()
                    .add((*gap).len as usize)
                    .write(reovim_xstrdup(name, self.allocation));
                (*gap).len += 1;
            }
            reovim_os_closedir(dir);
            if (*gap).len > 0 {
                reovim_sort_strings((*gap).data.cast(), (*gap).len);
            }
            1
        }
    }

    #[unsafe(export_name = "reovim_fileio_delete_recursive")]
    pub(crate) unsafe extern "C-unwind" fn remove(&self, name: *const u8) -> i32 {
        unsafe {
            if !reovim_os_isrealdir(name) {
                return if reovim_os_remove(name) == 0 { 0 } else { -1 };
            }
            // The incoming name can point into the global scratch buffer used for children.
            let parent = reovim_xstrdup(name, self.allocation);
            let mut entries = MaybeUninit::<GArray>::uninit();
            let mut status = -1;
            if self.read_dir(entries.as_mut_ptr(), parent, core::ptr::null_mut(), None) != 0 {
                let mut entries = entries.assume_init();
                let dest = self.name_buffer;
                reovim_text_strlcpy(dest, parent, self.capacity);
                let prefix = reovim_text_strlcat(dest, c"/".as_ptr().cast(), self.capacity);
                status = 0;
                for i in 0..entries.len as usize {
                    if prefix >= self.capacity {
                        status = -1;
                        break;
                    }
                    let child = *entries.data.cast::<*const u8>().add(i);
                    reovim_text_strlcpy(dest.add(prefix), child, self.capacity - prefix);
                    if self.remove(dest) != 0 {
                        status = -1;
                    }
                }
                reovim_ga_clear_strings(self.arrays, &mut entries);
                if reovim_os_rmdir(parent) != 0 {
                    status = -1;
                }
            }
            reovim_xfree(parent.cast(), self.allocation);
            status
        }
    }
}
