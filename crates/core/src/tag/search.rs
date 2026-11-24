//! Top-level tag search owns rounds and restoration; file scanning stays in Rust.
use super::{files::NameState, stream::State};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
const BUFFER_TAG_CASE: usize = 10872;
const BUFFER_TAGFUNC: usize = 10328;
const MANY: i32 = 300;
unsafe fn apply(s: *mut State, pat: *mut u8, filename: *mut u8) -> i32 {
    unsafe {
        if (*s).flags & 256 != 0
            || super::retired::tfu_in_use
            || **(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_TAGFUNC)
                .cast::<*mut u8>()
                == 0
        {
            return 2;
        }
        super::retired::tfu_in_use = true;
        let result = super::function::reovim_tag_function(
            pat,
            ptr::addr_of_mut!((*s).arrays).cast(),
            ptr::addr_of_mut!((*s).count),
            (*s).flags,
            filename,
        );
        super::retired::tfu_in_use = false;
        result
    }
}
/// # Safety
/// Pattern/result pointers and Native expansion frame retain caller ownership.
#[allow(clippy::too_many_arguments)] // Mirrors the Native entry and caller-owned expansion frame.
pub(crate) unsafe fn reovim_tag_find(
    pat: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    flags: i32,
    minimum: i32,
    filename: *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let saved_ic = *super::retired::p_ic_ptr();
        let local_case = *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(BUFFER_TAG_CASE)
            .cast::<u32>();
        let case = if local_case != 0 {
            local_case
        } else {
            *super::retired::tc_flags_ptr()
        };
        if case == 1 {
        } else if case == 2 {
            *super::retired::p_ic_ptr() = 1;
        } else if case == 4 {
            *super::retired::p_ic_ptr() = 0;
        } else if case == 8 {
            let search = &super::retired::reovim_search_host;
            *super::retired::p_ic_ptr() = crate::search::patterns::reovim_ignorecase_opt(
                pat,
                *search.ignorecase(),
                *search.smartcase(),
                &raw const super::retired::reovim_search_host,
            );
        } else if case == 16 {
            *super::retired::p_ic_ptr() = crate::search::patterns::reovim_ignorecase_opt(
                pat,
                1,
                1,
                &raw const super::retired::reovim_search_host,
            );
        } else {
            std::process::abort();
        }
        let saved_help = *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>();
        let mut state = MaybeUninit::<State>::uninit();
        let s = state.as_mut_ptr();
        super::stream::reovim_tag_state_init(s, pat, flags, minimum);
        if (*s).help_only {
            *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(super::files::BUFFER_HELP)
                .cast::<bool>() = true;
        }
        let mut saved_pat = ptr::null_mut();
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
            && (*(*s).pattern).len > 3
        {
            let len = (*(*s).pattern).len as usize;
            if *pat.add(len - 3) == b'@'
                && (*pat.add(len - 2)).is_ascii_alphabetic()
                && (*pat.add(len - 1)).is_ascii_alphabetic()
            {
                let size = len - 3;
                saved_pat = r.alloc(size + 1).cast::<u8>();
                ptr::copy_nonoverlapping(pat, saved_pat, size);
                *saved_pat.add(size) = 0;
                (*s).language_find = pat.add(len - 2);
                (*(*s).pattern).pattern = saved_pat;
                (*(*s).pattern).len -= 3;
            }
        }
        if *super::retired::p_tl_ptr() != 0
            && i64::from((*(*s).pattern).len) > *super::retired::p_tl_ptr()
        {
            (*(*s).pattern).len = *super::retired::p_tl_ptr() as i32;
        }
        let saved_errors = *super::retired::emsg_off_ptr();
        *super::retired::emsg_off_ptr() = 1;
        super::prepare((*s).pattern, flags & 4 != 0);
        *super::retired::emsg_off_ptr() = saved_errors;
        let result = (|| {
            if flags & 4 != 0 && (*(*s).pattern).matched.prog.is_null() {
                return 0;
            }
            let callback = apply(s, pat, filename);
            if callback != 2 {
                return callback;
            }
            if flags & 128 != 0 && (*s).language_find.is_null() {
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
                        (*s).text = true;
                    }
                }
            }
            let all = minimum == i32::MAX || minimum == MANY;
            let noic = flags & 8 != 0;
            (*(*s).pattern).matched.ic = (*super::retired::p_ic_ptr() != 0 || !noic)
                && (all || (*(*s).pattern).head_len == 0 || *super::retired::p_tbs_ptr() == 0);
            let mut result = 0;
            for round in 1..=2 {
                (*s).linear = (*(*s).pattern).head_len == 0
                    || *super::retired::p_tbs_ptr() == 0
                    || round == 2;
                let mut name = MaybeUninit::<NameState>::uninit();
                let n = name.as_mut_ptr();
                let mut first = 1;
                while super::enumerate::reovim_tag_next_filename(n, first, (*s).filename) == 1 {
                    super::collect::reovim_tag_in_file(s, flags, filename, frame);
                    if (*s).stop {
                        result = 1;
                        break;
                    }
                    first = 0;
                }
                super::files::reovim_tag_free_name(n);
                if (*s).stop
                    || (*s).linear
                    || (*super::retired::p_ic_ptr() == 0 && noic)
                    || (*(*s).pattern).matched.ic
                {
                    break;
                }
                (*(*s).pattern).matched.ic = true;
            }
            if !(*s).stop {
                if !(*s).opened && flags & 32 != 0 {
                    let m = &raw const super::retired::reovim_message_core_host;
                    crate::message::reovim_emsg(
                        (crate::input::prompt::prompt_hf::translate)(
                            c"E433: No tags file".as_ptr().cast(),
                        ),
                        m,
                    );
                }
                result = 1;
            }
            result
        })();
        super::stream::reovim_tag_state_free(s);
        if result == 0 {
            (*s).count = 0;
        }
        *count = super::matching::reovim_tag_copy_matches(s, output);
        *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>() = saved_help;
        r.free(saved_pat.cast());
        *super::retired::p_ic_ptr() = saved_ic;
        result
    }
}
