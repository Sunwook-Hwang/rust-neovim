//! Top-level tag search owns rounds and restoration; file scanning stays in Rust.
use super::{files::NameState, stream::State};
use core::{ffi::c_void, ptr};
const BUFFER_TAG_CASE: usize = 10872;
const BUFFER_TAGFUNC: usize = 10328;
const MANY: i32 = 300;
fn apply(s: &mut State, pat: *mut u8, filename: *mut u8) -> i32 {
    // SAFETY: Caller passes valid `pat`/`filename` pointers on the editor main thread.
    unsafe {
        if s.flags & 256 != 0
            || super::retired::tfu_in_use()
            || **(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_TAGFUNC)
                .cast::<*mut u8>()
                == 0
        {
            return 2;
        }
        let _guard = super::retired::TagFuncInUseGuard::enter();
        super::function::reovim_tag_function(
            pat,
            s.arrays.as_mut_ptr(),
            &raw mut s.count,
            s.flags,
            filename,
        )
    }
}
/// # Safety
/// Pattern/result pointers and Native expansion frame retain caller ownership.
#[allow(clippy::too_many_arguments)] // Mirrors the Native entry and caller-owned expansion frame.
pub(crate) fn reovim_tag_find(
    pat: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    flags: i32,
    minimum: i32,
    filename: *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let saved_ic = reovim_base::option_values::IGNORECASE.get();
        let local_case = *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(BUFFER_TAG_CASE)
            .cast::<u32>();
        let case = if local_case != 0 {
            local_case
        } else {
            reovim_base::editor_globals::TC_FLAGS.get()
        };
        if case == 1 {
        } else if case == 2 {
            reovim_base::option_values::IGNORECASE.set(true);
        } else if case == 4 {
            reovim_base::option_values::IGNORECASE.set(false);
        } else if case == 8 {
            reovim_base::option_values::IGNORECASE.set(
                crate::search::patterns::reovim_ignorecase_opt(
                    pat,
                    i32::from(reovim_base::option_values::IGNORECASE.get()),
                    i32::from(reovim_base::option_values::SMARTCASE.get()),
                ) != 0,
            );
        } else if case == 16 {
            reovim_base::option_values::IGNORECASE
                .set(crate::search::patterns::reovim_ignorecase_opt(pat, 1, 1) != 0);
        } else {
            std::process::abort();
        }
        let saved_help = *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>();
        let pat_len = crate::text::length(pat) as i32;
        let mut s = State::new(pat, pat_len, flags, minimum);
        s.init_tables();
        if s.help_only {
            *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(super::files::BUFFER_HELP)
                .cast::<bool>() = true;
        }
        let mut saved_pat: Option<Vec<u8>> = None;
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
            && s.pattern.len > 3
        {
            let len = s.pattern.len as usize;
            if *pat.add(len - 3) == b'@'
                && (*pat.add(len - 2)).is_ascii_alphabetic()
                && (*pat.add(len - 1)).is_ascii_alphabetic()
            {
                let size = len - 3;
                let mut buf = Vec::with_capacity(size + 1);
                buf.extend_from_slice(core::slice::from_raw_parts(pat, size));
                buf.push(0);
                let ptr = buf.as_mut_ptr();
                saved_pat = Some(buf);
                s.language_find = pat.add(len - 2);
                s.pattern.pattern = ptr;
                s.pattern.len -= 3;
            }
        }
        if reovim_base::option_values::TAGLENGTH.get() != 0
            && i64::from(s.pattern.len) > reovim_base::option_values::TAGLENGTH.get()
        {
            s.pattern.len = reovim_base::option_values::TAGLENGTH.get() as i32;
        }
        let saved_errors = reovim_base::editor_globals::emsg_off();
        reovim_base::editor_globals::set_emsg_off(1);
        super::prepare(&raw mut s.pattern, flags & 4 != 0);
        reovim_base::editor_globals::set_emsg_off(saved_errors);
        let result = (|| {
            if flags & 4 != 0 && s.pattern.matched.prog.is_null() {
                return 0;
            }
            let callback = apply(&mut s, pat, filename);
            if callback != 2 {
                return callback;
            }
            if flags & 128 != 0 && s.language_find.is_null() {
                let name = *(*super::retired::curbuf_ptr())
                    .cast::<u8>()
                    .add(super::stream::BUFFER_NAME)
                    .cast::<*mut u8>();
                if !name.is_null() {
                    let len = crate::text::length(name);
                    if len > 4
                        && crate::text::reovim_vim_strnicmp(
                            name.add(len - 4),
                            c".txt".as_ptr().cast_mut().cast(),
                            usize::MAX,
                        ) == 0
                    {
                        s.text = true;
                    }
                }
            }
            let all = minimum == i32::MAX || minimum == MANY;
            let noic = flags & 8 != 0;
            s.pattern.matched.ic = (reovim_base::option_values::IGNORECASE.get() || !noic)
                && (all
                    || s.pattern.head_len == 0
                    || !reovim_base::option_values::TAGBSEARCH.get());
            let mut result = 0;
            for round in 1..=2 {
                s.linear = s.pattern.head_len == 0
                    || !reovim_base::option_values::TAGBSEARCH.get()
                    || round == 2;
                let mut name = NameState::default();
                let mut first = 1;
                while super::enumerate::reovim_tag_next_filename(
                    &raw mut name,
                    first,
                    s.filename.as_mut_ptr(),
                ) == 1
                {
                    super::collect::reovim_tag_in_file(&mut s, flags, filename, frame);
                    if s.stop {
                        result = 1;
                        break;
                    }
                    first = 0;
                }
                super::files::reovim_tag_free_name(&raw mut name);
                if s.stop
                    || s.linear
                    || (!reovim_base::option_values::IGNORECASE.get() && noic)
                    || s.pattern.matched.ic
                {
                    break;
                }
                s.pattern.matched.ic = true;
            }
            if !s.stop {
                if !s.opened && flags & 32 != 0 {
                    crate::message::reovim_emsg(c"E433: No tags file".as_ptr().cast());
                }
                result = 1;
            }
            result
        })();
        if result == 0 {
            s.count = 0;
        }
        *count = super::matching::reovim_tag_copy_matches(&mut s, output);
        *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>() = saved_help;
        drop(saved_pat);
        reovim_base::option_values::IGNORECASE.set(saved_ic);
        result
    }
}
