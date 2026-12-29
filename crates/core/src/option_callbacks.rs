//! The functions that options and prompt buffers name: one table for the whole editor, with the
//! values for all buffers and the ones that a buffer has of its own.
//!
//! What is asked for comes with a reference of its own, so a function that sets its own option while
//! it runs, or wipes its buffer out, stays alive until the caller is done with it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::rc::Rc;

use reovim_base::buffer_store::BufferNumber;

use crate::upcalls_l4_eval as eval;
use crate::value::Callback;

/// A callback and the reference it holds: a clone takes one of its own, a drop gives it back.
#[derive(Debug, Default)]
pub struct HeldCallback(Callback);

impl HeldCallback {
    pub const NONE: Self = Self(Callback::None);

    /// The function that an option names with `text`: a name, a lambda, `function()` or `funcref()`.
    /// An empty text names none. `None` when it is no function, after the error message if there is
    /// one. This can run script code.
    pub fn named(text: &CStr) -> Option<Self> {
        let bytes = text.to_bytes();
        if bytes.is_empty() {
            return Some(Self::NONE);
        }
        let mut value = if bytes[0] == b'{'
            || bytes.starts_with(b"function(")
            || bytes.starts_with(b"funcref(")
        {
            eval::reovim_upcall_l4e_e_eval_expr(text)?
        } else {
            crate::allocation::HeapText::copy_of(bytes).into()
        };
        let callback = eval::reovim_upcall_l4e_e_cb_from_tv(&value);
        value.clear();
        callback
            .filter(|callback| !callback.is_none())
            .map(Self::from)
    }
}

/// Takes the reference of `callback` over.
impl From<Callback> for HeldCallback {
    fn from(callback: Callback) -> Self {
        Self(callback)
    }
}

impl Clone for HeldCallback {
    fn clone(&self) -> Self {
        if self.0.is_none() {
            return Self::NONE;
        }
        Self(eval::reovim_upcall_l4e_e_cb_copy(&self.0))
    }
}

impl Deref for HeldCallback {
    type Target = Callback;

    fn deref(&self) -> &Callback {
        &self.0
    }
}

impl Drop for HeldCallback {
    fn drop(&mut self) {
        if !self.0.is_none() {
            eval::reovim_upcall_l4e_e_cb_free(&mut self.0);
        }
    }
}

/// What a callback is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackUse {
    /// 'completefunc'
    Complete,
    /// 'omnifunc'
    Omni,
    /// 'thesaurusfunc'
    Thesaurus,
    /// 'tagfunc'
    Tag,
    /// 'findfunc'
    Find,
    /// 'operatorfunc'
    Operator,
    /// 'quickfixtextfunc'
    QuickfixText,
    /// `prompt_setcallback()`
    Prompt,
    /// `prompt_setinterrupt()`
    PromptInterrupt,
}

const USES: usize = CallbackUse::PromptInterrupt as usize + 1;

/// Whose callback is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackOwner {
    Global,
    Buffer(BufferNumber),
}

/// The functions that the entries of a 'complete' value name, one place for each entry.
pub type CompleteEntries = Rc<[HeldCallback]>;

#[derive(Default)]
struct Callbacks {
    single: [HeldCallback; USES],
    entries: Option<CompleteEntries>,
}

impl Callbacks {
    const NONE: Self = Self {
        single: [HeldCallback::NONE; USES],
        entries: None,
    };

    fn any(&self, visit: &mut impl FnMut(&Callback) -> bool) -> bool {
        self.single
            .iter()
            .chain(self.entries.iter().flat_map(|entries| entries.iter()))
            .any(|callback| visit(callback))
    }
}

struct Table {
    global: Callbacks,
    /// By buffer number. A buffer without a callback has no place here.
    buffers: BTreeMap<i32, Callbacks>,
}

impl Table {
    fn of(&self, owner: CallbackOwner) -> Option<&Callbacks> {
        match owner {
            CallbackOwner::Global => Some(&self.global),
            CallbackOwner::Buffer(buffer) => self.buffers.get(&buffer.into()),
        }
    }

    fn of_mut(&mut self, owner: CallbackOwner) -> &mut Callbacks {
        match owner {
            CallbackOwner::Global => &mut self.global,
            CallbackOwner::Buffer(buffer) => self.buffers.entry(buffer.into()).or_default(),
        }
    }
}

std::thread_local! {
    /// Not dropped at exit: what the callbacks refer to can be gone by then.
    static TABLE: ManuallyDrop<RefCell<Table>> = const {
        ManuallyDrop::new(RefCell::new(Table {
            global: Callbacks::NONE,
            buffers: BTreeMap::new(),
        }))
    };
}

/// Changes the table. `change` gives back what it takes out: that is dropped when the table is free
/// again.
fn change<R>(change: impl FnOnce(&mut Table) -> R) -> R {
    TABLE.with(|table| change(&mut table.borrow_mut()))
}

fn read<R>(read: impl FnOnce(&Table) -> R) -> R {
    TABLE.with(|table| read(&table.borrow()))
}

/// The callback of `owner`, with a reference of its own.
pub fn callback(owner: CallbackOwner, which: CallbackUse) -> HeldCallback {
    read(|table| {
        table.of(owner).map_or(HeldCallback::NONE, |callbacks| {
            callbacks.single[which as usize].clone()
        })
    })
}

pub fn is_set(owner: CallbackOwner, which: CallbackUse) -> bool {
    read(|table| {
        table
            .of(owner)
            .is_some_and(|callbacks| !callbacks.single[which as usize].is_none())
    })
}

pub fn set(owner: CallbackOwner, which: CallbackUse, callback: HeldCallback) {
    if callback.is_none() && !is_set(owner, which) {
        return;
    }
    drop(change(|table| {
        core::mem::replace(&mut table.of_mut(owner).single[which as usize], callback)
    }));
}

/// Sets the callback to the function that `text`, the value of the option, names. When it names no
/// function the callback stays, and this gives `false`.
pub fn set_named(owner: CallbackOwner, which: CallbackUse, text: &CStr) -> bool {
    let Some(callback) = HeldCallback::named(text) else {
        return false;
    };
    // Code in the text can have wiped the buffer out.
    if let CallbackOwner::Buffer(buffer) = owner
        && !buffer.is_live()
    {
        return true;
    }
    set(owner, which, callback);
    true
}

/// Sets the callback of an option that every buffer has a value of, whose new value is `text`: the global
/// one, that of `buffer` for the flag `OPT_LOCAL` (2), or both without `OPT_GLOBAL` (1) either. Gives
/// `false` as [`set_named`] does.
pub fn set_for_buffer_option(
    buffer: BufferNumber,
    which: CallbackUse,
    text: &CStr,
    flags: i32,
) -> bool {
    if flags & 2 != 0 {
        return set_named(CallbackOwner::Buffer(buffer), which, text);
    }
    let set = set_named(CallbackOwner::Global, which, text);
    if set && flags & 1 == 0 {
        use_global(buffer, which);
    }
    set
}

/// Gives `buffer` the global callback.
pub fn use_global(buffer: BufferNumber, which: CallbackUse) {
    set(
        CallbackOwner::Buffer(buffer),
        which,
        callback(CallbackOwner::Global, which),
    );
}

/// The functions of the entries of 'complete'.
pub fn complete_entries(owner: CallbackOwner) -> Option<CompleteEntries> {
    read(|table| table.of(owner)?.entries.clone())
}

pub fn set_complete_entries(owner: CallbackOwner, entries: Option<CompleteEntries>) {
    if entries.is_none() && read(|table| table.of(owner).is_none()) {
        return;
    }
    drop(change(|table| {
        core::mem::replace(&mut table.of_mut(owner).entries, entries)
    }));
}

/// Gives `buffer` the functions of the global 'complete', if that names any.
pub fn use_global_complete(buffer: BufferNumber) {
    if let Some(entries) = complete_entries(CallbackOwner::Global) {
        set_complete_entries(CallbackOwner::Buffer(buffer), Some(entries));
    }
}

/// Drops the callbacks of the options of `buffer`; the ones of a prompt buffer are no options.
pub fn release_options(buffer: BufferNumber) {
    drop(change(|table| {
        let callbacks = table.buffers.get_mut(&buffer.into())?;
        let mut old = core::mem::take(callbacks);
        for kept in [CallbackUse::Prompt, CallbackUse::PromptInterrupt] {
            core::mem::swap(
                &mut callbacks.single[kept as usize],
                &mut old.single[kept as usize],
            );
        }
        Some(old)
    }));
}

/// Drops all callbacks of `buffer`, which is on its way out.
pub fn release_buffer(buffer: BufferNumber) {
    drop(change(|table| table.buffers.remove(&buffer.into())));
}

/// Shows every callback to `visit` until it gives `true`, and tells whether it did.
pub fn any(mut visit: impl FnMut(&Callback) -> bool) -> bool {
    read(|table| {
        table.global.any(&mut visit)
            || table
                .buffers
                .values()
                .any(|callbacks| callbacks.any(&mut visit))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(id: i32) -> HeldCallback {
        Callback::Lua(id).into()
    }

    fn id(owner: CallbackOwner, which: CallbackUse) -> Option<i32> {
        let mut found = None;
        read(|table| {
            if let Some(callbacks) = table.of(owner) {
                found = callbacks.single[which as usize].script().map(|(_, id)| id);
            }
        });
        found
    }

    #[test]
    fn a_buffer_keeps_its_own_callbacks() {
        let [one, two] = [1, 2].map(|n| CallbackOwner::Buffer(BufferNumber::from(n)));
        set(CallbackOwner::Global, CallbackUse::Tag, script(5));
        set(one, CallbackUse::Tag, script(6));
        set(one, CallbackUse::Prompt, script(7));
        set(two, CallbackUse::Tag, HeldCallback::NONE);
        assert!(read(|table| table.of(two).is_none()));
        assert_eq!(id(CallbackOwner::Global, CallbackUse::Tag), Some(5));
        assert_eq!(id(one, CallbackUse::Tag), Some(6));

        release_options(BufferNumber::from(1));
        assert_eq!(id(one, CallbackUse::Tag), None);
        assert_eq!(id(one, CallbackUse::Prompt), Some(7));
        release_buffer(BufferNumber::from(1));
        assert!(read(|table| table.of(one).is_none()));
    }

    #[test]
    fn every_callback_is_shown_until_one_answers() {
        let buffer = CallbackOwner::Buffer(BufferNumber::from(3));
        set(buffer, CallbackUse::Find, script(8));
        set_complete_entries(buffer, Some([script(9), HeldCallback::NONE].into()));
        let mut seen = Vec::new();
        assert!(!any(|callback| {
            seen.extend(callback.script().map(|(_, id)| id));
            false
        }));
        assert_eq!(seen, [8, 9]);
        assert!(any(|callback| !callback.is_none()));
    }
}
