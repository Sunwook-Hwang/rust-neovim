//! Fold trees retain Native window storage and allocator ownership.
use crate::garray::{self, GArray};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Fold {
    pub top: i32,
    pub len: i32,
    pub nested: GArray,
    pub flags: i8,
    pub small: i32,
}
/// `MODE_INSERT` (state_defs.h) and `UPD_INVERTED` (drawscreen.h).
const MODE_INSERT: i32 = 0x10;
const UPD_INVERTED: i32 = 20;
// `win_T` and `buf_T` field offsets.
pub(super) const W_BUFFER: usize = 8;
pub(super) const W_FOLDINVALID: usize = 665;
pub(super) const W_P_FEN: usize = 856;
pub(super) const W_P_FDM: usize = 888;

pub mod host {
    use super::*;

    #[inline(always)]
    pub(crate) fn state() -> *const i32 {
        crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn invalid() -> usize {
        W_FOLDINVALID
    }
    #[inline(always)]
    pub fn method() -> usize {
        W_P_FDM
    }
    #[inline(always)]
    pub fn enabled() -> usize {
        W_P_FEN
    }

    #[inline(always)]
    pub(crate) fn current() -> *const *mut c_void {
        crate::startup::globals_retired::curwin
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *mut c_void {
        crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
    }
    #[inline(always)]
    pub fn foldlevel() -> usize {
        retired::W_P_FDL
    }

    #[inline(always)]
    pub(crate) fn first_window() -> *const *mut c_void {
        crate::startup::globals_retired::firstwin
            .get()
            .cast_const()
            .cast()
    }
}
const OPEN: i8 = 0;
const LEVEL: i8 = 2;
const NONE: i32 = -1;
use crate::options::field;
/// Pure Safe Rust constructor for an empty `GArray` header.
#[inline]
const fn new_garray(itemsize: i32, growsize: i32) -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize,
        growsize,
        data: ptr::null_mut(),
    }
}

/// Pure Safe Rust binary search in a sorted `Fold` slice.
/// Returns `Ok(idx)` when `line` falls inside `folds[idx]`, or `Err(insert_idx)` otherwise.
#[inline]
fn find_fold_index(folds: &[Fold], line: i32) -> Result<usize, usize> {
    let mut low = 0usize;
    let mut high = folds.len();
    while low < high {
        let mid = low + (high - low) / 2;
        let f = &folds[mid];
        if f.top > line {
            high = mid;
        } else if f.top + f.len <= line {
            low = mid + 1;
        } else {
            return Ok(mid);
        }
    }
    Err(low)
}

/// Safe read-only view over a Neovim `GArray` of `Fold` entries.
#[derive(Clone, Copy)]
struct FoldList<'a>(&'a GArray);

impl<'a> FoldList<'a> {
    #[inline]
    const fn from_ref(ga: &'a GArray) -> Self {
        Self(ga)
    }

    #[inline]
    fn from_window(window: reovim_state::typed_refs::LiveWindow<'a>) -> Self {
        // SAFETY: `window` is a live `win_T` for `'a` with an initialized `w_folds` growarray.
        Self(unsafe {
            &*window
                .field_ptr(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>()
        })
    }

    #[inline]
    fn as_slice(&self) -> &'a [Fold] {
        &self.slots()[..self.0.len.max(0) as usize]
    }

    /// The folds and the free slots after them. A free slot is zero, or holds the fold that was there
    /// before the list became shorter; the fields other than `top` and `len` mean nothing then.
    #[inline]
    fn slots(&self) -> &'a [Fold] {
        if self.0.len <= 0 || self.0.data.is_null() {
            &[]
        } else {
            // SAFETY: A live fold `GArray` has `maxlen >= len` slots at `data`; `garray::grow` zeroes
            // new ones, which is a valid `Fold`.
            unsafe {
                core::slice::from_raw_parts(self.0.data.cast::<Fold>(), self.0.maxlen as usize)
            }
        }
    }

    #[inline]
    fn find(&self, line: i32) -> Result<usize, usize> {
        find_fold_index(self.as_slice(), line)
    }
}

/// Safe mutable view over a Neovim `GArray` of `Fold` entries.
struct FoldListMut<'a>(&'a mut GArray);

impl<'a> FoldListMut<'a> {
    #[inline]
    fn from_mut(ga: &'a mut GArray) -> Self {
        Self(ga)
    }

    #[inline]
    fn as_slice(&self) -> &[Fold] {
        FoldList(self.0).as_slice()
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [Fold] {
        FoldListMut(self.0).into_mut_slice()
    }

    #[inline]
    fn into_mut_slice(self) -> &'a mut [Fold] {
        if self.0.len <= 0 || self.0.data.is_null() {
            &mut []
        } else {
            // SAFETY: Exclusive `&'a mut GArray` grants exclusive access for `'a` to `len` initialized `Fold` entries.
            unsafe {
                core::slice::from_raw_parts_mut(self.0.data.cast::<Fold>(), self.0.len as usize)
            }
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.0.len.max(0) as usize
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    fn find(&self, line: i32) -> Result<usize, usize> {
        find_fold_index(self.as_slice(), line)
    }

    #[inline]
    fn reserve(&mut self, extra: usize) {
        if extra == 0 {
            return;
        }
        // SAFETY: `self.0` is a valid `GArray` header initialized for `Fold` items.
        unsafe { garray::grow(self.0, extra as i32) };
    }

    #[inline]
    fn clear_shallow(&mut self) {
        // SAFETY: `self.0` is a valid `GArray` whose children have already been cleared.
        unsafe { garray::clear(self.0) };
    }

    fn insert_slot(&mut self, index: usize) {
        let len = self.len();
        debug_assert!(index <= len);
        self.reserve(1);
        // SAFETY: `reserve(1)` guarantees capacity for `len + 1` `Fold`s at `self.0.data`.
        unsafe {
            let base = self.0.data.cast::<Fold>();
            if index < len {
                ptr::copy(base.add(index), base.add(index + 1), len - index);
            }
            ptr::addr_of_mut!((*base.add(index)).nested)
                .write(new_garray(mem::size_of::<Fold>() as i32, 10));
            self.0.len = (len + 1) as i32;
        }
    }

    fn remove_slot(&mut self, index: usize) {
        let len = self.len();
        debug_assert!(index < len);
        if index + 1 < len {
            // The free slot keeps the last fold, as after nvim's memmove(): see `FoldList::slots`.
            let folds = self.as_mut_slice();
            let last = (folds[len - 1].top, folds[len - 1].len);
            folds[index..].rotate_left(1);
            (folds[len - 1].top, folds[len - 1].len) = last;
        }
        self.0.len = (len - 1) as i32;
    }

    fn splice_nested_up(&mut self, index: usize) {
        let len = self.len();
        debug_assert!(index < len);
        let moved = self.as_slice()[index].nested.len as usize;
        debug_assert!(moved > 0);
        self.reserve(moved - 1);
        let nested = {
            let fold = &mut self.as_mut_slice()[index];
            let top = fold.top;
            let flags = fold.flags;
            let small = fold.small;
            let mut children = FoldListMut::from_mut(&mut fold.nested);
            for child in children.as_mut_slice() {
                child.top += top;
                if flags == LEVEL {
                    child.flags = LEVEL;
                }
                if small == NONE {
                    child.small = NONE;
                }
            }
            fold.nested.data.cast::<Fold>()
        };
        // SAFETY: `reserve(moved - 1)` ensures `len + moved - 1` capacity; `nested` is disjoint from `self.0.data`.
        unsafe {
            let base = self.0.data.cast::<Fold>();
            if index + 1 < len {
                ptr::copy(
                    base.add(index + 1),
                    base.add(index + moved),
                    len - index - 1,
                );
            }
            ptr::copy_nonoverlapping(nested, base.add(index), moved);
            reovim_base::array_host::free(nested.cast());
            self.0.len = (len + moved - 1) as i32;
        }
    }

    fn drain_tail_into(&mut self, from_idx: usize, dest: &mut FoldListMut<'_>, top_delta: i32) {
        let len = self.len();
        if from_idx >= len {
            return;
        }
        let count = len - from_idx;
        let dst_len = dest.len();
        dest.reserve(count);
        // SAFETY: `self.0` and `dest.0` are disjoint `GArray`s; `dest` has capacity for `dst_len + count`.
        unsafe {
            let src = self.0.data.cast::<Fold>().add(from_idx);
            let dst = dest.0.data.cast::<Fold>().add(dst_len);
            ptr::copy_nonoverlapping(src, dst, count);
            dest.0.len = (dst_len + count) as i32;
            self.0.len = from_idx as i32;
        }
        for fold in &mut dest.as_mut_slice()[dst_len..] {
            fold.top += top_delta;
        }
    }
}

fn clone_tree_safe(from: FoldList<'_>, to: &mut FoldListMut<'_>) {
    *to.0 = new_garray(from.0.itemsize, from.0.growsize);
    let src_slice = from.as_slice();
    if src_slice.is_empty() {
        return;
    }
    to.reserve(src_slice.len());
    for (i, src) in src_slice.iter().enumerate() {
        to.insert_slot(i);
        let dst = &mut to.as_mut_slice()[i];
        dst.top = src.top;
        dst.len = src.len;
        dst.flags = src.flags;
        dst.small = src.small;
        if src.nested.len == 0 {
            dst.nested = new_garray(src.nested.itemsize, src.nested.growsize);
        } else {
            clone_tree_safe(
                FoldList::from_ref(&src.nested),
                &mut FoldListMut::from_mut(&mut dst.nested),
            );
        }
    }
}

fn level_safe(mut folds: FoldList<'_>, mut line: i32) -> i32 {
    let mut count = 0;
    while let Ok(idx) = folds.find(line) {
        let fold = &folds.as_slice()[idx];
        line -= fold.top;
        folds = FoldList::from_ref(&fold.nested);
        count += 1;
    }
    count
}

impl Fold {
    #[inline]
    fn children(&self) -> &[Fold] {
        FoldList::from_ref(&self.nested).as_slice()
    }

    #[inline]
    fn children_mut(&mut self) -> &mut [Fold] {
        FoldListMut::from_mut(&mut self.nested).into_mut_slice()
    }
}

fn open_nested_safe(fold: &mut Fold) {
    for child in fold.children_mut() {
        open_nested_safe(child);
        child.flags = OPEN;
    }
}

fn delete_tree_safe(array: &mut FoldListMut<'_>) {
    for fold in array.as_mut_slice() {
        delete_tree_safe(&mut FoldListMut::from_mut(&mut fold.nested));
    }
    array.clear_shallow();
}

fn delete_entry_safe(array: &mut FoldListMut<'_>, index: usize, recursive: bool) {
    if recursive || array.as_slice()[index].nested.len == 0 {
        delete_tree_safe(&mut FoldListMut::from_mut(
            &mut array.as_mut_slice()[index].nested,
        ));
        array.remove_slot(index);
    } else {
        array.splice_nested_up(index);
    }
}

fn deepest_safe(folds: &[Fold]) -> i32 {
    let mut maximum = 0;
    for fold in folds {
        let depth = if fold.children().is_empty() {
            1
        } else {
            deepest_safe(fold.children()) + 1
        };
        maximum = maximum.max(depth);
    }
    maximum
}

fn small_maybe_safe(folds: &mut [Fold]) {
    for fold in folds {
        fold.small = NONE;
    }
}

fn split_safe(array: &mut FoldListMut<'_>, index: usize, top: i32, bottom: i32) {
    array.insert_slot(index + 1);
    let (left, right) = array.as_mut_slice().split_at_mut(index + 1);
    let fold = &mut left[index];
    let next = &mut right[0];
    next.top = bottom + 1;
    assert!(next.top > bottom);
    next.len = fold.len - (next.top - fold.top);
    next.flags = fold.flags;
    next.small = NONE;
    fold.small = NONE;
    let delta = next.top - fold.top;
    let mut first_nested = FoldListMut::from_mut(&mut fold.nested);
    let mut second_nested = FoldListMut::from_mut(&mut next.nested);
    let split_idx = match first_nested.find(bottom + 1 - fold.top) {
        Ok(i) | Err(i) => i,
    };
    first_nested.drain_tail_into(split_idx, &mut second_nested, -delta);
    fold.len = top - fold.top;
}

fn adjust_safe(
    array: &mut FoldListMut<'_>,
    line1: i32,
    line2: i32,
    amount: i32,
    after: i32,
    insert_mode: bool,
) {
    if array.is_empty() {
        return;
    }
    let top = if insert_mode && amount == 1 && line2 == i32::MAX {
        line1 + 1
    } else {
        line1
    };
    let mut index = match array.find(line1) {
        Ok(i) | Err(i) => i,
    };
    while index < array.len() {
        let (fold_top, fold_len) = {
            let f = &array.as_slice()[index];
            (f.top, f.len)
        };
        let last = fold_top + fold_len - 1;
        if last < line1 {
            index += 1;
            continue;
        }
        if fold_top > line2 {
            if after == 0 {
                break;
            }
            array.as_mut_slice()[index].top += after;
        } else if fold_top >= top && last <= line2 {
            if amount == i32::MAX {
                delete_entry_safe(array, index, true);
                continue;
            }
            array.as_mut_slice()[index].top += amount;
        } else if fold_top < top {
            let f = &mut array.as_mut_slice()[index];
            adjust_safe(
                &mut FoldListMut::from_mut(&mut f.nested),
                line1 - f.top,
                line2 - f.top,
                amount,
                after,
                insert_mode,
            );
            if last <= line2 {
                if amount == i32::MAX {
                    f.len = line1 - f.top;
                } else {
                    f.len += amount;
                }
            } else {
                f.len += after;
            }
        } else if amount == i32::MAX {
            let f = &mut array.as_mut_slice()[index];
            adjust_safe(
                &mut FoldListMut::from_mut(&mut f.nested),
                0,
                line2 - f.top,
                amount,
                after + (f.top - top),
                insert_mode,
            );
            f.len -= line2 - f.top + 1;
            f.top = line1;
        } else {
            let f = &mut array.as_mut_slice()[index];
            adjust_safe(
                &mut FoldListMut::from_mut(&mut f.nested),
                0,
                line2 - f.top,
                amount,
                after - amount,
                insert_mode,
            );
            f.len += after - amount;
            f.top += amount;
        }
        index += 1;
    }
}

fn remove_safe(array: &mut FoldListMut<'_>, top: i32, bottom: i32, insert_mode: bool) -> bool {
    if bottom < top {
        return false;
    }
    let mut changed = false;
    loop {
        if array.is_empty() {
            break;
        }
        match array.find(top) {
            Ok(idx) if array.as_slice()[idx].top < top => {
                let (fold_top, fold_end) = {
                    let f = &array.as_slice()[idx];
                    (f.top, f.top + f.len - 1)
                };
                remove_safe(
                    &mut FoldListMut::from_mut(&mut array.as_mut_slice()[idx].nested),
                    top - fold_top,
                    bottom - fold_top,
                    insert_mode,
                );
                if fold_end > bottom {
                    split_safe(array, idx, top, bottom);
                } else {
                    array.as_mut_slice()[idx].len = top - fold_top;
                }
                changed = true;
                continue;
            }
            Ok(idx) | Err(idx) => {
                if idx >= array.len() || array.as_slice()[idx].top > bottom {
                    break;
                }
                if array.as_slice()[idx].top >= top {
                    changed = true;
                    let fold = &mut array.as_mut_slice()[idx];
                    if fold.top + fold.len - 1 > bottom {
                        adjust_safe(
                            &mut FoldListMut::from_mut(&mut fold.nested),
                            0,
                            bottom - fold.top,
                            i32::MAX,
                            fold.top - bottom - 1,
                            insert_mode,
                        );
                        fold.len -= bottom - fold.top + 1;
                        fold.top = bottom + 1;
                        break;
                    }
                    delete_entry_safe(array, idx, true);
                }
            }
        }
    }
    changed
}

fn merge_into_safe(first: &mut Fold, array: &mut FoldListMut<'_>, second_idx: usize) {
    let mut second_nested = FoldListMut::from_mut(&mut array.as_mut_slice()[second_idx].nested);
    let mut first_nested = FoldListMut::from_mut(&mut first.nested);
    if let (Ok(a_idx), Ok(b_idx)) = (first_nested.find(first.len - 1), second_nested.find(0)) {
        merge_into_safe(
            &mut first_nested.as_mut_slice()[a_idx],
            &mut second_nested,
            b_idx,
        );
    }
    if !second_nested.is_empty() {
        second_nested.drain_tail_into(0, &mut first_nested, first.len);
    }
    first.len += array.as_slice()[second_idx].len;
    delete_entry_safe(array, second_idx, true);
}

fn merge_siblings_safe(array: &mut FoldListMut<'_>, first_idx: usize, second_idx: usize) {
    debug_assert!(first_idx != second_idx);
    let (first, second) = if first_idx < second_idx {
        let (left, right) = array.as_mut_slice().split_at_mut(second_idx);
        (&mut left[first_idx], &mut right[0])
    } else {
        let (left, right) = array.as_mut_slice().split_at_mut(first_idx);
        (&mut right[0], &mut left[second_idx])
    };
    let mut first_nested = FoldListMut::from_mut(&mut first.nested);
    let mut second_nested = FoldListMut::from_mut(&mut second.nested);
    if let (Ok(a_idx), Ok(b_idx)) = (first_nested.find(first.len - 1), second_nested.find(0)) {
        merge_into_safe(
            &mut first_nested.as_mut_slice()[a_idx],
            &mut second_nested,
            b_idx,
        );
    }
    if !second_nested.is_empty() {
        second_nested.drain_tail_into(0, &mut first_nested, first.len);
    }
    first.len += second.len;
    delete_entry_safe(array, second_idx, true);
}
fn close_recursive_safe(folds: &mut [Fold], line: i32, level: i32) -> bool {
    let mut changed = false;
    for fold in folds {
        if fold.flags == OPEN {
            if level <= 0 && (line < fold.top || line >= fold.top + fold.len) {
                fold.flags = LEVEL;
                changed = true;
            } else {
                let rel = line - fold.top;
                changed |= close_recursive_safe(fold.children_mut(), rel, level - 1);
            }
        }
    }
    changed
}
#[inline]
fn live_window(window: *mut c_void) -> reovim_state::typed_refs::LiveWindow<'static> {
    // SAFETY: Caller passes a live `win_T` pointer on the editor main thread.
    unsafe { reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).as_live() }
}

#[inline]
fn live_window_mut(window: *mut c_void) -> reovim_state::typed_refs::LiveWindowMut<'static> {
    // SAFETY: Caller passes a live `win_T` pointer on the editor main thread.
    unsafe { reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).as_live_mut() }
}

#[inline]
fn method_matches(foldmethod: &[u8], index: usize, character: u8) -> bool {
    !foldmethod.is_empty() && foldmethod.get(index) == Some(&character)
}

#[inline]
fn window_method(
    window: reovim_state::typed_refs::LiveWindow<'_>,
    index: usize,
    character: u8,
) -> bool {
    let foldmethod = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMETHOD);
    method_matches(foldmethod, index, character)
}

pub(crate) fn method(window: *mut c_void, index: usize, character: u8) -> bool {
    window_method(live_window(window), index, character)
}
pub(super) fn fold_level_window(window: *mut c_void, line: i32) -> i32 {
    level_safe(FoldList::from_window(live_window(window)), line)
}
macro_rules! safe_query_export {($vis:vis $name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 $vis fn $name($($arg:$ty),*)->$ret{
     // SAFETY: Runs on the editor thread with active window/fold state.
     unsafe{$body}
 }
};}
macro_rules! export {($internal:ident,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 pub(crate) fn $internal($($arg:$ty),*)->$ret{
     // SAFETY: Runs on the editor thread with active window/fold state.
     unsafe{$body}
 }
 /// # Safety
 /// Actual Native fold/window storage and allocator obey their original contracts.
 pub unsafe fn $name($($arg:$ty),*)->$ret{
     $internal($($arg),*)
 }
};}
safe_query_export!(pub(crate) reovim_fold_clone,(from:*mut GArray,to:*mut GArray)->(),{clone_tree_safe(FoldList::from_ref(&*from),&mut FoldListMut::from_mut(&mut *to))});
safe_query_export!(pub(crate) reovim_fold_delete_tree,(buffer:*mut c_void,array:*mut GArray)->(),{let _=buffer;delete_tree_safe(&mut FoldListMut::from_mut(&mut *array))});
export!(fold_adjust_internal,reovim_fold_adjust,(window:*mut c_void,line1:i32,line2:i32,amount:i32,after:i32)->(),{let mut line1=line1;let mut line2=line2;if amount==i32::MAX&&line2>=line1&&line2-line1>=-after{line2=line1-after-1;}line2=line2.max(line1);let insert_mode=*host::state()&MODE_INSERT!=0;if insert_mode&&amount==1&&line2==i32::MAX{line1-=1;}let ga=&mut *live_window_mut(window).field_ptr(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();adjust_safe(&mut FoldListMut::from_mut(ga),line1,line2,amount,after,insert_mode)});
safe_query_export!(pub(crate) reovim_fold_copy_state,(from:*mut c_void,to:*mut c_void)->(),{let src_win=live_window(from);let mut dst_win=live_window_mut(to);dst_win.write(reovim_state::typed_refs::win::FOLD_MANUAL,src_win.read(reovim_state::typed_refs::win::FOLD_MANUAL));dst_win.write(reovim_state::typed_refs::win::FOLDINVALID,src_win.read(reovim_state::typed_refs::win::FOLDINVALID));let dst=&mut *dst_win.field_ptr(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();clone_tree_safe(FoldList::from_window(src_win),&mut FoldListMut::from_mut(dst));});
export!(fold_clear_internal,reovim_fold_clear,(window:*mut c_void)->(),{let mut w=live_window_mut(window);let ga=&mut *w.field_ptr(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();delete_tree_safe(&mut FoldListMut::from_mut(ga));w.write(reovim_state::typed_refs::win::FOLDINVALID,false);});
safe_query_export!(pub(crate) reovim_fold_init,(window:*mut c_void)->(),{live_window_mut(window).field_ptr(reovim_state::typed_refs::win::FOLDS).cast::<GArray>().write(new_garray(mem::size_of::<Fold>() as i32,10))});
pub(crate) fn fold_any_internal(window: *mut c_void) -> i32 {
    let w = live_window(window);
    let Some(buffer) = w.buffer() else {
        return 0;
    };
    i32::from(
        buffer
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_null()
            && w.read(reovim_state::typed_refs::win::FOLDENABLE) != 0
            && (!window_method(w, 3, b'u') || !FoldList::from_window(w).as_slice().is_empty()),
    )
}
/// # Safety
/// Actual Native fold/window storage and allocator obey their original contracts.
pub unsafe fn reovim_fold_any(window: *mut c_void) -> i32 {
    fold_any_internal(window)
}
pub fn reovim_fold_method_manual(window: *mut c_void) -> bool {
    method(window, 3, b'u')
}
pub(crate) fn reovim_fold_method_indent(window: *mut c_void) -> bool {
    method(window, 0, b'i')
}
pub fn reovim_fold_method_expr(window: *mut c_void) -> bool {
    method(window, 1, b'x')
}
pub fn reovim_fold_method_marker(window: *mut c_void) -> bool {
    method(window, 2, b'r')
}
pub fn reovim_fold_method_syntax(window: *mut c_void) -> bool {
    method(window, 0, b's')
}
pub fn reovim_fold_method_diff(window: *mut c_void) -> bool {
    method(window, 0, b'd')
}

/// Native services surrounding the Rust fold state machine.
fn check_update(window: *mut c_void) {
    let mut w = live_window_mut(window);
    if w.read(reovim_state::typed_refs::win::FOLDINVALID) {
        update_folds(window, 1, i32::MAX);
        w.write(reovim_state::typed_refs::win::FOLDINVALID, false);
    }
}
fn check_small_safe(
    fold: &mut Fold,
    offset: i32,
    foldminlines: i64,
    mut plines: impl FnMut(i32) -> i32,
) {
    if fold.small != NONE {
        return;
    }
    small_maybe_safe(fold.children_mut());
    if i64::from(fold.len) > foldminlines {
        fold.small = 0;
    } else {
        let mut count = 0;
        for n in 0..fold.len {
            count += plines(fold.top + offset + n);
            if i64::from(count) > foldminlines {
                fold.small = 0;
                return;
            }
        }
        fold.small = 1;
    }
}

#[derive(Clone, Copy)]
struct ClosedCheckCtx {
    level: i32,
    offset: i32,
    foldlevel: i64,
    foldminlines: i64,
}

fn check_closed_safe(
    fold: &mut Fold,
    use_level: &mut bool,
    maybe_small: &mut bool,
    ctx: ClosedCheckCtx,
    plines: impl FnMut(i32) -> i32,
) -> bool {
    let mut closed = false;
    if *use_level || fold.flags == LEVEL {
        *use_level = true;
        closed = i64::from(ctx.level) >= ctx.foldlevel;
    } else if fold.flags == 1 {
        closed = true;
    }
    if fold.small == NONE {
        *maybe_small = true;
    }
    if closed {
        if *maybe_small {
            fold.small = NONE;
        }
        check_small_safe(fold, ctx.offset, ctx.foldminlines, plines);
        if fold.small == 1 {
            closed = false;
        }
    }
    closed
}
#[derive(Clone, Copy)]
struct ManualCtx {
    opening: bool,
    recursive: bool,
    foldlevel: i64,
}

struct ManualState {
    use_level: bool,
    next: i32,
    done: i32,
}

fn manual_tree_safe(
    folds: &mut [Fold],
    line: i32,
    offset: i32,
    level: i32,
    ctx: ManualCtx,
    state: &mut ManualState,
) -> (bool, bool) {
    let idx = match find_fold_index(folds, line) {
        Ok(i) => i,
        Err(i) => {
            if let Some(f) = folds.get(i) {
                state.next = f.top + offset;
            }
            return (false, false);
        }
    };
    if let Some(after_fold) = folds.get(idx + 1) {
        state.next = after_fold.top + offset;
    }
    let fold = &mut folds[idx];
    if state.use_level || fold.flags == LEVEL {
        state.use_level = true;
        fold.flags = if i64::from(level) >= ctx.foldlevel {
            1
        } else {
            OPEN
        };
        for child in fold.children_mut() {
            child.flags = LEVEL;
        }
    }
    if !ctx.opening && ctx.recursive {
        if fold.flags != 1 {
            state.done |= 1;
            fold.flags = 1;
        }
    } else if fold.flags == 1 {
        if ctx.opening {
            fold.flags = OPEN;
            state.done |= 1;
            if ctx.recursive {
                open_nested_safe(fold);
            }
        }
        return (true, false);
    }
    let fold_top = fold.top;
    let (_, child_closed_target) = manual_tree_safe(
        fold.children_mut(),
        line - fold_top,
        offset + fold_top,
        level + 1,
        ctx,
        state,
    );
    if !child_closed_target && !ctx.opening {
        fold.flags = 1;
        state.done |= 1;
    }
    (true, true)
}

fn manual_window(
    window: *mut c_void,
    line: i32,
    opening: bool,
    recursive: bool,
    done_out: Option<&mut i32>,
) -> i32 {
    check_update(window);
    let mut w = live_window_mut(window);
    let foldlevel = w.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let mut state = ManualState {
        use_level: false,
        next: i32::MAX,
        done: 0,
    };
    // SAFETY: `window` is a live `win_T` with an initialized fold tree on the main thread.
    let found_fold = unsafe {
        let ga = &mut *w
            .field_ptr(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        let (found_fold, _) = manual_tree_safe(
            FoldListMut::from_mut(ga).as_mut_slice(),
            line,
            0,
            0,
            ManualCtx {
                opening,
                recursive,
                foldlevel,
            },
            &mut state,
        );
        if found_fold && state.done & 1 != 0 {
            retired::changed_window_setting(window);
        }
        found_fold
    };
    if found_fold {
        w.write(reovim_state::typed_refs::win::FOLD_MANUAL, true);
        state.done |= 2;
    } else if done_out.is_none() && window == host::current_window() {
        retired::reovim_fold_native_nofold_error();
    }
    if let Some(out) = done_out {
        *out |= state.done;
    }
    state.next
}
fn new_level_window(window: *mut c_void) {
    check_update(window);
    let mut w = live_window_mut(window);
    // SAFETY: `window` is a live `win_T` on the editor main thread.
    unsafe {
        if w.read(reovim_state::typed_refs::win::FOLD_MANUAL) {
            let ga = &mut *w
                .field_ptr(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            for f in FoldListMut::from_mut(ga).as_mut_slice() {
                f.flags = LEVEL;
            }
            w.write(reovim_state::typed_refs::win::FOLD_MANUAL, false);
        }
        retired::changed_window_setting(window);
    }
}
pub(super) fn fold_level(line: i32) -> i32 {
    let window = host::current_window();
    let (inv_top, inv_bot) = retired::invalid_range();
    let (prev_line, prev_lvl) = retired::prev_level();
    if inv_top == 0 {
        check_update(window);
    } else if line == prev_line && prev_lvl >= 0 {
        return prev_lvl;
    } else if line >= inv_top && line <= inv_bot {
        return -1;
    }
    if fold_any_internal(window) == 0 {
        0
    } else {
        fold_level_window(window, line)
    }
}
pub(crate) fn fold_deepest_window_internal(window: *mut c_void) -> i32 {
    check_update(window);
    deepest_safe(FoldList::from_window(live_window(window)).as_slice())
}
/// # Safety
/// Actual Native fold/window storage and allocator obey their original contracts.
pub unsafe fn reovim_fold_deepest_window(window: *mut c_void) -> i32 {
    fold_deepest_window_internal(window)
}
safe_query_export!(pub reovim_fold_check_close,()->(),{if reovim_base::option_values::FOLDCLOSE.first_byte()!=0&& let Some(cw)=crate::value::window::host::curwin_live_mut(){let window=cw.as_ptr();check_update(window);let cursor_line=cw.read(reovim_state::typed_refs::win::CURSOR).line;let foldlevel=cw.read(reovim_state::typed_refs::win::FOLDLEVEL) as i32;let ga=&mut *cw.field_ptr(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();if close_recursive_safe(FoldListMut::from_mut(ga).as_mut_slice(),cursor_line,foldlevel){retired::changed_window_setting(window);}}});

use crate::value::mbyte::Position;
#[repr(C)]
pub struct WindowLine {
    pub line: i32,
    pub size: u16,
    pub valid: bool,
    pub folded: bool,
    pub fold_end: i32,
    pub last_line: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct FoldInfo {
    pub line: i32,
    pub level: i32,
    pub low_level: i32,
    pub lines: i32,
}
fn cached_line_safe(entries: &[WindowLine], line: i32) -> i32 {
    for (i, entry) in entries.iter().enumerate() {
        if entry.valid {
            if line < entry.line {
                return -1;
            }
            if line <= entry.fold_end {
                return i as i32;
            }
        }
    }
    -1
}
/// Most windows have no folds. When the fold tree is up to date and the window has no
/// folds, answer here without entering the general search below.
#[inline]
fn has_fold(
    window: *mut c_void,
    line: i32,
    first_out: Option<&mut i32>,
    last_out: Option<&mut i32>,
    cache: bool,
    info: Option<&mut FoldInfo>,
) -> bool {
    let no_folds = !live_window(window).read(reovim_state::typed_refs::win::FOLDINVALID)
        && fold_any_internal(window) == 0;
    if no_folds {
        if let Some(info) = info {
            info.level = 0;
        }
        return false;
    }
    find_fold(window, line, first_out, last_out, cache, info)
}
struct FoldSearchResult {
    folded: bool,
    first: i32,
    last: i32,
    level: i32,
    low_level: i32,
    relative: i32,
}

fn find_fold_in_tree_safe(
    mut folds: &mut [Fold],
    line: i32,
    foldlevel: i64,
    foldminlines: i64,
    mut plines: impl FnMut(i32) -> i32,
) -> FoldSearchResult {
    let mut folded = false;
    let mut first = 0;
    let mut last = 0;
    let mut relative = line;
    let mut level = 0;
    let mut low_level = 0;
    let mut maybe_small = false;
    let mut use_level = false;
    while let Ok(idx) = find_fold_index(folds, relative) {
        let fold = &mut folds[idx];
        if relative == fold.top && low_level == 0 {
            low_level = level + 1;
        }
        first += fold.top;
        last += fold.top;
        folded = check_closed_safe(
            fold,
            &mut use_level,
            &mut maybe_small,
            ClosedCheckCtx {
                level,
                offset: line - relative,
                foldlevel,
                foldminlines,
            },
            &mut plines,
        );
        if folded {
            last += fold.len - 1;
            break;
        }
        relative -= fold.top;
        folds = fold.children_mut();
        level += 1;
    }
    FoldSearchResult {
        folded,
        first,
        last,
        level,
        low_level,
        relative,
    }
}

#[inline(never)]
fn find_fold(
    window: *mut c_void,
    line: i32,
    first_out: Option<&mut i32>,
    last_out: Option<&mut i32>,
    cache: bool,
    info: Option<&mut FoldInfo>,
) -> bool {
    check_update(window);
    if fold_any_internal(window) == 0 {
        if let Some(info) = info {
            info.level = 0;
        }
        return false;
    }
    let w = live_window_mut(window);
    let foldlevel = w.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let foldminlines = w.read(reovim_state::typed_refs::win::FOLDMINLINES);
    let entries_ptr = w
        .read(reovim_state::typed_refs::win::LINES)
        .cast::<WindowLine>();
    let valid_len = w.read(reovim_state::typed_refs::win::LINES_VALID);
    let mut folded = false;
    let mut first = 0;
    let mut last = 0;
    // SAFETY: `window` is a live `win_T` with valid `w_lines` cache and `w_folds` tree on the main thread.
    let search = unsafe {
        if cache && valid_len > 0 && !entries_ptr.is_null() {
            let entries = core::slice::from_raw_parts(entries_ptr, valid_len as usize);
            let index = cached_line_safe(entries, line);
            if index >= 0 {
                let entry = &entries[index as usize];
                first = entry.line;
                last = entry.fold_end;
                folded = entry.folded;
            }
        }
        if first == 0 {
            let ga = &mut *w
                .field_ptr(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            let res = find_fold_in_tree_safe(
                FoldListMut::from_mut(ga).into_mut_slice(),
                line,
                foldlevel,
                foldminlines,
                |l| retired::plines_win_nofold(window, l),
            );
            folded = res.folded;
            first = res.first;
            last = res.last;
            Some(res)
        } else {
            None
        }
    };
    let (level, low_level, relative) = match search {
        Some(res) => (res.level, res.low_level, res.relative),
        None => (0, 0, line),
    };
    if !folded {
        if let Some(info) = info {
            info.level = level;
            info.line = line - relative;
            info.low_level = if low_level == 0 { level } else { low_level };
        }
        return false;
    }
    if let Some(buffer) = w.as_ref().buffer() {
        last = last.min(buffer.line_count());
    }
    if let Some(out) = last_out {
        *out = last;
    }
    if let Some(out) = first_out {
        *out = first;
    }
    if let Some(info) = info {
        info.level = level + 1;
        info.line = first;
        info.low_level = if low_level == 0 { level + 1 } else { low_level };
    }
    true
}
fn fold_info(window: *mut c_void, line: i32) -> FoldInfo {
    let mut info = FoldInfo::default();
    let mut last = 0;
    if has_fold(window, line, None, Some(&mut last), false, Some(&mut info)) {
        info.lines = last - line + 1;
    }
    info
}
fn manual(position: Position, opening: bool, recursive: bool, done: Option<&mut i32>) -> i32 {
    if let Some(current) = crate::value::window::host::curwin_live() {
        let current_ptr = current.as_ptr();
        if window_method(current, 0, b'd')
            && current.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
        {
            let cursor = current.read(reovim_state::typed_refs::win::CURSOR);
            let mut next_win = crate::value::window::host::firstwin_live();
            while let Some(win) = next_win {
                let win_ptr = win.as_ptr();
                if win_ptr != current_ptr
                    && window_method(win, 0, b'd')
                    && win.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
                {
                    // SAFETY: `win_ptr` is a live diff-mode window and `cursor.line` is the current cursor line.
                    let line = unsafe { retired::diff_lnum_win(cursor.line, win_ptr) };
                    if line != 0 {
                        manual_window(win_ptr, line, opening, recursive, None);
                    }
                }
                next_win = win.next();
            }
        }
    }
    manual_window(
        host::current_window(),
        position.line,
        opening,
        recursive,
        done,
    )
}
fn repeat(position: Position, count: i32, opening: bool) {
    for n in 0..count {
        let mut done = 0;
        manual(position, opening, false, Some(&mut done));
        if done & 1 == 0 {
            if n == 0 && done & 2 == 0 {
                retired::reovim_fold_native_nofold_error();
            }
            break;
        }
    }
}
safe_query_export!(pub(crate) reovim_fold_cache_entry,(window:*mut c_void,line:i32)->i32,{
    let w = live_window(window);
    let entries_ptr = w
        .read(reovim_state::typed_refs::win::LINES)
        .cast::<WindowLine>();
    let valid_len = w.read(reovim_state::typed_refs::win::LINES_VALID);
    let entries = if valid_len <= 0 || entries_ptr.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(entries_ptr, valid_len as usize)
    };
    cached_line_safe(entries, line)
});
export!(fold_has_window_internal,reovim_fold_has_window,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,{has_fold(window,line,first.as_mut(),last.as_mut(),cache,info.as_mut())});
/// First and last line of the closed fold in `window` that holds `line`, if there is one.
pub fn closed_fold(
    window: reovim_state::typed_refs::LiveWindow<'_>,
    line: i32,
) -> Option<(i32, i32)> {
    let (mut first, mut last) = (line, line);
    has_fold(
        window.as_ptr(),
        line,
        Some(&mut first),
        Some(&mut last),
        true,
        None,
    )
    .then_some((first, last))
}
export!(fold_has_internal,reovim_fold_has,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32)->bool,{has_fold(window,line,first.as_mut(),last.as_mut(),true,None)});
/// # Safety
/// `window` must be a live `win_T` on the editor main thread; retained as `unsafe fn` for `crates/ui` caller.
pub unsafe fn reovim_fold_info(window: *mut c_void, line: i32) -> FoldInfo {
    fold_info(window, line)
}
pub fn reovim_fold_line_folded(window: *mut c_void, line: i32) -> bool {
    fold_info(window, line).lines != 0
}
pub(crate) fn reovim_fold_adjust_cursor(window: *mut c_void) {
    let mut w = live_window_mut(window);
    let mut pos = w.read(reovim_state::typed_refs::win::CURSOR);
    let cur = pos.line;
    if has_fold(window, cur, Some(&mut pos.line), None, true, None) {
        w.write(reovim_state::typed_refs::win::CURSOR, pos);
    }
}
pub fn reovim_fold_open(position: Position, count: i32) {
    repeat(position, count, true);
}
pub fn reovim_fold_close(position: Position, count: i32) {
    repeat(position, count, false);
}
pub fn reovim_fold_open_recursive(position: Position) {
    manual(position, true, true, None);
}
pub fn reovim_fold_close_recursive(position: Position) {
    manual(position, false, true, None);
}
pub fn reovim_fold_open_cursor() {
    let Some(cw) = crate::value::window::host::curwin_live() else {
        return;
    };
    let cw_ptr = cw.as_ptr();
    check_update(cw_ptr);
    if fold_any_internal(cw_ptr) != 0 {
        loop {
            let mut done = 0;
            let pos = cw.read(reovim_state::typed_refs::win::CURSOR);
            manual(pos, true, false, Some(&mut done));
            if done & 1 == 0 {
                break;
            }
        }
    }
}
pub fn reovim_fold_new_level() {
    let Some(current) = crate::value::window::host::curwin_live() else {
        return;
    };
    new_level_window(current.as_ptr());
    let Some(current) = crate::value::window::host::curwin_live() else {
        return;
    };
    let current_ptr = current.as_ptr();
    if window_method(current, 0, b'd')
        && current.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
    {
        let foldlevel = current.read(reovim_state::typed_refs::win::FOLDLEVEL);
        let mut next_win = crate::value::window::host::firstwin_live_mut();
        while let Some(mut window) = next_win {
            let win_ptr = window.as_ptr();
            if win_ptr != current_ptr
                && window_method(window.as_ref(), 0, b'd')
                && window.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
            {
                window.write(reovim_state::typed_refs::win::FOLDLEVEL, foldlevel);
                new_level_window(win_ptr);
            }
            next_win = window.into_next();
        }
    }
}
pub(crate) fn reovim_fold_range(
    first: Position,
    last: Position,
    opening: i32,
    recursive: i32,
    visual: bool,
) {
    let mut done = 0;
    let mut line = first.line;
    while line <= last.line {
        let mut next = line;
        let pos = Position {
            line,
            col: 0,
            extra: 0,
        };
        if opening != 0 && recursive == 0 {
            has_fold(
                host::current_window(),
                line,
                None,
                Some(&mut next),
                true,
                None,
            );
        }
        manual(pos, opening != 0, recursive != 0, Some(&mut done));
        if opening == 0 && recursive == 0 {
            has_fold(
                host::current_window(),
                line,
                None,
                Some(&mut next),
                true,
                None,
            );
        }
        line = next + 1;
    }
    if done == 0 {
        retired::reovim_fold_native_nofold_error();
    }
    if visual {
        retired::redraw_curbuf_later(UPD_INVERTED);
    }
}

fn create_fold_in_list_safe(
    mut list: FoldListMut<'_>,
    mut first: i32,
    mut last: i32,
    foldlevel: i64,
) -> (bool, bool) {
    let mut use_level = false;
    let mut closed = false;
    let mut depth = 0;
    let index = if list.is_empty() {
        0
    } else {
        loop {
            match list.find(first) {
                Ok(idx) if list.as_slice()[idx].top + list.as_slice()[idx].len > last => {
                    let fold = &mut list.into_mut_slice()[idx];
                    first -= fold.top;
                    last -= fold.top;
                    if use_level || fold.flags == LEVEL {
                        use_level = true;
                        if i64::from(depth) >= foldlevel {
                            closed = true;
                        }
                    } else if fold.flags == 1 {
                        closed = true;
                    }
                    list = FoldListMut::from_mut(&mut fold.nested);
                    depth += 1;
                }
                Ok(idx) | Err(idx) => break idx,
            }
        }
    };
    let len = list.len();
    let slice = list.as_slice();
    let contained = slice[index..].iter().take_while(|f| f.top <= last).count();
    let mut nested = new_garray(mem::size_of::<Fold>() as i32, 10);
    if contained > 0 {
        first = first.min(slice[index].top);
        let last_contained = &slice[index + contained - 1];
        last = last.max(last_contained.top + last_contained.len - 1);
        list.as_mut_slice()[index..].rotate_left(contained);
        let mut nested_list = FoldListMut::from_mut(&mut nested);
        list.drain_tail_into(len - contained, &mut nested_list, -first);
    }
    list.insert_slot(index);
    let fold = &mut list.as_mut_slice()[index];
    fold.nested = nested;
    fold.top = first;
    fold.len = last - first + 1;
    fold.flags = 1;
    fold.small = NONE;
    let needs_close = use_level && !closed && i64::from(depth) < foldlevel;
    (use_level, needs_close)
}

fn create_fold(window: *mut c_void, mut start: Position, mut end: Position) {
    if start.line > end.line {
        mem::swap(&mut start, &mut end);
    }
    if method(window, 2, b'r') {
        create_markers(window, start, end);
        return;
    }
    check_update(window);
    let mut w = live_window_mut(window);
    let foldlevel = w.read(reovim_state::typed_refs::win::FOLDLEVEL);
    // SAFETY: `window` is a live `win_T` with an initialized fold tree on the main thread.
    unsafe {
        let ga = &mut *w
            .field_ptr(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        let (use_level, needs_close) =
            create_fold_in_list_safe(FoldListMut::from_mut(ga), start.line, end.line, foldlevel);
        if needs_close {
            repeat(start, 1, false);
        }
        if !use_level {
            w.write(reovim_state::typed_refs::win::FOLD_MANUAL, true);
        }
        retired::changed_window_setting(window);
    }
}

#[derive(Clone, Copy)]
struct DeleteCtx {
    line: i32,
    recursive: bool,
    is_manual: bool,
    foldlevel: i64,
    foldminlines: i64,
}

struct DeleteWalkState {
    use_level: bool,
    maybe_small: bool,
    depth: i32,
}

fn delete_fold_step_safe(
    array: &mut FoldListMut<'_>,
    ctx: DeleteCtx,
    offset: i32,
    walk: &mut DeleteWalkState,
    plines: &mut impl FnMut(i32) -> i32,
    on_markers: &mut impl FnMut(&mut Fold, i32),
) -> Option<(i32, i32)> {
    let idx = array.find(ctx.line - offset).ok()?;
    let (closed, child_top, span) = {
        let fold = &mut array.as_mut_slice()[idx];
        let closed = check_closed_safe(
            fold,
            &mut walk.use_level,
            &mut walk.maybe_small,
            ClosedCheckCtx {
                level: walk.depth,
                offset,
                foldlevel: ctx.foldlevel,
                foldminlines: ctx.foldminlines,
            },
            &mut *plines,
        );
        (
            closed,
            fold.top,
            (fold.top + offset, fold.top + fold.len + offset),
        )
    };
    if !closed {
        walk.depth += 1;
        let nested_res = delete_fold_step_safe(
            &mut FoldListMut::from_mut(&mut array.as_mut_slice()[idx].nested),
            ctx,
            offset + child_top,
            walk,
            plines,
            on_markers,
        );
        if nested_res.is_some() {
            return nested_res;
        }
    }
    if ctx.is_manual {
        delete_entry_safe(array, idx, ctx.recursive);
    } else {
        on_markers(&mut array.as_mut_slice()[idx], offset);
    }
    Some(span)
}

fn delete_fold(window: *mut c_void, start: i32, end: i32, recursive: bool, visual: bool) {
    check_update(window);
    let w = live_window(window);
    let foldlevel = w.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let foldminlines = w.read(reovim_state::typed_refs::win::FOLDMINLINES);
    let is_manual = window_method(w, 3, b'u');
    let buf_ptr = w.buffer().map_or(ptr::null_mut(), |b| b.as_ptr());
    let mut walk = DeleteWalkState {
        use_level: false,
        maybe_small: false,
        depth: 0,
    };
    let mut line = start;
    let mut did_one = false;
    let mut first_line = i32::MAX;
    let mut last_line = 0;
    // SAFETY: `window` is a live `win_T` with a live buffer and initialized fold tree on the main thread.
    unsafe {
        let ga = &mut *w
            .field_ptr(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        while line <= end {
            walk.use_level = false;
            let deleted = delete_fold_step_safe(
                &mut FoldListMut::from_mut(ga),
                DeleteCtx {
                    line,
                    recursive,
                    is_manual,
                    foldlevel,
                    foldminlines,
                },
                0,
                &mut walk,
                &mut |l| retired::plines_win_nofold(window, l),
                &mut |fold, offset| {
                    if !did_one {
                        parse_markers(w);
                    }
                    delete_markers(window, fold, recursive, offset);
                },
            );
            match deleted {
                None => line += 1,
                Some((span_first, span_end)) => {
                    line = span_end;
                    if !is_manual {
                        first_line = first_line.min(span_first);
                        last_line = last_line.max(span_end);
                    }
                    did_one = true;
                    retired::changed_window_setting(window);
                }
            }
        }
        if !did_one {
            retired::reovim_fold_native_nofold_error();
            if visual {
                retired::redraw_buf_later(buf_ptr, UPD_INVERTED);
            }
        } else {
            retired::check_cursor_col(window);
        }
        if last_line > 0 {
            retired::changed_lines(buf_ptr, first_line, 0, last_line, 0, false);
            let count = i64::from(last_line - first_line);
            self::retired::buf_updates_send_changes(buf_ptr, first_line, count, count);
        }
    }
}
fn truncate_safe(fold: &mut Fold, end: i32, insert_mode: bool) -> bool {
    let end = end + 1;
    let changed = remove_safe(
        &mut FoldListMut::from_mut(&mut fold.nested),
        end - fold.top,
        i32::MAX,
        insert_mode,
    );
    fold.len = end - fold.top;
    changed
}

fn move_range_safe(
    array: &mut FoldListMut<'_>,
    line1: i32,
    line2: i32,
    destination: i32,
    insert_mode: bool,
) -> bool {
    let range = line2 - line1 + 1;
    let movement = destination - line2;
    let mut changed = false;
    let mut idx = match array.find(line1 - 1) {
        Ok(i) => {
            let fold = &mut array.as_mut_slice()[i];
            let end = fold.top + fold.len - 1;
            if end > destination {
                return move_range_safe(
                    &mut FoldListMut::from_mut(&mut fold.nested),
                    line1 - fold.top,
                    line2 - fold.top,
                    destination - fold.top,
                    insert_mode,
                );
            } else if end > line2 {
                adjust_safe(
                    &mut FoldListMut::from_mut(&mut fold.nested),
                    line1 - fold.top,
                    line2 - fold.top,
                    i32::MAX,
                    -range,
                    insert_mode,
                );
                fold.len -= range;
            } else {
                changed |= truncate_safe(fold, line1 - 1, insert_mode);
            }
            i + 1
        }
        Err(i) => i,
    };
    let len = array.len();
    if len == 0 || idx >= len || array.as_slice()[idx].top > destination {
        return changed;
    }
    if array.as_slice()[idx].top > line2 {
        let slice = array.as_mut_slice();
        while idx < len && slice[idx].top + slice[idx].len - 1 <= destination {
            slice[idx].top -= range;
            idx += 1;
        }
        if idx < len && slice[idx].top <= destination {
            changed |= truncate_safe(&mut slice[idx], destination, insert_mode);
            slice[idx].top -= range;
        }
        return changed;
    }
    if array.as_slice()[idx].top + array.as_slice()[idx].len - 1 > destination {
        let fold = &mut array.as_mut_slice()[idx];
        adjust_safe(
            &mut FoldListMut::from_mut(&mut fold.nested),
            line2 + 1 - fold.top,
            destination - fold.top,
            i32::MAX,
            -movement,
            insert_mode,
        );
        fold.len -= movement;
        fold.top += movement;
        return changed;
    }
    let first = idx;
    let mut middle = 0usize;
    let slice = array.as_mut_slice();
    while idx < len && slice[idx].top <= destination {
        if slice[idx].top <= line2 {
            if slice[idx].top + slice[idx].len - 1 > line2 {
                changed |= truncate_safe(&mut slice[idx], line2, insert_mode);
            }
            slice[idx].top += movement;
            idx += 1;
            continue;
        }
        if middle == 0 {
            middle = idx;
        }
        if slice[idx].top + slice[idx].len - 1 > destination {
            changed |= truncate_safe(&mut slice[idx], destination, insert_mode);
        }
        slice[idx].top -= range;
        idx += 1;
    }
    let end = idx;
    if middle != 0 {
        slice[first..end].rotate_left(middle - first);
    }
    changed
}
#[derive(Clone, Copy)]
struct MoveToCtx {
    cursor: i32,
    updown: bool,
    direction: i32,
    foldlevel: i64,
    foldminlines: i64,
}

fn move_to_step_safe(
    mut folds: &mut [Fold],
    ctx: MoveToCtx,
    mut plines: impl FnMut(i32) -> i32,
) -> i32 {
    let mut offset = 0;
    let mut use_level = false;
    let mut maybe_small = false;
    let mut found_line = ctx.cursor;
    let mut depth = 0;
    let mut last = false;
    loop {
        let mut before_first = false;
        let arr_len = folds.len();
        let idx = match find_fold_index(folds, ctx.cursor - offset) {
            Ok(i) => i,
            Err(i) => {
                if !ctx.updown || arr_len == 0 {
                    break;
                }
                last = true;
                if ctx.direction == retired::FORWARD {
                    if i >= arr_len {
                        break;
                    }
                    if i == 0 {
                        before_first = true;
                        0
                    } else {
                        i - 1
                    }
                } else if i == 0 {
                    break;
                } else {
                    i
                }
            }
        };
        if !last {
            let fold = &mut folds[idx];
            if check_closed_safe(
                fold,
                &mut use_level,
                &mut maybe_small,
                ClosedCheckCtx {
                    level: depth,
                    offset,
                    foldlevel: ctx.foldlevel,
                    foldminlines: ctx.foldminlines,
                },
                &mut plines,
            ) {
                last = true;
            }
            if last && !ctx.updown {
                break;
            }
        }
        if ctx.updown {
            if ctx.direction == retired::FORWARD {
                let next_idx = if before_first { idx } else { idx + 1 };
                if let Some(next) = folds.get(next_idx) {
                    let line = next.top + offset;
                    if line > ctx.cursor {
                        found_line = line;
                    }
                }
            } else if idx > 0 {
                let previous = &folds[idx - 1];
                let line = previous.top + offset + previous.len - 1;
                if line < ctx.cursor {
                    found_line = line;
                }
            }
        } else if ctx.direction == retired::FORWARD {
            let fold = &folds[idx];
            let line = fold.top + offset + fold.len - 1;
            if line > ctx.cursor {
                found_line = line;
            }
        } else {
            let fold = &folds[idx];
            let line = fold.top + offset;
            if line < ctx.cursor {
                found_line = line;
            }
        }
        if last {
            break;
        }
        let fold_mut = &mut folds[idx];
        offset += fold_mut.top;
        folds = fold_mut.children_mut();
        depth += 1;
    }
    found_line
}

fn move_to(updown: bool, direction: i32, count: i32) -> i32 {
    let Some(mut cw) = crate::value::window::host::curwin_live_mut() else {
        return 0;
    };
    let cw_ptr = cw.as_ptr();
    check_update(cw_ptr);
    let mut result = 0;
    // SAFETY: `cw` is the live `curwin` on the main thread with an initialized fold tree.
    unsafe {
        for _ in 0..count {
            let foldlevel = cw.read(reovim_state::typed_refs::win::FOLDLEVEL);
            let foldminlines = cw.read(reovim_state::typed_refs::win::FOLDMINLINES);
            let mut cursor = cw.read(reovim_state::typed_refs::win::CURSOR);
            let ga = &mut *cw
                .field_ptr(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            let list = FoldListMut::from_mut(ga);
            if list.is_empty() {
                break;
            }
            let found_line = move_to_step_safe(
                list.into_mut_slice(),
                MoveToCtx {
                    cursor: cursor.line,
                    updown,
                    direction,
                    foldlevel,
                    foldminlines,
                },
                |l| retired::plines_win_nofold(cw_ptr, l),
            );
            if found_line != cursor.line {
                if result == 0 {
                    retired::setpcmark();
                }
                cursor.line = found_line;
                cursor.col = 0;
                cw.write(reovim_state::typed_refs::win::CURSOR, cursor);
                result = 1;
            } else {
                break;
            }
        }
    }
    result
}
pub(crate) fn update_folds(window: *mut c_void, top: i32, bottom: i32) {
    let w = live_window(window);
    let foldmethod = w.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMETHOD);
    let method = |index, letter| method_matches(foldmethod, index, letter);
    // SAFETY: `window` is a live `win_T` with an initialized fold tree on the main thread.
    unsafe {
        if reovim_base::editor_globals::disable_fold_update() != 0
            || (*host::state() & MODE_INSERT != 0 && !method(0, b'i'))
            || reovim_base::editor_globals::need_diff_redraw()
        {
            return;
        }
        let array = &mut *w
            .field_ptr(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        let mut list = FoldListMut::from_mut(array);
        if !list.is_empty() {
            let start = match list.find(top.min(bottom)) {
                Ok(i) | Err(i) => i,
            };
            let hi = top.max(bottom);
            for fold in &mut list.as_mut_slice()[start..] {
                if fold.top > hi {
                    break;
                }
                fold.small = NONE;
            }
        }
        if method(0, b'i')
            || method(1, b'x')
            || method(2, b'r')
            || method(0, b'd')
            || method(0, b's')
        {
            let previous = reovim_base::editor_globals::got_int();
            reovim_base::editor_globals::set_got_int(false);
            engine::update(window, top, bottom);
            reovim_base::editor_globals::set_got_int(
                reovim_base::editor_globals::got_int() | previous,
            );
        }
    }
}
pub fn reovim_fold_create(window: *mut c_void, start: Position, end: Position) {
    create_fold(window, start, end);
}
pub fn reovim_fold_delete(window: *mut c_void, start: i32, end: i32, recursive: i32, visual: bool) {
    delete_fold(window, start, end, recursive != 0, visual);
}
safe_query_export!(pub(crate) reovim_fold_move_range,(window:*mut c_void,array:*mut GArray,first:i32,last:i32,destination:i32)->(),{let _=window;if move_range_safe(&mut FoldListMut::from_mut(&mut *array),first,last,destination,*host::state()&MODE_INSERT!=0){retired::set_fold_changed(true);}});
pub fn reovim_fold_move_to(updown: bool, direction: i32, count: i32) -> i32 {
    move_to(updown, direction, count)
}
pub fn reovim_fold_update(window: *mut c_void, top: i32, bottom: i32) {
    update_folds(window, top, bottom);
}
export!(fold_update_all_internal,reovim_fold_update_all,(window:*mut c_void)->(),{live_window_mut(window).write(reovim_state::typed_refs::win::FOLDINVALID,true);retired::redraw_later(window,retired::UPD_NOT_VALID);});
pub fn reovim_fold_update_after_insert() {
    let window = host::current_window();
    if method(window, 3, b'u') || method(window, 0, b's') || method(window, 1, b'x') {
        return;
    }
    fold_update_all_internal(window);
    reovim_fold_open_cursor();
}
pub(crate) fn reovim_fold_manual_allowed(create: bool) -> i32 {
    let window = host::current_window();
    if method(window, 3, b'u') || method(window, 2, b'r') {
        1
    } else {
        self::retired::reovim_fold_native_manual_error(create);
        0
    }
}

#[repr(C)]
pub struct FoldLine {
    pub window: *mut c_void,
    pub line: i32,
    pub offset: i32,
    pub saved_line: i32,
    pub level: i32,
    pub next_level: i32,
    pub start: i32,
    pub end: i32,
    pub previous_end: i32,
}
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_foldmarker_option(fmr: &[u8]) -> Option<(usize, usize, usize)> {
    let comma = fmr.iter().position(|&b| b == b',')?;
    let end_offset = comma + 1;
    Some((comma, end_offset, fmr.len() - end_offset))
}

fn find_fold_marker_span(line: &[u8], marker: &[u8], comment: &[u8]) -> Option<(usize, usize)> {
    if marker.is_empty() {
        return None;
    }
    let mut column = find_subslice(line, marker)?;
    let mut length = marker.len();
    if line.get(column + length).is_some_and(u8::is_ascii_digit) {
        length += 1;
    }
    if !comment.is_empty()
        && let Some(prefix_len) = find_subslice(comment, b"%s")
    {
        let prefix = &comment[..prefix_len];
        let suffix = &comment[prefix_len + 2..];
        if column >= prefix_len
            && &line[column - prefix_len..column] == prefix
            && line[column + length..].starts_with(suffix)
        {
            column -= prefix_len;
            length += comment.len() - 2;
        }
    }
    Some((column, length))
}

fn parse_ascii_digits(bytes: &[u8]) -> i32 {
    let mut value: i32 = 0;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(i32::from(byte - b'0'));
    }
    value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FoldMarkerScan {
    level: i32,
    next_level: i32,
    start: i32,
}

fn scan_fold_marker_level(
    line: &[u8],
    start_marker: &[u8],
    end_marker: &[u8],
    initial: i32,
    mut non_ascii_len: impl FnMut(usize) -> usize,
) -> FoldMarkerScan {
    let mut level = initial;
    let mut next_level = initial;
    let mut start = 0;
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if !start_marker.is_empty() && rest.starts_with(start_marker) {
            i += start_marker.len();
            if line.get(i).is_some_and(u8::is_ascii_digit) {
                let number = parse_ascii_digits(&line[i..]);
                if number > 0 {
                    level = number;
                    next_level = number;
                    start = (number - initial).max(1);
                }
            } else {
                level += 1;
                next_level += 1;
                start += 1;
            }
        } else if !end_marker.is_empty() && rest.starts_with(end_marker) {
            i += end_marker.len();
            if line.get(i).is_some_and(u8::is_ascii_digit) {
                let number = parse_ascii_digits(&line[i..]);
                if number > 0 {
                    level = number;
                    next_level = (number - 1).min(initial);
                }
            } else {
                next_level -= 1;
            }
        } else {
            // Match canonical utfc_ptr2len's ASCII short path; keep cluster semantics otherwise.
            let step = if line[i] < 0x80 && line.get(i + 1).copied().unwrap_or(0) < 0x80 {
                1
            } else {
                non_ascii_len(i).max(1)
            };
            i = (i + step).min(line.len());
        }
    }
    FoldMarkerScan {
        level,
        next_level: next_level.max(0),
        start,
    }
}

fn parse_markers(window: reovim_state::typed_refs::LiveWindow<'_>) {
    let fmr = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMARKER);
    let (start_len, end_offset, end_len) =
        parse_foldmarker_option(fmr).unwrap_or((fmr.len(), fmr.len(), 0));
    retired::set_markers(
        start_len,
        fmr.as_ptr().wrapping_add(end_offset).cast_mut(),
        end_len,
    );
}
/// Pure Safe Rust builder for appending a fold marker (wrapped in `commentstring` when
/// not already inside a comment) to a line slice. Returns `(new_line, added_bytes)`.
fn build_line_with_marker(
    line: &[u8],
    marker: &[u8],
    comment: &[u8],
    is_comment: bool,
) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(line.len() + marker.len() + comment.len());
    out.extend_from_slice(line);
    let added = if let Some(prefix) = find_subslice(comment, b"%s")
        && !is_comment
    {
        out.extend_from_slice(&comment[..prefix]);
        out.extend_from_slice(marker);
        out.extend_from_slice(&comment[prefix + 2..]);
        marker.len() + comment.len() - 2
    } else {
        out.extend_from_slice(marker);
        marker.len()
    };
    (out, added)
}

/// Pure Safe Rust builder for removing `[column..column + length]` from a line slice.
fn build_line_without_marker(line: &[u8], column: usize, length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(line.len().saturating_sub(length));
    out.extend_from_slice(&line[..column]);
    out.extend_from_slice(&line[column + length..]);
    out
}

fn fold_marker_slices<'a>(
    window: reovim_state::typed_refs::LiveWindow<'a>,
) -> (&'a [u8], &'a [u8]) {
    let fmr = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMARKER);
    match parse_foldmarker_option(fmr) {
        Some((start_len, end_offset, end_len)) => {
            (&fmr[..start_len], &fmr[end_offset..end_offset + end_len])
        }
        None => (fmr, &[]),
    }
}

fn add_marker(
    buffer: reovim_state::typed_refs::LiveBuffer<'_>,
    position: Position,
    marker_bytes: &[u8],
) {
    let comment_bytes = buffer.read_cstr_bytes(reovim_state::typed_refs::buf::COMMENTSTRING);
    let buf_ptr = buffer.as_ptr();
    // SAFETY: `buf_ptr` is a live `buf_T`, and line storage is NUL-terminated.
    unsafe {
        let mut is_comment = false;
        let line = retired::ml_get_buf(buf_ptr, position.line);
        let line_length = retired::ml_get_buf_len(buf_ptr, position.line) as usize;
        if retired::u_save(position.line - 1, position.line + 1) != 1 {
            return;
        }
        retired::skip_comment(line, false, false, &mut is_comment);
        let line_bytes = core::slice::from_raw_parts(line, line_length);
        let (built, added) =
            build_line_with_marker(line_bytes, marker_bytes, comment_bytes, is_comment);
        let newline = reovim_base::array_host::alloc(built.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(built.as_ptr(), newline, built.len());
        *newline.add(built.len()) = 0;
        retired::ml_replace_buf(buf_ptr, position.line, newline, false, false);
        if added != 0 {
            retired::extmark_splice_cols(
                buf_ptr,
                position.line - 1,
                line_length as i32,
                0,
                added as i32,
                retired::EXTMARK_UNDO,
            );
        }
    }
}
fn delete_marker(
    buffer: reovim_state::typed_refs::LiveBuffer<'_>,
    line_number: i32,
    marker_bytes: &[u8],
) {
    if line_number > buffer.line_count() {
        return;
    }
    let comment_bytes = buffer.read_cstr_bytes(reovim_state::typed_refs::buf::COMMENTSTRING);
    let buf_ptr = buffer.as_ptr();
    // SAFETY: `buf_ptr` is a live `buf_T`, and line storage is NUL-terminated.
    unsafe {
        let line = retired::ml_get_buf(buf_ptr, line_number);
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        if let Some((column, length)) =
            find_fold_marker_span(line_bytes, marker_bytes, comment_bytes)
            && retired::u_save(line_number - 1, line_number + 1) == 1
        {
            let built = build_line_without_marker(line_bytes, column, length);
            let newline = reovim_base::array_host::alloc(built.len() + 1).cast::<u8>();
            ptr::copy_nonoverlapping(built.as_ptr(), newline, built.len());
            *newline.add(built.len()) = 0;
            retired::ml_replace_buf(buf_ptr, line_number, newline, false, false);
            retired::extmark_splice_cols(
                buf_ptr,
                line_number - 1,
                column as i32,
                length as i32,
                0,
                retired::EXTMARK_UNDO,
            );
        }
    }
}
fn create_markers(window: *mut c_void, start: Position, end: Position) {
    let w = live_window(window);
    let Some(buffer) = w.buffer() else {
        return;
    };
    if buffer.modifiable() == 0 {
        retired::reovim_fold_native_marker_error();
        return;
    }
    parse_markers(w);
    let (start_marker, end_marker) = fold_marker_slices(w);
    add_marker(buffer, start, start_marker);
    add_marker(buffer, end, end_marker);
    let buf_ptr = buffer.as_ptr();
    let count = i64::from(1 + end.line - start.line);
    // SAFETY: `buf_ptr` is a live `buf_T` and `[start.line, end.line]` is the modified span.
    unsafe {
        retired::changed_lines(buf_ptr, start.line, 0, end.line, 0, false);
        self::retired::buf_updates_send_changes(buf_ptr, start.line, count, count);
    }
}
fn delete_markers(window: *mut c_void, fold: &mut Fold, recursive: bool, offset: i32) {
    if recursive {
        let child_offset = offset + fold.top;
        for child in fold.children_mut() {
            delete_markers(window, child, true, child_offset);
        }
    }
    let w = live_window(window);
    let Some(buffer) = w.buffer() else {
        return;
    };
    let (start_marker, end_marker) = fold_marker_slices(w);
    delete_marker(buffer, fold.top + offset, start_marker);
    delete_marker(buffer, fold.top + offset + fold.len - 1, end_marker);
}
pub(super) fn marker_level(info: &mut FoldLine) {
    let initial = info.level;
    let w = live_window(info.window);
    let (start_marker, end_marker) = fold_marker_slices(w);
    let Some(buffer) = w.buffer() else {
        return;
    };
    let buf_ptr = buffer.as_ptr();
    let lnum = info.line + info.offset;
    // SAFETY: `buf_ptr` is a live `buf_T` with a NUL-terminated line at `lnum`.
    let scan = unsafe {
        let line_ptr = retired::ml_get_buf(buf_ptr, lnum);
        let line_bytes = core::ffi::CStr::from_ptr(line_ptr.cast()).to_bytes();
        scan_fold_marker_level(line_bytes, start_marker, end_marker, initial, |offset| {
            retired::utfc_ptr2len(line_ptr.add(offset)) as usize
        })
    };
    info.level = scan.level;
    info.next_level = scan.next_level;
    info.start = scan.start;
}

#[cfg(test)]
mod tests {
    use super::{
        FoldMarkerScan, find_fold_marker_span, parse_foldmarker_option, scan_fold_marker_level,
    };

    #[test]
    fn foldmarker_option_splits_start_and_end_markers() {
        assert_eq!(parse_foldmarker_option(b"{{{,}}}"), Some((3, 4, 3)));
        assert_eq!(parse_foldmarker_option(b"/*{,}*/"), Some((3, 4, 3)));
        assert_eq!(parse_foldmarker_option(b"a,bcde"), Some((1, 2, 4)));
        assert_eq!(parse_foldmarker_option(b"missing_comma"), None);
        assert_eq!(parse_foldmarker_option(b""), None);
    }

    #[test]
    fn fold_marker_span_handles_plain_digits_and_commentstring() {
        assert_eq!(
            find_fold_marker_span(b"code {{{1 end", b"{{{", b""),
            Some((5, 4))
        );
        assert_eq!(
            find_fold_marker_span(b"code /*{{{2*/ tail", b"{{{", b"/*%s*/"),
            Some((5, 8))
        );
        assert_eq!(
            find_fold_marker_span(b"code {{{ tail", b"{{{", b"/*%s*/"),
            Some((5, 3))
        );
        assert_eq!(find_fold_marker_span(b"no markers", b"{{{", b"//%s"), None);
        assert_eq!(find_fold_marker_span(b"{{{", b"", b""), None);
    }

    #[test]
    fn fold_marker_level_tracks_relative_and_explicit_levels() {
        let open = scan_fold_marker_level(b"fn a() { // {{{", b"{{{", b"}}}", 0, |_| 1);
        assert_eq!(
            open,
            FoldMarkerScan {
                level: 1,
                next_level: 1,
                start: 1
            }
        );

        let explicit_open = scan_fold_marker_level(b"// {{{3", b"{{{", b"}}}", 1, |_| 1);
        assert_eq!(
            explicit_open,
            FoldMarkerScan {
                level: 3,
                next_level: 3,
                start: 2
            }
        );

        let explicit_close = scan_fold_marker_level(b"// }}}2", b"{{{", b"}}}", 2, |_| 1);
        assert_eq!(
            explicit_close,
            FoldMarkerScan {
                level: 2,
                next_level: 1,
                start: 0
            }
        );

        let underflow_clamped = scan_fold_marker_level(b"}}}}}}", b"{{{", b"}}}", 0, |_| 1);
        assert_eq!(
            underflow_clamped,
            FoldMarkerScan {
                level: 0,
                next_level: 0,
                start: 0
            }
        );
    }

    #[test]
    fn find_fold_index_and_build_line_with_marker_work_safely() {
        use super::{Fold, build_line_with_marker, find_fold_index, new_garray};
        let mk = |top, len| Fold {
            top,
            len,
            nested: new_garray(0, 10),
            flags: 0,
            small: 0,
        };
        let folds = [mk(2, 3), mk(10, 5), mk(20, 1)];
        assert_eq!(find_fold_index(&folds, 1), Err(0));
        assert_eq!(find_fold_index(&folds, 2), Ok(0));
        assert_eq!(find_fold_index(&folds, 4), Ok(0));
        assert_eq!(find_fold_index(&folds, 5), Err(1));
        assert_eq!(find_fold_index(&folds, 14), Ok(1));
        assert_eq!(find_fold_index(&folds, 21), Err(3));

        assert_eq!(
            build_line_with_marker(b"int x;", b"{{{", b"/* %s */", false),
            (b"int x;/* {{{ */".to_vec(), 9)
        );
        assert_eq!(
            build_line_with_marker(b"// hi", b"{{{", b"/* %s */", true),
            (b"// hi{{{".to_vec(), 3)
        );
    }

    #[test]
    fn fold_tree_safe_queries_and_state_matrix() {
        use super::{
            ClosedCheckCtx, Fold, FoldList, LEVEL, NONE, OPEN, WindowLine, cached_line_safe,
            check_closed_safe, close_recursive_safe, deepest_safe, level_safe, new_garray,
            open_nested_safe, small_maybe_safe,
        };
        let fold_size = core::mem::size_of::<Fold>() as i32;
        let mut child = [Fold {
            top: 2,
            len: 3,
            nested: new_garray(fold_size, 10),
            flags: 1,
            small: 0,
        }];
        let mut nested_ga = new_garray(fold_size, 10);
        nested_ga.len = 1;
        nested_ga.maxlen = 1;
        nested_ga.data = child.as_mut_ptr().cast();

        let mut top_folds = [
            Fold {
                top: 1,
                len: 10,
                nested: nested_ga,
                flags: LEVEL,
                small: NONE,
            },
            Fold {
                top: 11,
                len: 5,
                nested: new_garray(fold_size, 10),
                flags: OPEN,
                small: 0,
            },
        ];
        let mut root = new_garray(fold_size, 10);
        root.len = 2;
        root.maxlen = 2;
        root.data = top_folds.as_mut_ptr().cast();

        // level_safe & deepest_safe
        assert_eq!(level_safe(FoldList::from_ref(&root), 1), 1);
        assert_eq!(level_safe(FoldList::from_ref(&root), 3), 2);
        assert_eq!(level_safe(FoldList::from_ref(&root), 12), 1);
        assert_eq!(level_safe(FoldList::from_ref(&root), 20), 0);
        assert_eq!(deepest_safe(FoldList::from_ref(&root).as_slice()), 2);

        // open_nested_safe & small_maybe_safe
        open_nested_safe(&mut top_folds[0]);
        assert_eq!(top_folds[0].children()[0].flags, OPEN);
        small_maybe_safe(&mut top_folds);
        assert_eq!(top_folds[1].small, NONE);

        // close_recursive_safe closes OPEN fold outside cursor line
        assert!(close_recursive_safe(&mut top_folds, 2, 0));
        assert_eq!(top_folds[1].flags, LEVEL);

        // check_closed_safe respects foldlevel & foldminlines
        let mut use_level = false;
        let mut maybe_small = false;
        let closed = check_closed_safe(
            &mut top_folds[0],
            &mut use_level,
            &mut maybe_small,
            ClosedCheckCtx {
                level: 0,
                offset: 0,
                foldlevel: 0,
                foldminlines: 1,
            },
            |_| 1,
        );
        assert!(closed);
        assert!(use_level);
        assert_eq!(top_folds[0].small, 0);

        // cached_line_safe lookup
        let lines = [
            WindowLine {
                line: 1,
                size: 1,
                valid: true,
                folded: false,
                fold_end: 1,
                last_line: 1,
            },
            WindowLine {
                line: 2,
                size: 1,
                valid: true,
                folded: true,
                fold_end: 5,
                last_line: 5,
            },
        ];
        assert_eq!(cached_line_safe(&lines, 4), 1);
        assert_eq!(cached_line_safe(&lines, 6), -1);
    }

    #[test]
    fn foldmethod_matching_and_marker_building_are_safe() {
        assert!(super::method_matches(b"manual", 3, b'u'));
        assert!(super::method_matches(b"indent", 0, b'i'));
        assert!(super::method_matches(b"expr", 1, b'x'));
        assert!(super::method_matches(b"marker", 2, b'r'));
        assert!(super::method_matches(b"syntax", 0, b's'));
        assert!(super::method_matches(b"diff", 0, b'd'));
        assert!(!super::method_matches(b"", 0, b'd'));
        assert!(!super::method_matches(b"ab", 3, b'u'));

        let (built, added) = super::build_line_with_marker(b"hello", b"{{{", b"/* %s */", false);
        assert_eq!(built, b"hello/* {{{ */");
        assert_eq!(added, 9);
        let (built_in_comment, added_in_comment) =
            super::build_line_with_marker(b"// hello", b"{{{", b"// %s", true);
        assert_eq!(built_in_comment, b"// hello{{{");
        assert_eq!(added_in_comment, 3);

        assert_eq!(
            super::build_line_without_marker(b"code /*{{{2*/ tail", 5, 8),
            b"code  tail"
        );
        assert_eq!(super::build_line_without_marker(b"{{{end", 0, 3), b"end");
        assert_eq!(
            super::build_line_without_marker(b"start{{{", 5, 3),
            b"start"
        );
    }

    #[test]
    fn fold_list_remove_slot_and_drain_tail_are_safe() {
        use super::{Fold, FoldListMut, new_garray};
        let fold_size = core::mem::size_of::<Fold>() as i32;
        let mk = |top, len| Fold {
            top,
            len,
            nested: new_garray(fold_size, 10),
            flags: 0,
            small: 0,
        };
        let mut src_storage = [mk(10, 2), mk(20, 3), mk(30, 4), mk(40, 5)];
        let mut src_ga = new_garray(fold_size, 10);
        src_ga.len = 4;
        src_ga.maxlen = 4;
        src_ga.data = src_storage.as_mut_ptr().cast();

        let mut dst_storage = [mk(0, 0), mk(0, 0), mk(0, 0), mk(0, 0)];
        let mut dst_ga = new_garray(fold_size, 10);
        dst_ga.len = 0;
        dst_ga.maxlen = 4;
        dst_ga.data = dst_storage.as_mut_ptr().cast();

        {
            let mut src_list = FoldListMut::from_mut(&mut src_ga);
            src_list.remove_slot(1);
            assert_eq!(src_list.len(), 3);
            assert_eq!(
                src_list
                    .as_slice()
                    .iter()
                    .map(|f| f.top)
                    .collect::<Vec<_>>(),
                vec![10, 30, 40]
            );

            let mut dst_list = FoldListMut::from_mut(&mut dst_ga);
            src_list.drain_tail_into(1, &mut dst_list, -10);
            assert_eq!(src_list.len(), 1);
            assert_eq!(src_list.as_slice()[0].top, 10);
            assert_eq!(dst_list.len(), 2);
            assert_eq!(
                dst_list
                    .as_slice()
                    .iter()
                    .map(|f| f.top)
                    .collect::<Vec<_>>(),
                vec![20, 30]
            );
        }
    }
}

pub mod engine;

pub mod finish;

pub mod text;

pub mod retired;
