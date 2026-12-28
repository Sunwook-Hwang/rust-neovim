//! Thin facade for `crate::event::rpc_channel::*` forwarding to `reovim-events`
//! via `crate::upcalls_events`. Implementation lives in `crates/events/src/event/rpc_channel*.rs`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::upcalls_events as ue;

pub use ue::{
    reovim_upcall_ev_rpc_send_event as reovim_rpc_channel_rpc_send_event,
    reovim_upcall_ev_rpc_set_client_info as reovim_rpc_channel_rpc_set_client_info,
    reovim_upcall_ev_rpc_write_raw as reovim_rpc_channel_rpc_write_raw,
};

pub mod retired {
    pub use crate::upcalls_events::{
        reovim_upcall_ev_rpc_get_client_info as get_client_info,
        reovim_upcall_ev_rpc_send_call as rpc_send_call,
        reovim_upcall_ev_rpc_send_event as rpc_send_event,
    };
}
