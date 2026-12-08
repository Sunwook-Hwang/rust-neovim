use super::command::*;
use crate::{
    allocation::{xmalloc, xstrdup},
    filesystem::reovim_os_can_exe,
    message,
    os_time::reovim_os_delay,
    paths::{
        HOST_PATH_FLAGS,
        native::{is_separator, path_tail_slice, separator_byte},
        wild_bytes,
    },
    runtime_rs::uv::fs,
    text::halve_with,
};
use core::{ffi::CStr, mem::size_of_val, ptr, slice};
use std::io::Read as _;
use std::path::Path;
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

fn patterns<'a>(count: i32, list: *mut *mut u8) -> Vec<&'a CStr> {
    if count <= 0 {
        Vec::new()
    } else {
        // SAFETY: Caller guarantees `list` holds `count` NUL-terminated C strings live for `'a`.
        unsafe { slice::from_raw_parts(list, count as usize) }
            .iter()
            // SAFETY: Each entry of `list` is a NUL-terminated C string (caller contract above).
            .map(|&p| unsafe { CStr::from_ptr(p.cast()) })
            .collect()
    }
}
/// Copy `items` into a fresh `xmalloc`-owned C pointer array the caller frees.
fn export_list(items: &[*mut u8]) -> *mut *mut u8 {
    // SAFETY: `xmalloc` never returns null (it exits on OOM) and the fresh block holds
    // `items.len()` pointers, so it cannot overlap `items`.
    unsafe {
        let list = xmalloc(size_of_val(items)).cast::<*mut u8>();
        ptr::copy_nonoverlapping(items.as_ptr(), list, items.len());
        list
    }
}
fn reovim_save_patterns(pats: &[&CStr], num: &mut i32, out: &mut *mut *mut u8) {
    let copies: Vec<*mut u8> = pats
        .iter()
        .map(|pat| {
            // SAFETY: `pat` is a NUL-terminated C string; `xstrdup` returns a fresh owned copy,
            // which `halve_with` edits in place within its terminator.
            unsafe {
                let item = xstrdup(pat.as_ptr().cast());
                halve_with(item, |p| {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(p)
                });
                item
            }
        })
        .collect();
    *out = export_list(&copies);
    *num = pats.len() as i32;
}
fn has_dollar_in_patterns(pats: &[&[u8]]) -> bool {
    pats.iter().any(|p| p.contains(&b'$'))
}

fn check_sandbox_or_backtick_secure(sandbox: i32, secure: i32, pats: &[&[u8]]) -> bool {
    sandbox != 0 || (secure != 0 && pats.iter().any(|p| p.contains(&b'`')))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Echo,
    Glob,
    Vimglob,
    Print,
    Backtick,
    Globstar,
}

fn style_from_parts(single_pattern: Option<&[u8]>, shell: &[u8], tail: &[u8]) -> Style {
    if let Some(s) = single_pattern
        && s.len() > 2
        && s.first() == Some(&b'`')
        && s.last() == Some(&b'`')
    {
        return Style::Backtick;
    }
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

fn style(pats: &[&[u8]], shell: &[u8]) -> Style {
    let single = match pats {
        [p] => Some(*p),
        _ => None,
    };
    style_from_parts(single, shell, path_tail_slice(shell))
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
fn build_wildcard_command(
    pats: &[&[u8]],
    style: Style,
    name: &[u8],
    flags: i32,
    fish: bool,
) -> (Vec<u8>, bool) {
    let mut cmd = Vec::new();
    let mut background = false;
    if style == Style::Backtick {
        cmd.extend_from_slice(if fish { b"begin; " } else { b"(" });
        let body = pats[0];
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
        for pat in pats {
            append_pattern(&mut cmd, pat, flags);
        }
    }
    if background {
        cmd.push(b'&');
    }
    cmd.push(0);
    (cmd, background)
}

#[cfg(unix)]
fn is_fish_shell_with(shell: &[u8], arabic: bool) -> bool {
    let mut idx = shell.iter().take_while(|&&b| b == b'/').count();
    let mut last = idx;
    while idx < shell.len() && shell[idx] != b' ' {
        if shell[idx] == b'/' {
            idx += crate::grapheme::cluster_len_slice::<false>(
                &shell[idx..],
                arabic,
                |a, b, state| crate::utf8proc::grapheme_break_stateful(a, b, Some(state)),
            )
            .max(1);
            last = idx;
        } else {
            idx += 1;
        }
    }
    shell[last..].starts_with(b"fish")
}

fn command(
    pats: &[&[u8]],
    style: Style,
    name: &[u8],
    flags: i32,
    shell: &[u8],
) -> (Vec<u8>, bool) {
    let fish = if style == Style::Backtick {
        #[cfg(unix)]
        {
            is_fish_shell_with(shell, crate::value::mbyte::arabic_shaping())
        }
        #[cfg(not(unix))]
        {
            let _ = shell;
            false
        }
    } else {
        false
    };
    build_wildcard_command(pats, style, name, flags, fish)
}

fn wild_error(command_failed: bool, flags: i32) {
    if flags & SILENT == 0 {
        // SAFETY: Main-thread message globals (`cmdline_row`, `Rows`, `e_wildexpand`) are initialized.
        unsafe {
            if command_failed {
                message::reovim_msg_putchar(10);
                *crate::startup::globals_retired::cmdline_row
                    .get()
                    .cast::<i32>() = *crate::startup::globals_retired::Rows
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    - 1;
            }
            message::reovim_msg(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_wildexpand).cast(),
                ),
                0,
            );
            message::reovim_msg_start();
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadError {
    NoFile,
    Read,
}

fn read_output_from_path(path: &Path) -> Result<Vec<u8>, ReadError> {
    let mut file = std::fs::File::open(path).map_err(|_| ReadError::NoFile)?;
    let mut buffer = Vec::new();
    let read_res = file.read_to_end(&mut buffer);
    drop(file);
    let _ = std::fs::remove_file(path);
    read_res.map_err(|_| ReadError::Read)?;
    // Trailing NUL sentinel expected by `names()`.
    buffer.push(0);
    Ok(buffer)
}

fn read_output(name: &CStr) -> Result<Vec<u8>, ReadError> {
    let result = with_path_from_bytes(name.to_bytes(), read_output_from_path)
        .unwrap_or(Err(ReadError::NoFile));
    if result == Err(ReadError::Read) {
        // SAFETY: `name` is a valid C string and `e_cant_read_file_str` is a static format string.
        unsafe {
            crate::message::semsg_fmt(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast(),
                ),
                &[crate::message::FormatArg::Str(name.as_ptr().cast())],
            );
        }
    }
    result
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
fn should_check_path_exists(flags: i32) -> bool {
    flags & NOTFOUND == 0
}

fn matches_entry_type(is_dir: bool, flags: i32) -> bool {
    flags & if is_dir { DIR } else { FILE } != 0
}

fn needs_executable_check(is_dir: bool, flags: i32) -> bool {
    !is_dir && flags & EXEC != 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShellExpandExtraArg {
    None,
    PrintNoGlob,
    GlobNoExpand,
}

fn shell_expand_extra_arg(style: Style, has_dollars: bool) -> ShellExpandExtraArg {
    match style {
        Style::Print => ShellExpandExtraArg::PrintNoGlob,
        Style::Glob if !has_dollars => ShellExpandExtraArg::GlobNoExpand,
        _ => ShellExpandExtraArg::None,
    }
}

fn shell_expand_opts(flags: i32) -> i32 {
    SHELL_OPT_EXPAND
        | SHELL_OPT_SILENT
        | if flags & SILENT != 0 {
            SHELL_OPT_HIDE_MESS
        } else {
            0
        }
}

fn select_files(
    mut buffer: Vec<u8>,
    style: Style,
    flags: i32,
    num: &mut i32,
    out: &mut *mut *mut u8,
) -> bool {
    let mut matches = Vec::new();
    for start in names(&mut buffer, style) {
        let name = CStr::from_bytes_until_nul(&buffer[start..])
            .expect("names() NUL-terminates every entry inside the buffer");
        let stat = fs::stat(name);
        if should_check_path_exists(flags) && stat.is_err() {
            continue;
        }
        let dir = stat.is_ok_and(|s| (s.mode & 0o170000) == 0o040000);
        if !matches_entry_type(dir, flags) {
            continue;
        }
        let raw = name.to_bytes();
        let add_sep = dir
            && !raw.is_empty()
            && !is_separator(raw[raw.len() - 1])
            && raw.len() + 2 <= MAXPATHL;
        // SAFETY: `name` is a valid NUL-terminated path; `copy` is a fresh `xmalloc` buffer
        // sized for `raw.len() + usize::from(add_sep) + 1` bytes.
        let copy = unsafe {
            if needs_executable_check(dir, flags)
                && !reovim_os_can_exe(
                    name.as_ptr().cast(),
                    ptr::null_mut(),
                    flags & SHELLCMD == 0,
                )
            {
                continue;
            }
            let copy = xmalloc(raw.len() + usize::from(add_sep) + 1).cast::<u8>();
            ptr::copy_nonoverlapping(raw.as_ptr(), copy, raw.len());
            if add_sep {
                copy.add(raw.len()).write(separator_byte());
            }
            copy.add(raw.len() + usize::from(add_sep)).write(0);
            copy
        };
        matches.push(copy);
    }
    if matches.is_empty() {
        return false;
    }
    *num = matches.len() as i32;
    *out = export_list(&matches);
    true
}
/// # Safety
/// Retains Neovim's `os_expand_wildcards` C entry point contract.
pub unsafe extern "C" fn reovim_os_expand_wildcards(
    count: i32,
    list: *mut *mut u8,
    num: *mut i32,
    out: *mut *mut *mut u8,
    flags: i32,
) -> i32 {
    // SAFETY: Caller satisfies Neovim's `os_expand_wildcards` pointer contracts for `list`, `num`, and `out`.
    unsafe {
        *num = 0;
        *out = ptr::null_mut();
        let pats = patterns(count, list);
        if !pats
            .iter()
            .any(|p| wild_bytes(p.to_bytes(), HOST_PATH_FLAGS, 0))
        {
            reovim_save_patterns(&pats, &mut *num, &mut *out);
            return 1;
        }
        let pat_slices: Vec<&[u8]> = pats.iter().map(|p| p.to_bytes()).collect();
        let sandbox_val = *crate::startup::globals_retired::sandbox
            .get()
            .cast_const()
            .cast::<i32>();
        let secure_val = *crate::startup::globals_retired::secure
            .get()
            .cast_const()
            .cast::<i32>();
        if check_sandbox_or_backtick_secure(sandbox_val, secure_val, &pat_slices) && check_secure()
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
        let p_sh = *crate::startup::globals_retired::p_sh
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let shell = if p_sh.is_null() {
            &[]
        } else {
            CStr::from_ptr(p_sh.cast()).to_bytes()
        };
        let name_cstr = CStr::from_ptr(name.cast());
        let style = style(&pat_slices, shell);
        let (mut cmd, background) = command(&pat_slices, style, name_cstr.to_bytes(), flags, shell);
        let extra = match shell_expand_extra_arg(style, has_dollar_in_patterns(&pat_slices)) {
            ShellExpandExtraArg::PrintNoGlob => c"-G".as_ptr().cast_mut().cast(),
            ShellExpandExtraArg::GlobNoExpand => c"-f".as_ptr().cast_mut().cast(),
            ShellExpandExtraArg::None => ptr::null_mut(),
        };
        let opts = shell_expand_opts(flags);
        let code = reovim_call_shell(cmd.as_mut_ptr(), opts, extra);
        if background {
            reovim_os_delay(10, true);
        }
        if code != 0 {
            let _ = fs::unlink(name_cstr);
            free(name);
            wild_error(true, flags);
            if style == Style::Backtick {
                return 0;
            }
        } else {
            let result = read_output(name_cstr);
            free(name);
            match result {
                Ok(buf) => {
                    if select_files(buf, style, flags, &mut *num, &mut *out) {
                        return 1;
                    }
                }
                Err(ReadError::NoFile) => wild_error(false, flags),
                Err(ReadError::Read) => return 0,
            }
        }
        if flags & NOTFOUND != 0 {
            reovim_save_patterns(&pats, &mut *num, &mut *out);
            1
        } else {
            0
        }
    }
}

pub use self::reovim_os_expand_wildcards as entry_os_expand_wildcards;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_from_parts_classifies_shells_and_backticks() {
        assert_eq!(
            style_from_parts(Some(b"`ls`"), b"/bin/bash", b"bash"),
            Style::Backtick
        );
        assert_eq!(style_from_parts(None, b"/bin/csh", b"csh"), Style::Glob);
        assert_eq!(style_from_parts(None, b"/bin/zsh", b"zsh"), Style::Print);
        assert_eq!(
            style_from_parts(None, b"/usr/local/bin/bash", b"bash"),
            Style::Globstar
        );
        assert_eq!(style_from_parts(None, b"/bin/sh", b"sh"), Style::Vimglob);
        assert_eq!(
            style_from_parts(None, b"/usr/bin/fish", b"fish"),
            Style::Echo
        );
    }

    #[test]
    fn build_wildcard_command_backtick_and_background_for_sh_and_fish() {
        let (sh_cmd, sh_bg) =
            build_wildcard_command(&[b"`echo hi &`"], Style::Backtick, b"/tmp/out", 0, false);
        assert!(sh_bg);
        assert_eq!(sh_cmd, b"(echo hi  )>/tmp/out&\0");

        let (fish_cmd, fish_bg) =
            build_wildcard_command(&[b"`echo hi`"], Style::Backtick, b"/tmp/out", 0, true);
        assert!(!fish_bg);
        assert_eq!(fish_cmd, b"begin; echo hi; end>/tmp/out\0");
    }

    #[test]
    fn build_wildcard_command_glob_and_vimglob_prefixes() {
        let (cmd, bg) = build_wildcard_command(&[b"*.rs"], Style::Glob, b"/tmp/f", NOTFOUND, false);
        assert!(!bg);
        assert_eq!(cmd, b"set nonomatch; glob >/tmp/f *.rs\0");

        let (cmd2, _) = build_wildcard_command(&[b"a b$c"], Style::Echo, b"/tmp/f", 0, false);
        assert_eq!(cmd2, b"echo >/tmp/f a\\ b\\$c\0");

        let (cmd3, _) =
            build_wildcard_command(&[b"a b$c"], Style::Echo, b"/tmp/f", KEEPDOLLAR, false);
        assert_eq!(cmd3, b"echo >/tmp/f a\\ b$c\0");
    }

    #[test]
    fn append_pattern_preserves_backtick_sections() {
        let mut out = Vec::new();
        append_pattern(&mut out, b"foo `a b` c d", 0);
        assert_eq!(out, b" foo `a b` c\\ d");
    }

    #[test]
    fn names_splits_nul_delimited_glob_output() {
        let mut buf = b"one\0two three\0\0".to_vec();
        let offsets = names(&mut buf, Style::Glob);
        assert_eq!(offsets, vec![0, 4]);
        assert_eq!(&buf[0..3], b"one");
        assert_eq!(&buf[4..13], b"two three");
    }

    #[test]
    fn names_splits_echo_and_vimglob_outputs() {
        let mut echo_buf = b"foo  bar\tbaz\nignored\0".to_vec();
        let echo_offsets = names(&mut echo_buf, Style::Echo);
        assert_eq!(echo_offsets, vec![0, 5, 9]);

        let mut vg_buf = b"alpha\nbeta gamma\n\0".to_vec();
        let vg_offsets = names(&mut vg_buf, Style::Vimglob);
        assert_eq!(vg_offsets, vec![0, 6]);
    }

    #[test]
    fn wildcard_filters_and_security_predicates() {
        assert!(should_check_path_exists(0));
        assert!(!should_check_path_exists(NOTFOUND));

        assert!(matches_entry_type(true, DIR));
        assert!(!matches_entry_type(true, FILE));
        assert!(matches_entry_type(false, FILE));
        assert!(!matches_entry_type(false, DIR));

        assert!(needs_executable_check(false, EXEC));
        assert!(!needs_executable_check(true, EXEC));
        assert!(!needs_executable_check(false, 0));

        assert!(has_dollar_in_patterns(&[b"foo", b"$HOME/*.rs"]));
        assert!(!has_dollar_in_patterns(&[b"foo", b"*.rs"]));

        assert!(check_sandbox_or_backtick_secure(1, 0, &[b"*.rs"]));
        assert!(check_sandbox_or_backtick_secure(0, 1, &[b"`ls`"]));
        assert!(!check_sandbox_or_backtick_secure(0, 1, &[b"*.rs"]));
        assert!(!check_sandbox_or_backtick_secure(0, 0, &[b"`ls`"]));
    }

    #[test]
    fn shell_expand_extra_arg_and_opts_match_style_and_flags() {
        assert_eq!(
            shell_expand_extra_arg(Style::Print, true),
            ShellExpandExtraArg::PrintNoGlob
        );
        assert_eq!(
            shell_expand_extra_arg(Style::Glob, false),
            ShellExpandExtraArg::GlobNoExpand
        );
        assert_eq!(
            shell_expand_extra_arg(Style::Glob, true),
            ShellExpandExtraArg::None
        );
        assert_eq!(
            shell_expand_extra_arg(Style::Vimglob, false),
            ShellExpandExtraArg::None
        );

        assert_eq!(shell_expand_opts(0), SHELL_OPT_EXPAND | SHELL_OPT_SILENT);
        assert_eq!(
            shell_expand_opts(SILENT),
            SHELL_OPT_EXPAND | SHELL_OPT_SILENT | SHELL_OPT_HIDE_MESS
        );
    }

    #[test]
    fn read_output_from_path_reads_appends_nul_and_removes_file() {
        let missing = std::env::temp_dir().join("reovim_display_wildcard_missing_test_file");
        let _ = std::fs::remove_file(&missing);
        assert_eq!(read_output_from_path(&missing), Err(ReadError::NoFile));

        let temp = std::env::temp_dir().join(format!(
            "reovim_display_wildcard_test_{}.tmp",
            std::process::id()
        ));
        std::fs::write(&temp, b"a.rs\nb.rs\n").unwrap();
        let data = read_output_from_path(&temp).unwrap();
        assert_eq!(data, b"a.rs\nb.rs\n\0");
        assert!(!temp.exists());
    }

    #[cfg(unix)]
    #[test]
    fn is_fish_shell_with_detects_fish_invocation_and_ignores_args() {
        assert!(is_fish_shell_with(b"/usr/bin/fish", false));
        assert!(is_fish_shell_with(b"///opt/homebrew/bin/fish -i", false));
        assert!(is_fish_shell_with(b"/bin/fish /tmp/script.sh", false));
        assert!(!is_fish_shell_with(b"/bin/bash", false));
        assert!(!is_fish_shell_with(b"/bin/sh -c fish", false));
    }
}
