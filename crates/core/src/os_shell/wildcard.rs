use super::command::*;
use crate::{
    allocation::{xmalloc, xstrdup},
    filesystem::{
        operations::reovim_os_remove, reovim_os_can_exe, reovim_os_isdir, reovim_os_path_exists,
    },
    message,
    os_time::reovim_os_delay,
    paths::{add_pathsep, path_tail, reovim_path_wild},
    text::halve_with,
    value::expression::text::reovim_rem_backslash,
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr, slice,
};
use std::sync::atomic::{AtomicBool, Ordering};

const DIR: i32 = 0x01;
const FILE: i32 = 0x02;
const NOTFOUND: i32 = 0x04;
const SILENT: i32 = 0x20;
const EXEC: i32 = 0x40;
const KEEPDOLLAR: i32 = 0x800;
const SHELLCMD: i32 = 0x2000;
const SPECIAL: &[u8] = b"\t \"&'$;<>()\\|\n";
const VIMGLOB: &[u8] = b"vimglob() { while [ $# -ge 1 ]; do echo \"$1\"; shift; done }; vimglob >";
const GLOBSTAR: &[u8] = b"[[ ${BASH_VERSINFO[0]} -ge 4 ]] && shopt -s globstar; ";

unsafe extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
}

#[cfg(unix)]
unsafe extern "C" fn ascii_alpha(c: i32) -> i32 {
    i32::from((0..=0x7f).contains(&c) && (c as u8).is_ascii_alphabetic())
}

unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn patterns<'a>(count: i32, list: *mut *mut u8) -> &'a [*mut u8] {
    if count <= 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(list, count as usize) }
    }
}
unsafe fn allocate_list(len: usize) -> *mut *mut u8 {
    unsafe { xmalloc(len * size_of::<*mut u8>()).cast() }
}
unsafe extern "C" fn reovim_save_patterns(
    count: i32,
    list: *mut *mut u8,
    num: *mut i32,
    out: *mut *mut *mut u8,
) {
    unsafe {
        let pats = patterns(count, list);
        *out = allocate_list(pats.len());
        for (i, &pat) in pats.iter().enumerate() {
            let item = xstrdup(pat);
            halve_with(item, |p| {
                reovim_rem_backslash(reovim_message_core_host.text, p)
            });
            *(*out).add(i) = item;
        }
        *num = count;
    }
}
unsafe extern "C" fn reovim_have_wildcard(count: i32, list: *mut *mut u8) -> bool {
    unsafe {
        patterns(count, list)
            .iter()
            .any(|&p| reovim_path_wild(p, u32::from(cfg!(unix)), 0))
    }
}
unsafe extern "C" fn reovim_have_dollars(count: i32, list: *mut *mut u8) -> bool {
    unsafe {
        patterns(count, list)
            .iter()
            .any(|&p| bytes(p).contains(&b'$'))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Echo,
    Glob,
    Vimglob,
    Print,
    Backtick,
    Globstar,
}
unsafe fn style(pats: &[*mut u8]) -> Style {
    unsafe {
        if let &[p] = pats {
            let s = bytes(p);
            if s.len() > 2 && s.first() == Some(&b'`') && s.last() == Some(&b'`') {
                return Style::Backtick;
            }
        }
        let p_sh = *(&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>();
        let shell = bytes(p_sh);
        let tail = bytes(path_tail(p_sh));
        if shell.ends_with(b"csh") {
            Style::Glob
        } else if shell.ends_with(b"zsh") {
            Style::Print
        } else if tail.windows(4).any(|s| s == b"bash") {
            Style::Globstar
        } else if tail.windows(2).any(|s| s == b"sh") {
            Style::Vimglob
        } else {
            Style::Echo
        }
    }
}
fn append_pattern(cmd: &mut Vec<u8>, pattern: &[u8], flags: i32) {
    cmd.push(b' ');
    let mut tick = false;
    let mut it = pattern.iter().copied();
    while let Some(mut c) = it.next() {
        if c == b'`' {
            tick = !tick;
        } else if c == b'\\'
            && let Some(next) = it.next()
        {
            if tick || SPECIAL.contains(&next) || next == b'`' {
                cmd.push(b'\\');
            }
            c = next;
        } else if !tick && (flags & KEEPDOLLAR == 0 || c != b'$') && SPECIAL.contains(&c) {
            cmd.push(b'\\');
        }
        cmd.push(c);
    }
}
unsafe fn command(pats: &[*mut u8], style: Style, name: &[u8], flags: i32) -> (Vec<u8>, bool) {
    unsafe {
        let mut cmd = Vec::new();
        let mut background = false;
        if style == Style::Backtick {
            let fish = {
                #[cfg(unix)]
                {
                    let msg = &reovim_message_core_host;
                    bytes(crate::paths::reovim_path_invocation(
                        *(&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>(),
                        ptr::null_mut(),
                        1,
                        ascii_alpha,
                        msg.breaks,
                        *msg.arabic != 0 && *msg.bidi == 0,
                    ))
                    .starts_with(b"fish")
                }
                #[cfg(not(unix))]
                {
                    false
                }
            };
            cmd.extend_from_slice(if fish { b"begin; " } else { b"(" });
            let body = bytes(pats[0]);
            cmd.extend_from_slice(&body[1..body.len() - 1]);
            if let Some(c) = cmd.iter_mut().rfind(|&&mut c| !matches!(c, b' ' | b'\t'))
                && *c == b'&'
            {
                *c = b' ';
                background = true;
            }
            cmd.extend_from_slice(if fish { b"; end>" } else { b")>" });
        } else {
            match style {
                Style::Glob => {
                    cmd.extend_from_slice(if flags & NOTFOUND != 0 {
                        b"set nonomatch; "
                    } else {
                        b"unset nonomatch; "
                    });
                    cmd.extend_from_slice(b"glob >");
                }
                Style::Print => cmd.extend_from_slice(b"print -N >"),
                Style::Globstar => {
                    cmd.extend_from_slice(GLOBSTAR);
                    cmd.extend_from_slice(VIMGLOB);
                }
                Style::Vimglob => cmd.extend_from_slice(VIMGLOB),
                Style::Echo => cmd.extend_from_slice(b"echo >"),
                Style::Backtick => unreachable!(),
            }
        }
        cmd.extend_from_slice(name);
        if style != Style::Backtick {
            for &p in pats {
                append_pattern(&mut cmd, bytes(p), flags);
            }
        }
        if background {
            cmd.push(b'&');
        }
        cmd.push(0);
        (cmd, background)
    }
}

unsafe fn wild_error(command_failed: bool, flags: i32) {
    unsafe {
        if flags & SILENT == 0 {
            let h = &reovim_message_core_host;
            if command_failed {
                message::reovim_msg_putchar(10, h);
                *(&raw mut crate::startup::globals_retired::cmdline_row).cast::<i32>() =
                    *(&raw const crate::startup::globals_retired::Rows).cast::<i32>() - 1;
            }
            message::reovim_msg(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_wildexpand).cast(),
                ),
                0,
                h,
            );
            message::reovim_msg_start(h);
        }
    }
}
enum ReadError {
    NoFile,
    Read,
}
unsafe fn read_output(name: *mut u8) -> Result<Vec<u8>, ReadError> {
    unsafe {
        let f = fopen(name, READBIN.as_ptr().cast());
        if f.is_null() {
            return Err(ReadError::NoFile);
        }
        let len = if fseek(f, 0, SEEK_END) < 0 {
            -1
        } else {
            ftell(f)
        };
        if len < 0 {
            fclose(f);
            return Err(ReadError::Read);
        }
        fseek(f, 0, SEEK_SET);
        let len = len as usize;
        let mut buffer = vec![0; len + 1];
        let read = fread(buffer.as_mut_ptr().cast(), 1, len, f);
        fclose(f);
        reovim_os_remove(name);
        if read != len {
            crate::message::semsg_fmt(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast(),
                ),
                &[crate::message::FormatArg::Str(name)],
            );
            return Err(ReadError::Read);
        }
        Ok(buffer)
    }
}

// Return byte offsets in the now NUL-separated buffer.
fn names(buf: &mut [u8], style: Style) -> Vec<usize> {
    let len = buf.len() - 1;
    let mut out = Vec::new();
    if matches!(style, Style::Glob | Style::Print) {
        // Once zsh emits a NUL it always supports space-containing names.
        static FOUND_NUL: AtomicBool = AtomicBool::new(false);
        let spaces = style == Style::Print
            && !FOUND_NUL.load(Ordering::Relaxed)
            && if buf[..len].contains(&0) {
                FOUND_NUL.store(true, Ordering::Relaxed);
                false
            } else {
                true
            };
        let end = len - usize::from(len > 0 && buf[len - 1] == 0);
        if end > 0 {
            out.push(0);
            for (i, c) in buf[..end].iter_mut().enumerate() {
                if *c == 0 || (spaces && *c == b' ') {
                    *c = 0;
                    out.push(i + 1);
                }
            }
        }
    } else {
        let echo = style == Style::Echo;
        let mut i = 0;
        // Echo stops at the first newline. Newline-delimited styles stop at the first NUL.
        let stop = if echo { b'\n' } else { 0 };
        buf[len] = stop;
        let mut count = 0;
        while buf[i] != stop {
            count += 1;
            while buf[i] != stop && buf[i] != if echo { b' ' } else { b'\n' } {
                i += 1;
            }
            if !echo && buf[i] != 0 {
                i += 1;
            }
            while matches!(buf[i], b' ' | b'\t') {
                i += 1;
            }
        }
        i = 0;
        for _ in 0..count {
            out.push(i);
            while buf[i] != b'\n' && buf[i] != 0 && !(echo && buf[i] == b' ') {
                i += 1;
            }
            buf[i] = 0;
            if i < len {
                i += 1;
                while matches!(buf[i], b' ' | b'\t') {
                    i += 1;
                }
            }
        }
    }
    out
}
unsafe fn select_files(
    mut buffer: Vec<u8>,
    style: Style,
    flags: i32,
    num: *mut i32,
    out: *mut *mut *mut u8,
) -> bool {
    unsafe {
        let mut matches = Vec::new();
        for start in names(&mut buffer, style) {
            let p = buffer.as_ptr().add(start);
            if flags & NOTFOUND == 0 && !reovim_os_path_exists(p) {
                continue;
            }
            let dir = reovim_os_isdir(p);
            if flags & if dir { DIR } else { FILE } == 0 {
                continue;
            }
            if !dir
                && flags & EXEC != 0
                && !reovim_os_can_exe(p, ptr::null_mut(), flags & SHELLCMD == 0)
            {
                continue;
            }
            let len = bytes(p).len() + 1;
            let copy = xmalloc(len + usize::from(dir)).cast::<u8>();
            ptr::copy_nonoverlapping(p, copy, len);
            if dir {
                add_pathsep(copy);
            }
            matches.push(copy);
        }
        if matches.is_empty() {
            return false;
        }
        *num = matches.len() as i32;
        *out = allocate_list(matches.len());
        ptr::copy_nonoverlapping(matches.as_ptr(), *out, matches.len());
        true
    }
}
unsafe extern "C" fn reovim_os_expand_wildcards(
    count: i32,
    list: *mut *mut u8,
    num: *mut i32,
    out: *mut *mut *mut u8,
    flags: i32,
) -> i32 {
    unsafe {
        *num = 0;
        *out = ptr::null_mut();
        if !reovim_have_wildcard(count, list) {
            reovim_save_patterns(count, list, num, out);
            return 1;
        }
        let pats = patterns(count, list);
        if (*(&raw const crate::startup::globals_retired::sandbox).cast::<i32>() != 0
            || (*(&raw const crate::startup::globals_retired::secure).cast::<i32>() != 0
                && pats.iter().any(|&p| bytes(p).contains(&b'`'))))
            && check_secure()
        {
            return 0;
        }
        let name = vim_tempname();
        if name.is_null() {
            crate::message::emsg(reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_notmp).cast(),
            ));
            return 0;
        }
        let style = style(pats);
        let (mut cmd, background) = command(pats, style, bytes(name), flags);
        let extra = match style {
            Style::Print => c"-G".as_ptr().cast_mut().cast(),
            Style::Glob if !reovim_have_dollars(count, list) => c"-f".as_ptr().cast_mut().cast(),
            _ => ptr::null_mut(),
        };
        let opts = SHELL_OPT_EXPAND
            | SHELL_OPT_SILENT
            | if flags & SILENT != 0 {
                SHELL_OPT_HIDE_MESS
            } else {
                0
            };
        let code = reovim_call_shell(cmd.as_mut_ptr(), opts, extra);
        if background {
            reovim_os_delay(10, true);
        }
        if code != 0 {
            reovim_os_remove(name);
            free(name);
            wild_error(true, flags);
            if style == Style::Backtick {
                return 0;
            }
        } else {
            let result = read_output(name);
            free(name);
            match result {
                Ok(buf) => {
                    if select_files(buf, style, flags, num, out) {
                        return 1;
                    }
                }
                Err(ReadError::NoFile) => wild_error(false, flags),
                Err(ReadError::Read) => return 0,
            }
        }
        if flags & NOTFOUND != 0 {
            reovim_save_patterns(count, list, num, out);
            1
        } else {
            0
        }
    }
}

/// # Safety
/// Retains Neovim's `os_expand_wildcards` C entry point contract.
#[unsafe(export_name = "os_expand_wildcards")]
pub unsafe extern "C" fn entry_os_expand_wildcards(
    num_pat: i32,
    pat: *mut *mut u8,
    num_file: *mut i32,
    file: *mut *mut *mut u8,
    flags: i32,
) -> i32 {
    unsafe { reovim_os_expand_wildcards(num_pat, pat, num_file, file, flags) }
}
