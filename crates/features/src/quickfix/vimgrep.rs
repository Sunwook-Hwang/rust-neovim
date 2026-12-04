//! Internal grep keeps file loading, matching, list invalidation and jump ownership connected.
use super::{
    List, Stack, buffer, command, dummy, flow, intake, jump, render, retired, window_state,
};
use crate::{
    autocmd::{context, dispatch},
    fold,
    garray::string_len,
    message,
    regex::{self, MultiMatch},
    search::patterns::state,
    storage::memline,
    text,
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::{ffi::c_void, mem, ptr};
const IDS: [i32; 8] = [510, 267, 511, 268, 172, 239, 173, 240];
const FLAGS: [i32; 7] = [4, 1, 2, 32, 16, 1, 58];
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
fn name(id: i32) -> *mut u8 {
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
    IDS.iter()
        .position(|&x| x == id)
        .map_or(ptr::null_mut(), |i| names[i].as_ptr().cast_mut().cast())
}
unsafe fn initialize(m: *mut MultiMatch, s: *mut u8) {
    unsafe {
        (*m).prog = ptr::null_mut();
        let mut pattern = s;
        if pattern.is_null() || *pattern == 0 {
            pattern = state::reovim_search_last_used_pattern(
                &raw const retired::reovim_search_state_host,
            );
            if pattern.is_null() {
                vgr_error(0, ptr::null());
                return;
            }
        }
        (*m).prog =
            regex::reovim_vim_regcomp(pattern, FLAGS[5], &raw const regex::reovim_regex_host);
        (*m).ic = *retired::p_ic_ptr();
        (*m).maxcol = 0;
    }
}
unsafe fn display(name: *mut u8) {
    unsafe {
        let msg = &raw const retired::reovim_message_core_host;
        message::reovim_msg_start(msg);
        let p = message::reovim_msg_strtrunc(name, 1, msg);
        message::reovim_msg_outtrans(if p.is_null() { name } else { p }, 0, false, msg);
        if !p.is_null() {
            crate::allocation::xfree(p.cast());
        }
        message::reovim_msg_clr_eos(msg);
        *(*msg).did_out() = false;
        *(*msg).nowait() = true;
        *(*msg).column() = 0;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
unsafe fn load(name: *mut u8, start: *mut u8, now: *mut u8) -> *mut c_void {
    unsafe {
        let au = &raw const retired::reovim_autocmd_dispatch_host;
        let saved =
            dispatch::reovim_autocmd_disable_event(c",Filetype".as_ptr().cast_mut().cast(), au);
        let modelines = *retired::p_mls_ptr();
        *retired::p_mls_ptr() = 0;
        let b = dummy::load(name, start, now);
        *retired::p_mls_ptr() = modelines;
        dispatch::reovim_autocmd_restore_event(saved, au);
        b
    }
}
unsafe fn valid(win: *mut c_void, s: *mut Stack, id: u32, title: *mut u8) -> bool {
    unsafe {
        if !window_state::reovim_qf_valid_id(win, id) {
            if !win.is_null() {
                vgr_error(4, ptr::null());
                return false;
            }
            super::reovim_qf_new_list(s, title, &raw const retired::reovim_quickfix_host);
            return true;
        }
        super::reovim_qf_restore(s, id) != 0
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn matches(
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
        let w = retired::window_host();
        let ml = retired::memline_host() as *const _;
        let pat_len = string_len(pattern).min(1024);
        let mut found = false;
        let total_lines = *field::<i32>(b, crate::value::window::BUF_LINES);
        if flags & FLAGS[0] == 0
            && total_lines >= 1024
            && *maximum > 0
            && !(*m).prog.is_null()
            && regex::entry_re_multiline((*m).prog) == 0
        {
            let pat_bytes = core::slice::from_raw_parts(pattern, string_len(pattern));
            if let Some(sp) =
                crate::storage::parallel_search::parse_simple_pattern(pat_bytes, (*m).ic != 0)
            {
                match crate::storage::parallel_search::scan_matching_lines(
                    b,
                    1,
                    total_lines,
                    sp,
                    ml,
                    retired::got_int_ptr().cast_const(),
                    Some(crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck),
                ) {
                    crate::storage::parallel_search::ScanOutcome::Done(hits) => {
                        for hit in hits {
                            if *maximum <= 0 || *retired::got_int_ptr() {
                                break;
                            }
                            let line = hit.lnum;
                            let mut col = 0i32;
                            while regex::reovim_vim_regexec_multi(
                                m,
                                *w.current_win(),
                                b,
                                line,
                                col,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                &raw const regex::reovim_regex_host,
                            ) > 0
                            {
                                let text = memline::reovim_ml_get_buf(
                                    b,
                                    (*m).start[0].line.wrapping_add(line),
                                    ml,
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
                                        *field(b, crate::value::window::BUF_NUMBER)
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
                                ) == 0
                                {
                                    *retired::got_int_ptr() = true;
                                    break;
                                }
                                found = true;
                                *maximum -= 1;
                                if *maximum == 0 {
                                    break;
                                }
                                if flags & FLAGS[1] == 0 || (*m).end[0].line > 0 {
                                    break;
                                }
                                let end = (*m).end[0].col;
                                col = end.wrapping_add(i32::from(col == end));
                                if col > memline::reovim_ml_get_length(b, line, ml) {
                                    break;
                                }
                            }
                        }
                        return found;
                    }
                    crate::storage::parallel_search::ScanOutcome::Interrupted => {
                        return found;
                    }
                    crate::storage::parallel_search::ScanOutcome::Fallback => {}
                }
            }
        }
        let mut line = 1i32;
        while line <= total_lines && *maximum > 0 {
            let mut col = 0i32;
            if flags & FLAGS[0] == 0 {
                while regex::reovim_vim_regexec_multi(
                    m,
                    *w.current_win(),
                    b,
                    line,
                    col,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &raw const regex::reovim_regex_host,
                ) > 0
                {
                    let text =
                        memline::reovim_ml_get_buf(b, (*m).start[0].line.wrapping_add(line), ml);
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
                            *field(b, crate::value::window::BUF_NUMBER)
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
                    ) == 0
                    {
                        *retired::got_int_ptr() = true;
                        break;
                    }
                    found = true;
                    *maximum -= 1;
                    if *maximum == 0 {
                        break;
                    }
                    if flags & FLAGS[1] == 0 || (*m).end[0].line > 0 {
                        break;
                    }
                    let end = (*m).end[0].col;
                    col = end.wrapping_add(i32::from(col == end));
                    if col > memline::reovim_ml_get_length(b, line, ml) {
                        break;
                    }
                }
            } else {
                let text = memline::reovim_ml_get_buf(b, line, ml);
                let len = memline::reovim_ml_get_length(b, line, ml);
                let mut score = 0;
                let mut positions = [0u32; 1024];
                while crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match(
                    text.offset(col as isize),
                    pattern,
                    false,
                    &mut score,
                    positions.as_mut_ptr(),
                    1024,
                ) {
                    if flow::reovim_qf_add_entry(
                        list,
                        ptr::null_mut(),
                        name,
                        ptr::null_mut(),
                        if duplicate != 0 {
                            0
                        } else {
                            *field(b, crate::value::window::BUF_NUMBER)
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
                    ) == 0
                    {
                        *retired::got_int_ptr() = true;
                        break;
                    }
                    found = true;
                    *maximum -= 1;
                    if *maximum == 0 || flags & FLAGS[1] == 0 {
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
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            if *retired::got_int_ptr() {
                break;
            }
            line = line.wrapping_add(1);
        }
        found
    }
}
unsafe fn jump_match(
    s: *mut Stack,
    force: i32,
    redraw: *mut bool,
    first: *mut c_void,
    dir: *mut u8,
) {
    unsafe {
        let w = retired::window_host();
        let before = *w.current_buf();
        jump::reovim_qf_jump(s, 0, 0, force);
        if before != *w.current_buf() {
            *redraw = false;
        }
        if *w.current_buf() == first && !dir.is_null() {
            let mut e: Exarg = mem::zeroed();
            e.arg = dir;
            e.cmdidx = dummy::IDS[1];
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_cd(&raw mut e);
        }
    }
}
unsafe fn arguments(e: *mut Exarg, a: *mut Arguments) -> i32 {
    unsafe {
        ptr::write_bytes(a, 0, 1);
        let _v = &retired::reovim_value_host;
        let title = command::reovim_qf_command_title(*(*e).cmdlinep);
        let n = string_len(title) + 1;
        (*a).title = crate::allocation::xmalloc(n).cast();
        ptr::copy_nonoverlapping(title, (*a).title, n);
        (*a).maximum = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            i32::MAX
        };
        let p = crate::upcalls_l4_eval::reovim_upcall_l4e_vimgrep_pattern(
            (*e).arg,
            &mut (*a).pattern,
            &mut (*a).flags,
        );
        if p.is_null() {
            vgr_error(1, ptr::null());
            return 0;
        }
        initialize(&mut (*a).matched, (*a).pattern);
        if (*a).matched.prog.is_null() {
            return 0;
        }
        let p = text::reovim_text_skipwhite(p);
        if *p == 0 {
            vgr_error(2, ptr::null());
            return 0;
        }
        if retired::get_arglist_exp(p, &mut (*a).count, &mut (*a).names, true) == 0
            || (*a).count == 0
        {
            vgr_error(3, ptr::null());
            return 0;
        }
        1
    }
}
unsafe fn files(
    win: *mut c_void,
    s: *mut Stack,
    a: *mut Arguments,
    redraw: *mut bool,
    first: *mut *mut c_void,
    target: *mut *mut u8,
) -> i32 {
    unsafe {
        let w = retired::window_host();
        let mut id = (*super::reovim_qf_current_list(s)).id;
        let mut duplicate = false;
        let start = crate::allocation::xmalloc(4096usize).cast();
        let now = crate::allocation::xmalloc(4096usize).cast();
        crate::filesystem::operations::reovim_os_dirname(start, 4096usize);
        let mut seconds = 0i64;
        let mut status = 1;
        for i in 0..(*a).count {
            if *retired::got_int_ptr() || (*a).maximum <= 0 {
                break;
            }
            let fname = super::try_shorten_fname(*(*a).names.add(i as usize));
            let now_time = crate::os_time::reovim_os_time() as i64;
            if now_time > seconds {
                seconds = now_time;
                display(fname);
            }
            let mut b = window::reovim_buflist_findname_exp(*(*a).names.add(i as usize), w);
            let using_dummy = b.is_null()
                || (*field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE)).is_null();
            if using_dummy {
                duplicate = !b.is_null();
                *redraw = true;
                b = load(fname, start, now);
            }
            if !valid(win, s, id, (*a).title) {
                status = 0;
                break;
            }
            id = (*super::reovim_qf_current_list(s)).id;
            if b.is_null() {
                if !*retired::got_int_ptr() {
                    vgr_error(5, fname);
                }
            } else {
                let found = matches(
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
                        dummy::wipe(b, start);
                        b = ptr::null_mut();
                    } else {
                        if *(&raw const crate::startup::globals_retired::cmdmod).cast::<i32>()
                            & FLAGS[3]
                            == 0
                            || matches!(
                                **field::<*mut u8>(b, crate::value::window::BUFFER_HIDDEN),
                                b'u' | b'w' | b'd'
                            )
                        {
                            if !found {
                                dummy::wipe(b, start);
                                b = ptr::null_mut();
                            } else if b != *first || (*a).flags & FLAGS[2] != 0 || dummy::swap(b) {
                                dummy::unload(b, start);
                                *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &=
                                    !dummy::FLAGS[0];
                                b = ptr::null_mut();
                            }
                        }
                    }
                    if !b.is_null() {
                        *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &= !dummy::FLAGS[0];
                        if b == *first && (*target).is_null() && !dummy::equal(start, now) {
                            let n = string_len(now) + 1;
                            *target = crate::allocation::xmalloc(n).cast();
                            ptr::copy_nonoverlapping(now, *target, n);
                        }
                        let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
                        let ctx = &raw const retired::reovim_autocmd_context_host;
                        context::reovim_autocmd_prepare(saved.as_mut_ptr(), b, ctx);
                        dispatch::reovim_autocmd_apply(
                            FLAGS[6],
                            *field(b, crate::value::window::BUFFER_FILETYPE),
                            *field(b, render::BUFFER_NAME),
                            true,
                            b,
                            &raw const retired::reovim_autocmd_dispatch_host,
                        );
                        window::reovim_do_modelines(FLAGS[4], w);
                        context::reovim_autocmd_restore(saved.as_mut_ptr(), ctx);
                    }
                }
            }
        }
        crate::allocation::xfree(now.cast());
        crate::allocation::xfree(start.cast());
        status
    }
}
unsafe fn execute(e: *mut Exarg) {
    unsafe {
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        if !window::reovim_check_can_set_curbuf_forceit((*e).forceit, w) {
            return;
        }
        let name = name((*e).cmdidx);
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
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
        let mut target = ptr::null_mut();
        let mut a: Arguments = mem::zeroed();
        if arguments(e, &mut a) != 0 {
            if ![IDS[2], IDS[3], IDS[6], IDS[7]].contains(&(*e).cmdidx)
                || super::reovim_qf_stack_empty(s)
            {
                super::reovim_qf_new_list(s, a.title, owner);
            }
            super::reovim_qf_increment_busy(owner);
            let mut redraw = false;
            let mut first = ptr::null_mut();
            let status = files(win, s, &mut a, &mut redraw, &mut first, &mut target);
            crate::paths::retired::entry_free_wild(a.count, a.names);
            if status == 0 {
                super::reovim_qf_decrement_busy(owner);
            } else {
                let list = super::reovim_qf_current_list(s);
                (*list).none_valid = false;
                (*list).current = (*list).first;
                (*list).index = 1;
                super::reovim_qf_changed(list);
                buffer::reovim_qf_buffer_update(s, ptr::null_mut());
                let id = (*super::reovim_qf_current_list(s)).id;
                if !name.is_null() {
                    event(true);
                }
                let valid = window_state::reovim_qf_valid_id(win, id)
                    && super::reovim_qf_restore(s, id) != 0;
                if valid {
                    if !super::reovim_qf_list_empty(super::reovim_qf_current_list(s)) {
                        if a.flags & FLAGS[2] == 0 {
                            jump_match(s, (*e).forceit, &mut redraw, first, target);
                        }
                    } else {
                        vgr_error(6, a.pattern);
                    }
                }
                super::reovim_qf_decrement_busy(owner);
                if valid && redraw {
                    fold::reovim_fold_update_all(
                        *w.current_win(),
                        &raw const crate::fold::retired::reovim_fold_mutation_host,
                    );
                }
            }
        }
        crate::allocation::xfree(a.title.cast());
        crate::allocation::xfree(target.cast());
        regex::boundaries::reovim_regex_free_program(
            a.matched.prog,
            &raw const retired::reovim_regex_boundary_host,
        );
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native arguments and borrowed file/list state retain original vimgrep lifetime contracts.
 #[allow(clippy::too_many_arguments, unused_unsafe)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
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
/// # Safety
/// Native Ex caller supplies the live command and canonical host.
pub unsafe extern "C-unwind" fn reovim_qf_vimgrep_native(e: *mut Exarg) {
    unsafe { execute(e) }
}
