//! The table of autocommands: for each event its commands, in the order in which they were defined.
//!
//! Nothing of the table is lent out. A borrow of it lasts for one look or one change; what runs, is
//! shown or is compared for longer is held by a count of its own (`Rc`).
use super::registration::FastPatternKind;
use crate::allocation::Arena;
use crate::regex::SharedRegex;
use crate::script::api_build::arena_bytes;
use crate::value::Callback;
use crate::value::abi_types::{AutocmdFilter, AutocmdRow, AutocmdRowAction, ScriptContext};
use core::{
    cell::{OnceCell, RefCell},
    ffi::CStr,
    mem::ManuallyDrop,
    num::NonZeroI32,
};
use std::ffi::CString;
use std::rc::Rc;

/// `NUM_EVENTS`
pub(crate) const COUNT: i32 = crate::autocmd::retired::NUM_EVENTS as i32;

/// What an autocommand pattern is compared with: file names, or one buffer (`<buffer=N>`). It is
/// nvim's `buflocal_nr`, whose 0 is no buffer number, so it cannot be mistaken for a buffer here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PatternScope(Option<NonZeroI32>);

impl PatternScope {
    pub(super) const FILE_NAMES: Self = Self(None);

    /// The scope of `<buffer=number>`.
    pub(super) const fn buffer_local(number: i32) -> Self {
        Self(NonZeroI32::new(number))
    }

    /// The buffer of a buffer-local pattern.
    pub(super) fn buffer(self) -> Option<i32> {
        self.0.map(NonZeroI32::get)
    }

    /// Whether this is the pattern of buffer `number`. A pattern for file names is of no buffer.
    pub(super) fn is_of_buffer(self, number: i32) -> bool {
        self.buffer() == Some(number)
    }
}

/// How a pattern for file names is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternKind {
    /// With the last part of the name, by comparing bytes where that gives what the program would.
    Fast(FastPatternKind),
    /// With the last part of the name.
    Tail,
    /// With the whole name, or the short one.
    WholePath,
}

/// A pattern; commands defined one after the other for the same one share it.
pub(super) struct Pattern {
    pub(super) text: CString,
    pub(super) group: i32,
    pub(super) scope: PatternScope,
    pub(super) kind: PatternKind,
    /// The compiled form. `None` for `<buffer=N>`, and for a fast one until it is needed.
    pub(super) regex: RefCell<Option<SharedRegex>>,
    /// `'regexpengine'` when it was defined: the engine of a program that is made later.
    pub(super) engine: i64,
    /// `<event> Autocommands for "<pattern>"`, made at the first match: what the execution stack
    /// shows while a command of it runs.
    pub(super) name: OnceCell<Rc<CStr>>,
}

/// A callback; the function it holds is given back with the last holder.
pub(super) struct HeldCallback(Callback);

impl HeldCallback {
    pub(super) fn copy_of(callback: &Callback) -> Rc<Self> {
        Rc::new(Self(crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
            callback,
        )))
    }

    pub(super) fn get(&self) -> &Callback {
        &self.0
    }
}

impl Drop for HeldCallback {
    fn drop(&mut self) {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut self.0);
    }
}

/// What an autocommand does.
#[derive(Clone)]
pub(super) enum Handler {
    Command(Rc<CStr>),
    Callback(Rc<HeldCallback>),
}

impl Handler {
    /// The command, or what stands for the callback.
    pub(super) fn text(&self) -> CString {
        match self {
            Self::Command(command) => CStr::to_owned(command),
            Self::Callback(callback) => {
                reovim_expr::value::expression::callback_text(callback.get())
            }
        }
    }
}

/// An autocommand. The place of a deleted one stays until [`cleanup`], as commands that run count
/// the places.
#[derive(Clone)]
pub(super) struct Command {
    /// `None` for a deleted one, and for a `++once` callback while it runs.
    pub(super) pattern: Option<Rc<Pattern>>,
    pub(super) id: i64,
    pub(super) desc: Option<Rc<CStr>>,
    /// `None` for a deleted one.
    pub(super) handler: Option<Handler>,
    pub(super) script: ScriptContext,
    pub(super) once: bool,
    pub(super) nested: bool,
}

/// What a deleted autocommand held. It is dropped when the table is not borrowed: the end of a
/// function can run code that defines autocommands.
type Released = (Option<Rc<Pattern>>, Option<Handler>, Option<Rc<CStr>>);

impl Command {
    /// nvim's `aucmd_del()`; one that was deleted before is left as it is.
    fn release(&mut self) -> Released {
        if self.id > 0 {
            DEAD_IDS.with_borrow_mut(|ids| ids.insert(self.id));
        }
        super::retired::set_need_clean(true);
        (self.pattern.take(), self.handler.take(), self.desc.take())
    }
}

thread_local! {
    /// The commands of each event. They are not dropped at the end of the thread, when the scripts
    /// that the callbacks belong to may be gone: [`reovim_autocmd_free_all`] does that.
    static TABLE: RefCell<ManuallyDrop<[Vec<Command>; COUNT as usize]>> =
        const { RefCell::new(ManuallyDrop::new([const { Vec::new() }; COUNT as usize])) };
    /// Ids of released commands that upstream would still keep as dead slots until the next
    /// `au_cleanup()`. `nvim_del_autocmd` compacts its dead slots at once, and upstream's
    /// `autocmd_delete_id` still reports success for a dead slot, so the id is remembered
    /// here until `cleanup` runs.
    static DEAD_IDS: RefCell<std::collections::HashSet<i64>> =
        RefCell::new(std::collections::HashSet::new());
}

/// Calls `f` with the commands of `event`. It must not run anything that could ask for the table.
fn with_commands<R>(event: i32, f: impl FnOnce(&mut Vec<Command>) -> R) -> R {
    TABLE.with_borrow_mut(|table| f(&mut table[event as usize]))
}

/// Whether `event` has autocommands. Deleted ones count until [`cleanup`], as in Neovim.
pub(super) fn has_commands(event: i32) -> bool {
    event_command_count(event) != 0
}

pub(super) fn event_command_count(event: i32) -> usize {
    TABLE.with_borrow(|table| {
        usize::try_from(event)
            .ok()
            .and_then(|event| table.get(event))
            .map_or(0, Vec::len)
    })
}

/// Goes over the commands of `event` in the places from `start` on and before `end`, the deleted ones
/// too, until `look` gives something. `look` only looks: it must not run anything that could ask for
/// the table.
pub(super) fn find<R>(
    event: i32,
    start: usize,
    end: usize,
    mut look: impl FnMut(usize, &Command) -> Option<R>,
) -> Option<R> {
    TABLE.with_borrow(|table| {
        let commands = &table[event as usize];
        let end = end.min(commands.len());
        commands
            .get(start..end)?
            .iter()
            .enumerate()
            .find_map(|(offset, command)| look(start + offset, command))
    })
}

/// The first command of `event` from place `start` on that is not deleted, with its place. It is held:
/// the table can change while the caller has it.
pub(super) fn next_live(event: i32, start: usize) -> Option<(usize, Rc<Pattern>, Command)> {
    find(event, start, usize::MAX, |place, command| {
        let pattern = command.pattern.as_ref()?;
        Some((place, Rc::clone(pattern), command.clone()))
    })
}

/// Whether `event` has an autocommand with a pattern for which `matches` holds.
pub(super) fn any_live_pattern(event: i32, matches: impl Fn(&Pattern) -> bool) -> bool {
    find(event, 0, usize::MAX, |_, command| {
        command
            .pattern
            .as_deref()
            .filter(|pat| matches(pat))
            .map(drop)
    })
    .is_some()
}

/// The pattern of the last command of `event` that is not deleted.
pub(super) fn last_pattern(event: i32) -> Option<Rc<Pattern>> {
    with_commands(event, |commands| {
        commands.iter().rev().find_map(|ac| ac.pattern.clone())
    })
}

/// Adds `command` after the other ones of `event`.
pub(super) fn add(event: i32, command: Command) {
    with_commands(event, |commands| commands.push(command));
}

/// Deletes the first command of `event` from place `start` on for which `which` holds, and gives its
/// place. What it held is dropped before this returns.
fn delete_next(event: i32, start: usize, which: impl Fn(&Command) -> bool) -> Option<usize> {
    let (place, released) = with_commands(event, |commands| {
        let place = start + commands.get(start..)?.iter().position(which)?;
        Some((place, commands[place].release()))
    })?;
    drop(released);
    Some(place)
}

/// Deletes the commands of `event` with a pattern for which `which` holds, and calls `deleted` after
/// each one.
pub(super) fn delete_matching(
    event: i32,
    which: impl Fn(&Pattern) -> bool,
    mut deleted: impl FnMut(),
) {
    let mut start = 0;
    while let Some(place) =
        delete_next(event, start, |ac| ac.pattern.as_deref().is_some_and(&which))
    {
        deleted();
        start = place + 1;
    }
}

/// Takes the pattern from the command at `place`, so that it is not found while it runs.
pub(super) fn hide(event: i32, place: usize) {
    // The active command holds the pattern too: nothing ends here.
    let pattern = with_commands(event, |commands| {
        commands.get_mut(place).and_then(|ac| ac.pattern.take())
    });
    drop(pattern);
}

/// Deletes the command at `place`.
pub(super) fn delete_at(event: i32, place: usize) {
    let released = with_commands(event, |commands| {
        commands.get_mut(place).map(Command::release)
    });
    drop(released);
}

/// Takes the deleted commands of `event` out and gives what they still held. With `keep_one`, one of
/// them stays when there are no others: Neovim's checks for an empty list still see the event then.
fn compact(event: i32, keep_one: bool) -> Vec<Released> {
    with_commands(event, |commands| {
        let mut held = Vec::new();
        if keep_one && commands.iter().all(|ac| ac.pattern.is_none()) {
            let first = commands.len().min(1);
            for ac in commands.drain(first..) {
                held.extend(ac.handler.map(|handler| (None, Some(handler), ac.desc)));
            }
            return held;
        }
        commands.retain_mut(|ac| {
            if ac.pattern.is_none() && ac.handler.is_some() {
                held.push((None, ac.handler.take(), ac.desc.take()));
            }
            ac.pattern.is_some()
        });
        if commands.is_empty() {
            *commands = Vec::new();
        }
        held
    })
}

/// The autocommands of `event` that `filter` lets through. Nothing of the table is lent: the texts
/// are copies in `arena`, so that a caller may define and delete autocommands while it has them.
pub(crate) fn rows(
    event: i32,
    filter: AutocmdFilter<'_>,
    mut arena: Option<&mut Arena>,
) -> Vec<AutocmdRow> {
    let mut rows = Vec::new();
    let mut place = 0;
    while let Some((at, pat, ac)) = next_live(event, place) {
        place = at + 1;
        let shown = filter.group.is_none_or(|group| group == pat.group)
            && (filter.patterns.is_empty() || filter.patterns.contains(&pat.text.as_bytes()))
            && filter.id.is_none_or(|id| id == ac.id);
        let Some(handler) = ac.handler.filter(|_| shown) else {
            continue;
        };
        let mut copy = |text: &CStr| arena_bytes(arena.as_deref_mut(), text.to_bytes());
        let action = match &handler {
            Handler::Command(command) => AutocmdRowAction::Command(copy(command)),
            Handler::Callback(callback) => match callback.get().script() {
                Some((engine, id)) => AutocmdRowAction::Script(engine, id),
                None => AutocmdRowAction::Function(copy(&handler.text())),
            },
        };
        rows.push(AutocmdRow {
            id: ac.id,
            group: pat.group,
            group_name: (pat.group != super::groups::AUGROUP_DEFAULT)
                .then(|| super::groups::shown_name(pat.group))
                .flatten()
                .map(|name| copy(name.as_c_str())),
            desc: ac.desc.as_deref().map(&mut copy),
            action,
            pattern: copy(&pat.text),
            once: ac.once,
            buffer: pat.scope.buffer(),
        });
    }
    rows
}

/// Whether each autocommand of `event` calls a Lua function.
pub(crate) fn all_call_lua(event: i32) -> bool {
    find(event, 0, usize::MAX, |_, ac| {
        let calls_lua = matches!(&ac.handler, Some(Handler::Callback(callback))
            if matches!(callback.get(), Callback::Lua(_)));
        (ac.pattern.is_some() && !calls_lua).then_some(())
    })
    .is_none()
}

/// nvim's `au_cleanup()`: takes the deleted commands out, unless autocommands run.
pub(super) fn cleanup() {
    if reovim_base::editor_globals::autocmd_busy() != 0 || !super::retired::need_clean() {
        return;
    }
    super::retired::set_need_clean(false);
    DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
    for event in 0..COUNT {
        drop(compact(event, false));
    }
}
pub fn reovim_autocmd_delete_group_event(event: i32, group: i32, _h: *const core::ffi::c_void) {
    let range = if event < 0 {
        0..COUNT
    } else {
        event..(event + 1)
    };
    for ev in range {
        delete_matching(ev, |pat| pat.group == group, || {});
    }
    // Also when the group had none: it ends the time in which deleted ids still count as deleted now.
    cleanup();
    super::registration::maybe_dump_stats();
}
pub fn reovim_autocmd_delete_id(id: i64, _h: *const core::ffi::c_void) -> bool {
    debug_assert!(id > 0);
    let mut success = DEAD_IDS.with_borrow(|ids| ids.contains(&id));
    let idle = reovim_base::editor_globals::autocmd_busy() == 0;
    // Most events have none: one look at the table finds the others.
    let used: [bool; COUNT as usize] =
        TABLE.with_borrow(|table| core::array::from_fn(|event| !table[event].is_empty()));
    for event in (0..COUNT).filter(|&event| used[event as usize]) {
        let mut start = 0;
        while let Some(place) = delete_next(event, start, |ac| ac.id == id) {
            success = true;
            start = place + 1;
        }
        if idle {
            drop(compact(event, true));
        }
    }
    success
}
pub fn reovim_autocmd_free_all(_h: *const core::ffi::c_void) {
    for event in 0..COUNT {
        let commands = with_commands(event, core::mem::take);
        drop(commands);
    }
    super::retired::set_need_clean(false);
    DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
    super::groups::clear_all();
    super::registration::free_interned_regexes();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: i64, text: &CStr) -> Command {
        Command {
            pattern: Some(Rc::new(Pattern {
                text: text.to_owned(),
                group: 1,
                scope: PatternScope::FILE_NAMES,
                kind: PatternKind::Fast(FastPatternKind::Literal),
                regex: RefCell::new(None),
                engine: 0,
                name: OnceCell::new(),
            })),
            id,
            desc: None,
            handler: Some(Handler::Command(c"echo".into())),
            script: ScriptContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            },
            once: false,
            nested: false,
        }
    }

    fn ids(event: i32) -> Vec<i64> {
        let mut ids = Vec::new();
        find(event, 0, usize::MAX, |_, ac| {
            ids.extend(ac.pattern.as_ref().map(|_| ac.id));
            None::<()>
        });
        ids
    }

    #[test]
    fn deleted_commands_keep_their_places_until_they_are_taken_out() {
        for (id, text) in [(1, c"a"), (2, c"b"), (3, c"a"), (4, c"c")] {
            add(0, command(id, text));
        }
        let mut count = 0;
        delete_matching(0, |pat| pat.text.as_bytes() == b"a", || count += 1);
        assert_eq!(count, 2);
        assert_eq!(event_command_count(0), 4);
        assert_eq!(ids(0), [2, 4]);
        assert_eq!(next_live(0, 2).map(|(place, ..)| place), Some(3));
        assert!(compact(0, false).is_empty());
        assert_eq!((event_command_count(0), ids(0)), (2, vec![2, 4]));
    }

    #[test]
    fn a_held_command_outlives_its_place() {
        add(1, command(7, c"x"));
        let (place, pattern, held) = next_live(1, 0).expect("it was added");
        delete_at(1, place);
        assert!(has_commands(1) && next_live(1, 0).is_none());
        for id in 8..40 {
            add(1, command(id, c"y"));
        }
        assert_eq!(pattern.text.as_c_str(), c"x");
        assert_eq!(held.handler.expect("held").text().as_c_str(), c"echo");
    }

    #[test]
    fn a_hidden_command_is_not_found_and_keeps_its_handler_until_it_is_taken_out() {
        add(2, command(9, c"x"));
        hide(2, 0);
        assert!(!any_live_pattern(2, |_| true));
        assert_eq!(compact(2, false).len(), 1);
        assert!(!has_commands(2));
    }

    #[test]
    fn one_deleted_command_stays_when_all_are_deleted() {
        for id in [1, 2] {
            add(3, command(id, c"x"));
        }
        delete_matching(3, |_| true, || {});
        compact(3, true);
        assert_eq!(event_command_count(3), 1);
        compact(4, true);
        assert_eq!(event_command_count(4), 0);
    }

    #[test]
    fn no_event_outside_of_the_table_has_commands() {
        assert!(!has_commands(-1) && !has_commands(COUNT));
    }
}
