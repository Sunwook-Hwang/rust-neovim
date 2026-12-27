//! Source files, buffer ranges and strings under a nestable script context.
use super::{ScriptContext, reader::ScriptSource, retired, scripts};
use crate::value::execution_stack::{self, Kind, Name};
use crate::{
    allocation::{xfree, xstrdup},
    environment::expand::expand_env_owned,
    filesystem::os_isdir,
    garray::{GArray, ga_clear_strings},
    options::{field, load, vimrc_found},
    upcalls::{reovim_lua_exec_file, reovim_lua_exec_lines},
    value::{
        abi_types::Exarg,
        expr_types::SavedCall,
        mbyte::{Conversion, convert_setup, string_convert},
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::line_source::{BodyState, LineSource, SourceLine};
use reovim_command::command::commandline::run_lines;

pub(super) struct Cookie {
    pub(super) file: Option<super::script_bytes::ScriptReader>,
    pub(super) next: *mut u8,
    pub(super) from_memory: bool,
    pub(super) buffer_line: i32,
    pub(super) lines: GArray,
    #[cfg(windows)]
    pub(super) fileformat: i32,
    #[cfg(windows)]
    pub(super) format_error: bool,
    pub(super) filename: *mut u8,
    pub(super) state: BodyState,
    pub(super) conversion: Conversion,
}

impl Cookie {
    fn new(conversion: Conversion) -> Self {
        Self {
            file: None,
            next: ptr::null_mut(),
            from_memory: false,
            buffer_line: 0,
            lines: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            #[cfg(windows)]
            fileformat: 0,
            #[cfg(windows)]
            format_error: false,
            filename: ptr::null_mut(),
            state: BodyState::default(),
            conversion,
        }
    }

    fn cleanup(&mut self) {
        self.file = None;
        // SAFETY: `Cookie` is private and only constructed in `reovim_do_source_ext`; each
        // owned resource is cleared idempotently so `cleanup` can run before `SourcePost` and in `Drop`.
        unsafe {
            if self.from_memory {
                ga_clear_strings(&mut self.lines);
                self.from_memory = false;
            }
            if !self.next.is_null() {
                xfree(self.next.cast());
                self.next = ptr::null_mut();
            }
            convert_setup(&mut self.conversion, ptr::null_mut(), ptr::null_mut());
        }
    }
}

impl Drop for Cookie {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn autocmd(event: i32, name: &CStr) -> bool {
    crate::autocmd::fire(
        crate::autocmd::AutoEvent::current(event)
            .named(Some(name))
            .file(Some(name)),
    )
}
fn verbose(kind: i32, name: Option<&CStr>) {
    if retired::verbose_level() > 1 {
        crate::message::reovim_verbose_enter();
        retired::source_message(kind, name);
        crate::message::reovim_verbose_leave();
    }
}

fn start_profile(sid: i32) {
    let Some((name, profiling)) = scripts::with_script(sid, |it| (it.name, it.profiling)) else {
        return;
    };
    let mut force = false;
    // SAFETY: a script that is read from a file has a name, which ends in a NUL.
    let name = unsafe { CStr::from_ptr(name.cast()) };
    let starts = !profiling
        && reovim_expr::value::expression::evaluator::debugger::reovim_debug_has_profiling(
            true,
            name,
            Some(&mut force),
        );
    scripts::with_script(sid, |item| {
        if starts {
            // SAFETY: `item` is a script of the table.
            unsafe {
                crate::upcalls_features::reovim_upcall_feat_prof_init(ptr::from_mut(item).cast());
            }
            item.force = force;
        }
        if item.profiling {
            item.count += 1;
            item.start = crate::upcalls_features::reovim_upcall_feat_prof_start();
            item.children = 0;
        }
    });
}
fn finish_profile(sid: i32, wait: u64) {
    use crate::upcalls_features as feat;
    scripts::with_script(sid, |item| {
        if item.profiling {
            item.start = feat::reovim_upcall_feat_prof_sub_wait(
                wait,
                feat::reovim_upcall_feat_prof_end(item.start),
            );
            item.total = feat::reovim_upcall_feat_prof_add(item.total, item.start);
            item.own = feat::reovim_upcall_feat_prof_self(item.own, item.start, item.children);
        }
    });
}

fn has_lua_extension_bytes(path: &[u8], ignore_case: bool) -> bool {
    let Some(dot) = path.iter().rposition(|&c| c == b'.') else {
        return false;
    };
    let ext = &path[dot + 1..];
    if ignore_case {
        ext.eq_ignore_ascii_case(b"lua")
    } else {
        ext == b"lua"
    }
}

fn buffer_is_lua() -> bool {
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    let ic = reovim_base::option_values::FILEIGNORECASE.get();
    curbuf.read_cstr(reovim_base::typed_refs::buf::FILETYPE) == Some(c"lua")
        || curbuf
            .read_cstr(reovim_base::typed_refs::buf::FNAME)
            .is_some_and(|name| has_lua_extension_bytes(name.to_bytes(), ic))
}

/// Runs the script, and returns its first line: that one stays until the script has ended.
fn source_vim(cookie: &mut Cookie) -> Option<SourceLine> {
    let source = ScriptSource::new(cookie);
    let mut line = source.next_line(0, 0, true);
    let without_mark = line
        .as_deref()
        .and_then(|line| line.to_bytes().strip_prefix(&[0xef, 0xbb, 0xbf]))
        .map(SourceLine::copy_of);
    if let Some(mut text) = without_mark {
        // SAFETY: The conversion lives as long as `source`, and no line is being read.
        line = unsafe {
            let conversion = &raw mut (*source.cookie().as_ptr().cast::<Cookie>()).conversion;
            convert_setup(
                conversion,
                c"utf-8".as_ptr().cast_mut().cast(),
                reovim_base::option_values::ENCODING
                    .read()
                    .as_ptr()
                    .cast_mut()
                    .cast(),
            );
            SourceLine::from_raw(string_convert(
                conversion.cast_const(),
                text.as_mut_ptr(),
                ptr::null_mut(),
            ))
        }
        .or(Some(text));
    }
    run_lines(line.as_deref(), Some(&source), 0x01 | 0x02 | 0x04);
    line
}

fn alternate_rc_tail(tail: &mut [u8]) -> bool {
    let Some((&first, rest)) = tail.split_first() else {
        return false;
    };
    if matches!(first, b'.' | b'_')
        && (rest.eq_ignore_ascii_case(b"nvimrc") || rest.eq_ignore_ascii_case(b"exrc"))
    {
        tail[0] = if first == b'.' { b'_' } else { b'.' };
        return true;
    }
    false
}

fn name_cstr(name: &[u8]) -> &CStr {
    CStr::from_bytes_until_nul(name).unwrap_or(c"")
}

fn alternate_rc(name: &mut [u8]) -> bool {
    let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    let tail = reovim_base::paths::tail_start_offset(
        &name[..len],
        reovim_base::paths::HOST_PATH_FLAGS,
        |b| b.is_ascii_alphabetic(),
    );
    alternate_rc_tail(&mut name[tail..len])
}

pub(crate) fn reovim_do_source_ext(
    fname: Option<&CStr>,
    check_other: bool,
    is_vimrc: i32,
    ret_sid: Option<&mut i32>,
    eap: Option<&Exarg>,
    ex_lua: bool,
    text: Option<&CStr>,
) -> i32 {
    // SAFETY: All sourcing globals and `Cookie` pointers run on the main thread.
    unsafe {
        let mut cookie = Cookie::new(core::mem::zeroed());
        let saved_break_level = reovim_base::editor_globals::debug_break_level();
        let Some(mut name) = (if let Some(fname) = fname {
            if let Some(text) = text {
                super::lines::reovim_do_source_str_init(&mut cookie, text);
                Some(fname.to_bytes_with_nul().to_vec())
            } else {
                let mut expanded = expand_env_owned(fname);
                expanded.push(0);
                let raw = crate::paths::native::fix_name(expanded.as_ptr());
                if raw.is_null() {
                    return 0;
                }
                let resolved = CStr::from_ptr(raw.cast()).to_bytes_with_nul().to_vec();
                xfree(raw.cast());
                if os_isdir(name_cstr(&resolved)) {
                    retired::source_message(0, Some(fname));
                    return 0;
                }
                Some(resolved)
            }
        } else {
            debug_assert!(text.is_none());
            super::commands::reovim_do_source_buffer_init(&mut cookie, eap, ex_lua)
        }) else {
            return 0;
        };
        let mut sid = if text.is_none() {
            scripts::reovim_find_script_by_name(name.as_mut_ptr())
        } else {
            -10
        };
        if sid > 0
            && let Some(out) = ret_sid
        {
            *out = sid;
            return 1;
        }
        if text.is_none() {
            if crate::autocmd::retired::has_autocmd(
                retired::EVENT_SOURCECMD,
                name.as_mut_ptr(),
                ptr::null_mut(),
            ) && autocmd(retired::EVENT_SOURCECMD, name_cstr(&name))
            {
                let ok = !crate::upcalls_features::reovim_upcall_feat_ex_aborting();
                if ok {
                    autocmd(retired::EVENT_SOURCEPOST, name_cstr(&name));
                }
                return i32::from(ok);
            }
            autocmd(retired::EVENT_SOURCEPRE, name_cstr(&name));
        }
        if !cookie.from_memory {
            cookie.file = super::commands::reovim_open_script(name_cstr(&name));
        }
        if cookie.file.is_none() && check_other && alternate_rc(&mut name) {
            cookie.file = super::commands::reovim_open_script(name_cstr(&name));
        }
        if cookie.file.is_none() && !cookie.from_memory {
            verbose(1, fname);
            return 0;
        }
        verbose(2, fname);
        if is_vimrc == 1 {
            vimrc_found(name.as_mut_ptr(), c"MYVIMRC".as_ptr().cast_mut().cast());
        }
        #[cfg(windows)]
        {
            cookie.fileformat = if retired::ffs_is_empty() { 1 } else { -1 };
        }
        // A range of a buffer starts at the line before its first one.
        let line = cookie.state.line.take();
        cookie.state = BodyState::start(
            reovim_expr::value::expression::evaluator::debugger::retired::dbg_find_breakpoint(
                true,
                name_cstr(&name),
                0,
            ),
        );
        cookie.state.line.set(line);
        cookie.filename = name.as_mut_ptr();

        let timed = retired::time_fd_active();
        let (mut relative, mut start, mut wait) = (0, 0, 0);
        if timed {
            crate::upcalls_features::reovim_upcall_feat_prof_time_push(&mut relative, &mut start);
        }
        let profiling = reovim_base::editor_globals::do_profiling() == 1;
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_enter(&mut wait);
        }
        let mut call = SavedCall {
            top: ptr::null_mut(),
            next: ptr::null_mut(),
        };
        reovim_expr::value::expression::evaluator::userfunc::reovim_user_save_funccal(
            ptr::addr_of_mut!(call).cast(),
        );
        let saved_context = reovim_base::editor_globals::CURRENT_SCRIPT.get();
        let mut next_context = saved_context;
        next_context.sequence = retired::next_current_sid_seq();
        reovim_base::editor_globals::CURRENT_SCRIPT.set(next_context);
        if sid <= 0 && text.is_none() {
            let item = scripts::reovim_new_script_item(xstrdup(name.as_ptr()), &mut sid);
            (*item).lua =
                crate::paths::native::path_with_extension((*item).name, c"lua".as_ptr().cast());
            if let Some(out) = ret_sid {
                *out = sid;
            }
        }
        if text.is_none() || !scripts::reovim_script_is_lua(next_context.id) {
            next_context.id = sid;
            next_context.line = 0;
            reovim_base::editor_globals::CURRENT_SCRIPT.set(next_context);
        }
        let script_name = if sid > 0 {
            scripts::name_text(sid)
        } else {
            Some(name_cstr(&name).to_owned())
        };
        execution_stack::push(
            Kind::Script,
            script_name.map(|name| Name::Shared(name.into())),
            0,
        );
        struct SourceCleanup {
            timed: bool,
            relative: u64,
            profiling: bool,
            wait: *mut u64,
            saved_context: ScriptContext,
            armed: bool,
        }
        impl Drop for SourceCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                execution_stack::pop();
                if self.timed {
                    crate::upcalls_features::reovim_upcall_feat_prof_time_pop(self.relative);
                }
                reovim_base::editor_globals::CURRENT_SCRIPT.set(self.saved_context);
                reovim_expr::value::expression::evaluator::userfunc::reovim_user_restore_funccal();
                if self.profiling {
                    // SAFETY: `wait` is a local of the caller's frame, alive until this drop ends.
                    unsafe {
                        crate::upcalls_features::reovim_upcall_feat_prof_child_exit(self.wait);
                    }
                }
            }
        }
        let mut source_cleanup = SourceCleanup {
            timed,
            relative,
            profiling,
            wait: &mut wait,
            saved_context,
            armed: true,
        };
        if profiling && sid > 0 {
            start_profile(sid);
        }
        let injected = fname.is_none()
            && !ex_lua
            && !buffer_is_lua()
            && eap.is_some_and(retired::source_range_is_lua);
        let mut firstline = None;
        if fname.is_none() && (ex_lua || injected || buffer_is_lua()) {
            let code =
                crate::garray::reovim_ga_concat_strings(&cookie.lines, c"\n".as_ptr().cast());
            reovim_lua_exec_lines(
                CStr::from_ptr(code.cast()).to_bytes(),
                CStr::from_ptr(name.as_ptr().cast()),
            );
            reovim_base::allocation::ops::free(code.cast());
        } else if scripts::with_script(sid, |script| script.lua) == Some(true) {
            reovim_lua_exec_file(CStr::from_ptr(name.as_ptr().cast()));
        } else {
            firstline = source_vim(&mut cookie);
        }
        source_cleanup.armed = false;

        if profiling && sid > 0 {
            // A recursive source may grow the script table.
            finish_profile(reovim_base::editor_globals::CURRENT_SCRIPT.id(), wait);
        }
        if reovim_base::editor_globals::got_int() {
            retired::source_message(4, None);
        }
        execution_stack::pop();
        verbose(3, fname);
        if timed {
            retired::source_time_message(fname, &mut start);
            crate::upcalls_features::reovim_upcall_feat_prof_time_pop(relative);
        }
        let post = !reovim_base::editor_globals::got_int();
        if saved_break_level > reovim_base::editor_globals::ex_nesting_level()
            && reovim_base::editor_globals::debug_break_level()
                == reovim_base::editor_globals::ex_nesting_level()
        {
            reovim_base::editor_globals::set_debug_break_level(
                reovim_base::editor_globals::debug_break_level() + 1,
            );
        }
        reovim_base::editor_globals::CURRENT_SCRIPT.set(saved_context);
        reovim_expr::value::expression::evaluator::userfunc::reovim_user_restore_funccal();
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_exit(&mut wait);
        }
        cookie.cleanup();
        drop(firstline);
        if text.is_none() && post {
            autocmd(retired::EVENT_SOURCEPOST, name_cstr(&name));
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::{alternate_rc, alternate_rc_tail, has_lua_extension_bytes};

    #[test]
    fn has_lua_extension_bytes_matches_exact_and_case_folded() {
        assert!(has_lua_extension_bytes(b"init.lua", false));
        assert!(has_lua_extension_bytes(b"/a/b/foo.bar.lua", false));
        assert!(!has_lua_extension_bytes(b"init.LUA", false));
        assert!(has_lua_extension_bytes(b"init.LUA", true));
        assert!(has_lua_extension_bytes(b"init.LuA", true));
        assert!(!has_lua_extension_bytes(b"lua", true));
        assert!(!has_lua_extension_bytes(b"init.lua.bak", true));
        assert!(!has_lua_extension_bytes(b"", true));
    }

    #[test]
    fn alternate_rc_tail_toggles_dot_and_underscore_case_insensitively() {
        let mut nvimrc = *b".nvimrc";
        assert!(alternate_rc_tail(&mut nvimrc));
        assert_eq!(&nvimrc, b"_nvimrc");
        assert!(alternate_rc_tail(&mut nvimrc));
        assert_eq!(&nvimrc, b".nvimrc");

        let mut exrc = *b"_ExRc";
        assert!(alternate_rc_tail(&mut exrc));
        assert_eq!(&exrc, b".ExRc");

        let mut other = *b".vimrc";
        assert!(!alternate_rc_tail(&mut other));
        assert_eq!(&other, b".vimrc");

        let mut empty = [];
        assert!(!alternate_rc_tail(&mut empty));
    }

    #[test]
    fn alternate_rc_flips_leading_dot_and_underscore_in_place() {
        let mut buf = b"/home/user/.nvimrc\0".to_vec();
        assert!(alternate_rc(&mut buf));
        assert_eq!(buf, b"/home/user/_nvimrc\0");
        assert!(alternate_rc(&mut buf));
        assert_eq!(buf, b"/home/user/.nvimrc\0");

        let mut other = b"/home/user/init.vim\0".to_vec();
        assert!(!alternate_rc(&mut other));
        assert_eq!(other, b"/home/user/init.vim\0");
    }
}
