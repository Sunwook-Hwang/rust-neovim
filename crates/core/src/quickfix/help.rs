//! Help search keeps regex, option restoration and location-list ownership connected.
use super::{List, Stack, buffer, command, flow, intake, jump, open, properties, render, retired};
use crate::{
    autocmd::dispatch,
    garray::string_len,
    options::{self, OptionData, OptionString, OptionValue},
    regex::{self, Match},
    value::abi_types::Exarg,
};
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};
const IDS: [i32; 2] = [178, 241];
const FLAGS: [i32; 2] = [34, 3];
const CPO_OPTION: i32 = 61;
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn location(new: *mut bool) -> *mut Stack {
    unsafe {
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let p = if open::is_type(
            *field(*w.current_win(), crate::value::window::WIN_BUFFER),
            0,
        ) {
            *w.current_win()
        } else {
            open::reovim_qf_open_find_help()
        };
        let mut s: *mut Stack = if p.is_null() {
            ptr::null_mut()
        } else {
            *field(p, crate::quickfix::OFF_WIN_LL)
        };
        if s.is_null() {
            s = super::reovim_qf_alloc_stack(1, 1, owner);
            *new = true;
        }
        s
    }
}
unsafe fn file(list: *mut List, name: *mut u8, m: *mut Match) {
    unsafe {
        let fd = crate::filesystem::descriptors::reovim_os_fopen(name, c"r".as_ptr().cast());
        if fd.is_null() {
            return;
        }
        let mut line = 1i32;
        while !crate::fileio::stdio::vim_fgets(
            (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
            1025,
            fd,
        ) && !*retired::got_int_ptr()
        {
            if regex::reovim_vim_regexec_string(
                m,
                (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                0,
                false,
                &raw const crate::regex::reovim_regex_host,
            ) {
                let mut n =
                    string_len((&raw mut crate::startup::globals_retired::IObuff).cast::<u8>());
                // Native compares plain char; retain the platform's signedness for high bytes.
                while n > 0
                    && (i32::from(
                        *(&raw mut crate::startup::globals_retired::IObuff)
                            .cast::<u8>()
                            .add(n - 1) as c_char,
                    )) <= i32::from(b' ')
                {
                    n -= 1;
                    *(&raw mut crate::startup::globals_retired::IObuff)
                        .cast::<u8>()
                        .add(n) = 0;
                }
                if flow::reovim_qf_add_entry(
                    list,
                    ptr::null_mut(),
                    name,
                    ptr::null_mut(),
                    0,
                    (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                    line,
                    0,
                    (*m).start[0].offset_from(
                        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                    ) as i32
                        + 1,
                    (*m).end[0].offset_from(
                        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                    ) as i32
                        + 1,
                    0,
                    ptr::null_mut(),
                    0,
                    1,
                    ptr::null_mut(),
                    1,
                ) == 0
                {
                    *retired::got_int_ptr() = true;
                    break;
                }
            }
            line = line.wrapping_add(1);
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        }
        crate::ffi::libc_ext::fclose(fd);
    }
}
unsafe fn directory(list: *mut List, dir: *mut u8, m: *mut Match, lang: *const u8) {
    unsafe {
        crate::paths::retired::entry_add_pathsep(dir);
        let suffix = b"doc/*.\\(txt\\|??x\\)\0";
        ptr::copy_nonoverlapping(suffix.as_ptr(), dir.add(string_len(dir)), suffix.len());
        let mut count = 0;
        let mut names = ptr::null_mut();
        let mut pattern = dir;
        if crate::paths::retired::entry_gen_expand_wildcards(
            1,
            &mut pattern,
            &mut count,
            &mut names,
            FLAGS[0],
        ) == 1
            && count > 0
        {
            for i in 0..count {
                if *retired::got_int_ptr() {
                    break;
                }
                let name = *names.add(i as usize);
                let tail = name.add(string_len(name) - 3);
                if !lang.is_null()
                    && crate::text::reovim_text_ascii_compare(lang, tail, 2) != 0
                    && !(crate::text::reovim_text_ascii_compare(lang, c"en".as_ptr().cast(), 2)
                        == 0
                        && crate::text::reovim_text_ascii_compare(c"txt".as_ptr().cast(), tail, 3)
                            == 0)
                {
                    continue;
                }
                file(list, name, m);
            }
            crate::paths::retired::entry_free_wild(count, names);
        }
    }
}
unsafe fn runtime(list: *mut List, m: *mut Match, lang: *const u8) {
    unsafe {
        let mut p = *(&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>();
        while *p != 0 && !*retired::got_int_ptr() {
            options::reovim_copy_option_part(
                &mut p,
                (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>(),
                4096,
                c",".as_ptr().cast_mut().cast(),
                retired::option_host() as *const _,
            );
            directory(
                list,
                (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>(),
                m,
                lang,
            );
        }
    }
}
unsafe fn execute(e: *mut Exarg) {
    unsafe {
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let mut s = *owner.global();
        assert!(!s.is_null());
        let name: *mut u8 = if (*e).cmdidx == IDS[0] {
            c"helpgrep".as_ptr().cast_mut().cast()
        } else if (*e).cmdidx == IDS[1] {
            c"lhelpgrep".as_ptr().cast_mut().cast()
        } else {
            ptr::null_mut()
        };
        let event = |post: bool| {
            let b = *w.current_buf();
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                name,
                *field(b, render::BUFFER_NAME),
                true,
                b,
                &raw const retired::reovim_autocmd_dispatch_host,
            )
        };
        if !name.is_null() && event(false) && crate::upcalls_l4_eval::reovim_upcall_l4e_aborting() {
            return;
        }
        let saved = *retired::p_cpo_ptr();
        *retired::p_cpo_ptr() = retired::option_host().empty();
        let mut new = false;
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            s = location(&mut new);
        }
        super::reovim_qf_increment_busy(owner);
        let lang = crate::upcalls_l4_eval::reovim_upcall_l4e_help_language((*e).arg);
        let mut m: Match = mem::zeroed();
        m.prog = regex::reovim_vim_regcomp(
            (*e).arg,
            FLAGS[1],
            &raw const crate::regex::reovim_regex_host,
        );
        let updated = !m.prog.is_null();
        if updated {
            super::reovim_qf_new_list(s, command::reovim_qf_command_title(*(*e).cmdlinep), owner);
            let list = super::reovim_qf_current_list(s);
            runtime(list, &mut m, lang);
            regex::boundaries::reovim_regex_free_program(
                m.prog,
                &raw const retired::reovim_regex_boundary_host,
            );
            (*list).none_valid = false;
            (*list).current = (*list).first;
            (*list).index = 1;
            super::reovim_qf_changed(list);
        }
        if *retired::p_cpo_ptr() == retired::option_host().empty() {
            *retired::p_cpo_ptr() = saved;
        } else {
            if **retired::p_cpo_ptr() == 0 {
                options::reovim_set_option_value_give_err(
                    CPO_OPTION,
                    OptionValue {
                        kind: 2,
                        data: OptionData {
                            string: OptionString {
                                data: saved,
                                size: string_len(saved),
                            },
                        },
                    },
                    0,
                    retired::option_host() as *const _,
                );
            }
            options::free_option(retired::option_host(), saved);
        }
        if updated {
            buffer::reovim_qf_buffer_update(s, ptr::null_mut());
        }
        if !name.is_null() {
            event(true);
            if !new && (*s).kind == 1 && properties::reovim_qf_find_file_window(s).is_null() {
                super::reovim_qf_decrement_busy(owner);
                return;
            }
        }
        if !super::reovim_qf_list_empty(super::reovim_qf_current_list(s)) {
            jump::reovim_qf_jump(s, 0, 0, 0);
        } else {
            crate::message::semsg_fmt(
                c"E480: No match: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str((*e).arg)],
            );
        }
        super::reovim_qf_decrement_busy(owner);
        if (*e).cmdidx == IDS[1] {
            let slot = field::<*mut Stack>(*w.current_win(), crate::quickfix::OFF_WIN_LL);
            if !open::is_type(
                *field(*w.current_win(), crate::value::window::WIN_BUFFER),
                0,
            ) || *slot == s
            {
                if new {
                    super::reovim_qf_free_location(&mut s, owner);
                }
            } else if (*slot).is_null() && new {
                *slot = s;
            }
        }
    }
}
macro_rules! export {($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native hosts, borrowed inputs and Quickfix lifetimes follow their original contracts.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
};}
export!(reovim_qf_help_location,location,(new:*mut bool)->*mut Stack);
export!(reovim_qf_help_file,file,(list:*mut List,name:*mut u8,matched:*mut Match)->());
export!(reovim_qf_help_directory,directory,(list:*mut List,dir:*mut u8,matched:*mut Match,lang:*const u8)->());
export!(reovim_qf_help_runtime,runtime,(list:*mut List,matched:*mut Match,lang:*const u8)->());
export!(reovim_qf_help,execute,(e:*mut Exarg)->());
