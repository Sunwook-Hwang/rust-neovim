//! The sizes and offsets of a C structure, for a check against its declaration.

/// Exports `size_t name[]`: the size, the alignment and the offsets of the fields of each type.
#[macro_export]
macro_rules! layout {
    ($name:ident, $($ty:ty {$($field:ident),*}),+ $(,)?) => {
        #[unsafe(no_mangle)]
        pub static $name: [usize; [$("size", "alignment", $(stringify!($field),)*)+].len()] = [$(
            core::mem::size_of::<$ty>(),
            core::mem::align_of::<$ty>(),
            $(core::mem::offset_of!($ty, $field),)*
        )+];
    };
}
