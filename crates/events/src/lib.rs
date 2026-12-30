//! Parallel sibling crate for event/autocmd subsystems (`autocmd`, `event`),
//! depending only on `reovim-base` + `reovim-state`.
#![allow(clippy::missing_safety_doc)]

pub(crate) use reovim_state::*;

pub mod autocmd;
pub mod event;

pub mod upcall_exports {
    use crate::autocmd::retired as ar;
    use crate::script::api_object::ApiObject;
    use crate::value::{
        Callback,
        abi_types::{AutoCommandSave, AutocmdFilter, AutocmdRequest, AutocmdRow},
    };
    use core::ffi::c_void;
    use reovim_base::autocmd_event::AutoEvent;
    use reovim_base::buffer_store::BufferNumber;
    use reovim_base::typed_refs::LiveBuffer;

    macro_rules! ac_export {
        (safe $up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[allow(clippy::too_many_arguments)]
            #[unsafe(export_name = stringify!($up))]
            pub extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
        (rust $up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[unsafe(export_name = stringify!($up))]
            pub fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
}

    ac_export!(safe reovim_upcall_ev_ac_autocmd_init, ar::autocmd_init, ());
    ac_export!(
        safe reovim_upcall_ev_ac_autocmd_free_all_mem,
        ar::autocmd_free_all_mem,
        ()
    );
    ac_export!(safe reovim_upcall_ev_ac_aucmd_del_for_event_and_group, ar::aucmd_del_for_event_and_group, (event: i32, group: i32));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_rows(
        event: i32,
        filter: AutocmdFilter<'_>,
        arena: Option<&mut Arena>,
    ) -> Vec<AutocmdRow> {
        crate::autocmd::registry::rows(event, filter, arena)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_all_call_lua(event: i32) -> bool {
        crate::autocmd::registry::all_call_lua(event)
    }
    ac_export!(safe reovim_upcall_ev_ac_aubuflocal_remove, crate::autocmd::registration::reovim_autocmd_remove_buffer, (buffer: BufferNumber));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_add(name: &[u8]) -> i32 {
        crate::autocmd::groups::add_bytes(name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_del(
        name: Option<&core::ffi::CStr>,
        stupid_legacy_mode: bool,
    ) {
        crate::autocmd::groups::delete_group(name, stupid_legacy_mode);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_find(name: &[u8]) -> i32 {
        crate::autocmd::groups::find_bytes(name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_name(group: i32) -> Option<std::ffi::CString> {
        crate::autocmd::groups::shown_name(group)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_augroup_exists(name: &core::ffi::CStr) -> bool {
        crate::autocmd::groups::group_exists(name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_augroup(name: &core::ffi::CStr, delete: bool) {
        crate::autocmd::commands::group(name, delete);
    }
    ac_export!(
        safe reovim_upcall_ev_ac_free_all_autocmds,
        ar::free_all_autocmds,
        ()
    );
    ac_export!(safe reovim_upcall_ev_ac_is_aucmd_win, crate::autocmd::context::is_aucmd_win, (win: *mut c_void) -> bool);
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_event_name2nr_str(name: &[u8]) -> i32 {
        crate::autocmd::lookup_event(name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_event_nr2name(event: i32) -> &'static core::ffi::CStr {
        crate::autocmd::event_name(event)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_event_ignored(event: i32, ei: &core::ffi::CStr) -> bool {
        crate::autocmd::event_ignored(event, ei)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_check_ei(ei: &core::ffi::CStr, is_local: bool) -> bool {
        crate::autocmd::check_eventignore(ei.to_bytes(), is_local)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_event_disable(events: &core::ffi::CStr) -> std::ffi::CString {
        crate::autocmd::dispatch::disable_events(events)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_event_restore(old: &core::ffi::CStr) {
        crate::autocmd::dispatch::restore_events(old);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_autocmd(command: &mut crate::value::ex_command::ExCommand<'_>) {
        crate::autocmd::commands::reovim_autocmd_command(command);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_autocmd_register(request: AutocmdRequest<'_>) -> bool {
        crate::autocmd::registration::register(&request)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_doautocmd(
        arg: &core::ffi::CStr,
        message: bool,
        did: Option<&mut bool>,
    ) -> i32 {
        crate::autocmd::dispatch::reovim_autocmd_do(arg, message, did)
    }
    ac_export!(rust reovim_upcall_ev_ac_aucmd_prepbuf, crate::autocmd::context::aucmd_prepbuf, (aco: &mut AutoCommandSave, buf: LiveBuffer<'_>));
    ac_export!(safe reovim_upcall_ev_ac_aucmd_restbuf, crate::autocmd::context::aucmd_restbuf, (aco: &mut AutoCommandSave));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_aucmd_defer(
        event: i32,
        name: &core::ffi::CStr,
        buffer: BufferNumber,
        data: crate::script::api_own::OwnedObject,
    ) {
        crate::autocmd::context::defer(crate::autocmd::context::Deferred {
            event,
            name: Some(name.to_owned()),
            file: None,
            group: -3,
            buffer,
            data: Some(data),
        });
    }
    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire(request: AutoEvent<'_>) -> bool {
        crate::autocmd::dispatch::fire(request)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_command(
        request: AutoEvent<'_>,
        command: Option<&crate::value::abi_types::Exarg>,
    ) -> bool {
        crate::autocmd::dispatch::fire_command(request, command)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_status(request: AutoEvent<'_>, status: &mut i32) -> bool {
        crate::autocmd::dispatch::fire_status(request, status)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_autocmd_fire_group(
        request: AutoEvent<'_>,
        group: i32,
        data: Option<&ApiObject>,
    ) -> bool {
        crate::autocmd::dispatch::fire_group(request, group, data)
    }
    #[unsafe(export_name = "reovim_upcall_ev_ac_has_event")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_has_event(event: i32) -> bool {
        crate::autocmd::dispatch::reovim_autocmd_has_event(event)
    }
    ac_export!(safe reovim_upcall_ev_ac_trigger_cursorhold, ar::trigger_cursorhold, () -> bool);
    ac_export!(safe reovim_upcall_ev_ac_block_autocmds, ar::block_autocmds, ());
    ac_export!(
        safe reovim_upcall_ev_ac_unblock_autocmds,
        ar::unblock_autocmds,
        ()
    );
    #[unsafe(export_name = "reovim_upcall_ev_ac_is_autocmd_blocked")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_is_autocmd_blocked() -> bool {
        crate::autocmd::dispatch::is_blocked()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_has_autocmd(
        event: i32,
        short: &core::ffi::CStr,
        buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool {
        crate::autocmd::execution::has_match(event, short, buffer)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_augroup_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        crate::autocmd::groups::reovim_autocmd_expand_group(xp, idx, take)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_set_context_in_autocmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
        doautocmd: bool,
    ) -> Option<usize> {
        crate::autocmd::commands::set_context_in_autocmd(xp, argument, doautocmd)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_event_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        crate::autocmd::groups::reovim_autocmd_expand_event(xp, idx, take)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_get_event_name_no_group(
        index: i32,
        window: bool,
    ) -> Option<&'static core::ffi::CStr> {
        crate::autocmd::groups::reovim_autocmd_event_no_group(index, window)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_autocmd_supported(event: &core::ffi::CStr) -> bool {
        crate::autocmd::supported(event)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_au_exists(query: &core::ffi::CStr) -> bool {
        crate::autocmd::groups::exists(query)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_autocmd_delete_event(
        group: i32,
        event: i32,
        pattern: &[u8],
    ) -> bool {
        crate::autocmd::registration::delete_event(group, event, pattern)
    }
    #[unsafe(export_name = "reovim_upcall_ev_ac_autocmd_delete_id")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_autocmd_delete_id(id: i64) -> bool {
        crate::autocmd::registry::reovim_autocmd_delete_id(id, core::ptr::null())
    }
    ac_export!(safe reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, ar::may_trigger_vim_suspend_resume, (suspend: bool));
    ac_export!(safe reovim_upcall_ev_ac_do_autocmd_uienter, crate::autocmd::triggers::reovim_autocmd_ui, (chanid: u64, attached: bool));
    ac_export!(safe reovim_upcall_ev_ac_do_autocmd_focusgained, ar::do_autocmd_focusgained, (gained: bool));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_filetype_autocmd(buffer: LiveBuffer<'_>, force: bool) -> bool {
        crate::autocmd::triggers::filetype(buffer, force)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_do_termresponse_autocmd(sequence: &[u8]) {
        crate::autocmd::execution::termresponse(sequence);
    }

    #[unsafe(export_name = "reovim_upcall_ev_ac_dump_fire_stats")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_dump_fire_stats() {
        crate::autocmd::engine::dump_fire_stats();
    }

    // --- F4: event/{channel,rpc_channel} ---
    use crate::allocation::{Arena, HeapText};
    use crate::event::channel as ch;
    use crate::event::rpc_channel as rpc;
    use crate::script::api_object::{ApiArray as Array, ApiDict, ApiError as Error};
    use crate::script::api_own::ApiOwned;
    use crate::value::abi_types::{CallbackReader as Reader, ChannelFacts, JobRequest};
    use crate::value::shared::OwnedDict;
    use reovim_base::terminal_id::TerminalId;

    macro_rules! safe_export {
        (safe $up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[unsafe(export_name = stringify!($up))]
            pub extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
        ($up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[unsafe(export_name = stringify!($up))]
            pub unsafe extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
    }

    safe_export!(safe reovim_upcall_ev_ch_init, ch::init, ());
    safe_export!(safe reovim_upcall_ev_ch_teardown, ch::teardown, ());
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_incref_native(id: u64) -> bool {
        ch::incref(id)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_decref_native(id: u64) {
        ch::decref_id(id);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_facts(id: u64) -> Option<ChannelFacts> {
        ch::facts(id)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_for_each_callback(
        visit: &mut dyn FnMut(&Callback, Option<&OwnedDict>),
    ) {
        ch::for_each_callback(visit);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_open_internal(callback: i32) -> u64 {
        ch::open_internal(callback)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_internal_input(id: u64) -> Option<i32> {
        ch::internal_input(id)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_set_terminal(id: u64, term: TerminalId) {
        ch::set_terminal(id, term);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_terminal_closed(id: u64) {
        ch::terminal_closed(id);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_set_detach(id: u64, detach: bool) -> bool {
        ch::set_detach(id, detach)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_close_native(
        id: u64,
        part: i32,
    ) -> Result<(), &'static core::ffi::CStr> {
        ch::close(id, part)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_create_event_native(id: u64) {
        ch::create_event(id);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_send_native(
        id: u64,
        bytes: &[u8],
    ) -> Result<usize, &'static core::ffi::CStr> {
        ch::send(id, bytes)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_job_start_native(job: JobRequest) -> Result<u64, i64> {
        ch::job_start(job)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_terminal_alloc_native(
        buffer: reovim_base::typed_refs::LiveBufferMut<'_>,
        channel: u64,
    ) {
        ch::terminal_alloc(buffer, channel);
    }
    safe_export!(safe reovim_upcall_ev_ch_job_running_native, ch::job_running, (id: u64) -> bool);
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_from_stdio_native(
        rpc_mode: bool,
        out: Reader,
    ) -> Result<u64, &'static core::ffi::CStr> {
        ch::from_stdio(rpc_mode, out)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_info_native(id: u64, arena: Option<&mut Arena>) -> ApiDict {
        ch::info(id, arena)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_all_info_native(arena: Option<&mut Arena>) -> Array {
        ch::all_info(arena)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ch_connect(
        tcp: bool,
        address: &core::ffi::CStr,
        rpc: bool,
        on_output: Reader,
        timeout: i32,
    ) -> Result<u64, &'static core::ffi::CStr> {
        ch::connect(tcp, address, rpc, on_output, timeout)
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_notify(
        id: u64,
        method: &core::ffi::CStr,
        args: &[crate::event::packer::Item<'_>],
    ) -> bool {
        rpc::notify(id, method, args)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_send_event(
        id: u64,
        name: Option<&core::ffi::CStr>,
        args: &mut [ApiObject],
    ) -> bool {
        rpc::send_event(id, name, args)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_send_call(
        id: u64,
        method_name: Option<&core::ffi::CStr>,
        args: &mut [ApiObject],
        result_mem: &mut Arena,
        err: &mut Error,
    ) -> ApiObject {
        rpc::send_call(id, method_name, args, result_mem, err)
    }
    /// The bytes are given away here, so the Rust ABI is used.
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_write_raw(id: u64, bytes: std::rc::Rc<Vec<u8>>) -> bool {
        rpc::write_raw(id, bytes)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_set_client_info(
        id: u64,
        info: ApiOwned<ApiDict>,
    ) -> Result<(), &'static core::ffi::CStr> {
        rpc::set_info(id, info)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_rpc_get_client_info(id: u64, key: &[u8]) -> Option<HeapText> {
        rpc::client_text(id, key)
    }
}
