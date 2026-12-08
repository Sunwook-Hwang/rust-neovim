//! Ex entry points for sourcing Vimscript files, buffer ranges and strings.
use super::{StackEntry, exestack, lines};
use crate::{
    allocation::{xfree, xstrdup},
    garray::{ga_append_via_ptr, ga_init},
    options::{field, load},
    storage::memline::reovim_ml_get,
    value::abi_types::Exarg,
    value::mbyte::{Conversion, reovim_convert_setup_ext, reovim_enc_canonize},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct Commands {
    pub(super) full_name: usize,
    pub(super) buffer_id: usize,
    pub(super) conversion: usize,
    pub(super) io: *mut u8,
    pub(super) io_size: usize,
    pub(super) encoding: *const *mut u8,
    pub(super) modifiers: *const c_void,
    pub(super) options_script: *mut u8,
    pub(super) open_flags: i32,
    pub(super) error: fn(i32, Option<&CStr>),
}

fn write_truncated_cstr(buf: &mut [u8], parts: &[&[u8]]) {
    if buf.is_empty() {
        return;
    }
    let max_bytes = buf.len() - 1;
    let mut pos = 0;
    for &part in parts {
        let remaining = max_bytes - pos;
        if remaining == 0 {
            break;
        }
        let take = part.len().min(remaining);
        buf[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    buf[pos] = 0;
}

fn format_source_str_name(buf: &mut [u8], name: &[u8], caller: &[u8], line: i32) {
    let line_text = line.to_string();
    write_truncated_cstr(
        buf,
        &[name, b" called at ", caller, b":", line_text.as_bytes()],
    );
}

fn format_source_buffer_name(buf: &mut [u8], lua: bool, buf_id: i32) {
    let prefix: &[u8] = if lua {
        b":{range}lua buffer="
    } else {
        b":source buffer="
    };
    let id_text = buf_id.to_string();
    write_truncated_cstr(buf, &[prefix, id_text.as_bytes()]);
}

pub(crate) unsafe fn reovim_do_source(
    name: *mut u8,
    check_other: bool,
    vimrc: i32,
    sid: *mut i32,
) -> i32 {
    // SAFETY: Caller supplies valid `name` and optional `sid` on the main thread.
    unsafe {
        super::engine::reovim_do_source_ext(
            (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
            check_other,
            vimrc,
            sid.as_mut(),
            None,
            false,
            None,
        )
    }
}

pub(crate) unsafe fn reovim_cmd_source_buffer(e: *const Exarg, lua: bool) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        super::engine::reovim_do_source_ext(None, false, 0, None, e.as_ref(), lua, None);
    }
}

pub unsafe fn reovim_do_source_str(text: *const u8, mut name: *mut u8) -> i32 {
    // SAFETY: `text` and `name` are valid NUL-terminated C strings and `exestack` is non-empty.
    unsafe {
        let entry = (*exestack.get())
            .data
            .cast::<StackEntry>()
            .add((*exestack.get()).len as usize - 1);
        let mut buffer = [0u8; 256];
        if !(*entry).name.is_null() {
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            let caller_bytes = CStr::from_ptr((*entry).name.cast()).to_bytes();
            format_source_str_name(&mut buffer, name_bytes, caller_bytes, (*entry).line);
            name = buffer.as_mut_ptr();
        }
        super::engine::reovim_do_source_ext(
            (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
            false,
            0,
            None,
            None,
            false,
            (!text.is_null()).then(|| CStr::from_ptr(text.cast())),
        )
    }
}

fn reovim_cmd_source(name: &CStr, e: Option<&Exarg>) {
    let h = super::retired::commands_host();
    // SAFETY: `name` is a valid `CStr` and FFI calls run on the main editor thread.
    unsafe {
        if let Some(e) = e {
            if !name.is_empty() && e.addr_count > 0 {
                (h.error)(0, None);
                return;
            }
            if name.is_empty() {
                if e.forceit != 0 {
                    (h.error)(1, None);
                } else {
                    reovim_cmd_source_buffer(e, false);
                }
                return;
            }
            if e.forceit != 0 {
                let direct = reovim_base::editor_globals::global_busy() != 0
                    || reovim_base::editor_globals::listcmd_busy()
                    || !e.nextcmd.is_null()
                    || crate::upcalls_features::reovim_upcall_feat_ex_cstack_index(e.cstack.cast())
                        >= 0;
                reovim_edit::input::buffer::reovim_openscript(
                    name.as_ptr().cast_mut().cast(),
                    direct,
                );
                return;
            }
        }
        if reovim_do_source(name.as_ptr().cast_mut().cast(), false, 0, ptr::null_mut()) == 0 {
            (h.error)(2, Some(name));
        }
    }
}

pub(crate) unsafe fn reovim_ex_source(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    unsafe {
        reovim_cmd_source(CStr::from_ptr((*e).arg.cast()), e.as_ref());
    }
}

pub(crate) fn reovim_ex_options() {
    // SAFETY: Main-thread `:options` command reading global `cmdmod` and sourcing `optwin.lua`.
    unsafe {
        let h = super::retired::commands_host();
        let mut modifiers = [0u8; 500];
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            modifiers.as_mut_ptr(),
            h.modifiers.cast(),
            &mut false,
        );
        crate::environment::reovim_os_setenv(c"OPTWIN_CMD".as_ptr().cast(), modifiers.as_ptr(), 1);
        reovim_cmd_source(CStr::from_ptr(h.options_script.cast()), None);
    }
}

/// Opens a buffered stdio stream for `:source`, or returns null on failure.
pub(super) fn reovim_open_script(filename: &CStr) -> *mut c_void {
    // SAFETY: `filename` is a valid NUL-terminated C string.
    unsafe {
        let h = super::retired::commands_host();
        let fd = crate::filesystem::reovim_os_open(filename.as_ptr().cast(), h.open_flags, 0);
        if fd < 0 {
            return ptr::null_mut();
        }
        crate::filesystem::descriptors::os_set_cloexec(fd);
        let stream = crate::ffi::libc_ext::fdopen(fd, c"rb".as_ptr().cast());
        if stream.is_null() {
            crate::ffi::libc_ext::close(fd);
        }
        stream
    }
}

pub(super) fn reovim_do_source_buffer_init(
    cookie: &mut super::engine::Cookie,
    e: Option<&Exarg>,
    lua: bool,
) -> *mut u8 {
    let Some(e) = e else {
        return ptr::null_mut();
    };
    // SAFETY: `curbuf`, `h.io`, and `reovim_ml_get` are valid on the main editor thread.
    unsafe {
        if (*crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .is_null()
        {
            return ptr::null_mut();
        }
        let h = super::retired::commands_host();
        let mut name = load::<*mut u8>(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
            h.full_name,
        );
        if name.is_null() {
            let buf_id = load::<i32>(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>(),
                h.buffer_id,
            );
            let io_buf = core::slice::from_raw_parts_mut(h.io, h.io_size);
            format_source_buffer_name(io_buf, lua, buf_id);
            name = h.io;
        }
        let result = xstrdup(name);
        let arr = lines::buffer_lines(cookie);
        ga_init(arr, size_of::<*mut u8>() as i32, 100);
        for n in e.line1..=e.line2 {
            let line = reovim_ml_get(n);
            let slot = ga_append_via_ptr(arr, size_of::<*mut u8>()).cast::<*mut u8>();
            slot.write(xstrdup(line));
        }
        lines::start_buffer(cookie, e.line1 - 1);
        result
    }
}

pub(crate) unsafe fn reovim_ex_scriptencoding(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        let h = super::retired::commands_host();
        if lines::reovim_sourcing_a_script(e) == 0 {
            (h.error)(3, None);
            return;
        }
        let arg = (*e).arg;
        let name = if *arg != 0 {
            reovim_enc_canonize(arg)
        } else {
            arg
        };
        let conv = field::<Conversion>(lines::cookie(&*e), h.conversion);
        reovim_convert_setup_ext(conv, name, true, *h.encoding, true);
        if arg != name {
            xfree(name.cast());
        }
    }
}

pub(crate) unsafe fn reovim_do_finish(e: *mut Exarg, reanimate: bool) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        let cookie = &mut *lines::cookie(&*e).cast::<super::engine::Cookie>();
        if reanimate {
            lines::set_finished(cookie, false);
        }
        if !crate::upcalls_features::reovim_upcall_feat_ex_finish_cstack((*e).cstack.cast()) {
            lines::set_finished(cookie, true);
        }
    }
}

pub(crate) unsafe fn reovim_ex_finish(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        if lines::reovim_sourcing_a_script(e) != 0 {
            reovim_do_finish(e, false);
        } else {
            (super::retired::commands_host().error)(4, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr_prefix(buf: &[u8]) -> &[u8] {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        &buf[..end]
    }

    #[test]
    fn format_source_str_name_formats_full_and_negative_line() {
        let mut buf = [0xffu8; 64];
        format_source_str_name(&mut buf, b"nvim_exec2", b"init.lua", 42);
        assert_eq!(cstr_prefix(&buf), b"nvim_exec2 called at init.lua:42");

        format_source_str_name(&mut buf, b"cmd", b"a.vim", -1);
        assert_eq!(cstr_prefix(&buf), b"cmd called at a.vim:-1");
    }

    #[test]
    fn format_source_str_name_truncates_and_nul_terminates() {
        let mut small = [0xffu8; 10];
        format_source_str_name(&mut small, b"nvim_exec2", b"init.lua", 42);
        assert_eq!(small[9], 0);
        assert_eq!(cstr_prefix(&small), b"nvim_exec");

        let mut tiny = [0xffu8; 1];
        format_source_str_name(&mut tiny, b"a", b"b", 1);
        assert_eq!(tiny, [0]);

        let mut empty = [];
        format_source_str_name(&mut empty, b"a", b"b", 1);
    }

    #[test]
    fn format_source_buffer_name_matches_lua_and_vim_formats() {
        let mut buf = [0xffu8; 64];
        format_source_buffer_name(&mut buf, false, 7);
        assert_eq!(cstr_prefix(&buf), b":source buffer=7");

        format_source_buffer_name(&mut buf, true, 123);
        assert_eq!(cstr_prefix(&buf), b":{range}lua buffer=123");
    }
}
