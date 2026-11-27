//! Completion of runtime, colorscheme, compiler, filetype and optional package names.
use super::search::native_paths;
use super::source::{NO_RTP, OPT, START};
use crate::options::retired::REOVIM_OPTION_HOST;
use crate::{
    allocation::{xfree, xstrdup},
    completion::reovim_globpath,
    garray::{GArray, ga_grow, ga_remove_duplicate_strings},
};
use core::{ffi::CStr, ptr};
fn new_matches() -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: size_of::<*mut u8>() as i32,
        growsize: 10,
        data: ptr::null_mut(),
    }
}
unsafe fn collect(
    output: &mut GArray,
    path: *mut u8,
    prefix: &[u8],
    base: &[u8],
    suffix: &[u8],
    dirs: bool,
    flags: i32,
) {
    unsafe {
        let mut pat = [prefix, base, suffix, b"\0"].concat();
        reovim_globpath(
            path,
            pat.as_mut_ptr(),
            output,
            flags,
            dirs,
            &raw const REOVIM_OPTION_HOST.0,
        );
    }
}
unsafe fn finish(output: GArray, count: *mut i32, files: *mut *mut *mut u8) -> i32 {
    unsafe {
        *count = output.len;
        *files = output.data.cast();
        i32::from(output.len > 0)
    }
}
unsafe fn runtime_matches(
    pattern: &[u8],
    flags: i32,
    keep_ext: bool,
    mut names: *const *const u8,
) -> GArray {
    let mut output = new_matches();
    unsafe {
        while !(*names).is_null() {
            let dir = CStr::from_ptr((*names).cast()).to_bytes();
            let mut base = dir.to_vec();
            if !dir.is_empty() {
                base.push(b'/');
            }
            base.extend_from_slice(pattern);
            for &dirs in if dir.is_empty() {
                &[false, true][..]
            } else {
                &[false][..]
            } {
                let suffix = if dirs {
                    &b"*"[..]
                } else {
                    &b"*.{vim,lua,scm}"[..]
                };
                let glob_flags = if dirs { 0x10 } else { 0 };
                if flags & NO_RTP == 0 {
                    collect(
                        &mut output,
                        *(&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>(),
                        b"",
                        &base,
                        suffix,
                        dirs,
                        glob_flags,
                    );
                }
                for (flag, prefix) in [
                    (START, &b"pack/*/start/*/"[..]),
                    (START, b"start/*/"),
                    (OPT, b"pack/*/opt/*/"),
                    (OPT, b"opt/*/"),
                ] {
                    if flags & flag != 0 {
                        collect(
                            &mut output,
                            *(&raw const crate::startup::globals_retired::p_pp).cast::<*mut u8>(),
                            prefix,
                            &base,
                            suffix,
                            dirs,
                            glob_flags,
                        );
                    }
                }
            }
            names = names.add(1);
        }
        let paths = native_paths();
        let sep_count = pattern.iter().filter(|&&b| paths.is_separator(b)).count();
        let mut write = 0usize;
        for i in 0..output.len as usize {
            let p = *output.data.cast::<*mut u8>().add(i);
            let raw = CStr::from_ptr(p.cast()).to_bytes();
            let mut len = raw.len();
            if len > 4
                && raw[len - 4..].eq_ignore_ascii_case(b".scm")
                && super::steel_loader::is_queries_path_bytes(raw)
            {
                xfree(p.cast());
                continue;
            }
            if len > 4
                && !keep_ext
                && [b".vim", b".lua", b".scm"]
                    .iter()
                    .any(|ext| raw[len - 4..].eq_ignore_ascii_case(*ext))
            {
                len -= 4;
            }
            let name = &raw[..len];
            let skip = sep_count + usize::from(name.ends_with(b"/"));
            // The original walks back to the start, then advances one byte.
            let start = (1..len)
                .rev()
                .filter(|&at| paths.is_separator(name[at]))
                .nth(skip)
                .unwrap_or(0)
                + 1;
            if start <= len {
                ptr::copy(p.add(start), p, len - start);
                *p.add(len - start) = 0;
            }
            *output.data.cast::<*mut u8>().add(write) = p;
            write += 1;
        }
        output.len = write as i32;
        if output.len != 0 {
            ga_remove_duplicate_strings(&mut output);
        }
    }
    output
}
pub(super) unsafe extern "C" fn reovim_expand_rt_dir(
    pat: *const u8,
    flags: i32,
    count: *mut i32,
    files: *mut *mut *mut u8,
    names: *const *const u8,
) -> i32 {
    unsafe {
        let output = runtime_matches(CStr::from_ptr(pat.cast()).to_bytes(), flags, false, names);
        finish(output, count, files)
    }
}
pub(super) unsafe extern "C" fn reovim_expand_runtime_cmd(
    pat: *const u8,
    flags: i32,
    count: *mut i32,
    files: *mut *mut *mut u8,
) -> i32 {
    unsafe {
        let prefix = CStr::from_ptr(pat.cast()).to_bytes();
        let mut output = runtime_matches(
            prefix,
            flags,
            true,
            [c"".as_ptr().cast(), ptr::null()].as_ptr(),
        );
        if flags == 0 {
            for value in [c"START", c"OPT", c"PACK", c"ALL"] {
                if value.to_bytes().starts_with(prefix) {
                    ga_grow(&mut output, 1);
                    *output.data.cast::<*mut u8>().add(output.len as usize) =
                        xstrdup(value.as_ptr().cast());
                    output.len += 1;
                }
            }
        }
        finish(output, count, files)
    }
}
pub(super) unsafe extern "C" fn reovim_expand_packadd_dir(
    pat: *const u8,
    count: *mut i32,
    files: *mut *mut *mut u8,
) -> i32 {
    unsafe {
        let mut output = new_matches();
        let prefix = CStr::from_ptr(pat.cast()).to_bytes();
        for folder in [b"pack/*/opt/".as_slice(), b"opt/"] {
            collect(
                &mut output,
                *(&raw const crate::startup::globals_retired::p_pp).cast::<*mut u8>(),
                folder,
                prefix,
                b"*",
                true,
                0,
            );
        }
        for i in 0..output.len as usize {
            let name = *output.data.cast::<*mut u8>().add(i);
            let tail = native_paths().tail(name);
            let n = CStr::from_ptr(tail.cast()).to_bytes_with_nul().len();
            ptr::copy(tail, name, n);
        }
        if output.len != 0 {
            ga_remove_duplicate_strings(&mut output);
        }
        finish(output, count, files)
    }
}
