//! ABI metadata for the foundations migration, generated from the production layouts.
macro_rules! layout {
 ($name:ident,$($ty:ty {$($field:ident),*}),+ $(,)?)=>{
  /// # Safety
  /// Output addresses capacity writable usize slots, or is NULL for the required count.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $name(output:*mut usize,capacity:usize)->usize {
   let values=[$(core::mem::size_of::<$ty>(),core::mem::align_of::<$ty>(),$(core::mem::offset_of!($ty,$field),)* )+];
   if !output.is_null() {unsafe {core::ptr::copy_nonoverlapping(values.as_ptr(),output,capacity.min(values.len()));}}
   values.len()
  }
 }
}
pub(crate) use layout;

pub(crate) mod hashtab_retired;
pub(crate) mod map_retired;

pub(crate) mod garray_retired;
pub(crate) mod memory_retired;

pub(crate) mod cmdhist_retired;
pub(crate) mod state_retired;
