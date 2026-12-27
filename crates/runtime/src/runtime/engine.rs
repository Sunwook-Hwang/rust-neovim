//! Source files, buffer ranges and strings under a nestable script context.
use super::{
    ScriptContext,
    reader::{Input, RunningScript},
    retired,
};
use crate::value::{
    abi_types::Exarg,
    execution_stack::{self, Kind, Name},
    expr_types::SavedCall,
    script_table,
};
use crate::{
    environment::expand::expand_env_owned,
    filesystem::os_isdir,
    options::vimrc_found,
    upcalls::{reovim_lua_exec_file, reovim_lua_exec_lines},
};
use core::{ffi::CStr, ptr};
use reovim_base::line_source::{LineSource, SourceLine};
use reovim_command::command::commandline::run_lines;
use std::rc::Rc;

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
    let Some(script) = script_table::find(sid) else {
        return;
    };
    let mut force = false;
    let starts = !script.profile.borrow().profiling
        && reovim_expr::value::expression::evaluator::debugger::reovim_debug_has_profiling(
            true,
            script.name.as_deref().unwrap_or_default(),
            Some(&mut force),
        );
    let mut profile = script.profile.borrow_mut();
    if starts {
        profile.begin();
        profile.force = force;
    }
    if profile.profiling {
        profile.count += 1;
        profile.start = crate::upcalls_features::reovim_upcall_feat_prof_start();
        profile.children = 0;
    }
}
fn finish_profile(sid: i32, wait: u64) {
    use crate::upcalls_features as feat;
    let Some(script) = script_table::find(sid) else {
        return;
    };
    let mut item = script.profile.borrow_mut();
    if item.profiling {
        item.start = feat::reovim_upcall_feat_prof_sub_wait(
            wait,
            feat::reovim_upcall_feat_prof_end(item.start),
        );
        item.total = feat::reovim_upcall_feat_prof_add(item.total, item.start);
        item.own = feat::reovim_upcall_feat_prof_self(item.own, item.start, item.children);
    }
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
    curbuf.read_cstr_bytes(reovim_base::typed_refs::buf::FILETYPE) == b"lua"
        || curbuf
            .read_cstr(reovim_base::typed_refs::buf::FNAME)
            .is_some_and(|name| has_lua_extension_bytes(name.to_bytes(), ic))
}

/// Runs the script, and returns its first line: that one stays until the script has ended.
fn source_vim(source: &RunningScript) -> Option<SourceLine> {
    let mut line = source.next_line(0, 0, true);
    let without_mark = line
        .as_deref()
        .and_then(|line| line.to_bytes().strip_prefix(&[0xef, 0xbb, 0xbf]))
        .map(SourceLine::copy_of);
    if let Some(text) = without_mark {
        source.set_script_encoding(c"utf-8");
        line = Some(source.converted(text));
    }
    run_lines(line.as_deref(), Some(source), 0x01 | 0x02 | 0x04);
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
    let saved_break_level = reovim_base::editor_globals::debug_break_level();
    let mut input = None;
    let mut name = if let Some(fname) = fname {
        if let Some(text) = text {
            input = Some(Input::Lines(super::lines::text_lines(text).into_iter()));
            fname.to_bytes_with_nul().to_vec()
        } else {
            let expanded = std::ffi::CString::new(expand_env_owned(fname)).unwrap_or_default();
            let resolved = crate::paths::native::fix_name_text(&expanded);
            if os_isdir(&resolved) {
                retired::source_message(0, Some(fname));
                return 0;
            }
            resolved.into_bytes_with_nul()
        }
    } else {
        debug_assert!(text.is_none());
        let Some((name, lines)) = super::commands::reovim_do_source_buffer_init(eap, ex_lua) else {
            return 0;
        };
        input = Some(Input::Lines(lines.into_iter()));
        name
    };
    let mut sid = if text.is_none() {
        script_table::find_by_name(name_cstr(&name))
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
        // SAFETY: the name ends in a NUL, and no buffer is given.
        let replaced = unsafe {
            crate::autocmd::retired::has_autocmd(
                retired::EVENT_SOURCECMD,
                name.as_mut_ptr(),
                ptr::null_mut(),
            )
        };
        if replaced && autocmd(retired::EVENT_SOURCECMD, name_cstr(&name)) {
            let ok = !crate::upcalls_features::reovim_upcall_feat_ex_aborting();
            if ok {
                autocmd(retired::EVENT_SOURCEPOST, name_cstr(&name));
            }
            return i32::from(ok);
        }
        autocmd(retired::EVENT_SOURCEPRE, name_cstr(&name));
    }
    if input.is_none() {
        input = super::commands::reovim_open_script(name_cstr(&name)).map(Input::File);
    }
    if input.is_none() && check_other && alternate_rc(&mut name) {
        input = super::commands::reovim_open_script(name_cstr(&name)).map(Input::File);
    }
    let Some(input) = input else {
        verbose(1, fname);
        return 0;
    };
    verbose(2, fname);
    if is_vimrc == 1 {
        // SAFETY: both names end in a NUL.
        unsafe { vimrc_found(name.as_mut_ptr(), c"MYVIMRC".as_ptr().cast_mut().cast()) };
    }
    let timed = retired::time_fd_active();
    let (mut relative, mut start, mut wait) = (0, 0, 0);
    if timed {
        crate::upcalls_features::reovim_upcall_feat_prof_time_push(&mut relative, &mut start);
    }
    let profiling = reovim_base::editor_globals::do_profiling() == 1;
    if profiling {
        wait = crate::upcalls_features::reovim_upcall_feat_prof_child_enter();
    }
    let mut call = SavedCall {
        top: ptr::null_mut(),
        next: ptr::null_mut(),
    };
    // SAFETY: `call` stays in this frame until the matching restore, also when that one unwinds.
    unsafe {
        reovim_expr::value::expression::evaluator::userfunc::reovim_user_save_funccal(&mut call);
    }
    let saved_context = reovim_base::editor_globals::CURRENT_SCRIPT.get();
    let mut next_context = saved_context;
    next_context.sequence = retired::next_current_sid_seq();
    reovim_base::editor_globals::CURRENT_SCRIPT.set(next_context);
    if sid <= 0 && text.is_none() {
        let full = name_cstr(&name);
        let ignore_case = reovim_base::option_values::FILEIGNORECASE.get();
        let lua = has_lua_extension_bytes(full.to_bytes(), ignore_case);
        sid = script_table::add(Some(full), lua);
        if let Some(out) = ret_sid {
            *out = sid;
        }
    }
    if text.is_none() || !script_table::is_lua(next_context.id) {
        next_context.id = sid;
        next_context.line = 0;
        reovim_base::editor_globals::CURRENT_SCRIPT.set(next_context);
    }
    let script_name = if sid > 0 {
        script_table::name(sid)
    } else {
        Some(Rc::from(name_cstr(&name)))
    };
    execution_stack::push(Kind::Script, script_name.map(Name::Shared), 0);
    struct SourceCleanup {
        timed: bool,
        relative: u64,
        profiling: bool,
        wait: u64,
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
                crate::upcalls_features::reovim_upcall_feat_prof_child_exit(self.wait);
            }
        }
    }
    let mut source_cleanup = SourceCleanup {
        timed,
        relative,
        profiling,
        wait,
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
    // The first line outlives the commands, as the rest of the script does.
    let mut ran = None;
    match input {
        Input::Lines(lines) if fname.is_none() && (ex_lua || injected || buffer_is_lua()) => {
            let lines: Vec<_> = lines.collect();
            let lines: Vec<_> = lines.iter().map(|line| line.to_bytes()).collect();
            reovim_lua_exec_lines(&lines.join(&b'\n'), name_cstr(&name));
        }
        input if script_table::find(sid).is_some_and(|script| script.lua) => {
            reovim_lua_exec_file(name_cstr(&name));
            drop(input);
        }
        input => {
            // A range of a buffer starts at the line before its first one.
            let first = eap.filter(|_| fname.is_none()).map_or(1, |e| e.line1);
            let script = RunningScript::new(input, name_cstr(&name), first);
            let line = source_vim(&script);
            ran = Some((script, line));
        }
    }
    source_cleanup.armed = false;

    if profiling && sid > 0 {
        finish_profile(reovim_base::editor_globals::CURRENT_SCRIPT.id(), wait);
    }
    if reovim_base::editor_globals::got_int() {
        retired::source_message(4, None);
    }
    execution_stack::pop();
    verbose(3, fname);
    if timed {
        retired::source_time_message(fname, start);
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
        crate::upcalls_features::reovim_upcall_feat_prof_child_exit(wait);
    }
    // The file is closed before the autocommands run.
    drop(ran);
    if text.is_none() && post {
        autocmd(retired::EVENT_SOURCEPOST, name_cstr(&name));
    }
    1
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
