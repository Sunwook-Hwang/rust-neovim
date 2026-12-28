//! The scripts that the editor knows, by their ID. A script stays as long as the editor, and owns its
//! name, its `s:` variables and what the profiler counted for it.
use super::{Dict, abi_types::ScriptContext, expr_types::LineProfile, owned::OwnedDict};
use core::{cell::RefCell, ffi::CStr, mem::ManuallyDrop};
use std::{ffi::CString, rc::Rc};

/// What the profiler counted for a script.
#[derive(Default)]
pub struct Profile {
    pub profiling: bool,
    /// The functions of the script are profiled too.
    pub force: bool,
    pub child: u64,
    pub nesting: i32,
    pub count: i32,
    pub total: u64,
    pub own: u64,
    pub start: u64,
    pub children: u64,
    pub lines: Vec<LineProfile>,
    pub line_start: u64,
    pub line_children: u64,
    pub line_wait: u64,
    /// The line that runs, or -1.
    pub line_index: i32,
    pub line_executed: i32,
}

impl Profile {
    /// `profile_init()`.
    pub fn begin(&mut self) {
        self.count = 0;
        self.total = 0;
        self.own = 0;
        self.lines = Vec::new();
        self.line_index = -1;
        self.profiling = true;
        self.nesting = 0;
    }
}

/// `scriptitem_T`.
pub struct Script {
    /// Its full name, or none for a text that has no file.
    pub name: Option<Rc<CStr>>,
    pub lua: bool,
    pub variables: OwnedDict,
    pub profile: RefCell<Profile>,
}

thread_local! {
    /// It stays at the end of the thread, as the scripts do.
    static SCRIPTS: ManuallyDrop<RefCell<Vec<Rc<Script>>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// Adds a script and gives its ID, the next one.
pub fn add(name: Option<&CStr>, lua: bool) -> i32 {
    // The scope counts as shared for good, so it is never freed.
    let variables = Box::leak(Box::new(Dict::empty()));
    variables.start_scope(1);
    let script = Script {
        name: name.map(Rc::from),
        lua,
        variables: OwnedDict::share(variables),
        profile: RefCell::default(),
    };
    SCRIPTS.with(|scripts| {
        let mut scripts = scripts.borrow_mut();
        scripts.push(Rc::new(script));
        scripts.len() as i32
    })
}

/// The largest ID.
#[inline]
pub fn count() -> i32 {
    SCRIPTS.with(|scripts| scripts.borrow().len()) as i32
}

#[inline]
fn with<R>(id: i32, look: impl FnOnce(&Rc<Script>) -> R) -> Option<R> {
    let index = usize::try_from(id).ok()?.checked_sub(1)?;
    SCRIPTS.with(|scripts| scripts.borrow().get(index).map(look))
}

/// The script `id`, none when there is no such one.
pub fn find(id: i32) -> Option<Rc<Script>> {
    with(id, Rc::clone)
}

/// The scripts, the oldest first.
pub fn all() -> Vec<Rc<Script>> {
    SCRIPTS.with(|scripts| scripts.borrow().clone())
}

/// The name of the script `id`, none for a text that has no file.
pub fn name(id: i32) -> Option<Rc<CStr>> {
    with(id, |script| script.name.clone()).flatten()
}

/// The `s:` variables of the script `id`, null when there is no such script.
#[inline]
pub fn variables(id: i32) -> *mut Dict {
    with(id, |script| script.variables.as_ptr()).unwrap_or(core::ptr::null_mut())
}

/// A reference to the `s:` variables of the script `id`.
pub fn shared_variables(id: i32) -> Option<OwnedDict> {
    with(id, |script| script.variables.clone())
}

/// `script_is_lua()`.
pub fn is_lua(id: i32) -> bool {
    id == -8 || with(id, |script| script.lua) == Some(true)
}

/// `find_script_by_name()`: the ID of the newest script with this full name, or -1.
pub fn find_by_name(name: &CStr) -> i32 {
    let same = |script: &Rc<Script>| {
        let known = script.name.as_deref();
        known.is_some_and(|known| crate::paths::native::same_name(known, name))
    };
    let index = SCRIPTS.with(|scripts| scripts.borrow().iter().rposition(same));
    index.map_or(-1, |index| index as i32 + 1)
}

/// `get_scriptname()`: how a message names the script of `context`.
pub fn shown_name(context: ScriptContext) -> CString {
    let fixed = match context.id {
        -1 => c"modeline",
        -2 => c"--cmd argument",
        -3 => c"-c argument",
        -4 => c"environment variable",
        -5 => c"error handler",
        -7 => c"changed window size",
        -8 => c"Lua",
        -10 => c"anonymous :source",
        id => {
            let text = if id == -9 {
                format!("API client (channel id {})", context.channel).into_bytes()
            } else if let Some(name) = name(id) {
                name_from_home(&name)
            } else {
                format!("anonymous :source (script id {id})").into_bytes()
            };
            return CString::new(text).expect("a name has no NUL");
        }
    };
    fixed.to_owned()
}

/// `path` with the home directory as `~`.
pub fn name_from_home(path: &CStr) -> Vec<u8> {
    let path = path.to_bytes();
    let mut text = vec![0; path.len() + 3];
    let length = crate::environment::home::home_replace_into(path, &mut text, true);
    text.truncate(length);
    text
}

#[cfg(test)]
mod tests {
    use super::{ScriptContext, add, count, find, is_lua, name, shown_name, variables};

    #[test]
    fn a_script_without_a_file_has_no_name() {
        let id = add(None, false);
        assert_eq!((id, count()), (1, 1));
        assert!(name(id).is_none() && find(0).is_none() && find(-1).is_none() && find(2).is_none());
        assert!(!variables(id).is_null() && variables(2).is_null());
        assert!(!is_lua(id) && is_lua(-8));
    }

    #[test]
    fn messages_name_what_is_no_script() {
        let shown = |id| {
            shown_name(ScriptContext {
                id,
                sequence: 0,
                line: 0,
                channel: 42,
            })
        };
        assert_eq!(shown(-1).as_c_str(), c"modeline");
        assert_eq!(shown(-9).as_c_str(), c"API client (channel id 42)");
        assert_eq!(shown(-10).as_c_str(), c"anonymous :source");
        assert_eq!(shown(7).as_c_str(), c"anonymous :source (script id 7)");
    }
}
