//! Internal grep keeps file loading, matching, list invalidation and jump ownership connected.
use super::{
    List, Stack, buffer, command,
    dummy::{self, DummyHost},
    flow,
    help::HelpSearchHost,
    jump,
    make::MakeHost,
    open, window_state,
};
use crate::{
    autocmd::{context, dispatch},
    command::{directories, ranges::Exarg, substitution},
    fold,
    fuzzy::{self, FuzzyHost},
    garray::string_len,
    message,
    regex::{self, MultiMatch},
    search::patterns::state::{self, StateHost},
    storage::memline::{self, Host as MemlineHost},
    text, ui,
    value::{expression::evaluator::AutoCommandSave, window},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Arguments {
    pub maximum: i32,
    pub pattern: *mut u8,
    pub flags: i32,
    pub names: *mut *mut u8,
    pub count: i32,
    pub matched: MultiMatch,
    pub title: *mut u8,
}
#[repr(C)]
pub struct VimgrepHost {
    pub make: *const MakeHost,
    pub dummy: *const DummyHost,
    pub help: *const HelpSearchHost,
    pub search: *const StateHost,
    pub fuzzy: *const FuzzyHost,
    pub memory: *const MemlineHost,
    pub folds: *const fold::MutationHost,
    pub ids: [i32; 8],
    pub flags: [i32; 7],
    pub modelines: *mut i64,
    pub ignorecase: *const i32,
    pub arguments: unsafe extern "C-unwind" fn(*mut u8, *mut i32, *mut *mut *mut u8, bool) -> i32,
}
unsafe fn vgr_error(code: i32, value: *const u8) {
    unsafe {
        match code {
            0 => {
                crate::message::emsg(c"E35: No previous regular expression".as_ptr().cast());
            }
            1 => {
                crate::message::emsg(c"E682: Invalid search pattern or delimiter".as_ptr().cast());
            }
            2 => {
                crate::message::emsg(
                    c"E683: File name missing or invalid pattern"
                        .as_ptr()
                        .cast(),
                );
            }
            3 => {
                crate::message::emsg(c"E479: No match".as_ptr().cast());
            }
            4 => {
                crate::message::emsg(c"E926: Current location list was changed".as_ptr().cast());
            }
            5 => {
                crate::message::smsg_fmt(
                    0,
                    c"Cannot open file \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(value)],
                );
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E480: No match: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(value)],
                );
            }
        }
    }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn opens(h: &VimgrepHost) -> &open::OpenHost {
    unsafe { &*(*(*(*h.make).intake).jumps).opens }
}
fn name(h: &VimgrepHost, id: i32) -> *mut u8 {
    let names = [
        c"vimgrep",
        c"lvimgrep",
        c"vimgrepadd",
        c"lvimgrepadd",
        c"grep",
        c"lgrep",
        c"grepadd",
        c"lgrepadd",
    ];
    h.ids
        .iter()
        .position(|&x| x == id)
        .map_or(ptr::null_mut(), |i| names[i].as_ptr().cast_mut().cast())
}
unsafe fn initialize(h: &VimgrepHost, m: *mut MultiMatch, s: *mut u8) {
    unsafe {
        (*m).prog = ptr::null_mut();
        let mut pattern = s;
        if pattern.is_null() || *pattern == 0 {
            pattern = state::reovim_search_last_used_pattern(h.search);
            if pattern.is_null() {
                vgr_error(0, ptr::null());
                return;
            }
        }
        (*m).prog = regex::reovim_vim_regcomp(pattern, h.flags[5], (*(*h.help).regex).regex);
        (*m).ic = *h.ignorecase;
        (*m).maxcol = 0;
    }
}
unsafe fn display(h: &VimgrepHost, name: *mut u8) {
    unsafe {
        let msg = (*h.make).messages;
        message::reovim_msg_start(msg);
        let p = message::reovim_msg_strtrunc(name, 1, msg);
        message::reovim_msg_outtrans(if p.is_null() { name } else { p }, 0, false, msg);
        if !p.is_null() {
            ((*open::owner(opens(h)).values).free)(p.cast());
        }
        message::reovim_msg_clr_eos(msg);
        *(*msg).did_out = false;
        *(*msg).nowait = true;
        *(*msg).column = 0;
        ui::reovim_ui_flush((*msg).ui);
    }
}
unsafe fn load(h: &VimgrepHost, name: *mut u8, start: *mut u8, now: *mut u8) -> *mut c_void {
    unsafe {
        let au = (*(*h.make).intake).autocmd;
        let saved =
            dispatch::reovim_autocmd_disable_event(c",Filetype".as_ptr().cast_mut().cast(), au);
        let modelines = *h.modelines;
        *h.modelines = 0;
        let b = dummy::load(&*h.dummy, name, start, now);
        *h.modelines = modelines;
        dispatch::reovim_autocmd_restore_event(saved, au);
        b
    }
}
unsafe fn valid(h: &VimgrepHost, win: *mut c_void, s: *mut Stack, id: u32, title: *mut u8) -> bool {
    unsafe {
        if !window_state::reovim_qf_valid_id(win, id, open::control(opens(h))) {
            if !win.is_null() {
                vgr_error(4, ptr::null());
                return false;
            }
            super::reovim_qf_new_list(s, title, open::owner(opens(h)));
            return true;
        }
        super::reovim_qf_restore(s, id) != 0
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn matches(
    h: &VimgrepHost,
    list: *mut List,
    name: *mut u8,
    b: *mut c_void,
    pattern: *mut u8,
    m: *mut MultiMatch,
    maximum: *mut i32,
    duplicate: i32,
    flags: i32,
) -> bool {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let c = open::control(o);
        let pat_len = string_len(pattern).min(1024);
        let mut found = false;
        let mut line = 1i32;
        while line <= *field::<i32>(b, w.buf_lines) && *maximum > 0 {
            let mut col = 0i32;
            if flags & h.flags[0] == 0 {
                while regex::reovim_vim_regexec_multi(
                    m,
                    *w.current_win,
                    b,
                    line,
                    col,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    (*(*h.help).regex).regex,
                ) > 0
                {
                    let text = memline::reovim_ml_get_buf(
                        b,
                        (*m).start[0].line.wrapping_add(line),
                        h.memory,
                    );
                    let start = (*m).start[0];
                    let end = (*m).end[0];
                    if flow::reovim_qf_add_entry(
                        list,
                        ptr::null_mut(),
                        name,
                        ptr::null_mut(),
                        if duplicate != 0 {
                            0
                        } else {
                            *field(b, w.buf_number)
                        },
                        text,
                        start.line.wrapping_add(line),
                        end.line.wrapping_add(line),
                        start.col.wrapping_add(1),
                        end.col.wrapping_add(1),
                        0,
                        ptr::null_mut(),
                        0,
                        0,
                        ptr::null_mut(),
                        1,
                        c.flow,
                    ) == 0
                    {
                        *c.interrupted = true;
                        break;
                    }
                    found = true;
                    *maximum -= 1;
                    if *maximum == 0 {
                        break;
                    }
                    if flags & h.flags[1] == 0 || (*m).end[0].line > 0 {
                        break;
                    }
                    let end = (*m).end[0].col;
                    col = end.wrapping_add(i32::from(col == end));
                    if col > memline::reovim_ml_get_length(b, line, h.memory) {
                        break;
                    }
                }
            } else {
                let text = memline::reovim_ml_get_buf(b, line, h.memory);
                let len = memline::reovim_ml_get_length(b, line, h.memory);
                let mut score = 0;
                let mut positions = [0u32; 1024];
                while fuzzy::reovim_fuzzy_match(
                    text.offset(col as isize),
                    pattern,
                    false,
                    &mut score,
                    positions.as_mut_ptr(),
                    1024,
                    h.fuzzy,
                ) {
                    if flow::reovim_qf_add_entry(
                        list,
                        ptr::null_mut(),
                        name,
                        ptr::null_mut(),
                        if duplicate != 0 {
                            0
                        } else {
                            *field(b, w.buf_number)
                        },
                        text,
                        line,
                        0,
                        (positions[0] as i32).wrapping_add(col).wrapping_add(1),
                        0,
                        0,
                        ptr::null_mut(),
                        0,
                        0,
                        ptr::null_mut(),
                        1,
                        c.flow,
                    ) == 0
                    {
                        *c.interrupted = true;
                        break;
                    }
                    found = true;
                    *maximum -= 1;
                    if *maximum == 0 || flags & h.flags[1] == 0 {
                        break;
                    }
                    col = (positions[pat_len - 1] as i32)
                        .wrapping_add(col)
                        .wrapping_add(1);
                    if col > len {
                        break;
                    }
                }
            }
            ((*(*h.help).help).breakcheck)();
            if *c.interrupted {
                break;
            }
            line = line.wrapping_add(1);
        }
        found
    }
}
unsafe fn jump_match(
    h: &VimgrepHost,
    s: *mut Stack,
    force: i32,
    redraw: *mut bool,
    first: *mut c_void,
    dir: *mut u8,
) {
    unsafe {
        let w = open::windows(opens(h));
        let before = *w.current_buf;
        jump::reovim_qf_jump(s, 0, 0, force, (*(*h.make).intake).jumps);
        if before != *w.current_buf {
            *redraw = false;
        }
        if *w.current_buf == first && !dir.is_null() {
            let mut e: Exarg = mem::zeroed();
            e.arg = dir;
            e.cmdidx = (*h.dummy).ids[1];
            directories::reovim_ex_cd(&mut e, (*h.dummy).directory);
        }
    }
}
unsafe fn arguments(h: &VimgrepHost, e: *mut Exarg, a: *mut Arguments) -> i32 {
    unsafe {
        ptr::write_bytes(a, 0, 1);
        let o = opens(h);
        let v = &*open::owner(o).values;
        let title = command::reovim_qf_command_title(*(*e).cmdlinep, o.commands);
        let n = string_len(title) + 1;
        (*a).title = (v.malloc)(n).cast();
        ptr::copy_nonoverlapping(title, (*a).title, n);
        (*a).maximum = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            i32::MAX
        };
        let p = substitution::reovim_vimgrep_pattern(
            (*e).arg,
            &mut (*a).pattern,
            &mut (*a).flags,
            (*(*h.make).shell).substitution,
        );
        if p.is_null() {
            vgr_error(1, ptr::null());
            return 0;
        }
        initialize(h, &mut (*a).matched, (*a).pattern);
        if (*a).matched.prog.is_null() {
            return 0;
        }
        let p = text::reovim_text_skipwhite(p);
        if *p == 0 {
            vgr_error(2, ptr::null());
            return 0;
        }
        if (h.arguments)(p, &mut (*a).count, &mut (*a).names, true) == 0 || (*a).count == 0 {
            vgr_error(3, ptr::null());
            return 0;
        }
        1
    }
}
unsafe fn files(
    h: &VimgrepHost,
    win: *mut c_void,
    s: *mut Stack,
    a: *mut Arguments,
    redraw: *mut bool,
    first: *mut *mut c_void,
    target: *mut *mut u8,
) -> i32 {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let v = &*open::owner(o).values;
        let d = &*(*h.dummy).directory;
        let mut id = (*super::reovim_qf_current_list(s)).id;
        let mut duplicate = false;
        let start = (v.malloc)(d.capacity).cast();
        let now = (v.malloc)(d.capacity).cast();
        (d.dirname)(start, d.capacity);
        let mut seconds = 0i64;
        let mut status = 1;
        for i in 0..(*a).count {
            if *open::control(o).interrupted || (*a).maximum <= 0 {
                break;
            }
            let fname = super::try_shorten_fname(*(*a).names.add(i as usize));
            let now_time = crate::os_time::reovim_os_time() as i64;
            if now_time > seconds {
                seconds = now_time;
                display(h, fname);
            }
            let mut b = window::reovim_buflist_findname_exp(*(*a).names.add(i as usize), w);
            let using_dummy = b.is_null() || (*field::<*mut c_void>(b, w.buffer_memfile)).is_null();
            if using_dummy {
                duplicate = !b.is_null();
                *redraw = true;
                b = load(h, fname, start, now);
            }
            if !valid(h, win, s, id, (*a).title) {
                status = 0;
                break;
            }
            id = (*super::reovim_qf_current_list(s)).id;
            if b.is_null() {
                if !*open::control(o).interrupted {
                    vgr_error(5, fname);
                }
            } else {
                let found = matches(
                    h,
                    super::reovim_qf_current_list(s),
                    fname,
                    b,
                    (*a).pattern,
                    &mut (*a).matched,
                    &mut (*a).maximum,
                    i32::from(duplicate),
                    (*a).flags,
                );
                if using_dummy {
                    if found && (*first).is_null() {
                        *first = b;
                    }
                    if duplicate {
                        dummy::wipe(&*h.dummy, b, start);
                        b = ptr::null_mut();
                    } else {
                        if (*(*(*h.make).shell).modifiers).flags & h.flags[3] == 0
                            || matches!(**field::<*mut u8>(b, w.buffer_hidden), b'u' | b'w' | b'd')
                        {
                            if !found {
                                dummy::wipe(&*h.dummy, b, start);
                                b = ptr::null_mut();
                            } else if b != *first
                                || (*a).flags & h.flags[2] != 0
                                || dummy::swap(&*h.dummy, b)
                            {
                                dummy::unload(&*h.dummy, b, start);
                                *field::<i32>(b, w.buffer_flags) &= !(*h.dummy).flags[0];
                                b = ptr::null_mut();
                            }
                        }
                    }
                    if !b.is_null() {
                        *field::<i32>(b, w.buffer_flags) &= !(*h.dummy).flags[0];
                        if b == *first && (*target).is_null() && !dummy::equal(start, now) {
                            let n = string_len(now) + 1;
                            *target = (v.malloc)(n).cast();
                            ptr::copy_nonoverlapping(now, *target, n);
                        }
                        let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
                        context::reovim_autocmd_prepare(saved.as_mut_ptr(), b, (*h.dummy).context);
                        dispatch::reovim_autocmd_apply(
                            h.flags[6],
                            *field(b, w.buffer_filetype),
                            *field(b, (*(*(*o.commands).buffer).render).buffer_name),
                            true,
                            b,
                            (*(*h.make).intake).autocmd,
                        );
                        window::reovim_do_modelines(h.flags[4], w);
                        context::reovim_autocmd_restore(saved.as_mut_ptr(), (*h.dummy).context);
                    }
                }
            }
        }
        (v.free)(now.cast());
        (v.free)(start.cast());
        status
    }
}
unsafe fn execute(h: &VimgrepHost, e: *mut Exarg) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let owner = open::owner(o);
        let intake = &*(*h.make).intake;
        if !window::reovim_check_can_set_curbuf_forceit((*e).forceit, w) {
            return;
        }
        let name = name(h, (*e).cmdidx);
        let event = |post: bool| {
            let b = *w.current_buf;
            dispatch::reovim_autocmd_apply(
                intake.events[usize::from(post)],
                name,
                *field(b, (*(*(*o.commands).buffer).render).buffer_name),
                true,
                b,
                intake.autocmd,
            )
        };
        if !name.is_null() && event(false) && ((*intake.autocmd).aborting)() {
            return;
        }
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win, o.commands);
        let mut target = ptr::null_mut();
        let mut a: Arguments = mem::zeroed();
        if arguments(h, e, &mut a) != 0 {
            if ![h.ids[2], h.ids[3], h.ids[6], h.ids[7]].contains(&(*e).cmdidx)
                || super::reovim_qf_stack_empty(s)
            {
                super::reovim_qf_new_list(s, a.title, owner);
            }
            super::reovim_qf_increment_busy(owner);
            let mut redraw = false;
            let mut first = ptr::null_mut();
            let status = files(h, win, s, &mut a, &mut redraw, &mut first, &mut target);
            ((*(*h.help).help).free_wild)(a.count, a.names);
            if status == 0 {
                super::reovim_qf_decrement_busy(owner);
            } else {
                let list = super::reovim_qf_current_list(s);
                (*list).none_valid = false;
                (*list).current = (*list).first;
                (*list).index = 1;
                super::reovim_qf_changed(list);
                buffer::reovim_qf_buffer_update(s, ptr::null_mut(), (*o.commands).buffer);
                let id = (*super::reovim_qf_current_list(s)).id;
                if !name.is_null() {
                    event(true);
                }
                let valid = window_state::reovim_qf_valid_id(win, id, open::control(o))
                    && super::reovim_qf_restore(s, id) != 0;
                if valid {
                    if !super::reovim_qf_list_empty(super::reovim_qf_current_list(s)) {
                        if a.flags & h.flags[2] == 0 {
                            jump_match(h, s, (*e).forceit, &mut redraw, first, target);
                        }
                    } else {
                        vgr_error(6, a.pattern);
                    }
                }
                super::reovim_qf_decrement_busy(owner);
                if valid && redraw {
                    fold::reovim_fold_update_all(*w.current_win, h.folds);
                }
            }
        }
        ((*owner.values).free)(a.title.cast());
        ((*owner.values).free)(target.cast());
        regex::boundaries::reovim_regex_free_program(a.matched.prog, (*h.help).regex);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native arguments, host and borrowed file/list state retain original vimgrep lifetime contracts.
 #[allow(clippy::too_many_arguments)]#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const VimgrepHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_vgr_name,name,(id:i32)->*mut u8);
export!(reovim_qf_vgr_init,initialize,(m:*mut MultiMatch,s:*mut u8)->());
export!(reovim_qf_vgr_display,display,(name:*mut u8)->());
export!(reovim_qf_vgr_load,load,(name:*mut u8,start:*mut u8,now:*mut u8)->*mut c_void);
export!(reovim_qf_vgr_valid,valid,(win:*mut c_void,s:*mut Stack,id:u32,title:*mut u8)->bool);
export!(reovim_qf_vgr_matches,matches,(list:*mut List,name:*mut u8,b:*mut c_void,pattern:*mut u8,m:*mut MultiMatch,maximum:*mut i32,duplicate:i32,flags:i32)->bool);
export!(reovim_qf_vgr_jump,jump_match,(s:*mut Stack,force:i32,redraw:*mut bool,first:*mut c_void,dir:*mut u8)->());
export!(reovim_qf_vgr_arguments,arguments,(e:*mut Exarg,a:*mut Arguments)->i32);
export!(reovim_qf_vgr_files,files,(win:*mut c_void,s:*mut Stack,a:*mut Arguments,redraw:*mut bool,first:*mut *mut c_void,target:*mut *mut u8)->i32);
export!(reovim_qf_vimgrep,execute,(e:*mut Exarg)->());
unsafe extern "C" {
    static reovim_quickfix_vimgrep_host: VimgrepHost;
}
/// # Safety
/// Native Ex caller supplies the live command and canonical host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_qf_vimgrep_native(e: *mut Exarg) {
    unsafe { execute(&reovim_quickfix_vimgrep_host, e) }
}
/// # Safety
/// Output is writable for capacity native size_t values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_vgr_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<VimgrepHost>(),
        mem::align_of::<VimgrepHost>(),
        mem::offset_of!(VimgrepHost, make),
        mem::offset_of!(VimgrepHost, dummy),
        mem::offset_of!(VimgrepHost, help),
        mem::offset_of!(VimgrepHost, search),
        mem::offset_of!(VimgrepHost, fuzzy),
        mem::offset_of!(VimgrepHost, memory),
        mem::offset_of!(VimgrepHost, folds),
        mem::offset_of!(VimgrepHost, ids),
        mem::offset_of!(VimgrepHost, flags),
        mem::offset_of!(VimgrepHost, modelines),
        mem::offset_of!(VimgrepHost, ignorecase),
        mem::offset_of!(VimgrepHost, arguments),
        mem::size_of::<Arguments>(),
        mem::align_of::<Arguments>(),
        mem::offset_of!(Arguments, maximum),
        mem::offset_of!(Arguments, pattern),
        mem::offset_of!(Arguments, flags),
        mem::offset_of!(Arguments, names),
        mem::offset_of!(Arguments, count),
        mem::offset_of!(Arguments, matched),
        mem::offset_of!(Arguments, title),
    ];
    unsafe {
        if capacity >= values.len() {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
