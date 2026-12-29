//! Variables by name: the scope that a name leads to, and the item that the scope has for it.
use super::vars::retired::{
    SID_LUA, SID_STR, current_script_dict, new_context_script, reovim_evaluator_resolve_context,
    var_runtime_host,
};
use super::{eval_host, safe_tv, userfunc};
use crate::value::shared::OwnedDict;
use crate::value::window::{host, scope_vars};
use crate::value::{
    Dict, Value,
    dict_item::{DictItem, OwnedItem},
};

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
        let dict = match self {
            Self::Global => Some(eval_host::global_scope()),
            Self::Vim => Some(eval_host::vim_scope()),
            Self::Buffer => host::curbuf_live().and_then(scope_vars::of_buffer),
            Self::Window => host::curwin_live().and_then(scope_vars::of_window),
            Self::Tab => scope_vars::of_current_tab(),
            Self::Args => userfunc::args_in_view(),
            Self::Local => userfunc::locals_in_view(),
            Self::Script => current_script_dict(),
        };
        dict.map(ScopeDict)
    }

    /// The variable that `g:`, `b:` and so on is itself.
    fn item(self) -> Option<Variable> {
        let scope = self.dict()?;
        Some(Variable { scope, at: None })
    }
}

/// The dictionary of a scope. It stays while this is there, but script code can change it.
#[derive(Clone)]
pub(super) struct ScopeDict(OwnedDict);

impl ScopeDict {
    #[inline]
    pub(super) fn is_vim(&self) -> bool {
        eval_host::is_vim_scope(&self.0)
    }

    #[inline]
    fn is_global(&self) -> bool {
        eval_host::is_global_scope(&self.0)
    }

    /// Whether this is the dictionary that `scope` has now.
    pub(super) fn is_of(&self, scope: VarScope) -> bool {
        scope.dict().is_some_and(|dict| dict.0.same(&self.0))
    }

    /// Runs `f` on the dictionary.
    #[inline]
    pub(super) fn with<R>(&self, f: impl FnOnce(&OwnedDict) -> R) -> R {
        f(&self.0)
    }

    /// A reference that keeps the dictionary while script code runs.
    pub(super) fn share(&self) -> OwnedDict {
        self.0.clone()
    }

    /// The variable with the name `key`, which has no scope in front.
    #[inline]
    pub(super) fn find(&self, key: &[u8]) -> Option<Variable> {
        let at = Some(self.0.place_of(key)?);
        let scope = self.clone();
        Some(Variable { scope, at })
    }

    /// Adds a variable. False, and an internal error, when there is one with this name already.
    #[inline]
    pub(super) fn add(&self, key: &[u8], value: Value, flags: u8) -> bool {
        match self.0.add_item(key, value, flags) {
            Ok(()) => true,
            Err(mut value) => {
                value.clear();
                false
            }
        }
    }
}

/// A variable that was found or made. It is dropped before anything runs that can add or remove a
/// variable: from then on there may be another one, or none.
#[derive(Clone)]
pub(super) struct Variable {
    scope: ScopeDict,
    /// Its slot in the table; `None` for the variable that the scope is itself.
    at: Option<usize>,
}

impl Variable {
    /// Runs `f`, which runs no script code and shows no message, on the item of the variable.
    #[inline]
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut DictItem) -> R) -> Option<R> {
        match self.at {
            Some(at) => self.scope.0.change().item_at_mut(at).map(f),
            None => Some(self.with_scope_item(f)),
        }
    }

    /// Runs `f`, which runs no script code and shows no message, on the item of the variable.
    #[inline]
    pub(super) fn read<R>(&self, f: impl FnOnce(&DictItem) -> R) -> Option<R> {
        match self.at {
            Some(at) => self.scope.0.look().item_at(at).map(f),
            None => Some(self.with_scope_item(|item| f(item))),
        }
    }

    /// Runs `f` on the variable that the scope is itself, which script code cannot change.
    fn with_scope_item<R>(&self, f: impl FnOnce(&mut DictItem) -> R) -> R {
        let value = Value::from(self.scope.share()).locked(2);
        let mut item = OwnedItem::new(b"", value, DictItem::READ_ONLY | DictItem::FIXED);
        let result = f(&mut item);
        item.into_value().clear();
        result
    }

    /// The scope that has the variable.
    pub(super) fn scope(&self) -> &ScopeDict {
        &self.scope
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
    let context = &reovim_base::editor_globals::CURRENT_SCRIPT;
    let without_dict = || matches!(context.get().id, SID_STR | SID_LUA);
    let id = context.get().id;
    if id <= 0 && !without_dict() || id > crate::value::script_table::count() {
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
    // A Dictionary can have an item without a name. `g:` is not that one.
    if !key.is_empty()
        && let Some(at) = scope.0.place_of(key)
    {
        let at = Some(at);
        return Some(Variable { scope, at });
    }
    find_missing(name, (scope, key), autoload)
}

/// As [`find_in_scope`], for a `key` that is empty or that `scope` does not have.
fn find_missing(name: &[u8], (scope, key): (ScopeDict, &[u8]), autoload: bool) -> Option<Variable> {
    if key.is_empty() {
        return VarScope::from_byte(*name.first()?)?.item();
    }
    if !autoload || !scope.is_global() {
        return None;
    }
    if !crate::runtime::retired::c_script_autoload(key, false) || safe_tv::is_aborting() {
        return None;
    }
    scope.find(key)
}

/// `find_var()`: the variable `name`. It can be in the same scope of a function around the running
/// lambda.
#[inline]
pub(super) fn find_variable(name: &[u8], autoload: bool) -> Option<Variable> {
    find_in_scope(name, scope_of(name)?, autoload)
        .or_else(|| userfunc::find_in_closures(name, autoload))
}

/// Runs `read`, which runs no script code and shows no message, on the variable that [`find_variable`]
/// gives.
#[inline]
pub(super) fn read_variable<R>(
    name: &[u8],
    autoload: bool,
    read: impl FnOnce(&DictItem) -> R,
) -> Option<R> {
    let mut read = Some(read);
    // Nearly every read is of a local variable or of `v:val` and the like: no reference is counted for it.
    let mut find = |key: &[u8], dict: &Dict| {
        let items = dict.look();
        let item = items.find_item(key)?;
        read.take().map(|read| read(item))
    };
    let hot = match split_name(name)? {
        VarName::Scoped(VarScope::Vim, key @ [_, ..]) => {
            Some(eval_host::read_vim_scope(|dict| find(key, dict)))
        }
        VarName::Bare(key) if key != NAME_WITHOUT_SCOPE => {
            userfunc::read_locals(|dict| find(key, dict))
        }
        _ => None,
    };
    if let Some(Some(value)) = hot {
        return Some(value);
    }
    let read = read?;
    if hot.is_some() {
        return userfunc::find_in_closures(name, autoload)?.read(|item| read(item));
    }
    let (scope, key) = scope_of(name)?;
    if !key.is_empty()
        && let Some(item) = scope.0.look().find_item(key)
    {
        return Some(read(item));
    }
    find_missing(name, (scope, key), autoload)
        .or_else(|| userfunc::find_in_closures(name, autoload))?
        .read(|item| read(item))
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
