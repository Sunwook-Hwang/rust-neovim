//! Help search keeps regex, option restoration and location-list ownership connected.
use super::{List, Stack, buffer, command, flow, intake::IntakeHost, jump, open, properties};
use crate::{
    autocmd::dispatch,
    command::{help::HelpHost, lookup, ranges::Exarg},
    garray::string_len,
    options::{self, OptionData, OptionString, OptionValue},
    regex::{self, Match, boundaries::BoundaryHost},
};
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct HelpSearchHost {
    pub intake: *const IntakeHost,
    pub help: *const HelpHost,
    pub options: *const options::OptionHost,
    pub regex: *const BoundaryHost,
    pub ids: [i32; 2],
    pub flags: [i32; 2],
    pub cpo: *mut *mut u8,
    pub cpo_option: i32,
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn opens(h: &HelpSearchHost) -> &open::OpenHost {
    unsafe { &*(*(*h.intake).jumps).opens }
}
unsafe fn location(h: &HelpSearchHost, new: *mut bool) -> *mut Stack {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let p = if open::is_type(o, *field(*w.current_win, w.win_buffer), 0) {
            *w.current_win
        } else {
            open::reovim_qf_open_find_help(o)
        };
        let mut s: *mut Stack = if p.is_null() {
            ptr::null_mut()
        } else {
            *field(p, open::owner(o).window_list)
        };
        if s.is_null() {
            s = super::reovim_qf_alloc_stack(1, 1, open::owner(o));
            *new = true;
        }
        s
    }
}
unsafe fn file(h: &HelpSearchHost, list: *mut List, name: *mut u8, m: *mut Match) {
    unsafe {
        let help = &*h.help;
        let fd = (help.open)(name, c"r".as_ptr().cast());
        if fd.is_null() {
            return;
        }
        let c = open::control(opens(h));
        let mut line = 1i32;
        while !(help.gets)(help.io, help.io_size as i32, fd) && !*c.interrupted {
            if regex::reovim_vim_regexec_string(m, help.io, 0, false, (*h.regex).regex) {
                let mut n = string_len(help.io);
                // Native compares plain char; retain the platform's signedness for high bytes.
                while n > 0 && (i32::from(*help.io.add(n - 1) as c_char)) <= i32::from(b' ') {
                    n -= 1;
                    *help.io.add(n) = 0;
                }
                if flow::reovim_qf_add_entry(
                    list,
                    ptr::null_mut(),
                    name,
                    ptr::null_mut(),
                    0,
                    help.io,
                    line,
                    0,
                    (*m).start[0].offset_from(help.io) as i32 + 1,
                    (*m).end[0].offset_from(help.io) as i32 + 1,
                    0,
                    ptr::null_mut(),
                    0,
                    1,
                    ptr::null_mut(),
                    1,
                    c.flow,
                ) == 0
                {
                    *c.interrupted = true;
                    break;
                }
            }
            line = line.wrapping_add(1);
            (help.breakcheck)();
        }
        (help.close)(fd);
    }
}
unsafe fn directory(
    h: &HelpSearchHost,
    list: *mut List,
    dir: *mut u8,
    m: *mut Match,
    lang: *const u8,
) {
    unsafe {
        let help = &*h.help;
        (help.pathsep)(dir);
        let suffix = b"doc/*.\\(txt\\|??x\\)\0";
        ptr::copy_nonoverlapping(suffix.as_ptr(), dir.add(string_len(dir)), suffix.len());
        let mut count = 0;
        let mut names = ptr::null_mut();
        let mut pattern = dir;
        if (help.expand_wildcards)(1, &mut pattern, &mut count, &mut names, h.flags[0]) == 1
            && count > 0
        {
            for i in 0..count {
                if *open::control(opens(h)).interrupted {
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
                file(h, list, name, m);
            }
            (help.free_wild)(count, names);
        }
    }
}
unsafe fn runtime(h: &HelpSearchHost, list: *mut List, m: *mut Match, lang: *const u8) {
    unsafe {
        let help = &*h.help;
        let mut p = *help.runtime;
        while *p != 0 && !*open::control(opens(h)).interrupted {
            options::reovim_copy_option_part(
                &mut p,
                help.name,
                help.path_size,
                c",".as_ptr().cast_mut().cast(),
                h.options,
            );
            directory(h, list, help.name, m, lang);
        }
    }
}
unsafe fn execute(h: &HelpSearchHost, e: *mut Exarg) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let owner = open::owner(o);
        let mut s = *owner.global;
        assert!(!s.is_null());
        let name: *mut u8 = if (*e).cmdidx == h.ids[0] {
            c"helpgrep".as_ptr().cast_mut().cast()
        } else if (*e).cmdidx == h.ids[1] {
            c"lhelpgrep".as_ptr().cast_mut().cast()
        } else {
            ptr::null_mut()
        };
        let event = |post: bool| {
            let b = *w.current_buf;
            dispatch::reovim_autocmd_apply(
                (*h.intake).events[usize::from(post)],
                name,
                *field(b, (*(*(*o.commands).buffer).render).buffer_name),
                true,
                b,
                (*h.intake).autocmd,
            )
        };
        if !name.is_null() && event(false) && ((*(*h.intake).autocmd).aborting)() {
            return;
        }
        let saved = *h.cpo;
        *h.cpo = (*h.options).empty;
        let mut new = false;
        if lookup::reovim_cmd_is_loclist((*e).cmdidx, (*o.commands).lookup) {
            s = location(h, &mut new);
        }
        super::reovim_qf_increment_busy(owner);
        let lang = crate::command::help::reovim_help_language((*e).arg);
        let mut m: Match = mem::zeroed();
        m.prog = regex::reovim_vim_regcomp((*e).arg, h.flags[1], (*h.regex).regex);
        let updated = !m.prog.is_null();
        if updated {
            super::reovim_qf_new_list(
                s,
                command::reovim_qf_command_title(*(*e).cmdlinep, o.commands),
                owner,
            );
            let list = super::reovim_qf_current_list(s);
            runtime(h, list, &mut m, lang);
            regex::boundaries::reovim_regex_free_program(m.prog, h.regex);
            (*list).none_valid = false;
            (*list).current = (*list).first;
            (*list).index = 1;
            super::reovim_qf_changed(list);
        }
        if *h.cpo == (*h.options).empty {
            *h.cpo = saved;
        } else {
            if **h.cpo == 0 {
                options::reovim_set_option_value_give_err(
                    h.cpo_option,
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
                    h.options,
                );
            }
            options::free_option(&*h.options, saved);
        }
        if updated {
            buffer::reovim_qf_buffer_update(s, ptr::null_mut(), (*o.commands).buffer);
        }
        if !name.is_null() {
            event(true);
            if !new
                && (*s).kind == 1
                && properties::reovim_qf_find_file_window(s, open::control(o)).is_null()
            {
                super::reovim_qf_decrement_busy(owner);
                return;
            }
        }
        if !super::reovim_qf_list_empty(super::reovim_qf_current_list(s)) {
            jump::reovim_qf_jump(s, 0, 0, 0, (*h.intake).jumps);
        } else {
            crate::message::semsg_fmt(
                c"E480: No match: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str((*e).arg)],
            );
        }
        super::reovim_qf_decrement_busy(owner);
        if (*e).cmdidx == h.ids[1] {
            let slot = field::<*mut Stack>(*w.current_win, owner.window_list);
            if !open::is_type(o, *field(*w.current_win, w.win_buffer), 0) || *slot == s {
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
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const HelpSearchHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_help_location,location,(new:*mut bool)->*mut Stack);
export!(reovim_qf_help_file,file,(list:*mut List,name:*mut u8,matched:*mut Match)->());
export!(reovim_qf_help_directory,directory,(list:*mut List,dir:*mut u8,matched:*mut Match,lang:*const u8)->());
export!(reovim_qf_help_runtime,runtime,(list:*mut List,matched:*mut Match,lang:*const u8)->());
export!(reovim_qf_help,execute,(e:*mut Exarg)->());
/// # Safety
/// Output is writable for capacity native size_t values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_help_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<HelpSearchHost>(),
        mem::align_of::<HelpSearchHost>(),
        mem::offset_of!(HelpSearchHost, intake),
        mem::offset_of!(HelpSearchHost, help),
        mem::offset_of!(HelpSearchHost, options),
        mem::offset_of!(HelpSearchHost, regex),
        mem::offset_of!(HelpSearchHost, ids),
        mem::offset_of!(HelpSearchHost, flags),
        mem::offset_of!(HelpSearchHost, cpo),
        mem::offset_of!(HelpSearchHost, cpo_option),
    ];
    unsafe {
        if capacity >= values.len() {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
