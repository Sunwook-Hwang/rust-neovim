//! Publish ShaDa using a protected temporary file when merging into an existing file.
use super::*;
#[repr(C)]
struct Info {
    mode: u64,
    uid: u64,
    gid: u64,
    directory: bool,
}
#[repr(C)]
struct WriterHost {
    exists: i32,
    loop_error: i32,
    inspect: unsafe extern "C" fn(*const u8, *mut Info) -> bool,
    diagnostic: unsafe extern "C" fn(i32) -> *const c_char,
}
#[repr(i32)]
enum Error {
    Read,
    Exhausted,
    TempOpen,
    MakeDir,
    Open,
    Writing,
    NotWritable,
    Chown,
    Rename,
    NotShada,
    Write,
    Retained,
}
unsafe extern "C" {
    static reovim_shada_writer: WriterHost;
    fn modname(fname: *const u8, suffix: *const u8, dot: bool) -> *mut u8;
    fn os_getperm(fname: *const u8) -> i32;
    fn os_isdir(path: *const c_char) -> bool;
    fn path_tail_with_sep(path: *mut u8) -> *mut u8;
    fn os_mkdir_recurse(
        path: *const c_char,
        mode: i32,
        failed: *mut *mut c_char,
        created: *mut *mut c_char,
    ) -> i32;
    fn vim_rename(from: *const u8, to: *const u8) -> i32;
    fn os_remove(path: *const u8) -> i32;
    #[cfg(unix)]
    fn getuid() -> u32;
    #[cfg(unix)]
    fn getgid() -> u32;
    #[cfg(unix)]
    fn os_fchown(fd: i32, uid: u32, gid: u32) -> i32;
}
fn message(e: Error) -> *const c_char {
    unsafe { (reovim_shada_writer.diagnostic)(e as i32) }
}
unsafe fn publish(writer: *mut File, temp: *const u8, file: *const u8, status: i32) -> bool {
    unsafe {
        if status != 0 {
            semsg(
                message(if status == 1 {
                    Error::NotShada
                } else {
                    Error::Write
                }),
                temp,
                file,
            );
            return false;
        }
        let mut info = MaybeUninit::uninit();
        if !(reovim_shada_writer.inspect)(file, info.as_mut_ptr()) {
            semsg(message(Error::NotWritable), file);
            return false;
        }
        let info = info.assume_init();
        if info.directory {
            semsg(message(Error::NotWritable), file);
            return false;
        }
        #[cfg(unix)]
        {
            let uid = u64::from(getuid());
            let gid = u64::from(getgid());
            if uid != 0 {
                let perm = if info.uid == uid {
                    0o200
                } else if info.gid == gid {
                    0o020
                } else {
                    0o002
                };
                if info.mode & perm == 0 {
                    semsg(message(Error::NotWritable), file);
                    return false;
                }
            } else if info.uid != 0 || info.gid != gid {
                let err = os_fchown((*writer).fd, info.uid as u32, info.gid as u32);
                if err != 0 {
                    semsg(message(Error::Chown), temp, uv_strerror(err));
                    return false;
                }
            }
        }
        #[cfg(not(unix))]
        let _ = writer;
        if vim_rename(temp, file) == -1 {
            semsg(message(Error::Rename), temp, file);
            return false;
        }
        os_remove(temp);
        true
    }
}
unsafe fn create_direct(fp: *mut File, file: *mut u8) -> bool {
    unsafe {
        let tail = path_tail_with_sep(file);
        if tail != file {
            let saved = *tail;
            *tail = 0;
            if !os_isdir(file.cast()) {
                let mut failed = ptr::null_mut();
                let err = os_mkdir_recurse(file.cast(), 0o700, &raw mut failed, ptr::null_mut());
                if err != 0 {
                    semsg(message(Error::MakeDir), failed, uv_strerror(err));
                    reovim_xfree(failed.cast(), &raw const reovim_allocation_host);
                    *tail = saved;
                    return false;
                }
            }
            *tail = saved;
        }
        let err = file_open(fp, file, 2 | 32, 0o600);
        if err != 0 {
            semsg(message(Error::Open), file, uv_strerror(err));
        }
        err == 0
    }
}
unsafe fn create_temp(fp: *mut File, temp: *mut u8, file: *const u8) -> bool {
    unsafe {
        let mode = os_getperm(file);
        let mode = if mode < 0 {
            0o600
        } else {
            (mode & 0o777) | 0o600
        };
        let suffix = temp.add(CStr::from_ptr(temp.cast()).count_bytes() - 1);
        loop {
            let err = file_open(fp, temp, 16 | 8, mode);
            if err == 0 {
                return true;
            }
            if err != reovim_shada_writer.exists && err != reovim_shada_writer.loop_error {
                semsg(message(Error::TempOpen), temp, uv_strerror(err));
                return false;
            }
            if *suffix == b'z' {
                semsg(message(Error::Exhausted), file);
                return false;
            }
            *suffix += 1;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_write_file(name: *const u8, force: bool, part: *mut u8) -> i32 {
    unsafe {
        let file = reovim_shada_filename(name);
        if file.is_null() {
            return 0;
        }
        let mut reader = MaybeUninit::uninit();
        let mut writer = MaybeUninit::uninit();
        let mut temp = ptr::null_mut();
        let mut reader_open = false;
        if !force {
            let err = file_open(reader.as_mut_ptr(), file, 1, 0);
            if err == 0 {
                reader_open = true;
                temp = modname(file, c".tmp.a".as_ptr().cast(), false);
            } else if err != reovim_shada_io.missing {
                semsg(message(Error::Read), file, uv_strerror(err));
            }
        }
        let opened = if temp.is_null() {
            create_direct(writer.as_mut_ptr(), file)
        } else {
            create_temp(writer.as_mut_ptr(), temp, file)
        };
        if opened {
            if p_verbose > 1 {
                verbose_enter();
                smsg(0, message(Error::Writing).cast(), file);
                verbose_leave();
            }
            let merging = !temp.is_null();
            let status = super::emit::reovim_shada_write(
                writer.as_mut_ptr(),
                if merging {
                    reader.as_mut_ptr()
                } else {
                    ptr::null_mut()
                },
                part,
            );
            if reader_open {
                reovim_shada_close_file(reader.as_mut_ptr());
            }
            if merging && !publish(writer.as_mut_ptr(), temp, file, status) {
                semsg(message(Error::Retained), temp, file);
            }
            reovim_shada_close_file(writer.as_mut_ptr());
        } else if reader_open {
            reovim_shada_close_file(reader.as_mut_ptr());
        }
        reovim_xfree(temp.cast(), &raw const reovim_allocation_host);
        reovim_xfree(file.cast(), &raw const reovim_allocation_host);
        i32::from(opened)
    }
}
