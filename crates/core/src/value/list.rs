//! Reading a Vimscript list.

use super::{List, OwnedValue, Value};

impl List {
    /// A copy of the first value.
    #[inline]
    pub fn front(&self) -> Option<OwnedValue> {
        self.find(0)
    }

    /// Copies of the values, for a reader that runs script code between two of them and wants them as they
    /// are now.
    pub fn values(&self) -> Vec<OwnedValue> {
        self.look()
            .iter()
            .map(|value| OwnedValue(value.duplicate()))
            .collect()
    }

    /// Lets `read`, which runs no script code and shows no message, look at each value.
    #[inline]
    pub fn for_each(&self, read: impl FnMut(&Value)) {
        self.look().iter().for_each(read);
    }
}
