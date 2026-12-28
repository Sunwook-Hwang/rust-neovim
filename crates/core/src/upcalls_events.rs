//! Link-time upcall declarations into the parallel sibling crate `reovim-events`
//! (`autocmd`, `event`). Compile-time signature checks live in `upcall_checks_events.rs`.

use crate::allocation::Arena;
use crate::script::api_object::{
    ApiArray as Array, ApiDict, ApiError as Error, ApiObject, ApiString,
};
use crate::value::{
    Callback,
    abi_types::{
        AutoCommandSave, CallbackReader as Reader, ChannelFacts, Commands, Exarg, JobRequest,
    },
    owned::OwnedDict,
};
use core::ffi::c_void;
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::terminal_id::TerminalId;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut};

#[cfg(not(test))]
unsafe extern "Rust" {
    /// Makes `buffer` the terminal of the job behind the channel, when that is there.
    pub safe fn reovim_upcall_ev_ch_terminal_alloc_native(buffer: LiveBufferMut<'_>, channel: u64);
    pub safe fn reovim_upcall_ev_ac_augroup_exists(name: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_ev_ac_do_doautocmd(
        arg: &core::ffi::CStr,
        message: bool,
        did: Option<&mut bool>,
    ) -> i32;
    /// Opens the channel of the standard input and output.
    pub safe fn reovim_upcall_ev_ch_from_stdio_native(
        rpc_mode: bool,
        out: Reader,
    ) -> Result<u64, &'static core::ffi::CStr>;
    /// Opens a channel to the server at `address`, within `timeout` milliseconds.
    pub safe fn reovim_upcall_ev_ch_connect(
        tcp: bool,
        address: &core::ffi::CStr,
        rpc: bool,
        on_output: Reader,
        timeout: i32,
    ) -> Result<u64, &'static core::ffi::CStr>;
    /// Counts a reference to the channel `id`. False when there is none.
    pub safe fn reovim_upcall_ev_ch_incref_native(id: u64) -> bool;
    /// Gives a reference back. The channel goes in an event after the last one.
    pub safe fn reovim_upcall_ev_ch_decref_native(id: u64);
    pub safe fn reovim_upcall_ev_ch_facts(id: u64) -> Option<ChannelFacts>;
    /// Shows `visit` each callback and dictionary of all channels.
    pub safe fn reovim_upcall_ev_ch_for_each_callback(
        visit: &mut dyn FnMut(&Callback, Option<&OwnedDict>),
    );
    /// Opens a channel for a terminal without a job, whose keys go to the Lua function `callback`.
    pub safe fn reovim_upcall_ev_ch_open_internal(callback: i32) -> u64;
    /// The Lua function for the keys of the terminal of an internal channel.
    pub safe fn reovim_upcall_ev_ch_internal_input(id: u64) -> Option<i32>;
    pub safe fn reovim_upcall_ev_ch_set_terminal(id: u64, term: TerminalId);
    /// The terminal of an internal channel closes.
    pub safe fn reovim_upcall_ev_ch_terminal_closed(id: u64);
    /// An RPC channel of the standard streams ends the editor or not. False without the channel.
    pub safe fn reovim_upcall_ev_ch_set_detach(id: u64, detach: bool) -> bool;
    pub safe fn reovim_upcall_ev_ch_close_native(
        id: u64,
        part: i32,
    ) -> Result<(), &'static core::ffi::CStr>;
    /// Tells the autocommands of the new channel.
    pub safe fn reovim_upcall_ev_ch_create_event_native(id: u64);
    /// Writes `bytes`, and says how many went out.
    pub safe fn reovim_upcall_ev_ch_send_native(
        id: u64,
        bytes: &[u8],
    ) -> Result<usize, &'static core::ffi::CStr>;
    /// Starts a job. `Err` has the result of `jobstart()`, after the error message.
    pub safe fn reovim_upcall_ev_ch_job_start_native(request: JobRequest) -> Result<u64, i64>;
    pub safe fn reovim_autocmd_fire(request: AutoEvent<'_>) -> bool;
    pub safe fn reovim_autocmd_fire_command(
        request: AutoEvent<'_>,
        command: Option<&Exarg>,
    ) -> bool;
    pub safe fn reovim_upcall_ev_ac_au_get_autocmds_for_event(event: i32) -> *mut Commands;
    pub safe fn reovim_autocmd_fire_status(request: AutoEvent<'_>, status: &mut i32) -> bool;
    pub safe fn reovim_autocmd_fire_group(
        request: AutoEvent<'_>,
        group: i32,
        data: Option<&ApiObject>,
    ) -> bool;
}

#[cfg(not(test))]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_ev_ac_autocmd_init();
    pub fn reovim_upcall_ev_ac_autocmd_free_all_mem();
    pub safe fn reovim_upcall_ev_ac_aucmd_del_for_event_and_group(event: i32, group: i32);
    pub safe fn reovim_upcall_ev_ac_aubuflocal_remove(buffer: BufferNumber);
    pub fn reovim_upcall_ev_ac_augroup_add(name: *const u8) -> i32;
    pub fn reovim_upcall_ev_ac_augroup_del(name: *const u8, stupid_legacy_mode: bool);
    pub fn reovim_upcall_ev_ac_augroup_find(name: *const u8) -> i32;
    pub safe fn reovim_upcall_ev_ac_augroup_name(group: i32) -> *mut u8;
    pub safe fn reovim_upcall_ev_ac_free_all_autocmds();
    pub safe fn reovim_upcall_ev_ac_is_aucmd_win(win: *mut c_void) -> bool;
    pub fn reovim_upcall_ev_ac_event_name2nr(start: *const u8, end: *mut *mut u8) -> i32;
    pub fn reovim_upcall_ev_ac_event_name2nr_str(str: ApiString) -> i32;
    pub safe fn reovim_upcall_ev_ac_event_nr2name(event: i32) -> *const u8;
    pub fn reovim_upcall_ev_ac_event_ignored(event: i32, ei: *mut u8) -> bool;
    pub fn reovim_upcall_ev_ac_check_ei(ei: *mut u8) -> i32;
    pub fn reovim_upcall_ev_ac_do_all_autocmd_events(
        pat: *const u8,
        once: bool,
        nested: i32,
        cmd: *const u8,
        del: bool,
        group: i32,
    );
    pub fn reovim_upcall_ev_ac_do_autocmd_event(
        event: i32,
        pat: *const u8,
        once: bool,
        nested: i32,
        cmd: *const u8,
        del: bool,
        group: i32,
    ) -> i32;
    pub fn reovim_upcall_ev_ac_autocmd_register(
        id: i64,
        event: i32,
        pat: *const u8,
        patlen: i32,
        group: i32,
        once: bool,
        nested: bool,
        desc: *const u8,
        handler_cmd: *const u8,
        handler_fn: *mut Callback,
    ) -> i32;
    /// Makes `buf` the current buffer, in a window that shows it or in a temporary one.
    pub safe fn reovim_upcall_ev_ac_aucmd_prepbuf(aco: &mut AutoCommandSave, buf: LiveBuffer<'_>);
    /// Goes back to what [`reovim_upcall_ev_ac_aucmd_prepbuf`] left.
    pub safe fn reovim_upcall_ev_ac_aucmd_restbuf(aco: &mut AutoCommandSave);
    pub fn reovim_upcall_ev_ac_aucmd_defer(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        group: i32,
        buf: *mut c_void,
        eap: *mut c_void,
        data: *mut ApiObject,
    );
    pub safe fn reovim_upcall_ev_ac_has_event(event: i32) -> bool;
    pub safe fn reovim_upcall_ev_ac_trigger_cursorhold() -> bool;
    pub safe fn reovim_upcall_ev_ac_block_autocmds();
    pub safe fn reovim_upcall_ev_ac_unblock_autocmds();
    pub safe fn reovim_upcall_ev_ac_is_autocmd_blocked() -> bool;
    pub fn reovim_upcall_ev_ac_autocmd_supported(event: *const u8) -> bool;
    pub fn reovim_upcall_ev_ac_au_exists(arg: *const u8) -> bool;
    pub fn reovim_upcall_ev_ac_aupat_get_buflocal_nr(pat: *const u8, patlen: i32) -> i32;
    pub fn reovim_upcall_ev_ac_aupat_normalize_buflocal_pat(
        dest: *mut u8,
        pat: *const u8,
        patlen: i32,
        buflocal_nr: i32,
    );
    pub fn reovim_upcall_ev_ac_autocmd_delete_event(group: i32, event: i32, pat: *const u8) -> i32;
    pub safe fn reovim_upcall_ev_ac_autocmd_delete_id(id: i64) -> bool;
    pub safe fn reovim_upcall_ev_ac_may_trigger_vim_suspend_resume(suspend: bool);
    pub safe fn reovim_upcall_ev_ac_do_autocmd_uienter(chanid: u64, attached: bool);
    pub safe fn reovim_upcall_ev_ac_do_autocmd_focusgained(gained: bool);
    pub fn reovim_upcall_ev_ac_do_filetype_autocmd(buf: *mut c_void, force: bool) -> bool;
    pub fn reovim_upcall_ev_ac_do_termresponse_autocmd(sequence: ApiString);
    pub safe fn reovim_upcall_ev_ac_dump_fire_stats();

    // --- F4: event/{channel,rpc_channel} ---
    pub safe fn reovim_upcall_ev_ch_init();
    pub safe fn reovim_upcall_ev_ch_teardown();
    pub safe fn reovim_upcall_ev_ch_job_running_native(id: u64) -> bool;
    pub safe fn reovim_upcall_ev_ch_info_native(id: u64, arena: Option<&mut Arena>) -> ApiDict;
    pub safe fn reovim_upcall_ev_ch_all_info_native(arena: Option<&mut Arena>) -> Array;
    pub fn reovim_upcall_ev_rpc_send_event(id: u64, name: *const u8, args: Array) -> bool;
    pub fn reovim_upcall_ev_rpc_send_call(
        id: u64,
        method_name: *const u8,
        args: Array,
        result_mem: &mut Arena,
        err: &mut Error,
    ) -> ApiObject;
}

// The argument is lent here, so the Rust ABI is used.
#[cfg(not(test))]
unsafe extern "Rust" {
    /// Adds `events`, that start with a comma, to 'eventignore'. Gives the old value for
    /// [`reovim_upcall_ev_ac_au_event_restore`].
    pub safe fn reovim_upcall_ev_ac_au_event_disable(events: &core::ffi::CStr)
    -> std::ffi::CString;
    pub safe fn reovim_upcall_ev_ac_au_event_restore(old: &core::ffi::CStr);
    /// The channel takes over `info`.
    pub safe fn reovim_upcall_ev_rpc_set_client_info(
        id: u64,
        info: crate::script::api_own::ApiOwned<ApiDict>,
    );
    /// The text that the client of the channel gave for `key`.
    pub safe fn reovim_upcall_ev_rpc_get_client_info(
        id: u64,
        key: &[u8],
    ) -> Option<crate::allocation::HeapText>;
    /// `:augroup name`
    pub safe fn reovim_upcall_ev_ac_do_augroup(name: &core::ffi::CStr, delete: bool);
    /// `:autocmd`
    pub safe fn reovim_upcall_ev_ac_do_autocmd(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    );
    /// Sets what the argument of `:autocmd` or `:doautocmd` completes to. The result is the offset
    /// in `argument` of the command to run on the event.
    pub safe fn reovim_upcall_ev_ac_set_context_in_autocmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
        doautocmd: bool,
    ) -> Option<usize>;
}

#[cfg(test)]
pub use test_stubs::*;

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
unsafe extern "Rust" {
    /// Sends the notification `method` to channel `id`. `false` when there is no such channel.
    pub safe fn reovim_upcall_ev_rpc_notify(
        id: u64,
        method: &core::ffi::CStr,
        args: &[crate::event::packer::Item<'_>],
    ) -> bool;
    /// Writes `bytes` to a channel as they are. False when it is closed or refuses them.
    pub safe fn reovim_upcall_ev_rpc_write_raw(id: u64, bytes: std::rc::Rc<Vec<u8>>) -> bool;
    /// `has_autocmd()`: whether an autocommand of `event` is for the file `short` or for `buffer`.
    pub safe fn reovim_upcall_ev_ac_has_autocmd(
        event: i32,
        short: &core::ffi::CStr,
        buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool;
    pub safe fn reovim_upcall_ev_ac_expand_get_augroup_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
    ) -> *mut u8;
    pub safe fn reovim_upcall_ev_ac_expand_get_event_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
    ) -> *mut u8;
    /// The name of event `index` without the groups; with `window` only the events of a window.
    pub safe fn reovim_upcall_ev_ac_get_event_name_no_group(
        index: i32,
        window: bool,
    ) -> Option<&'static core::ffi::CStr>;
}

#[cfg(test)]
#[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
mod test_stubs {
    use super::*;
    use core::ptr;
    pub fn reovim_upcall_ev_ch_from_stdio_native(
        _: bool,
        _: Reader,
    ) -> Result<u64, &'static core::ffi::CStr> {
        Err(c"")
    }
    pub fn reovim_upcall_ev_ch_incref_native(_: u64) -> bool {
        false
    }
    pub fn reovim_upcall_ev_ch_decref_native(_: u64) {}
    pub fn reovim_upcall_ev_ch_facts(_: u64) -> Option<ChannelFacts> {
        None
    }
    pub fn reovim_upcall_ev_ch_for_each_callback(_: &mut dyn FnMut(&Callback, Option<&OwnedDict>)) {
    }
    pub fn reovim_upcall_ev_ch_open_internal(_: i32) -> u64 {
        0
    }
    pub fn reovim_upcall_ev_ch_internal_input(_: u64) -> Option<i32> {
        None
    }
    pub fn reovim_upcall_ev_ch_set_terminal(_: u64, _: TerminalId) {}
    pub fn reovim_upcall_ev_ch_terminal_closed(_: u64) {}
    pub fn reovim_upcall_ev_ch_set_detach(_: u64, _: bool) -> bool {
        false
    }
    pub fn reovim_upcall_ev_ch_close_native(
        _: u64,
        _: i32,
    ) -> Result<(), &'static core::ffi::CStr> {
        Ok(())
    }
    pub fn reovim_upcall_ev_ch_create_event_native(_: u64) {}
    pub fn reovim_upcall_ev_ch_send_native(
        _: u64,
        _: &[u8],
    ) -> Result<usize, &'static core::ffi::CStr> {
        Ok(0)
    }
    pub fn reovim_upcall_ev_ch_job_start_native(_: JobRequest) -> Result<u64, i64> {
        Err(0)
    }
    pub fn reovim_upcall_ev_ch_connect(
        _: bool,
        _: &core::ffi::CStr,
        _: bool,
        _: Reader,
        _: i32,
    ) -> Result<u64, &'static core::ffi::CStr> {
        Err(c"")
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_has_autocmd(
        _: i32,
        _: &core::ffi::CStr,
        _: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_event_disable(_: &core::ffi::CStr) -> std::ffi::CString {
        std::ffi::CString::default()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_event_restore(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_terminal_alloc_native(_: LiveBufferMut<'_>, _: u64) {}
    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire(_: AutoEvent<'_>) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_command(_: AutoEvent<'_>, _: Option<&Exarg>) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_status(_: AutoEvent<'_>, _: &mut i32) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_group(_: AutoEvent<'_>, _: i32, _: Option<&ApiObject>) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_set_client_info(
        _: u64,
        _: crate::script::api_own::ApiOwned<ApiDict>,
    ) {
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_get_client_info(
        _: u64,
        _: &[u8],
    ) -> Option<crate::allocation::HeapText> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_augroup(_: &core::ffi::CStr, _: bool) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_autocmd(_: &mut crate::value::ex_command::ExCommand<'_>) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_augroup_name(
        _: &reovim_base::expand::Expand,
        _: i32,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_event_name(
        _: &reovim_base::expand::Expand,
        _: i32,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_get_autocmds_for_event(_: i32) -> *mut Commands {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_get_event_name_no_group(
        _: i32,
        _: bool,
    ) -> Option<&'static core::ffi::CStr> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_doautocmd(
        _: &core::ffi::CStr,
        _: bool,
        _: Option<&mut bool>,
    ) -> i32 {
        1
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_exists(_: &core::ffi::CStr) -> bool {
        false
    }

    macro_rules! stub_zero {
        (safe: $($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            #[unsafe(no_mangle)]
            pub extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                // SAFETY: Return types are plain C POD / bool / pointers / unit.
                unsafe { core::mem::zeroed() }
            }
        )*};
        ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            #[unsafe(no_mangle)]
            pub unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                // SAFETY: Return types are plain C POD / bool / pointers / unit.
                unsafe { core::mem::zeroed() }
            }
        )*};
    }

    stub_zero! {
        reovim_upcall_ev_ac_autocmd_init();
        reovim_upcall_ev_ac_autocmd_free_all_mem();
        reovim_upcall_ev_ac_aucmd_del_for_event_and_group(i32, i32);
        reovim_upcall_ev_ac_augroup_add(*const u8) -> i32;
        reovim_upcall_ev_ac_augroup_del(*const u8, bool);
        reovim_upcall_ev_ac_augroup_find(*const u8) -> i32;
        reovim_upcall_ev_ac_event_name2nr(*const u8, *mut *mut u8) -> i32;
        reovim_upcall_ev_ac_event_name2nr_str(ApiString) -> i32;
        reovim_upcall_ev_ac_event_ignored(i32, *mut u8) -> bool;
        reovim_upcall_ev_ac_check_ei(*mut u8) -> i32;
        reovim_upcall_ev_ac_do_all_autocmd_events(*const u8, bool, i32, *const u8, bool, i32);
        reovim_upcall_ev_ac_do_autocmd_event(i32, *const u8, bool, i32, *const u8, bool, i32) -> i32;
        reovim_upcall_ev_ac_autocmd_register(i64, i32, *const u8, i32, i32, bool, bool, *const u8, *const u8, *mut Callback) -> i32;
        reovim_upcall_ev_ac_aucmd_defer(i32, *mut u8, *mut u8, i32, *mut c_void, *mut c_void, *mut ApiObject);
        reovim_upcall_ev_ac_autocmd_supported(*const u8) -> bool;
        reovim_upcall_ev_ac_au_exists(*const u8) -> bool;
        reovim_upcall_ev_ac_aupat_get_buflocal_nr(*const u8, i32) -> i32;
        reovim_upcall_ev_ac_aupat_normalize_buflocal_pat(*mut u8, *const u8, i32, i32);
        reovim_upcall_ev_ac_autocmd_delete_event(i32, i32, *const u8) -> i32;
        reovim_upcall_ev_ac_autocmd_delete_id(i64) -> bool;
        reovim_upcall_ev_ac_may_trigger_vim_suspend_resume(bool);
        reovim_upcall_ev_ac_do_autocmd_uienter(u64, bool);
        reovim_upcall_ev_ac_do_autocmd_focusgained(bool);
        reovim_upcall_ev_ac_do_filetype_autocmd(*mut c_void, bool) -> bool;
        reovim_upcall_ev_ac_do_termresponse_autocmd(ApiString);
        reovim_upcall_ev_ch_info_native(u64, Option<&mut Arena>) -> ApiDict;
        reovim_upcall_ev_ch_all_info_native(Option<&mut Arena>) -> Array;
        reovim_upcall_ev_rpc_send_event(u64, *const u8, Array) -> bool;
        reovim_upcall_ev_rpc_send_call(u64, *const u8, Array, &mut Arena, &mut Error) -> ApiObject;
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_notify(
        _: u64,
        _: &core::ffi::CStr,
        _: &[crate::event::packer::Item<'_>],
    ) -> bool {
        unreachable!("events is not linked")
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_set_context_in_autocmd(
        _: &reovim_base::expand::Expand,
        _: &core::ffi::CStr,
        _: bool,
    ) -> Option<usize> {
        None
    }

    stub_zero! {
        safe:
        reovim_upcall_ev_ac_aubuflocal_remove(BufferNumber);
        reovim_upcall_ev_ac_aucmd_prepbuf(&mut AutoCommandSave, LiveBuffer<'_>);
        reovim_upcall_ev_ac_aucmd_restbuf(&mut AutoCommandSave);
        reovim_upcall_ev_ac_is_aucmd_win(*mut c_void) -> bool;
        reovim_upcall_ev_ac_has_event(i32) -> bool;
        reovim_upcall_ev_ch_init();
        reovim_upcall_ev_ch_teardown();
        reovim_upcall_ev_ch_job_running_native(u64) -> bool;
        reovim_upcall_ev_ac_augroup_name(i32) -> *mut u8;
        reovim_upcall_ev_ac_free_all_autocmds();
        reovim_upcall_ev_ac_trigger_cursorhold() -> bool;
        reovim_upcall_ev_ac_block_autocmds();
        reovim_upcall_ev_ac_unblock_autocmds();
        reovim_upcall_ev_ac_event_nr2name(i32) -> *const u8;
        reovim_upcall_ev_ac_is_autocmd_blocked() -> bool;
        reovim_upcall_ev_ac_dump_fire_stats();
    }

    #[allow(dead_code)]
    const _: *const c_void = ptr::null();
}
