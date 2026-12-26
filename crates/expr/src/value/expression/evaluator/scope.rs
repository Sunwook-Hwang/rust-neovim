//! Variables by name: the scope that a name leads to, and the item that the scope has for it.
use super::vars::retired::{
    SID_LUA, SID_STR, VIMVAR_COUNT, current_script_dict, new_context_script,
    reovim_evaluator_resolve_context, reovim_gc_script_count, var_runtime_host,
};
use super::vars::{ScriptVars, VimVar, dict_item_from_key};
use super::{eval_host, is_empty_slot, lookup, safe_tv, userfunc};
use crate::value::owned::OwnedDict;
use crate::value::typval_retired::reovim_value_hash_add;
use crate::value::window::{host, tab_scope};
use crate::value::{Dict, DictItem};
use core::mem::offset_of;
use core::ptr::{self, NonNull};
use reovim_state::typed_refs::{buf, win};

/// The one `v:` variable that scripts also reach without the `v:` (nvim's `VV_COMPAT`).
const NAME_WITHOUT_SCOPE: &[u8] = b"version";

/// The scope that a letter in front of a variable name selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VarScope {
    Buffer,
    Window,
    Tab,
    Args,
    Local,
    Global,
    Vim,
    Script,
}

impl VarScope {
    #[inline]
    pub(super) const fn from_byte(b: u8) -> Option<Self> {
        match b {
            b'b' => Some(Self::Buffer),
            b'w' => Some(Self::Window),
            b't' => Some(Self::Tab),
            b'a' => Some(Self::Args),
            b'l' => Some(Self::Local),
            b'g' => Some(Self::Global),
            b'v' => Some(Self::Vim),
            b's' => Some(Self::Script),
            _ => None,
        }
    }

    /// The dictionary of this scope; `None` when it has none now, as `l:` outside a function.
    #[inline]
    pub(super) fn dict(self) -> Option<ScopeDict> {
        ScopeDict::new(match self {
            Self::Global => eval_host::global_dict(),
            Self::Vim => eval_host::vim_dict(),
            Self::Buffer => {
                host::curbuf_live().map_or(ptr::null_mut(), |b| b.read(buf::VARS).cast())
            }
            Self::Window => {
                host::curwin_live().map_or(ptr::null_mut(), |w| w.read(win::VARS).cast())
            }
            Self::Tab => tab_scope::current_dict(),
            Self::Args => userfunc::reovim_user_get_funccal_args_dict(),
            Self::Local => userfunc::reovim_user_get_funccal_local_dict(),
            Self::Script => current_script_dict(),
        })
    }

    /// The variable that `g:`, `b:` and so on is itself.
    fn item(self) -> Option<Variable> {
        Variable::new(match self {
            Self::Global => var_runtime_host::global_scope(),
            Self::Vim => var_runtime_host::vim_scope(),
            Self::Buffer => host::curbuf_live()
                .map_or(ptr::null_mut(), |b| b.field_ptr(buf::SCOPE_VARIABLE).cast()),
            Self::Window => {
                host::curwin_live().map_or(ptr::null_mut(), |w| w.field_ptr(win::WINVAR).cast())
            }
            Self::Tab => tab_scope::current_item(),
            Self::Args => userfunc::reovim_user_get_funccal_args_var(),
            Self::Local => userfunc::reovim_user_get_funccal_local_var(),
            Self::Script => {
                let dict = self.dict()?.0.as_ptr();
                dict.wrapping_byte_sub(offset_of!(ScriptVars, dict))
                    .wrapping_byte_add(offset_of!(ScriptVars, item))
                    .cast()
            }
        })
    }
}

/// The dictionary of a scope, which lives as long as its buffer, window, tab page, script, function
/// call or the editor. It is looked up for one use and not kept while script code runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ScopeDict(NonNull<Dict>);

impl ScopeDict {
    #[inline]
    fn new(dict: *mut Dict) -> Option<Self> {
        NonNull::new(dict).map(Self)
    }

    #[inline]
    pub(super) const fn as_ptr(self) -> *mut Dict {
        self.0.as_ptr()
    }

    #[inline]
    pub(super) fn is_vim(self) -> bool {
        self.as_ptr() == eval_host::vim_dict()
    }

    /// Runs `f` on the dictionary, which it only reads.
    #[inline]
    pub(super) fn with<R>(self, f: impl FnOnce(&Dict) -> R) -> R {
        // SAFETY: the scope is live, see the type.
        f(unsafe { self.0.as_ref() })
    }

    /// Runs `f`, which runs no script code and shows no message, on the dictionary.
    #[inline]
    pub(super) fn with_mut<R>(mut self, f: impl FnOnce(&mut Dict) -> R) -> R {
        // SAFETY: the scope is live, see the type, and nothing else reaches it while `f` runs.
        f(unsafe { self.0.as_mut() })
    }

    /// A reference that keeps the dictionary while script code runs.
    pub(super) fn share(self) -> OwnedDict {
        self.with_mut(OwnedDict::share)
    }

    /// The variable with the name `key`, which has no scope in front.
    #[inline]
    pub(super) fn find(self, key: &[u8]) -> Option<Variable> {
        let slot = self.with(|dict| lookup(&dict.table, key));
        // SAFETY: the lookup gives a slot of the table, which is live.
        let slot = unsafe { &*slot };
        // Not `Dict::find_item_mut`, which works the place of the slot out and looks at it again.
        if is_empty_slot(slot) {
            None
        } else {
            Variable::new(dict_item_from_key(slot.key))
        }
    }
}

/// A variable that was found or made. It is dropped before anything runs that can remove the
/// variable.
#[derive(Clone, Copy)]
pub(super) struct Variable(NonNull<DictItem>);

impl Variable {
    #[inline]
    fn new(item: *mut DictItem) -> Option<Self> {
        NonNull::new(item).map(Self)
    }

    #[inline]
    pub(super) fn of(item: &mut DictItem) -> Self {
        Self(NonNull::from(item))
    }

    /// The `v:` variable at `index`; `None` when the table has no such index.
    #[inline]
    pub(super) fn vim(index: i32) -> Option<Self> {
        let index = usize::try_from(index)
            .ok()
            .filter(|&at| at < VIMVAR_COUNT)?;
        let variable = var_runtime_host::vimvars().wrapping_add(index);
        Self::new(variable.wrapping_byte_add(offset_of!(VimVar, item)).cast())
    }

    /// Makes `scope`, which does not have the name of this variable, find it.
    pub(super) fn add_to(self, scope: ScopeDict) {
        let key = self.with(|item| ptr::from_ref(item.name()));
        // SAFETY: both are live, see the types, and the name ends with a NUL.
        unsafe { reovim_value_hash_add(&raw mut (*scope.as_ptr()).table, key.cast()) };
    }

    /// Runs `f`, which runs no script code and shows no message, on the item of the variable.
    #[inline]
    pub(super) fn with<R>(mut self, f: impl FnOnce(&mut DictItem) -> R) -> R {
        // SAFETY: the item is live, see the type, and nothing else reaches it while `f` runs.
        f(unsafe { self.0.as_mut() })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarName<'a> {
    /// No scope in front: a local variable in a function and a global one elsewhere.
    Bare(&'a [u8]),
    Scoped(VarScope, &'a [u8]),
}

/// Splits the scope from `name`; `None` when no variable can have this name.
fn split_name(name: &[u8]) -> Option<VarName<'_>> {
    match name {
        [letter, b':', key @ ..] => {
            let scope = VarScope::from_byte(*letter)?;
            // Only `g:` has the names of autoload scripts and of dictionaries in names.
            if scope != VarScope::Global && key.iter().any(|c| matches!(c, b':' | b'#')) {
                return None;
            }
            Some(VarName::Scoped(scope, key))
        }
        [] | [b':' | b'#', ..] => None,
        _ => Some(VarName::Bare(name)),
    }
}

/// The `s:` dictionary of the running script. Lua and anonymous scripts get theirs here.
fn script_dict() -> Option<ScopeDict> {
    let context = var_runtime_host::script_context();
    let without_dict = || matches!(context.get().id, SID_STR | SID_LUA);
    let id = context.get().id;
    if id <= 0 && !without_dict() || id > reovim_gc_script_count() {
        return None;
    }
    reovim_evaluator_resolve_context();
    if without_dict() {
        new_context_script();
    }
    VarScope::Script.dict()
}

/// `find_var_ht_dict()`: the scope that `name` leads to, and the name within it, which is empty for a
/// scope itself. `None` when no variable can have this name now.
#[inline]
pub(super) fn scope_of(name: &[u8]) -> Option<(ScopeDict, &[u8])> {
    match split_name(name)? {
        VarName::Bare(NAME_WITHOUT_SCOPE) => Some((VarScope::Vim.dict()?, name)),
        VarName::Bare(key) => {
            let dict = VarScope::Local.dict().or_else(|| {
                // Without this the compiler works out the address of `g:`, a thread local, for the
                // names in a function too and then picks one of the two.
                core::hint::cold_path();
                VarScope::Global.dict()
            });
            Some((dict?, key))
        }
        VarName::Scoped(VarScope::Script, key) => Some((script_dict()?, key)),
        // `map()` and `filter()` read `v:val` for each item. A scope that is known here needs no call.
        VarName::Scoped(VarScope::Vim, key) => Some((VarScope::Vim.dict()?, key)),
        VarName::Scoped(scope, key) => Some((scope.dict()?, key)),
    }
}

/// `find_var_in_ht()`: the variable `key` of `scope`, to which `name` led. `autoload` sources the script
/// that a global variable with a `#` in its name belongs to.
#[inline]
pub(super) fn find_in_scope(
    name: &[u8],
    (scope, key): (ScopeDict, &[u8]),
    autoload: bool,
) -> Option<Variable> {
    if key.is_empty() {
        return VarScope::from_byte(*name.first()?)?.item();
    }
    let found = scope.find(key);
    if found.is_some() || !autoload || scope.as_ptr() != eval_host::global_dict() {
        return found;
    }
    if !crate::runtime::retired::c_script_autoload(key, false) || safe_tv::is_aborting() {
        return None;
    }
    scope.find(key)
}

/// The variable `name` and the scope that the name leads to. The variable itself can be in the same
/// scope of a function around the running lambda.
#[inline]
pub(super) fn find_with_scope(name: &[u8], autoload: bool) -> Option<(ScopeDict, Variable)> {
    let place = scope_of(name)?;
    let found = find_in_scope(name, place, autoload)
        .or_else(|| userfunc::find_in_closures(name, autoload).map(|(_, variable)| variable));
    Some((place.0, found?))
}

/// `find_var()`: the variable `name`.
#[inline]
pub(super) fn find_variable(name: &[u8], autoload: bool) -> Option<Variable> {
    find_with_scope(name, autoload).map(|(_, variable)| variable)
}

#[cfg(test)]
mod tests {
    use super::{VarName, VarScope, split_name};

    #[test]
    fn a_name_is_split_from_its_scope() {
        assert_eq!(split_name(b"foo"), Some(VarName::Bare(b"foo")));
        assert_eq!(split_name(b"a"), Some(VarName::Bare(b"a")));
        assert_eq!(split_name(b"fo:o"), Some(VarName::Bare(b"fo:o")));
        for illegal in [
            b"".as_slice(),
            b":",
            b"#",
            b":foo",
            b"#foo",
            b"#:foo",
            b"::",
            b"x:foo",
        ] {
            assert_eq!(split_name(illegal), None);
        }
        let global = VarName::Scoped(VarScope::Global, b"auto#fn");
        assert_eq!(split_name(b"g:auto#fn"), Some(global));
        assert_eq!(split_name(b"b:auto#fn"), None);
        let scope_itself = VarName::Scoped(VarScope::Script, b"");
        assert_eq!(split_name(b"s:"), Some(scope_itself));
    }
}
