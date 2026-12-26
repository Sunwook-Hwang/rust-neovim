//! The references that Funcrefs and partials have to the functions which they call.
use super::abi_types::ScriptContext;
use super::expr_types::{Function, FunctionProfile};
use super::owned::{Counted, Owned};
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_func_ref, reovim_upcall_l4e_e_func_unref,
    reovim_upcall_l4e_x_clear_function,
};
use core::cell::{Cell, RefCell};
use core::ffi::CStr;
use core::mem::ManuallyDrop;
use core::ptr::NonNull;
use reovim_base::hash::hash_bytes;
use reovim_base::table::{Named, Place, Table};
use std::ffi::CString;

/// The name of a function, as a Funcref has it. The name of a numbered function or a lambda counts
/// as a reference to that function.
pub struct FunctionName(pub(super) NonNull<u8>);

impl FunctionName {
    #[inline]
    pub fn new(name: &CStr) -> Self {
        reovim_upcall_l4e_e_func_ref(name);
        Self(NonNull::new(super::duplicate_bytes(name.to_bytes())).expect("a copy"))
    }

    /// Hands the name with its reference to the caller.
    #[inline]
    pub fn into_raw(self) -> *mut u8 {
        core::mem::ManuallyDrop::new(self).0.as_ptr()
    }

    #[inline]
    pub fn as_cstr(&self) -> &CStr {
        // SAFETY: the text is NUL-terminated and lives as long as this.
        unsafe { CStr::from_ptr(self.0.as_ptr().cast()) }
    }
}

impl From<FunctionName> for super::Value {
    /// A Funcref, which has the name from then on.
    fn from(name: FunctionName) -> Self {
        Self::new(super::TypedPayload::Func(name.into_raw()))
    }
}

impl Clone for FunctionName {
    fn clone(&self) -> Self {
        Self::new(self.as_cstr())
    }
}

impl Drop for FunctionName {
    #[inline]
    fn drop(&mut self) {
        reovim_upcall_l4e_e_func_unref(self.as_cstr());
        let name = self.0.as_ptr();
        if !core::ptr::eq(name, super::host::empty()) {
            // SAFETY: this owns the text, which is on the C heap unless it is the shared empty one.
            unsafe { crate::allocation::xfree(name.cast()) };
        }
    }
}

/// A counted reference to a function, which stays when its name is given to another one. The last
/// reference frees the function; a call has one of its own.
pub type FunctionRef = Owned<Function>;

impl Function {
    /// A function without arguments and lines, which no table has yet.
    pub const fn new(name: CString, script: ScriptContext) -> Self {
        Self {
            varargs: false,
            flags: Cell::new(0),
            calls: Cell::new(0),
            cleared: Cell::new(false),
            args: Vec::new(),
            defaults: Vec::new(),
            lines: Vec::new(),
            lua_ref: Cell::new(0),
            profile: RefCell::new(FunctionProfile::NONE),
            script,
            refs: Cell::new(1),
            scoped: Cell::new(core::ptr::null_mut()),
            name,
            expanded_name: None,
            listed: Cell::new(false),
        }
    }

    /// The name for the user, where `<SNR>` stands for the special byte.
    pub fn display_name(&self) -> &CStr {
        self.expanded_name.as_deref().unwrap_or(&self.name)
    }
}

impl FunctionRef {
    pub fn name(&self) -> &CStr {
        &self.name
    }

    /// How many references there are besides this one.
    pub fn others(&self) -> i32 {
        self.refs.get() - 1
    }
}

impl From<Function> for FunctionRef {
    fn from(function: Function) -> Self {
        function.refs.set(0);
        function.listed.set(false);
        Self::share(Box::leak(Box::new(function)))
    }
}

impl Counted for Function {
    #[inline]
    fn count(&mut self) -> &Cell<i32> {
        &self.refs
    }

    #[inline]
    fn dispose(&'static mut self) {
        // From here on no name leads to the function.
        drop(unlist(self));
        reovim_upcall_l4e_x_clear_function(self);
        // SAFETY: every function is made as a box, and nothing refers to this one any more.
        drop(unsafe { Box::from_raw(self) });
    }
}

/// Whether the references to the function `name` are counted, which are numbered functions and lambdas.
/// The other ones stay until they are deleted.
#[inline]
pub const fn is_counted_name(name: &[u8]) -> bool {
    matches!(name, [b'0'..=b'9', ..] | [b'<', b'l', ..])
}

/// A function in the table.
enum Listed {
    /// The table has a reference of its own.
    Named(FunctionRef),
    /// A reference that does not count: the function leaves the table when its last other one goes.
    Counted(ManuallyDrop<FunctionRef>),
}

impl Listed {
    fn new(function: &FunctionRef) -> Self {
        function.listed.set(true);
        if is_counted_name(function.name.to_bytes()) {
            let uncounted = function.clone();
            uncounted.refs.update(|refs| refs - 1);
            Self::Counted(ManuallyDrop::new(uncounted))
        } else {
            Self::Named(function.clone())
        }
    }

    #[inline]
    fn function(&self) -> &FunctionRef {
        match self {
            Self::Named(function) => function,
            Self::Counted(function) => function,
        }
    }
}

impl Named for Listed {
    #[inline]
    fn name(&self) -> &[u8] {
        self.function().name.to_bytes()
    }
}

thread_local! {
    /// It stays at the end of the thread: the end of a function would ask for the table again.
    static FUNCTIONS: RefCell<ManuallyDrop<Table<Listed>>> =
        const { RefCell::new(ManuallyDrop::new(Table::EMPTY)) };
}

/// The function that has this name now.
#[inline]
pub fn find(name: &[u8]) -> Option<FunctionRef> {
    FUNCTIONS.with_borrow(|table| Some(table.find(name, hash_bytes(name))?.function().clone()))
}

#[inline]
pub fn exists(name: &[u8]) -> bool {
    FUNCTIONS.with_borrow(|table| table.find(name, hash_bytes(name)).is_some())
}

/// Adds a function to the table. One that has the name already loses its place to it.
pub fn list(function: &FunctionRef) {
    let name = function.name.to_bytes();
    let hash = hash_bytes(name);
    let listed = Listed::new(function);
    let old = FUNCTIONS.with_borrow_mut(|table| match table.place(name, hash) {
        Place::Taken(at) => table.get_mut(at).map(|old| {
            old.function().listed.set(false);
            core::mem::replace(old, listed)
        }),
        Place::Free(at) => {
            table.put(at, hash, listed);
            None
        }
    });
    // It can be the last reference: then values go, and scripts can run.
    drop(old);
}

/// Takes a function out of the table, with the reference that the table had. No name leads to it then.
#[must_use = "the reference of the table can be the last one"]
pub fn unlist(function: &Function) -> Option<FunctionRef> {
    if !function.listed.replace(false) {
        return None;
    }
    let name = function.name.to_bytes();
    let gone = FUNCTIONS.with_borrow_mut(|table| match table.place(name, hash_bytes(name)) {
        Place::Taken(at) => table.remove(at),
        Place::Free(_) => None,
    });
    match gone {
        Some(Listed::Named(function)) => Some(function),
        _ => None,
    }
}

/// How many functions there are.
pub fn count() -> usize {
    FUNCTIONS.with_borrow(|table| table.len())
}

/// A number that is another one after a function was added or taken out.
pub fn changes() -> i32 {
    FUNCTIONS.with_borrow(|table| table.changes())
}

/// The first function at the place `from` or behind it, and the place behind that function.
pub fn next_from(from: usize) -> Option<(FunctionRef, usize)> {
    FUNCTIONS.with_borrow(|table| {
        let (at, listed, _) = table.entries_from(from).next()?;
        Some((listed.function().clone(), at + 1))
    })
}

/// All functions, in the order of nvim. The table may change on the way.
pub fn all() -> impl Iterator<Item = FunctionRef> {
    let mut at = 0;
    core::iter::from_fn(move || {
        let (function, next) = next_from(at)?;
        at = next;
        Some(function)
    })
}

/// What a partial calls.
#[derive(Clone)]
pub enum PartialFunction {
    /// The function that has this name at the time of the call.
    Named(FunctionName),
    /// This function, whatever its name stands for by then.
    Bound(FunctionRef),
}

#[cfg(test)]
mod tests {
    use super::{Function, FunctionRef, ScriptContext, all, changes, exists, find, list, unlist};
    use std::ffi::CString;

    fn function(name: &str) -> FunctionRef {
        let script = ScriptContext {
            id: 0,
            sequence: 0,
            line: 0,
            channel: 0,
        };
        Function::new(CString::new(name).expect("a name"), script).into()
    }

    #[test]
    fn a_named_function_stays_until_it_is_taken_out() {
        let first = function("First");
        list(&first);
        assert_eq!(first.others(), 1);
        drop(first);
        let found = find(b"First").expect("listed");
        // A new definition takes the place, and who has the old one keeps it.
        list(&function("First"));
        assert_eq!(found.others(), 0);
        assert!(unlist(&found).is_none());
        let second = find(b"First").expect("the new one");
        assert_ne!(found.as_ptr(), second.as_ptr());
        assert!(unlist(&second).is_some());
        assert!(!exists(b"First"));
    }

    #[test]
    fn a_lambda_leaves_the_table_with_its_last_reference() {
        let lambda = function("<lambda>1");
        list(&lambda);
        assert_eq!(lambda.others(), 0);
        let before = changes();
        assert_eq!(all().count(), 1);
        drop(find(b"<lambda>1"));
        assert!(exists(b"<lambda>1"));
        drop(lambda);
        assert!(!exists(b"<lambda>1"));
        assert_ne!(changes(), before);
    }
}
