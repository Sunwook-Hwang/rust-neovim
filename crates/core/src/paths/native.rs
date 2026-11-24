//! Path operations using the running editor's platform, options and allocator.
use super::compare::reovim_path_with_extension;
use super::directory::reovim_path_add_separator;
use super::generate::reovim_path_generate;
#[cfg(not(test))]
use super::retired::isalpha;
use super::retired::{
    MAXPATHL, PATHSEP_STR, os_dirname, reovim_allocation_host, utf8proc_grapheme_break_stateful,
};
use super::wildcard::reovim_path_free_wild;

#[repr(C)]
pub struct NativePathHost(
    u8,
    #[cfg(test)] pub(super) u32,
    #[cfg(test)] pub(super) super::Alpha,
);

pub(crate) fn native_paths() -> &'static NativePathHost {
    &super::retired::reovim_native_path_host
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
impl core::ops::Deref for TestPaths {
    type Target = NativePathHost;

    fn deref(&self) -> &Self::Target {
        &self.host
    }
}

impl NativePathHost {
    pub(super) const fn new() -> Self {
        Self(
            0,
            #[cfg(test)]
            super::retired::PLATFORM,
            #[cfg(test)]
            super::retired::isalpha,
        )
    }
    #[inline(always)]
    fn platform(&self) -> u32 {
        #[cfg(test)]
        {
            self.1
        }
        #[cfg(not(test))]
        {
            super::retired::PLATFORM
        }
    }
    fn alpha(&self) -> super::Alpha {
        #[cfg(test)]
        {
            self.2
        }
        #[cfg(not(test))]
        {
            isalpha
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(platform: u32, alpha: super::Alpha) -> TestPaths {
        TestPaths {
            host: Self(0, platform, alpha),
        }
    }
    pub(crate) unsafe fn directory_exists(&self, path: *mut u8) -> bool {
        unsafe {
            super::directory::reovim_path_directory_exists(
                path,
                self.platform(),
                self.alpha(),
                crate::filesystem::reovim_os_isdir,
            )
        }
    }
    pub(crate) unsafe fn native_separator(&self) -> u8 {
        unsafe { *PATHSEP_STR }
    }

    pub(crate) unsafe fn full_into(&self, name: *const u8, dst: *mut u8, capacity: usize) -> i32 {
        unsafe {
            super::resolve::reovim_path_full_name(name, dst, capacity, false, self.platform())
        }
    }
    pub(crate) unsafe fn after_separator(&self, base: *const u8, end: *const u8) -> bool {
        unsafe { super::reovim_path_after_separator(base, end, self.platform()) != 0 }
    }

    pub(crate) unsafe fn cwd(&self, buf: *mut u8, len: usize) -> i32 {
        unsafe { os_dirname(buf, len) }
    }
    pub(crate) unsafe fn is_absolute(&self, name: *const u8) -> bool {
        unsafe { super::absolute(name, self.platform()) }
    }
    pub(crate) unsafe fn is_abs_name(&self, name: *const u8) -> bool {
        unsafe { super::reovim_path_abs_name(name, self.platform()) }
    }
    pub(crate) unsafe fn next_component(&self, name: *const u8) -> *const u8 {
        unsafe { super::reovim_path_next(name, self.platform()) }
    }
    pub(crate) unsafe fn shorten_dir(&self, path: *mut u8, trim: i32) {
        unsafe {
            let mb = &*(*crate::host_tables::option()).mbyte;
            super::reovim_path_shorten_dir(
                path,
                trim,
                self.platform(),
                self.alpha(),
                utf8proc_grapheme_break_stateful,
                *mb.arabic != 0 && *mb.bidi == 0,
            );
        }
    }
    pub(crate) unsafe fn adjust_slashes(&self, _path: *mut u8) {}
    pub(crate) unsafe fn shorten(&self, full: *mut u8, dir: *mut u8) -> *mut u8 {
        unsafe {
            super::shorten(full, dir, self.platform(), self.alpha(), |a, b, n| {
                super::compare::reovim_path_fnamencmp(a, b, n, self.platform())
            })
        }
    }

    pub(crate) fn backslash_filenames(&self) -> bool {
        self.platform() & super::BACKSLASH != 0
    }

    pub(crate) unsafe fn tail(&self, path: *const u8) -> *mut u8 {
        unsafe { super::reovim_path_tail(path, self.platform(), self.alpha()) }
    }

    pub(crate) unsafe fn tail_with_sep(&self, path: *mut u8) -> *mut u8 {
        unsafe { super::reovim_path_tail_sep(path, self.platform(), self.alpha()) }
    }

    pub(crate) fn separator_byte(&self) -> u8 {
        unsafe { *PATHSEP_STR }
    }
    pub(crate) unsafe fn append(&self, name: *mut u8, tail: *const u8, max: usize) -> i32 {
        unsafe { super::reovim_path_append(name, tail, max, self.platform(), PATHSEP_STR) }
    }

    pub(crate) unsafe fn fix_name(&self, name: *const u8) -> *mut u8 {
        unsafe { super::resolve::reovim_path_fix_name(name, self.platform()) }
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
            super::expand::reovim_path_expand_wildcards(
                count,
                patterns,
                num,
                files,
                flags,
                self.platform(),
            )
        }
    }

    pub(crate) unsafe fn full_name(&self, name: *const u8, force: bool) -> *mut u8 {
        unsafe { super::resolve::reovim_path_save_full_name(name, force, self.platform()) }
    }

    pub(crate) unsafe fn fnamecmp(&self, first: *const u8, second: *const u8) -> i32 {
        unsafe { super::compare::reovim_path_fnamecmp(first, second, self.platform()) }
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
        unsafe { reovim_path_generate(count, patterns, num, files, flags, self.platform()) }
    }

    #[unsafe(export_name = "reovim_native_free_wild")]
    pub(crate) unsafe extern "C" fn free_wild(&self, count: i32, files: *mut *mut u8) {
        unsafe { reovim_path_free_wild(count, files, &raw const reovim_allocation_host) }
    }

    #[unsafe(export_name = "reovim_native_path_with_extension")]
    pub(crate) unsafe extern "C" fn path_with_extension(
        &self,
        path: *const u8,
        extension: *const u8,
    ) -> bool {
        unsafe { reovim_path_with_extension(path, extension) }
    }

    #[unsafe(export_name = "reovim_native_add_pathsep")]
    pub(crate) unsafe extern "C" fn add_pathsep(&self, path: *mut u8) -> bool {
        unsafe { reovim_path_add_separator(path, MAXPATHL, self.platform(), *PATHSEP_STR as _) }
    }
    pub(crate) fn is_pathsep(&self, c: i32) -> bool {
        super::separator(c, self.platform(), false)
    }
    pub(crate) fn is_pathsep_nocolon(&self, c: i32) -> bool {
        super::separator(c, self.platform(), true)
    }
    pub(crate) fn is_separator(&self, byte: u8) -> bool {
        self.is_pathsep(i32::from(byte))
    }
    pub(crate) unsafe fn past_head(&self, path: *const u8) -> *mut u8 {
        unsafe { super::reovim_path_past_head(path, self.platform(), self.alpha()) }
    }
    pub(crate) fn is_separator_no_colon(&self, byte: u8) -> bool {
        self.is_pathsep_nocolon(i32::from(byte))
    }
    pub(crate) unsafe fn character_len(&self, path: *const u8) -> usize {
        unsafe {
            let mb = &*(*crate::host_tables::option()).mbyte;
            crate::grapheme::reovim_cluster_len(
                path,
                0,
                false,
                utf8proc_grapheme_break_stateful,
                *mb.arabic != 0 && *mb.bidi == 0,
            ) as usize
        }
    }
    pub(crate) unsafe fn fnamencmp(&self, a: *const u8, b: *const u8, n: usize) -> i32 {
        unsafe { super::compare::reovim_path_fnamencmp(a, b, n, self.platform()) }
    }
    pub(crate) unsafe fn concat_fnames(&self, a: *const u8, b: *const u8) -> *mut u8 {
        unsafe {
            super::directory::reovim_path_concat(
                a,
                b,
                true,
                self.platform(),
                *PATHSEP_STR as _,
                &raw const reovim_allocation_host,
            )
        }
    }
}
