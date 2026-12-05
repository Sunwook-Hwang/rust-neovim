//! Autocommand storage owns reference release and stable deferred compaction.
use crate::{
    garray::{ArrayHost, string_len},
    maps::{self, Map},
    script::api_object::ApiString,
    value::abi_types::{Command, Commands},
};
use core::ptr;
/// Drops one reference to `pat` and frees it with its text and cached name
/// when none remain.
pub(super) unsafe fn unref_pattern(pat: *mut crate::value::abi_types::Pattern) {
    unsafe {
        (*pat).refs -= 1;
        if (*pat).refs == 0 {
            (*ARRAYS).free((*pat).pattern.cast());
            (*pat).pattern = ptr::null_mut();
            (*ARRAYS).free((*pat).name.cast());
            (*pat).name = ptr::null_mut();
            // Non-null `(*pat).regex` pointers are refcounted in `registration::INTERNED_REGEX`.
            super::registration::release_interned_regex((*pat).regex);
            (*pat).regex = ptr::null_mut();
            (*ARRAYS).free(pat.cast());
        }
    }
}

pub(super) unsafe fn release(ac: *mut Command) {
    unsafe {
        let pat = (*ac).pattern;
        if !pat.is_null() {
            unref_pattern(pat);
        }
        (*ac).pattern = ptr::null_mut();
        if !(*ac).command.is_null() {
            (*ARRAYS).free((*ac).command.cast());
            (*ac).command = ptr::null_mut();
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(ptr::addr_of_mut!((*ac).callback));
        }
        (*ARRAYS).free((*ac).desc.cast());
        (*ac).desc = ptr::null_mut();
        if (*ac).id > 0 {
            DEAD_IDS.with_borrow_mut(|ids| ids.insert((*ac).id));
        }
        *NEED_CLEAN = true;
    }
}
thread_local! {
    /// Ids of released commands that upstream would still keep as dead slots until the next
    /// `au_cleanup()`. `nvim_del_autocmd` compacts its dead slots at once, and upstream's
    /// `autocmd_delete_id` still reports success for a dead slot, so the id is remembered
    /// here until `cleanup` runs.
    static DEAD_IDS: core::cell::RefCell<std::collections::HashSet<i64>> =
        core::cell::RefCell::new(std::collections::HashSet::new());
}
unsafe fn destroy(commands: *mut Commands) {
    unsafe {
        (*ARRAYS).free((*commands).items.cast());
        (*commands).items = ptr::null_mut();
        (*commands).size = 0;
        (*commands).capacity = 0;
    }
}
pub(super) unsafe fn cleanup() {
    unsafe {
        if *BUSY || !*NEED_CLEAN {
            return;
        }
        for event in 0..COUNT {
            let commands = COMMANDS.add(event as usize);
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
                destroy(commands);
            } else {
                (*commands).size = size;
            }
        }
        DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
        *NEED_CLEAN = false;
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Host and editor-owned storage obey the Native autocommand lifetime contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty,)* _h:*const core::ffi::c_void) -> $ret {
            unsafe { ($body)() }
        }
    };
}
export!(reovim_autocmd_release, (ac:*mut Command) -> (),|| release(ac));
export!(reovim_autocmd_cleanup, () -> (), cleanup);
export!(reovim_autocmd_commands, (event:i32) -> *mut Commands,|| COMMANDS.add(event as usize));
export!(reovim_autocmd_delete_group_event, (event:i32,group:i32) -> (),|| {
    let mut released = false;
    if event < 0 {
        for ev in 0..COUNT {
            let commands = COMMANDS.add(ev as usize);
            let size = (*commands).size;
            if size == 0 {
                continue;
            }
            let mut i = 0;
            while i < size {
                let ac = (*commands).items.add(i);
                if !(*ac).pattern.is_null() && (*(*ac).pattern).group == group {
                    release(ac);
                    released = true;
                }
                i += 1;
            }
        }
    } else {
        let commands = COMMANDS.add(event as usize);
        let mut i = 0;
        while i < (*commands).size {
            let ac = (*commands).items.add(i);
            if !(*ac).pattern.is_null() && (*(*ac).pattern).group == group {
                release(ac);
                released = true;
            }
            i += 1;
        }
    }
    if released {
        cleanup();
    }
    super::registration::maybe_dump_stats();
});
export!(reovim_autocmd_delete_id, (id:i64) -> bool,|| {
    debug_assert!(id>0);
    // Same result as upstream's scan, which also counts a dead slot with this id. Unless an
    // autocommand is running, dead slots are compacted here instead of left for the next
    // `au_cleanup()`, so later scans (`nvim_get_autocmds`, the next delete) do not walk them.
    // An event whose slots are all dead keeps one: upstream's list stays non-empty until
    // `au_cleanup()`, and `size == 0` decides whether dispatch (which runs that cleanup) and
    // `has_event` see the event.
    let mut success=DEAD_IDS.with_borrow(|ids| ids.contains(&id));
    let compact=!*BUSY;
    for event in 0..COUNT {
        let commands=COMMANDS.add(event as usize);
        let mut kept=0;
        let mut first_dead=None;
        for i in 0..(*commands).size {
            let ac=(*commands).items.add(i);
            if (*ac).id==id { release(ac);success=true; }
            if !compact { continue; }
            if (*ac).pattern.is_null() {
                first_dead.get_or_insert(i);
            } else {
                if kept!=i { ptr::copy(ac,(*commands).items.add(kept),1); }
                kept+=1;
            }
        }
        if compact {
            if let (0,Some(dead))=(kept,first_dead) {
                if dead!=0 { ptr::copy((*commands).items.add(dead),(*commands).items,1); }
                kept=1;
            }
            (*commands).size=kept;
        }
    }
    success
});
export!(reovim_autocmd_handler_string, (ac:*mut Command) -> *mut u8,|| {
    if (*ac).command.is_null() {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_to_string(ptr::addr_of_mut!((*ac).callback),ptr::null_mut())
    } else {
        let length=string_len((*ac).command)+1;
        let result=(*ARRAYS).alloc(length).cast::<u8>();
        ptr::copy_nonoverlapping((*ac).command,result,length);
        result
    }
});
export!(reovim_autocmd_free_all, () -> (),|| {
    for event in 0..COUNT {
        let commands=COMMANDS.add(event as usize);
        let mut i=0;
        while i<(*commands).size { release((*commands).items.add(i));i+=1; }
        destroy(commands);
        *NEED_CLEAN=false;
    }
    DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
    for i in 0..(*NAMES).set.hash.keys {
        let name=(*NAMES).set.keys.cast::<ApiString>().add(i as usize);
        (*ARRAYS).free((*name).data.cast());
    }
    maps::reovim_map_destroy(NAMES,ARRAYS);
    for i in 0..(*IDS).set.hash.keys {
        let name=(*IDS).values.cast::<ApiString>().add(i as usize);
        (*ARRAYS).free((*name).data.cast());
    }
    maps::reovim_map_destroy(IDS,ARRAYS);
    super::registration::free_interned_regexes();
});
/// # Safety
/// Output has room for `capacity` layout values.
pub unsafe extern "C" fn reovim_autocmd_registry_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let values = [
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

// Compile-time values that replaced `RegistryHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&autocmds`
pub(crate) const COMMANDS: *mut Commands = (&raw mut crate::autocmd::retired::autocmds).cast();
/// `NUM_EVENTS`
pub(crate) const COUNT: i32 = crate::autocmd::retired::NUM_EVENTS as i32;
/// `&autocmd_busy`
pub(crate) const BUSY: *const bool =
    (&raw const crate::startup::globals_retired::autocmd_busy).cast();
/// `&au_need_clean`
pub(crate) const NEED_CLEAN: *mut bool = &raw mut crate::autocmd::retired::au_need_clean;
/// `&reovim_array_host`
pub(crate) const ARRAYS: *const ArrayHost =
    &raw const crate::foundations::garray_retired::reovim_array_host;
/// `&map_augroup_name_to_id`
pub(crate) const NAMES: *mut Map = &raw mut crate::autocmd::retired::map_augroup_name_to_id;
/// `&map_augroup_id_to_name`
pub(crate) const IDS: *mut Map = &raw mut crate::autocmd::retired::map_augroup_id_to_name;
