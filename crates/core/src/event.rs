//! Event ownership and scheduling kernels. Native callers retain the C ABI.
pub mod libuv_proc;
pub mod libuv_proc_host;
pub mod lifecycle;
pub mod loop_state;
pub use crate::event_multiqueue as multiqueue;
pub mod packer;
pub mod packer_retired;
pub mod proc;
pub mod proc_host;
pub mod rstream;
pub mod rstream_host;
pub mod runtime;
pub mod socket;
pub mod socket_host;
pub mod stream;
pub mod stream_host;
pub mod watchers;
pub mod wstream;

pub mod server;

pub mod unpacker;
pub mod unpacker_retired;

pub mod rpc_channel_facade;
pub use rpc_channel_facade as rpc_channel;

pub mod channel_facade;
pub use channel_facade as channel;

#[cfg(test)]
mod multiqueue_tests {
    use super::multiqueue::{
        ITEM_FREELIST_CAP_FOR_TEST, NIL, drain_item_freelist, item_freelist_len,
        reovim_multiqueue_free, reovim_multiqueue_get, reovim_multiqueue_new,
        reovim_multiqueue_new_child, reovim_multiqueue_put_event,
    };
    use crate::foundations::memory_retired::reovim_allocation_host;
    use core::{ffi::c_void, ptr};

    #[test]
    fn item_freelist_reuses_caps_and_drains_cleanly() {
        let h = &raw const reovim_allocation_host;
        drain_item_freelist(h);
        assert_eq!(item_freelist_len(), 0);

        // SAFETY: `h` points to the static `reovim_allocation_host`; `root` and `child`
        // are owned exclusively by this test and freed before returning.
        unsafe {
            let root = reovim_multiqueue_new(None, ptr::null_mut(), h);
            let child = reovim_multiqueue_new_child(root, h);

            for i in 1usize..=256 {
                let mut ev = NIL;
                ev.argv[0] = i as *mut c_void;
                reovim_multiqueue_put_event(child, ev, h);
                let out = reovim_multiqueue_get(root, h);
                assert_eq!(out.argv[0] as usize, i);
                assert_eq!(item_freelist_len(), 2);
            }

            let burst = ITEM_FREELIST_CAP_FOR_TEST + 32;
            for i in 1usize..=burst {
                let mut ev = NIL;
                ev.argv[0] = i as *mut c_void;
                reovim_multiqueue_put_event(child, ev, h);
            }
            for i in 1usize..=burst {
                let out = reovim_multiqueue_get(root, h);
                assert_eq!(out.argv[0] as usize, i);
            }
            assert_eq!(item_freelist_len(), ITEM_FREELIST_CAP_FOR_TEST);

            reovim_multiqueue_free(child, h);
            reovim_multiqueue_free(root, h);
        }

        drain_item_freelist(h);
        assert_eq!(item_freelist_len(), 0);
    }
}
