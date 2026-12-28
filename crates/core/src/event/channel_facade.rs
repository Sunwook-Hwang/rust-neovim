//! Thin facade for `crate::event::channel::*` forwarding to `reovim-events`
//! via `crate::upcalls_events`. Implementation lives in `crates/events/src/event/channel*.rs`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::upcalls_events as ue;

pub const NO_REF: i32 = -2;

pub use crate::value::abi_types::{
    CallbackReader, ChannelFacts, ChannelKind, JobRequest, TerminalJob, TerminalOptions,
};
pub use ue::{
    reovim_upcall_ev_ch_all_info_native as reovim_channel_all_info_native,
    reovim_upcall_ev_ch_all_info_native as reovim_channel_channel_all_info,
    reovim_upcall_ev_ch_close_native as reovim_channel_close_native,
    reovim_upcall_ev_ch_create_event_native as reovim_channel_create_event_native,
    reovim_upcall_ev_ch_decref_native as give_up, reovim_upcall_ev_ch_facts as facts,
    reovim_upcall_ev_ch_for_each_callback as for_each_callback,
    reovim_upcall_ev_ch_from_stdio_native as reovim_channel_from_stdio_native,
    reovim_upcall_ev_ch_info_native as reovim_channel_channel_info,
    reovim_upcall_ev_ch_info_native as reovim_channel_info_native,
    reovim_upcall_ev_ch_init as reovim_channel_channel_init,
    reovim_upcall_ev_ch_internal_input as internal_input,
    reovim_upcall_ev_ch_job_running_native as reovim_channel_job_running_native,
    reovim_upcall_ev_ch_job_start_native as reovim_channel_job_start_native,
    reovim_upcall_ev_ch_open_internal as open_internal,
    reovim_upcall_ev_ch_send_native as reovim_channel_channel_send,
    reovim_upcall_ev_ch_send_native as reovim_channel_send_native,
    reovim_upcall_ev_ch_set_detach as set_detach, reovim_upcall_ev_ch_set_terminal as set_terminal,
    reovim_upcall_ev_ch_teardown as reovim_channel_channel_teardown,
    reovim_upcall_ev_ch_terminal_alloc_native as reovim_channel_terminal_alloc_native,
    reovim_upcall_ev_ch_terminal_closed as terminal_closed,
};

/// Keeps a channel, which is known by its id, in the table of the channels.
#[derive(Debug)]
pub struct ChannelHold(u64);

impl ChannelHold {
    /// `None` without a channel `id`.
    pub fn new(id: u64) -> Option<Self> {
        ue::reovim_upcall_ev_ch_incref_native(id).then_some(Self(id))
    }

    pub fn id(&self) -> u64 {
        self.0
    }

    pub fn facts(&self) -> Option<ChannelFacts> {
        facts(self.0)
    }
}

impl Drop for ChannelHold {
    fn drop(&mut self) {
        ue::reovim_upcall_ev_ch_decref_native(self.0);
    }
}

pub mod retired {
    pub use super::{
        reovim_channel_all_info_native as channel_all_info,
        reovim_channel_close_native as channel_close,
        reovim_channel_create_event_native as channel_create_event,
        reovim_channel_from_stdio_native as channel_from_stdio,
        reovim_channel_info_native as channel_info,
        reovim_channel_job_running_native as channel_job_running,
        reovim_channel_job_start_native as channel_job_start,
        reovim_channel_send_native as channel_send,
        reovim_channel_terminal_alloc_native as channel_terminal_alloc,
    };
    pub use crate::upcalls_events::{
        reovim_upcall_ev_ch_connect as channel_connect, reovim_upcall_ev_ch_init as channel_init,
        reovim_upcall_ev_ch_teardown as channel_teardown,
    };

    pub use crate::upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_alloc as terminal_alloc,
        reovim_upcall_l6g_terminal_buf as terminal_buf,
        reovim_upcall_l6g_terminal_destroy as terminal_destroy,
    };
}
