//! `v:event`, the dictionary that tells the autocommands of an event about it.
use super::chain::Chained;
use super::{DictItems, shared::OwnedDict};
use core::ops::Deref;

/// `v:event` of one event, empty at first. When this is dropped, the dictionary has again what the
/// event around this one had put there.
pub struct EventScope {
    event: OwnedDict,
    /// The items of the event around this one.
    outer: Option<DictItems>,
}

impl EventScope {
    pub fn enter() -> Self {
        Self::of(crate::upcalls_l4_eval::reovim_upcall_l4e_v_event())
    }

    fn of(event: OwnedDict) -> Self {
        let outer = (!event.is_empty()).then(|| core::mem::take(&mut *event.change()));
        Self { event, outer }
    }
}

impl Deref for EventScope {
    type Target = OwnedDict;

    fn deref(&self) -> &OwnedDict {
        &self.event
    }
}

impl Drop for EventScope {
    fn drop(&mut self) {
        self.event.release_items();
        if let Some(outer) = self.outer.take() {
            *self.event.change() = outer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EventScope, OwnedDict};

    #[test]
    fn an_event_inside_another_one_leaves_its_items() {
        let v_event = OwnedDict::new();
        let mut outer = EventScope::of(v_event.clone());
        outer.add_number(b"level", 1);
        outer.add_bytes(b"name", b"outer");
        {
            let mut inner = EventScope::of(v_event.clone());
            assert_eq!(inner.len(), 0);
            inner.add_number(b"level", 2);
            assert_eq!(v_event.number(b"level"), Some(2));
        }
        assert_eq!(v_event.len(), 2);
        assert_eq!(v_event.number(b"level"), Some(1));
        drop(outer);
        assert_eq!(v_event.len(), 0);
    }
}
