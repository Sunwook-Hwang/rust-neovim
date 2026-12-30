//! The option fields of buffers and windows, as typed places.

use core::sync::atomic::AtomicU32;

use reovim_base::option_slot::OptionSlot;
use reovim_base::option_table::OptionKind;
use reovim_base::option_values::{BoolOption, NumberOption, OptionText, StringOption};
use reovim_base::options_consts::{HeldValue, OldValue, WINDOW_OPTIONS_SIZE};
use reovim_base::typed_refs::{
    BoolField, BufferTag, Field, FlagsField, LiveBuffer, LiveRef, LiveWindow, NumberField,
    StringField, SynBlockTag, WindowTag, win,
};

/// The value `'undolevels'` of a buffer has while the global value counts.
pub const NO_LOCAL_UNDOLEVEL: i64 = -123456;

/// The flag word of an option in a field.
pub fn flag_word<Tag>(object: LiveRef<'_, Tag>, field: FlagsField<Tag>) -> &AtomicU32 {
    object.cell(field)
}

/// The same option in the second copy of its options that a window keeps: the values that new
/// windows get.
pub const fn for_new_windows<T, S>(field: Field<WindowTag, T, S>) -> Field<WindowTag, T, S> {
    field.for_new_windows()
}

/// The field that holds an option of a buffer, a window or a syntax block.
pub enum OptionField<Tag: 'static> {
    Boolean(BoolField<Tag>),
    Number(NumberField<Tag>),
    Text(StringField<Tag>),
}

impl<Tag> Clone for OptionField<Tag> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<Tag> Copy for OptionField<Tag> {}

impl<Tag> OptionField<Tag> {
    pub const fn boolean(field: BoolField<Tag>) -> Self {
        Self::Boolean(field)
    }
    pub const fn number(field: NumberField<Tag>) -> Self {
        Self::Number(field)
    }
    pub const fn text(field: StringField<Tag>) -> Self {
        Self::Text(field)
    }
    pub const fn kind(self) -> OptionKind {
        match self {
            Self::Boolean(_) => OptionKind::Boolean,
            Self::Number(_) => OptionKind::Number,
            Self::Text(_) => OptionKind::String,
        }
    }

    /// The option of `object`.
    #[inline]
    pub fn of(self, object: LiveRef<'_, Tag>) -> OptionSlot<'_> {
        match self {
            Self::Boolean(field) => OptionSlot::Boolean(object.cell(field)),
            Self::Number(field) => OptionSlot::Number(object.cell(field)),
            Self::Text(field) => OptionSlot::Text(object.cell(field)),
        }
    }
}

impl OptionField<WindowTag> {
    /// The value that new windows get.
    pub const fn for_new_windows(self) -> Self {
        match self {
            Self::Boolean(field) => Self::Boolean(for_new_windows(field)),
            Self::Number(field) => Self::Number(for_new_windows(field)),
            Self::Text(field) => Self::Text(for_new_windows(field)),
        }
    }
}

/// The local value that means "the global value counts".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unset {
    /// The local value always counts.
    Never,
    EmptyText,
    Negative,
    /// Every other number is a level.
    NoUndolevel,
}

impl Unset {
    /// Gives `slot` this value.
    pub fn give(self, slot: OptionSlot<'_>) {
        match (self, slot) {
            (Self::Never, _) => {}
            (Self::EmptyText, OptionSlot::Text(option)) => {
                drop(option.replace(OptionText::unset()))
            }
            (Self::Negative, OptionSlot::Boolean(option)) => option.set_tri_state(-1),
            (Self::Negative, OptionSlot::Number(option)) => option.set(-1),
            (Self::NoUndolevel, OptionSlot::Number(option)) => option.set(NO_LOCAL_UNDOLEVEL),
            _ => unreachable!("an unset value of another type"),
        }
    }

    /// Whether the value in `slot` is this one.
    fn holds(self, slot: OptionSlot<'_>) -> bool {
        match (self, slot) {
            (Self::EmptyText, OptionSlot::Text(option)) => option.is_empty(),
            (Self::Negative, OptionSlot::Boolean(option)) => option.tri_state() < 0,
            (Self::Negative, OptionSlot::Number(option)) => option.get() < 0,
            (Self::NoUndolevel, OptionSlot::Number(option)) => option.get() == NO_LOCAL_UNDOLEVEL,
            _ => false,
        }
    }
}

/// Where the local value of an option is.
#[derive(Clone, Copy)]
pub enum LocalVariable {
    /// The option is global.
    None,
    Buffer(OptionField<BufferTag>, Unset),
    Window(OptionField<WindowTag>, Unset),
    /// In the syntax block that a window uses.
    Syntax(OptionField<SynBlockTag>),
}

impl LocalVariable {
    pub const fn kind(self) -> Option<OptionKind> {
        match self {
            Self::None => None,
            Self::Buffer(field, _) => Some(field.kind()),
            Self::Window(field, _) => Some(field.kind()),
            Self::Syntax(field) => Some(field.kind()),
        }
    }

    /// The local value; `None` for a global option and without the buffer or window it is in.
    pub fn slot(self, owners: OptionOwners<'_>) -> Option<OptionSlot<'_>> {
        match self {
            Self::None => None,
            Self::Buffer(field, _) => owners.buffer.map(|buffer| field.of(buffer)),
            Self::Window(field, _) => owners.window.map(|window| field.of(window)),
            Self::Syntax(field) => owners
                .window
                .and_then(|window| window.read_linked(win::SYNTAX))
                .map(|block| field.of(block)),
        }
    }

    /// The local value of an option whose global value never counts instead.
    #[inline]
    pub fn slot_that_counts(self, owners: OptionOwners<'_>) -> Option<OptionSlot<'_>> {
        match self {
            Self::Buffer(field, Unset::Never) => owners.buffer.map(|buffer| field.of(buffer)),
            Self::Window(field, Unset::Never) => owners.window.map(|window| field.of(window)),
            _ => None,
        }
    }

    /// The local value, unless it says that the global value counts.
    pub fn slot_if_set(self, owners: OptionOwners<'_>) -> Option<OptionSlot<'_>> {
        let unset = match self {
            Self::Buffer(_, unset) | Self::Window(_, unset) => unset,
            Self::None | Self::Syntax(_) => Unset::Never,
        };
        self.slot(owners).filter(|slot| !unset.holds(*slot))
    }
}

/// The buffer and window whose local values are meant.
#[derive(Clone, Copy)]
pub struct OptionOwners<'a> {
    pub buffer: Option<LiveBuffer<'a>>,
    pub window: Option<LiveWindow<'a>>,
}

impl<'a> OptionOwners<'a> {
    /// The current buffer and window.
    #[inline]
    pub fn current() -> Self {
        Self {
            buffer: reovim_base::live_state::current_buffer(),
            window: reovim_base::live_state::current_window(),
        }
    }

    /// The one of them that `local` is in; the other one stays out.
    #[inline]
    pub fn current_of(local: LocalVariable) -> Self {
        let (buffer, window) = match local {
            LocalVariable::None => (None, None),
            LocalVariable::Buffer(..) => (reovim_base::live_state::current_buffer(), None),
            LocalVariable::Window(..) | LocalVariable::Syntax(_) => {
                (None, reovim_base::live_state::current_window())
            }
        };
        Self { buffer, window }
    }
}

/// Gives `to` the value of `from`, an option of the same type.
pub fn copy_value(from: OptionSlot<'_>, to: OptionSlot<'_>) {
    match (from, to) {
        (OptionSlot::Boolean(from), OptionSlot::Boolean(to)) => to.set_tri_state(from.tri_state()),
        (OptionSlot::Number(from), OptionSlot::Number(to)) => to.set(from.get()),
        (OptionSlot::Text(from), OptionSlot::Text(to)) => drop(to.replace(from.copy_text())),
        _ => unreachable!("the options have different types"),
    }
}

/// Sets a boolean option off, a number to 0 and a text to the empty one.
pub fn give_zero(slot: OptionSlot<'_>) {
    match slot {
        OptionSlot::Boolean(option) => option.set(false),
        OptionSlot::Number(option) => option.set(0),
        OptionSlot::Text(option) => drop(option.replace(OptionText::unset())),
    }
}

/// The previous value replaced in a slot when setting an option.
pub enum OldSlotValue {
    Boolean(i32),
    Number(i64),
    Text(OptionText),
}

impl OldSlotValue {
    /// Borrows this value as an [`OldValue`] for a `did_set` callback.
    pub fn as_old_value(&self) -> OldValue<'_> {
        match self {
            Self::Boolean(value) => OldValue::Boolean(*value),
            Self::Number(value) => OldValue::Number(*value),
            Self::Text(text) => OldValue::Text(text.to_bytes()),
        }
    }

    /// Matches C `optval_equal` between the replaced slot value and the incoming [`HeldValue`].
    pub fn same_as(&self, new: &HeldValue) -> bool {
        match (self, new) {
            (Self::Boolean(a), HeldValue::Boolean(b)) => a == b,
            (Self::Number(a), HeldValue::Number(b)) => a == b,
            (Self::Text(a), HeldValue::Text(b)) => {
                a.count_bytes() == b.len() && a.to_bytes() == b.as_cstr().to_bytes()
            }
            _ => false,
        }
    }
}

/// Stores `value` in `slot` and returns the replaced value.
pub fn store_option_value(slot: OptionSlot<'_>, value: HeldValue) -> OldSlotValue {
    match (slot, value) {
        (OptionSlot::Boolean(option), HeldValue::Boolean(boolean)) => {
            let old = option.tri_state();
            option.set_tri_state(boolean);
            OldSlotValue::Boolean(old)
        }
        (OptionSlot::Number(option), HeldValue::Number(number)) => {
            let old = option.get();
            option.set(number);
            reovim_base::editor_globals::update_lines_watched();
            OldSlotValue::Number(old)
        }
        (OptionSlot::Text(option), HeldValue::Text(text)) => {
            let old = option.replace(text.into());
            OldSlotValue::Text(old)
        }
        _ => std::process::abort(),
    }
}

/// Restores `old` into `slot` after a failed `did_set` callback.
pub fn restore_option_value(slot: OptionSlot<'_>, old: OldSlotValue) {
    match (slot, old) {
        (OptionSlot::Boolean(option), OldSlotValue::Boolean(boolean)) => {
            option.set_tri_state(boolean);
        }
        (OptionSlot::Number(option), OldSlotValue::Number(number)) => {
            option.set(number);
            reovim_base::editor_globals::update_lines_watched();
        }
        (OptionSlot::Text(option), OldSlotValue::Text(text)) => {
            drop(option.replace(text));
        }
        _ => std::process::abort(),
    }
}
