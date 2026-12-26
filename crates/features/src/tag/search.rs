//! Top-level tag search owns rounds and restoration; file scanning stays in Rust.
use super::{files::NameState, matches::TagMatches, stream::State};
use core::ffi::CStr;
use reovim_base::{option_values, typed_refs::buf};
pub(super) const MANY: i32 = 300;

/// What to search for, and how.
pub(super) struct Search<'a> {
    pub pattern: &'a CStr,
    /// The `TAG_` flags.
    pub flags: i32,
    /// The search ends with the file in which this many matches are reached.
    pub minimum: i32,
    /// The file whose tags go first.
    pub filename: Option<&'a CStr>,
}

fn apply(s: &mut State, search: &Search<'_>) -> i32 {
    let has_function = crate::value::window::host::curbuf_live()
        .is_some_and(|buffer| !buffer.read_cstr_bytes(buf::TAGFUNC).is_empty());
    if s.flags & 256 != 0 || super::retired::tfu_in_use() || !has_function {
        return 2;
    }
    let _guard = super::retired::TagFuncInUseGuard::enter();
    super::function::reovim_tag_function(&mut s.found, search)
}

/// Whether 'ignorecase' holds for this search, by 'tagcase'.
fn ignores_case(pattern: &CStr) -> bool {
    let ignorecase = option_values::IGNORECASE.get();
    let local = crate::value::window::host::curbuf_live().map_or(0, |b| b.read(buf::TAG_FLAGS));
    let by_pattern = |ignorecase: bool, smartcase: bool| {
        // SAFETY: the pattern ends with a NUL and is only read.
        unsafe {
            crate::search::patterns::reovim_ignorecase_opt(
                pattern.as_ptr().cast_mut().cast(),
                i32::from(ignorecase),
                i32::from(smartcase),
            ) != 0
        }
    };
    match if local != 0 {
        local
    } else {
        reovim_base::editor_globals::TC_FLAGS.get()
    } {
        1 => ignorecase,
        2 => true,
        4 => false,
        8 => by_pattern(ignorecase, option_values::SMARTCASE.get()),
        16 => by_pattern(true, true),
        _ => std::process::abort(),
    }
}

fn in_help_buffer() -> bool {
    crate::value::window::host::curbuf_live().is_some_and(|buffer| buffer.read(buf::HELP))
}

fn set_help_buffer(help: bool) {
    if let Some(mut buffer) = crate::value::window::host::curbuf_live_mut() {
        buffer.write(buf::HELP, help);
    }
}

/// The matches of `search`; `None` when it failed.
pub(super) fn find(search: &Search<'_>) -> Option<TagMatches> {
    let &Search {
        pattern,
        flags,
        minimum,
        filename,
    } = search;
    let saved_ic = option_values::IGNORECASE.get();
    option_values::IGNORECASE.set(ignores_case(pattern));
    let saved_help = in_help_buffer();
    let mut s = State::new(pattern, flags, minimum);
    if s.help_only {
        set_help_buffer(true);
    }
    if in_help_buffer()
        && let [subject @ .., b'@', first, second] = pattern.to_bytes()
        && !subject.is_empty()
        && first.is_ascii_alphabetic()
        && second.is_ascii_alphabetic()
    {
        s.language_find = Some([*first, *second]);
        s.pattern.truncate(subject.len());
    }
    s.pattern.len = super::shorten_to_taglength(s.pattern.len);
    let saved_errors = reovim_base::editor_globals::emsg_off();
    reovim_base::editor_globals::set_emsg_off(1);
    s.pattern.prepare(flags & 4 != 0);
    reovim_base::editor_globals::set_emsg_off(saved_errors);
    let found = 'search: {
        if flags & 4 != 0 && s.pattern.matched.prog.is_null() {
            break 'search false;
        }
        match apply(&mut s, search) {
            2 => {}
            result => break 'search result != 0,
        }
        if flags & 128 != 0 && s.language_find.is_none() {
            s.text = crate::value::window::host::curbuf_live().is_some_and(|buffer| {
                let name = buffer.read_cstr_bytes(buf::FNAME);
                name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".txt")
            });
        }
        let all = minimum == i32::MAX || minimum == MANY;
        let noic = flags & 8 != 0;
        s.pattern.matched.ic = (option_values::IGNORECASE.get() || !noic)
            && (all || s.pattern.head_len == 0 || !option_values::TAGBSEARCH.get());
        for round in 1..=2 {
            s.linear = s.pattern.head_len == 0 || !option_values::TAGBSEARCH.get() || round == 2;
            let mut name = NameState::default();
            let mut first = 1;
            while super::enumerate::reovim_tag_next_filename(
                &raw mut name,
                first,
                s.filename.as_mut_ptr(),
            ) == 1
            {
                super::collect::reovim_tag_in_file(&mut s, filename);
                if s.stop {
                    break;
                }
                first = 0;
            }
            super::files::reovim_tag_free_name(&raw mut name);
            if s.stop
                || s.linear
                || (!option_values::IGNORECASE.get() && noic)
                || s.pattern.matched.ic
            {
                break;
            }
            s.pattern.matched.ic = true;
        }
        if !s.stop && !s.opened && flags & 32 != 0 {
            crate::message::emsg_cstr(c"E433: No tags file");
        }
        true
    };
    set_help_buffer(saved_help);
    option_values::IGNORECASE.set(saved_ic);
    found.then(|| s.found.finish(flags & 2 == 0))
}
