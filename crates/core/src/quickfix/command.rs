//! Command selection and public value validation call canonical Quickfix owners.
use super::{
    List, Stack,
    buffer::{self, BufferHost},
    control::{self, ControlHost},
    lifecycle, properties,
};
use crate::{
    command::{
        lookup::{self, LookupHost},
        ranges::Exarg,
    },
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct CommandHost {
    pub buffer: *const BufferHost,
    pub lookup: *const LookupHost,
    pub ids: [i32; 4],
    pub recursive: *mut i32,
    pub title: *mut u8,
    pub text_function: *const *mut u8,
    pub invalid: *const u8,
}
unsafe fn command_error(code: i32, p: *const u8) {
    unsafe {
        match code {
            0 => {
                crate::message::emsg(c"E776: No location list".as_ptr().cast());
            }
            1 => {
                crate::message::emsg(c"E715: Dictionary required".as_ptr().cast());
            }
            2 => {
                crate::message::emsg(c"E714: List required".as_ptr().cast());
            }
            3 => {
                crate::message::emsg(
                    c"E952: Autocommand caused recursive behavior"
                        .as_ptr()
                        .cast(),
                );
            }
            4 => {
                crate::message::emsg(c"E928: String required".as_ptr().cast());
            }
            5 => {
                crate::message::semsg_fmt(
                    c"E927: Invalid action: '%s'".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(p)],
                );
            }
            _ => {}
        }
    }
}
unsafe fn control(h: &CommandHost) -> &ControlHost {
    unsafe { &*(*(*(*(*h.buffer).render).lifecycle).setters).control }
}
unsafe fn lifecycle(h: &CommandHost) -> *const lifecycle::LifecycleHost {
    unsafe { (*(*h.buffer).render).lifecycle }
}
unsafe fn owner(h: &CommandHost) -> &super::Host {
    unsafe { &*(*(*control(h).flow).parser).ownership }
}
unsafe fn current_list(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn stack(h: &CommandHost, e: *const Exarg, print: bool) -> *mut Stack {
    unsafe {
        let o = owner(h);
        let mut s = *o.global;
        assert!(!s.is_null());
        if lookup::reovim_cmd_is_loclist((*e).cmdidx, h.lookup) {
            let w = *(*(*control(h).flow).windows).current_win;
            s = *field(
                w,
                if properties::ll_window(control(h), w) {
                    o.window_reference
                } else {
                    o.window_list
                },
            );
            if s.is_null() {
                if print {
                    command_error(0, ptr::null());
                }
                return ptr::null_mut();
            }
        }
        s
    }
}
unsafe fn allocate(h: &CommandHost, e: *const Exarg, w: *mut *mut c_void) -> *mut Stack {
    unsafe {
        let mut s = *owner(h).global;
        if lookup::reovim_cmd_is_loclist((*e).cmdidx, h.lookup) {
            let wh = &*(*control(h).flow).windows;
            s = lifecycle::reovim_qf_location(*wh.current_win, lifecycle(h));
            *w = *wh.current_win;
        }
        s
    }
}
unsafe fn size(h: &CommandHost, e: *const Exarg) -> usize {
    unsafe {
        let s = stack(h, e, false);
        if s.is_null() {
            0
        } else {
            (*current_list(s)).count as usize
        }
    }
}
unsafe fn valid_size(h: &CommandHost, e: *const Exarg) -> usize {
    unsafe {
        let s = stack(h, e, false);
        if s.is_null() {
            return 0;
        }
        let l = current_list(s);
        assert!((*l).count >= 0);
        let mut previous = 0;
        let mut total = 0;
        let mut eidx = 1;
        let mut item = (*l).first;
        while !*control(h).interrupted && eidx <= (*l).count && !item.is_null() {
            if (*item).valid != 0 {
                if (*e).cmdidx == h.ids[0] || (*e).cmdidx == h.ids[1] {
                    total += 1;
                } else if (*item).buffer > 0 && (*item).buffer != previous {
                    total += 1;
                    previous = (*item).buffer;
                }
            }
            eidx += 1;
            item = (*item).next;
        }
        total
    }
}
unsafe fn index(h: &CommandHost, e: *const Exarg) -> usize {
    unsafe {
        let s = stack(h, e, false);
        if s.is_null() {
            return 0;
        }
        let l = current_list(s);
        assert!((*l).index >= 0);
        (*l).index as usize
    }
}
unsafe fn valid_index(h: &CommandHost, e: *const Exarg) -> i32 {
    unsafe {
        let s = stack(h, e, false);
        if s.is_null() {
            return 1;
        }
        let l = current_list(s);
        if !super::reovim_qf_list_valid(l) {
            return 1;
        }
        assert!((*l).index >= 0);
        let mut previous = 0;
        let mut total = 0;
        let mut i = 1usize;
        let mut item = (*l).first;
        // Unlike valid_size, the original index loop does not check got_int or count.
        while i <= (*l).index as usize && !item.is_null() {
            if (*item).valid != 0 {
                if (*e).cmdidx == h.ids[2] || (*e).cmdidx == h.ids[3] {
                    if (*item).buffer > 0 && (*item).buffer != previous {
                        total += 1;
                        previous = (*item).buffer;
                    }
                } else {
                    total += 1;
                }
            }
            i += 1;
            item = (*item).next;
        }
        if total == 0 { 1 } else { total }
    }
}
unsafe fn get(h: &CommandHost, quick: bool, w: *mut c_void, what: *const Value, ret: *mut Value) {
    unsafe {
        let v = &*owner(h).values;
        if (*what).kind == 0 {
            let list = value::reovim_tv_list_alloc_ret(v, ret, -3);
            if quick || !w.is_null() {
                properties::reovim_qf_export_errors(ptr::null_mut(), w, -1, 0, list, control(h));
            }
        } else {
            value::reovim_tv_dict_alloc_ret(v, ret);
            if quick || !w.is_null() {
                if (*what).kind == 5 {
                    let d = (*what).data.dict;
                    if !d.is_null() {
                        properties::reovim_qf_query_properties(w, d, (*ret).data.dict, control(h));
                    }
                } else {
                    command_error(1, ptr::null());
                }
            }
        }
    }
}
unsafe fn set(h: &CommandHost, w: *mut c_void, args: *mut Value, ret: *mut Value) {
    unsafe {
        (*ret).data.number = -1;
        if (*args).kind != 4 {
            command_error(2, ptr::null());
            return;
        }
        if *h.recursive != 0 {
            command_error(3, ptr::null());
            return;
        }
        let mut action = b' ';
        let mut title = ptr::null();
        let mut what = ptr::null_mut();
        let a = args.add(1);
        if (*a).kind != 0 {
            if (*a).kind != 2 {
                command_error(4, ptr::null());
                return;
            }
            let act = ((*h.buffer).string)(a);
            if matches!(*act, b'a' | b'r' | b'u' | b' ' | b'f') && *act.add(1) == 0 {
                action = *act;
            } else {
                command_error(5, act);
                return;
            }
            let q = args.add(2);
            if (*q).kind != 0 {
                if (*q).kind == 2 {
                    title = ((*h.buffer).string)(q);
                    if title.is_null() {
                        return;
                    }
                } else if (*q).kind == 5 && !(*q).data.dict.is_null() {
                    what = (*q).data.dict;
                } else {
                    command_error(1, ptr::null());
                    return;
                }
            }
        }
        if title.is_null() {
            title = if w.is_null() {
                c":setqflist()".as_ptr().cast()
            } else {
                c":setloclist()".as_ptr().cast()
            };
        }
        *h.recursive += 1;
        if lifecycle::reovim_qf_set_errors(
            w,
            (*args).data.list,
            i32::from(action),
            title.cast_mut(),
            what,
            lifecycle(h),
        ) == 1
        {
            (*ret).data.number = 0;
        }
        *h.recursive -= 1;
    }
}
unsafe fn get_location(h: &CommandHost, args: *mut Value, ret: *mut Value) {
    unsafe {
        let w = window::reovim_find_win_by_nr_or_id(args, (*control(h).flow).windows);
        get(h, false, w, args.add(1), ret);
    }
}
unsafe fn get_quick(h: &CommandHost, args: *mut Value, ret: *mut Value) {
    unsafe { get(h, true, ptr::null_mut(), args, ret) }
}
unsafe fn set_location(h: &CommandHost, args: *mut Value, ret: *mut Value) {
    unsafe {
        (*ret).data.number = -1;
        let w = window::reovim_find_win_by_nr_or_id(args, (*control(h).flow).windows);
        if !w.is_null() {
            set(h, w, args.add(1), ret);
        }
    }
}
unsafe fn set_quick(h: &CommandHost, args: *mut Value, ret: *mut Value) {
    unsafe { set(h, ptr::null_mut(), args, ret) }
}
unsafe fn busy(h: &CommandHost) {
    unsafe {
        let o = owner(h);
        if *o.busy != 0 {
            let n = i64::from(*o.busy);
            crate::message::semsg_bytes(format!("quickfix_busy not zero on exit: {n}").as_bytes());
            if o.abort_on_internal {
                std::process::abort();
            }
        }
    }
}
unsafe fn option(h: &CommandHost, _args: *mut c_void) -> *const u8 {
    unsafe {
        if crate::options::reovim_option_set_callback_func(
            *h.text_function,
            (*lifecycle(h)).callback,
            (*(*control(h).flow).parser).options,
        ) == 0
        {
            h.invalid
        } else {
            ptr::null()
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn initialize(
    h: &CommandHost,
    w: *mut c_void,
    file: *const u8,
    format: *mut u8,
    new: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    unsafe {
        let s = if w.is_null() {
            *owner(h).global
        } else {
            lifecycle::reovim_qf_location(w, lifecycle(h))
        };
        assert!(!s.is_null());
        control::reovim_qf_initialize(
            s,
            (*s).current,
            file,
            *(*(*control(h).flow).windows).current_buf,
            ptr::null_mut(),
            format,
            new != 0,
            0,
            0,
            title,
            encoding,
            control(h),
        )
    }
}
unsafe fn title(h: &CommandHost, cmd: *const u8) -> *mut u8 {
    unsafe {
        let n = (*(*control(h).flow).input).io_size;
        if n != 0 {
            *h.title = b':';
            let mut i = 1;
            while i + 1 < n && *cmd.add(i - 1) != 0 {
                *h.title.add(i) = *cmd.add(i - 1);
                i += 1;
            }
            *h.title.add(i.min(n - 1)) = 0;
        }
        h.title
    }
}
unsafe fn bottom(h: &CommandHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let w = properties::reovim_qf_find_window(s, control(h));
        if !w.is_null() {
            let wh = &*(*control(h).flow).windows;
            let b = *field::<*mut c_void>(w, wh.win_buffer);
            let n = (*field::<crate::storage::memline::Lines>(
                b,
                (*(*(*control(h).flow).input).memline).lines_offset,
            ))
            .count;
            if (*field::<value::mbyte::Position>(w, wh.win_cursor)).line != n {
                buffer::reovim_qf_buffer_goto(w, n, h.buffer);
            }
        }
    }
}
unsafe fn close(h: &CommandHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, false);
        if s.is_null() {
            return;
        }
        let w = properties::reovim_qf_find_window(s, control(h));
        if !w.is_null() {
            window::reovim_win_close(w, false, false, (*control(h).flow).windows);
        }
    }
}
unsafe fn cwindow(h: &CommandHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let l = current_list(s);
        let w = properties::reovim_qf_find_window(s, control(h));
        if super::reovim_qf_stack_empty(s) || (*l).none_valid || super::reovim_qf_list_empty(l) {
            if !w.is_null() {
                close(h, e);
            }
        } else if w.is_null() {
            super::open::reovim_qf_open_native(e);
        }
    }
}
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$func:ident)=>{
 /// # Safety
 /// Native arguments and owner state obey the corresponding Quickfix command contract.
 #[unsafe(no_mangle)]#[allow(clippy::too_many_arguments)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const CommandHost)->$ret{unsafe{$func(&*host,$($arg),*)}}
};}
export!(reovim_qf_command_stack,(e:*const Exarg,print:bool)->*mut Stack,stack);
export!(reovim_qf_command_allocate,(e:*const Exarg,w:*mut *mut c_void)->*mut Stack,allocate);
export!(reovim_qf_command_size,(e:*const Exarg)->usize,size);
export!(reovim_qf_command_valid_size,(e:*const Exarg)->usize,valid_size);
export!(reovim_qf_command_index,(e:*const Exarg)->usize,index);
export!(reovim_qf_command_valid_index,(e:*const Exarg)->i32,valid_index);
export!(reovim_qf_command_get,(quick:bool,w:*mut c_void,what:*const Value,ret:*mut Value)->(),get);
export!(reovim_qf_command_set,(w:*mut c_void,args:*mut Value,ret:*mut Value)->(),set);
export!(reovim_qf_command_get_location,(args:*mut Value,ret:*mut Value)->(),get_location);
export!(reovim_qf_command_get_quick,(args:*mut Value,ret:*mut Value)->(),get_quick);
export!(reovim_qf_command_set_location,(args:*mut Value,ret:*mut Value)->(),set_location);
export!(reovim_qf_command_set_quick,(args:*mut Value,ret:*mut Value)->(),set_quick);
export!(reovim_qf_command_busy,()->(),busy);
export!(reovim_qf_command_option,(args:*mut c_void)->*const u8,option);
export!(reovim_qf_command_initialize,(w:*mut c_void,file:*const u8,format:*mut u8,new:i32,title:*const u8,encoding:*mut u8)->i32,initialize);
export!(reovim_qf_command_title,(cmd:*const u8)->*mut u8,title);
export!(reovim_qf_command_bottom,(e:*mut Exarg)->(),bottom);
export!(reovim_qf_command_close,(e:*mut Exarg)->(),close);
export!(reovim_qf_command_window,(e:*mut Exarg)->(),cwindow);
/// # Safety
/// Output has capacity usize slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_command_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let r = [
        size_of::<CommandHost>(),
        align_of::<CommandHost>(),
        offset_of!(CommandHost, buffer),
        offset_of!(CommandHost, lookup),
        offset_of!(CommandHost, ids),
        offset_of!(CommandHost, recursive),
        offset_of!(CommandHost, title),
        offset_of!(CommandHost, text_function),
        offset_of!(CommandHost, invalid),
        size_of::<Exarg>(),
        align_of::<Exarg>(),
        offset_of!(Exarg, cmdidx),
    ];
    if capacity >= r.len() {
        unsafe {
            ptr::copy_nonoverlapping(r.as_ptr(), out, r.len());
        }
    }
    r.len()
}
