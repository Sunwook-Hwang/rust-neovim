//! Path operations using the running editor's platform, options and allocator.
use super::compare::{CompareHost, reovim_path_with_extension};
use super::directory::reovim_path_add_separator;
use super::generate::{GenerateHost, reovim_path_generate};
use super::resolve::ResolveHost;
use super::wildcard::reovim_path_free_wild;

#[repr(C)]
pub struct NativePathHost {
    platform: u32,
    resolve: *const ResolveHost,
    compare: *const CompareHost,
    generate: *const GenerateHost,
}

unsafe extern "C" {
    static reovim_native_path_host: NativePathHost;
}

pub(crate) fn native_paths() -> &'static NativePathHost {
    unsafe { &reovim_native_path_host }
}

pub(crate) unsafe fn path_tail(path: *const u8) -> *mut u8 {
    unsafe { native_paths().tail(path) }
}

pub(crate) unsafe fn path_tail_with_sep(path: *mut u8) -> *mut u8 {
    unsafe { native_paths().tail_with_sep(path) }
}

pub(crate) fn is_pathsep(c: i32) -> bool {
    native_paths().is_pathsep(c)
}

pub(crate) unsafe fn add_pathsep(path: *mut u8) -> bool {
    unsafe { native_paths().add_pathsep(path) }
}

pub(crate) unsafe fn after_pathsep(base: *const u8, end: *const u8) -> bool {
    unsafe { native_paths().after_separator(base, end) }
}

pub(crate) unsafe fn full_name_save(path: *const u8, force: bool) -> *mut u8 {
    unsafe { native_paths().full_name(path, force) }
}

#[cfg(test)]
pub(crate) struct TestPaths {
    host: NativePathHost,
}

#[cfg(test)]
impl Drop for TestPaths {
    fn drop(&mut self) {
        if !self.host.compare.is_null() {
            unsafe { drop(Box::from_raw(self.host.compare.cast_mut())) };
        }
    }
}

#[cfg(test)]
impl core::ops::Deref for TestPaths {
    type Target = NativePathHost;

    fn deref(&self) -> &Self::Target {
        &self.host
    }
}

impl NativePathHost {
    #[cfg(test)]
    pub(crate) fn for_test(platform: u32, alpha: super::Alpha) -> TestPaths {
        let compare = Box::into_raw(Box::new(CompareHost::for_test(alpha)));
        TestPaths {
            host: Self {
                platform,
                resolve: core::ptr::null(),
                compare,
                generate: core::ptr::null(),
            },
        }
    }
    pub(crate) unsafe fn directory_exists(&self, path: *mut u8) -> bool {
        unsafe {
            super::directory::reovim_path_directory_exists(
                path,
                self.platform,
                (*self.compare).alpha,
                crate::filesystem::reovim_os_isdir,
            )
        }
    }
    pub(crate) unsafe fn native_separator(&self) -> u8 {
        unsafe { *(*self.resolve).pathsep }
    }

    pub(crate) unsafe fn full_into(&self, name: *const u8, dst: *mut u8, capacity: usize) -> i32 {
        unsafe {
            super::resolve::reovim_path_full_name(
                name,
                dst,
                capacity,
                false,
                self.platform,
                &*self.resolve,
            )
        }
    }
    pub(crate) unsafe fn after_separator(&self, base: *const u8, end: *const u8) -> bool {
        unsafe { super::reovim_path_after_separator(base, end, self.platform) != 0 }
    }

    pub(crate) unsafe fn cwd(&self, buf: *mut u8, len: usize) -> i32 {
        unsafe { ((*self.resolve).cwd)(buf, len) }
    }
    pub(crate) unsafe fn is_absolute(&self, name: *const u8) -> bool {
        unsafe { super::absolute(name, self.platform) }
    }
    pub(crate) unsafe fn is_abs_name(&self, name: *const u8) -> bool {
        unsafe { super::reovim_path_abs_name(name, self.platform) }
    }
    pub(crate) unsafe fn next_component(&self, name: *const u8) -> *const u8 {
        unsafe { super::reovim_path_next(name, self.platform) }
    }
    pub(crate) unsafe fn shorten_dir(&self, path: *mut u8, trim: i32) {
        unsafe {
            let compare = &*self.compare;
            let mb = &*(*compare.options).mbyte;
            super::reovim_path_shorten_dir(
                path,
                trim,
                self.platform,
                compare.alpha,
                compare.breaks,
                *mb.arabic != 0 && *mb.bidi == 0,
            );
        }
    }
    pub(crate) unsafe fn adjust_slashes(&self, path: *mut u8) {
        unsafe {
            if let Some(adjust) = (*self.resolve).adjust_slashes {
                adjust(path);
            }
        }
    }
    pub(crate) unsafe fn shorten(&self, full: *mut u8, dir: *mut u8) -> *mut u8 {
        unsafe {
            let compare = &*self.compare;
            super::shorten(full, dir, self.platform, compare.alpha, |a, b, n| {
                super::compare::reovim_path_fnamencmp(a, b, n, self.platform, compare)
            })
        }
    }

    pub(crate) fn backslash_filenames(&self) -> bool {
        self.platform & super::BACKSLASH != 0
    }

    pub(crate) unsafe fn tail(&self, path: *const u8) -> *mut u8 {
        unsafe { super::reovim_path_tail(path, self.platform, (*self.compare).alpha) }
    }

    pub(crate) unsafe fn tail_with_sep(&self, path: *mut u8) -> *mut u8 {
        unsafe { super::reovim_path_tail_sep(path, self.platform, (*self.compare).alpha) }
    }

    pub(crate) fn separator_byte(&self) -> u8 {
        unsafe { *(*self.resolve).pathsep }
    }
    pub(crate) unsafe fn append(&self, name: *mut u8, tail: *const u8, max: usize) -> i32 {
        unsafe {
            super::reovim_path_append(name, tail, max, self.platform, (*self.resolve).pathsep)
        }
    }

    pub(crate) unsafe fn fix_name(&self, name: *const u8) -> *mut u8 {
        unsafe { super::resolve::reovim_path_fix_name(name, self.platform, &*self.resolve) }
    }

    pub(crate) unsafe fn expand_wildcards(
        &self,
        count: i32,
        patterns: *mut *mut u8,
        num: *mut i32,
        files: *mut *mut *mut u8,
        flags: i32,
    ) -> i32 {
        unsafe {
            let expand = &*(*(*self.generate).tree).expand;
            super::expand::reovim_path_expand_wildcards(
                count,
                patterns,
                num,
                files,
                flags,
                self.platform,
                expand,
            )
        }
    }

    pub(crate) unsafe fn full_name(&self, name: *const u8, force: bool) -> *mut u8 {
        unsafe {
            super::resolve::reovim_path_save_full_name(name, force, self.platform, &*self.resolve)
        }
    }

    pub(crate) unsafe fn fnamecmp(&self, first: *const u8, second: *const u8) -> i32 {
        unsafe {
            super::compare::reovim_path_fnamecmp(first, second, self.platform, &*self.compare)
        }
    }

    // Output storage and names follow gen_expand_wildcards/FreeWild ownership.
    #[unsafe(export_name = "reovim_native_gen_expand_wildcards")]
    pub(crate) unsafe extern "C-unwind" fn gen_expand_wildcards(
        &self,
        count: i32,
        patterns: *mut *mut u8,
        num: *mut i32,
        files: *mut *mut *mut u8,
        flags: i32,
    ) -> i32 {
        unsafe {
            reovim_path_generate(
                count,
                patterns,
                num,
                files,
                flags,
                self.platform,
                &*self.generate,
            )
        }
    }

    #[unsafe(export_name = "reovim_native_free_wild")]
    pub(crate) unsafe extern "C" fn free_wild(&self, count: i32, files: *mut *mut u8) {
        unsafe { reovim_path_free_wild(count, files, (*self.resolve).allocation) }
    }

    #[unsafe(export_name = "reovim_native_path_with_extension")]
    pub(crate) unsafe extern "C" fn path_with_extension(
        &self,
        path: *const u8,
        extension: *const u8,
    ) -> bool {
        unsafe { reovim_path_with_extension(path, extension, &*self.compare) }
    }

    #[unsafe(export_name = "reovim_native_add_pathsep")]
    pub(crate) unsafe extern "C" fn add_pathsep(&self, path: *mut u8) -> bool {
        unsafe {
            let resolve = &*self.resolve;
            reovim_path_add_separator(path, resolve.maxpath, self.platform, *resolve.pathsep as _)
        }
    }
    pub(crate) fn is_pathsep(&self, c: i32) -> bool {
        super::separator(c, self.platform, false)
    }
    pub(crate) fn is_pathsep_nocolon(&self, c: i32) -> bool {
        super::separator(c, self.platform, true)
    }
    pub(crate) fn is_separator(&self, byte: u8) -> bool {
        self.is_pathsep(i32::from(byte))
    }
    pub(crate) unsafe fn past_head(&self, path: *const u8) -> *mut u8 {
        unsafe { super::reovim_path_past_head(path, self.platform, (*self.compare).alpha) }
    }
    pub(crate) fn is_separator_no_colon(&self, byte: u8) -> bool {
        self.is_pathsep_nocolon(i32::from(byte))
    }
    pub(crate) unsafe fn character_len(&self, path: *const u8) -> usize {
        unsafe {
            let compare = &*self.compare;
            let mb = &*(*compare.options).mbyte;
            crate::grapheme::reovim_cluster_len(
                path,
                0,
                false,
                compare.breaks,
                *mb.arabic != 0 && *mb.bidi == 0,
            ) as usize
        }
    }
    pub(crate) unsafe fn fnamencmp(&self, a: *const u8, b: *const u8, n: usize) -> i32 {
        unsafe { super::compare::reovim_path_fnamencmp(a, b, n, self.platform, &*self.compare) }
    }
    pub(crate) unsafe fn concat_fnames(&self, a: *const u8, b: *const u8) -> *mut u8 {
        unsafe {
            let host = &*self.resolve;
            super::directory::reovim_path_concat(
                a,
                b,
                true,
                self.platform,
                *host.pathsep as _,
                host.allocation,
            )
        }
    }
}
