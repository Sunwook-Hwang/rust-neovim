//! The user commands: one table for all buffers and one for each buffer that has its own.
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::message::FormatArg;
use crate::script::{LuaCallback, api_value::truncate_at_nul};
use crate::value::abi_types::ScriptContext;
use reovim_base::buffer_store::BufferNumber;
use std::{
    cell::RefCell, cmp::Ordering, collections::HashMap, ffi::CString, mem::ManuallyDrop, rc::Rc,
};

/// A callback of the native script engine that the editor keeps, released when dropped.
pub struct NativeCallback(i32);

impl NativeCallback {
    /// The owner of `reference`, which nobody else releases.
    pub const fn owned(reference: i32) -> Self {
        Self(reference)
    }

    pub const fn reference(&self) -> i32 {
        self.0
    }
}

impl Drop for NativeCallback {
    fn drop(&mut self) {
        crate::script::free_ref(crate::script::ScriptEngine::Native, self.0);
    }
}

/// What a user command runs instead of its replacement text, which only describes it then.
pub enum Callback {
    Lua(LuaCallback),
    Native(NativeCallback),
}

/// What `:command` and `nvim_create_user_command()` say about a command besides its name and text.
pub struct Definition {
    pub flags: u32,
    pub default: i64,
    pub completion: i32,
    pub address: i32,
    pub completion_argument: Option<CString>,
    pub completion_callback: Option<LuaCallback>,
    pub preview: Option<LuaCallback>,
    pub callback: Option<Callback>,
}

/// A user command. The tables share it with whoever runs, lists or completes it: a command that
/// deletes or defines itself again while it runs only leaves the table.
pub struct Command {
    pub name: CString,
    pub replacement: CString,
    pub context: ScriptContext,
    pub definition: Definition,
}

type Commands = Vec<Rc<Command>>;

#[derive(Default)]
struct Tables {
    global: Commands,
    buffers: HashMap<BufferNumber, Commands>,
}

thread_local! {
    // Never dropped: the script engines are gone when the thread ends.
    static TABLES: ManuallyDrop<RefCell<Tables>> = ManuallyDrop::new(RefCell::default());
}

/// Names one table. Its commands are sorted by name. Nothing is borrowed between two calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Global,
    Buffer(BufferNumber),
}

impl Table {
    /// The commands of the buffer that a command line works on: not the command-line window.
    pub(super) fn local() -> Self {
        Self::Buffer(BufferNumber::of_opt(
            super::boundary::command_context_window().and_then(|window| window.buffer()),
        ))
    }

    /// The commands of the current buffer.
    pub fn current() -> Self {
        Self::Buffer(BufferNumber::of_opt(curbuf_live()))
    }

    /// The table that the number of a user command means, `None` for a builtin one.
    pub(super) fn of_command(kind: i32) -> Option<Self> {
        match kind {
            retired::CMD_USER => Some(Self::Global),
            retired::CMD_USER_BUF => Some(Self::local()),
            _ => None,
        }
    }

    /// `f` must not reach the tables to change them.
    pub(super) fn read<R>(self, f: impl FnOnce(&[Rc<Command>]) -> R) -> R {
        TABLES.with(|tables| {
            let tables = tables.borrow();
            f(match self {
                Self::Global => &tables.global,
                Self::Buffer(number) => tables.buffers.get(&number).map_or(&[], Vec::as_slice),
            })
        })
    }

    fn change<R>(self, f: impl FnOnce(&mut Commands) -> R) -> R {
        TABLES.with(|tables| {
            let mut tables = tables.borrow_mut();
            f(match self {
                Self::Global => &mut tables.global,
                Self::Buffer(number) => tables.buffers.entry(number).or_default(),
            })
        })
    }

    pub fn count(self) -> usize {
        self.read(<[_]>::len)
    }

    pub fn get(self, index: usize) -> Option<Rc<Command>> {
        self.read(|commands| commands.get(index).cloned())
    }

    /// Deletes the command `name`, the first one when the API made several (a name with a NUL inside
    /// is kept up to it); false when there is none.
    pub fn remove(self, name: &[u8]) -> bool {
        let place = self.read(|commands| {
            let first = commands.partition_point(|command| command.name.to_bytes() < name);
            let found = commands.get(first)?.name.to_bytes() == name;
            found.then_some(first)
        });
        // The callbacks are released when the table is not borrowed any more.
        let removed = place.map(|index| self.change(|commands| commands.remove(index)));
        removed.is_some()
    }

    /// Deletes all commands.
    pub fn clear(self) {
        let removed = TABLES.with(|tables| {
            let mut tables = tables.borrow_mut();
            match self {
                Self::Global => core::mem::take(&mut tables.global),
                Self::Buffer(number) => tables.buffers.remove(&number).unwrap_or_default(),
            }
        });
        // The callbacks are released when the table is not borrowed any more.
        drop(removed);
    }
}

/// Compares like `strncmp()` over the length of `name` and then by length: a name from the API that
/// has a NUL inside is longer than the text that is kept of it.
fn compare_bounded_c_name(name: &[u8], candidate: &[u8]) -> Ordering {
    match truncate_at_nul(name).cmp(candidate) {
        Ordering::Equal => name.len().cmp(&candidate.len()),
        ord => ord,
    }
}

/// `text` as a C string that ends at its first NUL.
pub(super) fn c_string(text: &[u8]) -> CString {
    CString::new(truncate_at_nul(text)).unwrap_or_default()
}

/// The place of the command `name`: `Ok` when it is there, `Err` where it goes.
fn find_place<'a>(
    len: usize,
    name: &[u8],
    candidate_at: impl Fn(usize) -> &'a [u8],
) -> Result<usize, usize> {
    let (mut left, mut right) = (0, len);
    while left < right {
        let middle = left + (right - left) / 2;
        if compare_bounded_c_name(name, candidate_at(middle)).is_gt() {
            left = middle + 1;
        } else {
            right = middle;
        }
    }
    if left < len && compare_bounded_c_name(name, candidate_at(left)).is_eq() {
        Ok(left)
    } else {
        Err(left)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct DelCommandArg<'a> {
    buffer_only: bool,
    name: &'a [u8],
}

fn parse_delcommand_arg(arg: &[u8]) -> DelCommandArg<'_> {
    if let Some(rest) = arg.strip_prefix(b"-buffer")
        && matches!(rest.first(), Some(b' ' | b'\t'))
    {
        DelCommandArg {
            buffer_only: true,
            name: super::attributes::skip_blanks(rest),
        }
    } else {
        DelCommandArg {
            buffer_only: false,
            name: arg,
        }
    }
}

/// `:comclear`
pub(crate) fn reovim_ex_comclear() {
    Table::Global.clear();
    Table::current().clear();
}

/// A name as the name providers of the completion hand it out: it stays until the command is
/// deleted, and they copy it at once.
pub(super) fn lent(name: &CStr) -> *mut u8 {
    name.as_ptr().cast_mut().cast()
}

/// The names of the commands of the buffer and then the global ones. A global one that the buffer
/// has too is empty; null after the last.
pub(crate) fn reovim_get_user_commands(index: i32) -> *mut u8 {
    let Ok(index) = usize::try_from(index) else {
        return ptr::null_mut();
    };
    Table::local().read(|local| {
        if let Some(command) = local.get(index) {
            return lent(&command.name);
        }
        Table::Global.read(|global| {
            let Some(command) = global.get(index - local.len()) else {
                return ptr::null_mut();
            };
            let hidden = local
                .binary_search_by(|entry| entry.name.cmp(&command.name))
                .is_ok();
            lent(if hidden { c"" } else { &command.name })
        })
    })
}
pub fn reovim_expand_user_command_name(index: i32) -> *mut u8 {
    reovim_get_user_commands(index - retired::CMD_SIZE)
}
/// The user command that a command number and its index mean.
pub fn user_command(index: i32, kind: i32) -> Option<Rc<Command>> {
    Table::of_command(kind)?.get(usize::try_from(index).ok()?)
}
pub(crate) fn reovim_get_user_cmd_addr_type(index: i32) -> *mut u8 {
    usize::try_from(index)
        .ok()
        .and_then(|index| retired::addr_type_complete.get(index))
        .map_or(ptr::null_mut(), |item| lent(item.name))
}

/// `:delcommand`
pub(crate) fn reovim_ex_delcommand(argument: &CStr) {
    let parsed = parse_delcommand_arg(argument.to_bytes());
    if !Table::current().remove(parsed.name)
        && (parsed.buffer_only || !Table::Global.remove(parsed.name))
    {
        retired::reovim_usercmd_native_registry_error(
            if parsed.buffer_only { 2 } else { 1 },
            FormatArg::Bytes(parsed.name),
        );
    }
}

/// Defines the command `name` in `table`. `shown` is what the error message says when it exists
/// already and may not be replaced; then the result is false.
pub fn add_command(
    table: Table,
    name: &[u8],
    shown: &[u8],
    replacement: &[u8],
    definition: Definition,
    force: bool,
) -> bool {
    let mut context = reovim_base::editor_globals::CURRENT_SCRIPT.get();
    let replacement = c_string(&reovim_base::keycodes::replace_termcodes(
        replacement,
        0,
        0,
        None,
        reovim_base::option_values::CPOPTIONS.read().to_bytes(),
    ));
    let (place, may_replace) = table.read(|commands| {
        let place = find_place(commands.len(), name, |index| {
            commands[index].name.to_bytes()
        });
        let may_replace = place.is_err()
            || force
            || place.is_ok_and(|index| {
                let old = commands[index].context;
                old.id == context.id && old.sequence != context.sequence
            });
        (place, may_replace)
    });
    if !may_replace {
        retired::reovim_usercmd_native_registry_error(0, FormatArg::Bytes(shown));
        return false;
    }
    context.line += retired::reovim_usercmd_native_registry_sourcing();
    crate::upcalls::reovim_lua_set_sctx(&mut context);
    let command = Rc::new(Command {
        name: c_string(name),
        replacement,
        context,
        definition,
    });
    let replaced = table.change(|commands| match place {
        Ok(index) => Some(core::mem::replace(&mut commands[index], command)),
        Err(index) => {
            commands.insert(index, command);
            None
        }
    });
    // Its callbacks are released when the table is not borrowed any more.
    drop(replaced);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_bounded_c_name_handles_prefixes_exact_and_embedded_nul() {
        assert_eq!(compare_bounded_c_name(b"Foo", b"Foo"), Ordering::Equal);
        assert_eq!(compare_bounded_c_name(b"Foo", b"FooBar"), Ordering::Less);
        assert_eq!(compare_bounded_c_name(b"FooBar", b"Foo"), Ordering::Greater);
        assert_eq!(compare_bounded_c_name(b"Alpha", b"Beta"), Ordering::Less);
        assert_eq!(compare_bounded_c_name(b"Foo\0x", b"Foo"), Ordering::Greater);
        assert_eq!(compare_bounded_c_name(b"Foo\0x", b"FooB"), Ordering::Less);
    }

    #[test]
    fn find_place_locates_sorted_slot_and_duplicates() {
        let names: &[&[u8]] = &[b"Alpha", b"Beta", b"Delta", b"Gamma"];
        let place = |name: &[u8]| find_place(names.len(), name, |index| names[index]);
        assert_eq!(place(b"Beta"), Ok(1));
        assert_eq!(place(b"Alpha"), Ok(0));
        assert_eq!(place(b"Charlie"), Err(2));
        assert_eq!(place(b"Zeta"), Err(4));
        assert_eq!(place(b"Bet"), Err(1));
        // The kept name ends at the NUL, the length does not.
        assert_eq!(place(b"Beta\0x"), Err(2));
        assert_eq!(find_place(0, b"Beta", |index| names[index]), Err(0));
    }

    #[test]
    fn parse_delcommand_arg_handles_buffer_flag_and_plain_names() {
        assert_eq!(
            parse_delcommand_arg(b"-buffer   MyCmd"),
            DelCommandArg {
                buffer_only: true,
                name: b"MyCmd",
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"-buffer\tFoo"),
            DelCommandArg {
                buffer_only: true,
                name: b"Foo",
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"-bufferExtra"),
            DelCommandArg {
                buffer_only: false,
                name: b"-bufferExtra",
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"PlainCmd"),
            DelCommandArg {
                buffer_only: false,
                name: b"PlainCmd",
            }
        );
    }

    fn command(name: &CStr) -> Rc<Command> {
        Rc::new(Command {
            name: name.into(),
            replacement: CString::default(),
            context: ScriptContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            },
            definition: Definition {
                flags: 0,
                default: 0,
                completion: 0,
                address: 0,
                completion_argument: None,
                completion_callback: None,
                preview: None,
                callback: None,
            },
        })
    }

    #[test]
    fn a_command_that_is_held_outlives_its_table() {
        let table = Table::Buffer(BufferNumber::from(7));
        assert_eq!(table.count(), 0);
        assert!(!table.remove(b"Alpha"));
        table.change(|commands| commands.extend([command(c"Alpha"), command(c"Beta")]));
        assert_eq!(Table::Global.count(), 0);
        let held = table.get(1).expect("two commands");
        assert!(table.remove(b"Beta"));
        assert!(!table.remove(b"Beta"));
        assert_eq!(table.count(), 1);
        table.clear();
        assert!(table.get(0).is_none());
        assert_eq!(held.name.as_c_str(), c"Beta");
    }
}
