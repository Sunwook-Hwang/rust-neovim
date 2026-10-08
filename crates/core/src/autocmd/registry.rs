//! Autocommand storage owns reference release and stable deferred compaction.
use crate::{
    api::autocmd::{Command, Commands},
    decoration::ApiString,
    garray::{ArrayHost, string_len},
    maps::{self, Map},
    value::expression::{self, ExpressionHost},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct RegistryHost {
    pub commands: *mut Commands,
    pub count: i32,
    pub busy: *const bool,
    pub need_clean: *mut bool,
    pub arrays: *const ArrayHost,
    pub expression: *const ExpressionHost,
    pub free_regex: unsafe extern "C-unwind" fn(*mut c_void),
    pub names: *mut Map,
    pub ids: *mut Map,
}
pub(super) unsafe fn release(h: &RegistryHost, ac: *mut Command) {
    unsafe {
        let pat = (*ac).pattern;
        if !pat.is_null() {
            (*pat).refs -= 1;
            if (*pat).refs == 0 {
                ((*h.arrays).free)((*pat).pattern.cast());
                (*pat).pattern = ptr::null_mut();
                (h.free_regex)((*pat).regex);
                ((*h.arrays).free)(pat.cast());
            }
        }
        (*ac).pattern = ptr::null_mut();
        if !(*ac).command.is_null() {
            ((*h.arrays).free)((*ac).command.cast());
            (*ac).command = ptr::null_mut();
        } else {
            expression::reovim_callback_free(h.expression, ptr::addr_of_mut!((*ac).callback));
        }
        ((*h.arrays).free)((*ac).desc.cast());
        (*ac).desc = ptr::null_mut();
        *h.need_clean = true;
    }
}
unsafe fn destroy(h: &RegistryHost, commands: *mut Commands) {
    unsafe {
        ((*h.arrays).free)((*commands).items.cast());
        (*commands).items = ptr::null_mut();
        (*commands).size = 0;
        (*commands).capacity = 0;
    }
}
pub(super) unsafe fn cleanup(h: &RegistryHost) {
    unsafe {
        if *h.busy || !*h.need_clean {
            return;
        }
        for event in 0..h.count {
            let commands = h.commands.add(event as usize);
            let mut size = 0;
            for i in 0..(*commands).size {
                let ac = (*commands).items.add(i);
                // Dead slots own no remaining values. Only surviving slots enter
                // the stable live prefix; this loop invokes no editor callbacks.
                if !(*ac).pattern.is_null() {
                    if size != i {
                        ptr::copy(ac, (*commands).items.add(size), 1);
                    }
                    size += 1;
                }
            }
            if size == 0 {
                destroy(h, commands);
            } else {
                (*commands).size = size;
            }
        }
        *h.need_clean = false;
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Host and editor-owned storage obey the Native autocommand lifetime contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty,)* host:*const RegistryHost) -> $ret {
            unsafe { ($body)(&*host) }
        }
    };
}
export!(reovim_autocmd_release, (ac:*mut Command) -> (), |h| release(h,ac));
export!(reovim_autocmd_cleanup, () -> (), cleanup);
export!(reovim_autocmd_commands, (event:i32) -> *mut Commands, |h:&RegistryHost| h.commands.add(event as usize));
export!(reovim_autocmd_delete_group_event, (event:i32,group:i32) -> (), |h:&RegistryHost| {
    let commands=h.commands.add(event as usize);
    let mut i=0;
    while i<(*commands).size {
        let ac=(*commands).items.add(i);
        if !(*ac).pattern.is_null() && (*(*ac).pattern).group==group { release(h,ac); }
        i+=1;
    }
    cleanup(h);
});
export!(reovim_autocmd_delete_id, (id:i64) -> bool, |h:&RegistryHost| {
    debug_assert!(id>0);
    let mut success=false;
    for event in 0..h.count {
        let commands=h.commands.add(event as usize);
        let mut i=0;
        while i<(*commands).size {
            let ac=(*commands).items.add(i);
            if (*ac).id==id { release(h,ac);success=true; }
            i+=1;
        }
    }
    success
});
export!(reovim_autocmd_handler_string, (ac:*mut Command) -> *mut u8, |h:&RegistryHost| {
    if (*ac).command.is_null() {
        expression::reovim_callback_to_string(h.expression,ptr::addr_of_mut!((*ac).callback),ptr::null_mut())
    } else {
        let length=string_len((*ac).command)+1;
        let result=((*h.arrays).alloc)(length).cast::<u8>();
        ptr::copy_nonoverlapping((*ac).command,result,length);
        result
    }
});
export!(reovim_autocmd_free_all, () -> (), |h:&RegistryHost| {
    for event in 0..h.count {
        let commands=h.commands.add(event as usize);
        let mut i=0;
        while i<(*commands).size { release(h,(*commands).items.add(i));i+=1; }
        destroy(h,commands);
        *h.need_clean=false;
    }
    for i in 0..(*h.names).set.hash.keys {
        let name=(*h.names).set.keys.cast::<ApiString>().add(i as usize);
        ((*h.arrays).free)((*name).data.cast());
    }
    maps::reovim_map_destroy(h.names,h.arrays);
    for i in 0..(*h.ids).set.hash.keys {
        let name=(*h.ids).values.cast::<ApiString>().add(i as usize);
        ((*h.arrays).free)((*name).data.cast());
    }
    maps::reovim_map_destroy(h.ids,h.arrays);
});
/// # Safety
/// Output has room for `capacity` layout values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_autocmd_registry_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let values = [
        size_of::<RegistryHost>(),
        align_of::<RegistryHost>(),
        offset_of!(RegistryHost, commands),
        offset_of!(RegistryHost, count),
        offset_of!(RegistryHost, busy),
        offset_of!(RegistryHost, need_clean),
        offset_of!(RegistryHost, arrays),
        offset_of!(RegistryHost, expression),
        offset_of!(RegistryHost, free_regex),
        offset_of!(RegistryHost, names),
        offset_of!(RegistryHost, ids),
        size_of::<Command>(),
        align_of::<Command>(),
        offset_of!(Command, pattern),
        offset_of!(Command, id),
        offset_of!(Command, desc),
        offset_of!(Command, command),
        offset_of!(Command, callback),
        offset_of!(Command, script),
        offset_of!(Command, once),
        offset_of!(Command, nested),
        size_of::<Commands>(),
        align_of::<Commands>(),
        offset_of!(Commands, size),
        offset_of!(Commands, capacity),
        offset_of!(Commands, items),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
