//! Top-level tag search owns rounds and restoration; file scanning stays in Rust.
use super::{collect::CollectHost, enumerate::EnumerateHost, files::NameState, stream::State};
use crate::{garray::GArray, search::patterns::SearchHost};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct SearchControllerHost {
    pub collect: *const CollectHost,
    pub enumerate: *const EnumerateHost,
    pub search: *const SearchHost,
    pub ignore_case: *mut i32,
    pub tag_case: *const u32,
    pub buffer_tag_case: usize,
    pub buffer_tagfunc: usize,
    pub tagfunc_active: *mut bool,
    pub errors_off: *mut i32,
    pub binary_search: *const i32,
    pub flags: [i32; 6],
    pub cases: [u32; 5],
    pub many: i32,
    pub tagfunc: unsafe extern "C" fn(
        *mut u8,
        *mut GArray,
        *mut i32,
        i32,
        *mut u8,
        *const super::function::FunctionHost,
    ) -> i32,
    pub missing_file: unsafe extern "C" fn(),
    pub function: *const super::function::FunctionHost,
}
unsafe extern "C" {
    fn abort() -> !;
}
unsafe fn apply(h: &SearchControllerHost, s: *mut State, pat: *mut u8, filename: *mut u8) -> i32 {
    unsafe {
        let f = &*(*h.enumerate).files;
        if (*s).flags & h.flags[5] != 0
            || *h.tagfunc_active
            || **(*f.buffer)
                .cast::<u8>()
                .add(h.buffer_tagfunc)
                .cast::<*mut u8>()
                == 0
        {
            return 2;
        }
        *h.tagfunc_active = true;
        let result = (h.tagfunc)(
            pat,
            ptr::addr_of_mut!((*s).arrays).cast(),
            ptr::addr_of_mut!((*s).count),
            (*s).flags,
            filename,
            h.function,
        );
        *h.tagfunc_active = false;
        result
    }
}
#[allow(clippy::too_many_arguments)] // Mirrors the Native entry and caller-owned expansion frame.
unsafe fn find(
    h: &SearchControllerHost,
    pat: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    flags: i32,
    minimum: i32,
    filename: *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let ch = &*h.collect;
        let mh = &*ch.matching;
        let stream = &*mh.stream;
        let f = &*ch.files;
        let tag = &*stream.tag;
        let r = &*tag.regex;
        let saved_ic = *h.ignore_case;
        let local_case = *(*f.buffer)
            .cast::<u8>()
            .add(h.buffer_tag_case)
            .cast::<u32>();
        let case = if local_case != 0 {
            local_case
        } else {
            *h.tag_case
        };
        if case == h.cases[0] {
        } else if case == h.cases[1] {
            *h.ignore_case = 1;
        } else if case == h.cases[2] {
            *h.ignore_case = 0;
        } else if case == h.cases[3] {
            let search = &*h.search;
            *h.ignore_case = crate::search::patterns::reovim_ignorecase_opt(
                pat,
                *search.ignorecase,
                *search.smartcase,
                h.search,
            );
        } else if case == h.cases[4] {
            *h.ignore_case = crate::search::patterns::reovim_ignorecase_opt(pat, 1, 1, h.search);
        } else {
            abort();
        }
        let saved_help = *(*f.buffer).cast::<u8>().add(f.buffer_help).cast::<bool>();
        let mut state = MaybeUninit::<State>::uninit();
        let s = state.as_mut_ptr();
        super::stream::reovim_tag_state_init(s, pat, flags, minimum, mh.stream);
        if (*s).help_only {
            *(*f.buffer).cast::<u8>().add(f.buffer_help).cast::<bool>() = true;
        }
        let mut saved_pat = ptr::null_mut();
        if *(*f.buffer).cast::<u8>().add(f.buffer_help).cast::<bool>() && (*(*s).pattern).len > 3 {
            let len = (*(*s).pattern).len as usize;
            if *pat.add(len - 3) == b'@'
                && (*pat.add(len - 2)).is_ascii_alphabetic()
                && (*pat.add(len - 1)).is_ascii_alphabetic()
            {
                let size = len - 3;
                saved_pat = (r.alloc)(size + 1).cast::<u8>();
                ptr::copy_nonoverlapping(pat, saved_pat, size);
                *saved_pat.add(size) = 0;
                (*s).language_find = pat.add(len - 2);
                (*(*s).pattern).pattern = saved_pat;
                (*(*s).pattern).len -= 3;
            }
        }
        if *tag.length != 0 && i64::from((*(*s).pattern).len) > *tag.length {
            (*(*s).pattern).len = *tag.length as i32;
        }
        let saved_errors = *h.errors_off;
        *h.errors_off = 1;
        super::prepare(tag, (*s).pattern, flags & h.flags[0] != 0);
        *h.errors_off = saved_errors;
        let result = (|| {
            if flags & h.flags[0] != 0 && (*(*s).pattern).matched.prog.is_null() {
                return 0;
            }
            let callback = apply(h, s, pat, filename);
            if callback != 2 {
                return callback;
            }
            if flags & h.flags[3] != 0 && (*s).language_find.is_null() {
                let name = *(*stream.buffer)
                    .cast::<u8>()
                    .add(stream.buffer_name)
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
            let all = minimum == i32::MAX || minimum == h.many;
            let noic = flags & h.flags[1] != 0;
            (*(*s).pattern).matched.ic = (*h.ignore_case != 0 || !noic)
                && (all || (*(*s).pattern).head_len == 0 || *h.binary_search == 0);
            let mut result = 0;
            for round in 1..=2 {
                (*s).linear = (*(*s).pattern).head_len == 0 || *h.binary_search == 0 || round == 2;
                let mut name = MaybeUninit::<NameState>::uninit();
                let n = name.as_mut_ptr();
                let mut first = 1;
                while super::enumerate::reovim_tag_next_filename(
                    n,
                    first,
                    (*s).filename,
                    h.enumerate,
                ) == 1
                {
                    super::collect::reovim_tag_in_file(s, flags, filename, frame, h.collect);
                    if (*s).stop {
                        result = 1;
                        break;
                    }
                    first = 0;
                }
                super::files::reovim_tag_free_name(n, ch.files);
                if (*s).stop
                    || (*s).linear
                    || (*h.ignore_case == 0 && noic)
                    || (*(*s).pattern).matched.ic
                {
                    break;
                }
                (*(*s).pattern).matched.ic = true;
            }
            if !(*s).stop {
                if !(*s).opened && flags & h.flags[2] != 0 {
                    (h.missing_file)();
                }
                result = 1;
            }
            result
        })();
        super::stream::reovim_tag_state_free(s, mh.stream);
        if result == 0 {
            (*s).count = 0;
        }
        *count = super::matching::reovim_tag_copy_matches(s, output, ch.matching);
        *(*f.buffer).cast::<u8>().add(f.buffer_help).cast::<bool>() = saved_help;
        (r.free)(saved_pat.cast());
        *h.ignore_case = saved_ic;
        result
    }
}
/// # Safety
/// State and live buffer/tagfunc slots obey Native callback and restoration contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tag_apply_function(
    state: *mut State,
    pattern: *mut u8,
    filename: *mut u8,
    host: *const SearchControllerHost,
) -> i32 {
    unsafe { apply(&*host, state, pattern, filename) }
}
/// # Safety
/// Pattern/result pointers and Native expansion frame retain caller ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tag_find(
    pattern: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    flags: i32,
    minimum: i32,
    filename: *mut u8,
    frame: *mut c_void,
    host: *const SearchControllerHost,
) -> i32 {
    unsafe {
        find(
            &*host, pattern, count, output, flags, minimum, filename, frame,
        )
    }
}
crate::foundations::layout!(
    reovim_tag_search_layout,
    SearchControllerHost {
        collect,
        enumerate,
        search,
        ignore_case,
        tag_case,
        buffer_tag_case,
        buffer_tagfunc,
        tagfunc_active,
        errors_off,
        binary_search,
        flags,
        cases,
        many,
        tagfunc,
        missing_file,
        function
    }
);
