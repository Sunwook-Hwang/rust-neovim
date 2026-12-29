//! The references that Funcrefs and partials have to the functions which they call.
use super::abi_types::ScriptContext;
use super::expr_types::{Function, FunctionProfile};
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_func_ref, reovim_upcall_l4e_e_func_unref,
    reovim_upcall_l4e_x_clear_function,
};
use core::cell::{Cell, RefCell};
use core::ffi::CStr;
use core::mem::ManuallyDrop;
use core::ops::Deref;
use reovim_base::c_memory::CText;
use reovim_base::hash::hash_bytes;
use reovim_base::table::{Named, Place, Table};
use std::ffi::CString;
use std::rc::{Rc, Weak};

/// The name of a function, as a Funcref has it. The name of a numbered function or a lambda counts
/// as a reference to that function.
pub struct FunctionName(Option<CText>);

impl FunctionName {
    #[inline]
    pub fn new(name: &CStr) -> Self {
        reovim_upcall_l4e_e_func_ref(name);
        Self(Some(CText::from(name)))
    }

    /// `text` as a name whose reference is counted already.
    #[inline]
    pub const fn from_heap(text: CText) -> Self {
        Self(Some(text))
    }

    /// Hands the name with its reference to the caller.
    #[inline]
    pub fn into_raw(mut self) -> *mut u8 {
        self.0.take().map_or(core::ptr::null_mut(), CText::into_raw)
    }

    #[inline]
    pub fn as_cstr(&self) -> &CStr {
        self.0.as_deref().unwrap_or(c"")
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
        if let Some(name) = self.0.take() {
            reovim_upcall_l4e_e_func_unref(&name);
        }
    }
}

/// A counted reference to a function, which stays when its name is given to another one. The last
/// reference frees the function; a call has one of its own.
#[derive(Clone)]
pub struct FunctionRef(Rc<Function>);

impl Deref for FunctionRef {
    type Target = Function;

    #[inline]
    fn deref(&self) -> &Function {
        &self.0
    }
}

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
            name_refs: Cell::new(0),
            scoped: RefCell::new(None),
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

impl Drop for Function {
    #[inline]
    fn drop(&mut self) {
        // From here on no name leads to the function.
        drop(unlist(self));
        reovim_upcall_l4e_x_clear_function(self);
    }
}

impl FunctionRef {
    pub fn name(&self) -> &CStr {
        &self.name
    }

    /// Raw identity address of the underlying function.
    #[inline]
    pub fn as_ptr(&self) -> *const Function {
        Rc::as_ptr(&self.0)
    }

    /// How many references there are besides this one.
    pub fn others(&self) -> i32 {
        let name_refs = self.name_refs.get();
        let total = Rc::strong_count(&self.0) + name_refs - usize::from(name_refs > 0);
        (total - 1) as i32
    }
}

impl From<Function> for FunctionRef {
    fn from(function: Function) -> Self {
        function.name_refs.set(0);
        function.listed.set(false);
        Self(Rc::new(function))
    }
}

/// Whether the references to the function `name` are counted, which are numbered functions and lambdas.
/// The other ones stay until they are deleted.
#[inline]
pub const fn is_counted_name(name: &[u8]) -> bool {
    matches!(name, [b'0'..=b'9', ..] | [b'<', b'l', ..])
}

/// Short inline name storage for counted entries (`123`, `<lambda>42`) so `FUNCTIONS` lookup needs
/// no heap allocation and no raw pointer into a `Weak<Function>`.
enum ShortName {
    Inline(u8, [u8; 23]),
    Heap(Box<[u8]>),
}

impl ShortName {
    fn new(bytes: &[u8]) -> Self {
        if bytes.len() <= 23 {
            let mut buf = [0u8; 23];
            buf[..bytes.len()].copy_from_slice(bytes);
            Self::Inline(bytes.len() as u8, buf)
        } else {
            Self::Heap(bytes.into())
        }
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Inline(len, buf) => &buf[..usize::from(*len)],
            Self::Heap(bytes) => bytes,
        }
    }
}

/// A function in the table.
enum Listed {
    /// The table has a reference of its own.
    Named(FunctionRef),
    /// A weak reference: the function leaves the table when its last strong reference goes.
    /// `held` keeps one strong reference alive while `function.name_refs > 0` (`func_ref`).
    Counted {
        name: ShortName,
        weak: Weak<Function>,
        held: Option<FunctionRef>,
    },
}

impl Listed {
    fn new(function: &FunctionRef) -> Self {
        function.listed.set(true);
        if is_counted_name(function.name.to_bytes()) {
            let held = (function.name_refs.get() > 0).then(|| function.clone());
            Self::Counted {
                name: ShortName::new(function.name.to_bytes()),
                weak: Rc::downgrade(&function.0),
                held,
            }
        } else {
            Self::Named(function.clone())
        }
    }

    #[inline]
    fn upgrade(&self) -> Option<FunctionRef> {
        match self {
            Self::Named(function) => Some(function.clone()),
            Self::Counted { weak, .. } => weak.upgrade().map(FunctionRef),
        }
    }

    fn add_name_ref(&mut self) -> bool {
        match self {
            Self::Named(_) => true,
            Self::Counted { weak, held, .. } => {
                let Some(function) = weak.upgrade().map(FunctionRef) else {
                    return false;
                };
                let refs = function.name_refs.get();
                function.name_refs.set(refs + 1);
                if refs == 0 {
                    *held = Some(function);
                }
                true
            }
        }
    }

    fn release_name_ref(&mut self) -> (bool, Option<FunctionRef>) {
        match self {
            Self::Named(_) => (true, None),
            Self::Counted { weak, held, .. } => {
                let Some(function) = weak.upgrade() else {
                    return (false, held.take());
                };
                let refs = function.name_refs.get();
                let next = refs.saturating_sub(1);
                function.name_refs.set(next);
                let dropped = if next == 0 { held.take() } else { None };
                (true, dropped)
            }
        }
    }
}

impl Named for Listed {
    #[inline]
    fn name(&self) -> &[u8] {
        match self {
            Self::Named(function) => function.name.to_bytes(),
            Self::Counted { name, .. } => name.as_bytes(),
        }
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
    FUNCTIONS.with_borrow(|table| table.find(name, hash_bytes(name))?.upgrade())
}

#[inline]
pub fn exists(name: &[u8]) -> bool {
    FUNCTIONS.with_borrow(|table| {
        table
            .find(name, hash_bytes(name))
            .is_some_and(|listed| listed.upgrade().is_some())
    })
}

/// Adds one name-based reference (`func_ref`) to the listed function `name`.
/// Returns `false` if no live function with `name` is in the table.
pub fn add_name_ref(name: &[u8]) -> bool {
    let hash = hash_bytes(name);
    FUNCTIONS.with_borrow_mut(|table| match table.place(name, hash) {
        Place::Taken(at) => table.get_mut(at).is_some_and(Listed::add_name_ref),
        Place::Free(_) => false,
    })
}

/// Releases one name-based reference (`func_unref`) on the listed function `name`.
/// Drops any released `FunctionRef` outside the `FUNCTIONS` borrow so `Function::drop` can unlist.
/// Returns `false` if no live function with `name` was found.
pub fn release_name_ref(name: &[u8]) -> bool {
    let hash = hash_bytes(name);
    let (found, dropped) = FUNCTIONS.with_borrow_mut(|table| match table.place(name, hash) {
        Place::Taken(at) => table
            .get_mut(at)
            .map_or((false, None), Listed::release_name_ref),
        Place::Free(_) => (false, None),
    });
    drop(dropped);
    found
}

/// Adds a function to the table. One that has the name already loses its place to it.
pub fn list(function: &FunctionRef) {
    let name = function.name.to_bytes();
    let hash = hash_bytes(name);
    let listed = Listed::new(function);
    let old = FUNCTIONS.with_borrow_mut(|table| match table.place(name, hash) {
        Place::Taken(at) => table.get_mut(at).map(|old| {
            if let Some(old_fn) = old.upgrade() {
                old_fn.listed.set(false);
            }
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
        Some(Listed::Counted { held, .. }) => held,
        None => None,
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
        for (at, listed, _) in table.entries_from(from) {
            if let Some(function) = listed.upgrade() {
                return Some((function, at + 1));
            }
        }
        None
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

    #[test]
    fn name_refs_keep_counted_function_alive_until_released() {
        let numbered = function("42");
        list(&numbered);
        assert_eq!(numbered.others(), 0);
        assert!(super::add_name_ref(b"42"));
        assert_eq!(numbered.others(), 1);
        assert!(super::add_name_ref(b"42"));
        assert_eq!(numbered.others(), 2);
        drop(numbered);
        assert!(exists(b"42"));
        let found = find(b"42").expect("kept alive by name_refs");
        assert_eq!(found.others(), 2);
        drop(found);
        assert!(super::release_name_ref(b"42"));
        assert!(exists(b"42"));
        assert!(super::release_name_ref(b"42"));
        assert!(!exists(b"42"));
        assert!(!super::release_name_ref(b"42"));
    }
}
