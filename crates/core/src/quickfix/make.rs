//! Make/external grep command construction and cleanup retain Native ownership.
use super::{command, intake::IntakeHost, jump, open, properties, window_state};
use crate::{
    autocmd::dispatch,
    command::{
        buffer_commands::{self, BufferCommandHost},
        ranges::Exarg,
        shell_controller::{self, ShellControllerHost},
        substitution,
    },
    garray::string_len,
    message,
    value::ValueHost,
};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
#[repr(C)]
pub struct MakeHost {
    pub intake: *const IntakeHost,
    pub messages: *const message::Host,
    pub shell: *const ShellControllerHost,
    pub buffers: *const BufferCommandHost,
    pub ids: [i32; 6],
    pub quote: *const *mut u8,
    pub pipe: *const *mut u8,
    pub errorfile: *const *mut u8,
    pub grep: *const *mut u8,
    pub grepformat: *const *mut u8,
    pub local_grep: usize,
    pub local_grepformat: usize,
    pub start: *mut i32,
    pub offset: *mut i32,
    pub pid: unsafe extern "C" fn() -> i32,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub error: unsafe extern "C" fn(),
    pub vimgrep: unsafe extern "C-unwind" fn(*mut Exarg),
}
unsafe fn opens(h: &MakeHost) -> &open::OpenHost {
    unsafe { &*(*(*h.intake).jumps).opens }
}
unsafe fn values(h: &MakeHost) -> &ValueHost {
    unsafe { &*open::owner(opens(h)).values }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
fn name(h: &MakeHost, cmd: i32) -> *mut u8 {
    let names = [
        c"make",
        c"lmake",
        c"grep",
        c"lgrep",
        c"grepadd",
        c"lgrepadd",
    ];
    h.ids
        .iter()
        .position(|&i| cmd == i)
        .map_or(ptr::null_mut(), |i| names[i].as_ptr().cast_mut().cast())
}
unsafe fn full_command(h: &MakeHost, command: *const u8, file: *const u8) -> *mut u8 {
    unsafe {
        let mut len = string_len(*h.quote) * 2 + string_len(command) + 1;
        if **h.pipe != 0 {
            len += string_len(*h.pipe) + string_len(file) + 3;
        }
        let out = (values(h).malloc)(len).cast();
        snprintf(
            out,
            len,
            c"%s%s%s".as_ptr().cast(),
            *h.quote,
            command,
            *h.quote,
        );
        if **h.pipe != 0 {
            substitution::reovim_filter_append_redir(
                out,
                len,
                *h.pipe,
                file,
                (*h.shell).substitution,
            );
        }
        if *(*h.messages).column == 0 {
            *(*h.messages).did_out = false;
        }
        message::reovim_msg_start(h.messages);
        message::reovim_msg_puts(c":!".as_ptr().cast(), h.messages);
        message::reovim_msg_outtrans(out, 0, false, h.messages);
        out
    }
}
unsafe fn errorfile(h: &MakeHost) -> *mut u8 {
    unsafe {
        if **h.errorfile == 0 {
            let p = ((*h.shell).tempname)();
            if p.is_null() {
                (h.error)();
            }
            return p;
        }
        let mut marker = *h.errorfile;
        while *marker != 0 {
            if *marker == b'#' && *marker.add(1) == b'#' {
                break;
            }
            marker = marker.add(1);
        }
        if *marker == 0 {
            let len = string_len(*h.errorfile) + 1;
            let p = (values(h).malloc)(len).cast();
            ptr::copy_nonoverlapping(*h.errorfile, p, len);
            return p;
        }
        loop {
            if *h.start == -1 {
                *h.start = (h.pid)();
            } else {
                *h.offset = (*h.offset).wrapping_add(19);
            }
            let p = (values(h).malloc)(string_len(*h.errorfile) + 30).cast::<u8>();
            ptr::copy_nonoverlapping(*h.errorfile, p, string_len(*h.errorfile) + 1);
            let index = marker.offset_from(*h.errorfile) as usize;
            // The original capacity is the full copied pattern length, not the suffix capacity.
            snprintf(
                p.add(index),
                string_len(p),
                c"%d%d".as_ptr().cast(),
                *h.start,
                *h.offset,
            );
            let n = string_len(p);
            ptr::copy_nonoverlapping(marker.add(2), p.add(n), string_len(marker.add(2)) + 1);
            if !(h.exists)(p) {
                return p;
            }
            (values(h).free)(p.cast());
        }
    }
}
unsafe fn internal(h: &MakeHost, cmd: i32) -> i32 {
    unsafe {
        if !h.ids[2..].contains(&cmd) {
            return 0;
        }
        let w = open::windows(opens(h));
        let local = *field::<*mut u8>(*w.current_buf, h.local_grep);
        let p = if *local == 0 { *h.grep } else { local };
        let expected = b"internal\0";
        for (i, &b) in expected.iter().enumerate() {
            if *p.add(i) != b {
                return 0;
            }
        }
        1
    }
}
unsafe fn run(h: &MakeHost, e: *mut Exarg) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let c = open::control(o);
        let owner = open::owner(o);
        let intake = &*h.intake;
        let local = *field::<*mut u8>(*w.current_buf, intake.buffer_encoding);
        let encoding = if *local != 0 { local } else { *intake.encoding };
        if internal(h, (*e).cmdidx) != 0 {
            (h.vimgrep)(e);
            return;
        }
        let au = name(h, (*e).cmdidx);
        let event = |post: bool| {
            let b = *w.current_buf;
            dispatch::reovim_autocmd_apply(
                intake.events[usize::from(post)],
                au,
                *field(b, (*(*(*o.commands).buffer).render).buffer_name),
                true,
                b,
                intake.autocmd,
            )
        };
        if !au.is_null() && event(false) && ((*intake.autocmd).aborting)() {
            return;
        }
        let win =
            if crate::command::lookup::reovim_cmd_is_loclist((*e).cmdidx, (*o.commands).lookup) {
                *w.current_win
            } else {
                ptr::null_mut()
            };
        buffer_commands::reovim_cmd_autowrite_all(h.buffers);
        let file = errorfile(h);
        if file.is_null() {
            return;
        }
        ((*h.shell).remove)(file);
        let cmd = full_command(h, (*e).arg, file);
        shell_controller::reovim_do_shell(cmd, 0, h.shell);
        super::reovim_qf_increment_busy(owner);
        let format = if h.ids[..2].contains(&(*e).cmdidx) {
            *c.global_format
        } else {
            let local = *field::<*mut u8>(*w.current_buf, h.local_grepformat);
            if *local != 0 { local } else { *h.grepformat }
        };
        let result = command::reovim_qf_command_initialize(
            win,
            file,
            format,
            i32::from(!h.ids[4..].contains(&(*e).cmdidx)),
            command::reovim_qf_command_title(*(*e).cmdlinep, o.commands),
            encoding,
            o.commands,
        );
        let mut s = *owner.global;
        assert!(!s.is_null());
        if !win.is_null() {
            s = *field(
                win,
                if properties::ll_window(c, win) {
                    owner.window_reference
                } else {
                    owner.window_list
                },
            );
        }
        if !s.is_null() {
            let l = (*s).lists.add((*s).current as usize);
            if result >= 0 {
                super::reovim_qf_changed(l);
            }
            let id = (*l).id;
            if !au.is_null() {
                event(true);
            }
            if result > 0 && (*e).forceit == 0 && window_state::reovim_qf_valid_id(win, id, c) {
                jump::reovim_qf_jump_first(s, id, 0, intake.jumps);
            }
        }
        super::reovim_qf_decrement_busy(owner);
        ((*h.shell).remove)(file);
        (values(h).free)(file.cast());
        (values(h).free)(cmd.cast());
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native options, Ex arguments, buffers and allocator/services follow the original live-state contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const MakeHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_qf_make_command,full_command,(command:*const u8,file:*const u8)->*mut u8);
export!(reovim_qf_make_errorfile,errorfile,()->*mut u8);
export!(reovim_qf_make_internal,internal,(cmd:i32)->i32);
export!(reovim_qf_make,run,(e:*mut Exarg)->());
/// # Safety
/// Host contains Native command identities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_make_name(cmd: i32, host: *const MakeHost) -> *mut u8 {
    unsafe { name(&*host, cmd) }
}
/// # Safety
/// Output has capacity writable usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_make_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let a = [
        size_of::<MakeHost>(),
        align_of::<MakeHost>(),
        offset_of!(MakeHost, intake),
        offset_of!(MakeHost, messages),
        offset_of!(MakeHost, shell),
        offset_of!(MakeHost, buffers),
        offset_of!(MakeHost, ids),
        offset_of!(MakeHost, quote),
        offset_of!(MakeHost, pipe),
        offset_of!(MakeHost, errorfile),
        offset_of!(MakeHost, grep),
        offset_of!(MakeHost, grepformat),
        offset_of!(MakeHost, local_grep),
        offset_of!(MakeHost, local_grepformat),
        offset_of!(MakeHost, start),
        offset_of!(MakeHost, offset),
        offset_of!(MakeHost, pid),
        offset_of!(MakeHost, exists),
        offset_of!(MakeHost, error),
        offset_of!(MakeHost, vimgrep),
    ];
    if capacity >= a.len() {
        unsafe {
            ptr::copy_nonoverlapping(a.as_ptr(), out, a.len());
        }
    }
    a.len()
}
