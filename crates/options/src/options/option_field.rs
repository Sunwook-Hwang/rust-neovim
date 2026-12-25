//! The option fields of buffers and windows, as typed places.

use core::sync::atomic::AtomicU32;

use reovim_base::option_slot::OptionSlot;
use reovim_base::option_table::OptionKind;
use reovim_base::option_values::{BoolOption, NumberOption, OptionText, StringOption};
use reovim_base::options_consts::{OptionValue, WINDOW_OPTIONS_SIZE};
use reovim_base::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveRef, LiveWindow, SynBlockTag, WindowTag, win,
};

/// The value `'undolevels'` of a buffer has while the global value counts.
pub const NO_LOCAL_UNDOLEVEL: i64 = -123456;

mod storage {
    use super::{AtomicU32, BoolOption, NumberOption, StringOption};
    /// The option cells: atomics with the layout of the C field, valid behind a shared reference
    /// while other code reads or stores the field.
    pub trait OptionCell {}
    impl OptionCell for BoolOption {}
    impl OptionCell for NumberOption {}
    impl OptionCell for StringOption {}
    impl OptionCell for AtomicU32 {}
}

/// The option in a field, as the cell that global options have.
fn option_cell<'a, Tag, T: storage::OptionCell>(
    object: LiveRef<'a, Tag>,
    field: FieldOffset<Tag, T>,
) -> &'a T {
    // SAFETY: the object lives for `'a` and has a `T` at `field`; `OptionCell` allows a shared
    // reference to a field that others store to, and no code keeps a `&mut` to such a field.
    unsafe { &*object.field_ptr(field) }
}

/// The flag word of an option in a field.
pub fn flag_word<Tag>(object: LiveRef<'_, Tag>, field: FieldOffset<Tag, u32>) -> &AtomicU32 {
    option_cell(object, FieldOffset::new(field.offset()))
}

/// The same option in the second copy of its options that a window keeps: the values that new
/// windows get.
pub const fn for_new_windows<T>(field: FieldOffset<WindowTag, T>) -> FieldOffset<WindowTag, T> {
    FieldOffset::new(field.offset() + WINDOW_OPTIONS_SIZE)
}

/// The field that holds an option of a buffer, a window or a syntax block.
pub enum OptionField<Tag> {
    Boolean(FieldOffset<Tag, BoolOption>),
    Number(FieldOffset<Tag, NumberOption>),
    Text(FieldOffset<Tag, StringOption>),
}

impl<Tag> Clone for OptionField<Tag> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<Tag> Copy for OptionField<Tag> {}

impl<Tag> OptionField<Tag> {
    pub const fn boolean(field: FieldOffset<Tag, i32>) -> Self {
        Self::Boolean(FieldOffset::new(field.offset()))
    }
    pub const fn number(field: FieldOffset<Tag, i64>) -> Self {
        Self::Number(FieldOffset::new(field.offset()))
    }
    pub const fn text(field: FieldOffset<Tag, *mut u8>) -> Self {
        Self::Text(FieldOffset::new(field.offset()))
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
            Self::Boolean(field) => OptionSlot::Boolean(option_cell(object, field)),
            Self::Number(field) => OptionSlot::Number(option_cell(object, field)),
            Self::Text(field) => OptionSlot::Text(option_cell(object, field)),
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
    pub fn current() -> Self {
        Self {
            buffer: reovim_base::live_state::current_buffer(),
            window: reovim_base::live_state::current_window(),
        }
    }
}

/// Stores `value` in `slot` and returns the text it replaces, for a text option.
///
/// # Safety
/// The text of `value` meets the contract of [`OptionText::from_raw`]: the slot owns it after this.
pub unsafe fn store_option_value(slot: OptionSlot<'_>, value: OptionValue) -> Option<OptionText> {
    // SAFETY: `kind` tells which member of the union `value` holds, and the caller gives the text.
    unsafe {
        match slot {
            OptionSlot::Boolean(option) if value.kind == OptionKind::Boolean.code() => {
                option.set_tri_state(value.data.boolean);
            }
            OptionSlot::Number(option) if value.kind == OptionKind::Number.code() => {
                option.set(value.data.number);
            }
            OptionSlot::Text(option) if value.kind == OptionKind::String.code() => {
                return Some(option.replace(OptionText::from_raw(value.data.string.data)));
            }
            _ => std::process::abort(),
        }
    }
    None
}
