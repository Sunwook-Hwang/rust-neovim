//! ABI layout export macro shared by L0+ crates.

#[macro_export]
macro_rules! layout {
    ($name:ident, $($ty:ty {$($field:ident),*}),+ $(,)?) => {
        /// # Safety
        /// Output addresses capacity writable usize slots, or is NULL for the required count.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(output: *mut usize, capacity: usize) -> usize {
            let values = [$(
                core::mem::size_of::<$ty>(),
                core::mem::align_of::<$ty>(),
                $(core::mem::offset_of!($ty, $field),)*
            )+];
            if !output.is_null() {
                // SAFETY: caller guarantees `output` addresses at least `capacity` writable `usize` slots.
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        values.as_ptr(),
                        output,
                        capacity.min(values.len()),
                    );
                }
            }
            values.len()
        }
    };
}
