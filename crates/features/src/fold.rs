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
    pub(crate) fn changed() -> *mut bool {
        retired::fold_changed.get()
    }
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
    pub(crate) fn foldclose() -> *const *const u8 {
        crate::startup::globals_retired::p_fcl
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_top() -> *const i32 {
        retired::invalid_top.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn invalid_bottom() -> *const i32 {
        retired::invalid_bot.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn previous_line() -> *const i32 {
        retired::prev_lnum.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn previous_level() -> *const i32 {
        retired::prev_lnum_lvl.get().cast_const()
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

    #[inline(always)]
    pub(crate) fn diff_redraw() -> *const bool {
        crate::startup::globals_retired::need_diff_redraw
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *mut bool {
        crate::startup::globals_retired::got_int.get().cast()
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
    fn as_slice(&self) -> &'a [Fold] {
        if self.0.len <= 0 || self.0.data.is_null() {
            &[]
        } else {
            // SAFETY: A live fold `GArray` stores `len` initialized `Fold` entries at `data`.
            unsafe { core::slice::from_raw_parts(self.0.data.cast::<Fold>(), self.0.len as usize) }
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
        // SAFETY: `index < len` and `self.0.data` holds `len` valid `Fold`s.
        unsafe {
            let base = self.0.data.cast::<Fold>();
            if index + 1 < len {
                ptr::copy(base.add(index + 1), base.add(index), len - index - 1);
            }
            self.0.len = (len - 1) as i32;
        }
    }

    fn splice_nested_up(&mut self, index: usize) {
        let len = self.len();
        debug_assert!(index < len);
        let moved = self.as_slice()[index].nested.len as usize;
        debug_assert!(moved > 0);
        self.reserve(moved - 1);
        // SAFETY: `reserve(moved - 1)` ensures `len + moved - 1` capacity; `nested.data` is disjoint from `self.0.data`.
        unsafe {
            let base = self.0.data.cast::<Fold>();
            let fold = base.add(index);
            let top = (*fold).top;
            let flags = (*fold).flags;
            let small = (*fold).small;
            let nested = (*fold).nested.data.cast::<Fold>();
            for i in 0..moved {
                let child = &mut *nested.add(i);
                child.top += top;
                if flags == LEVEL {
                    child.flags = LEVEL;
                }
                if small == NONE {
                    child.small = NONE;
                }
            }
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
            for i in 0..count {
                (*dst.add(i)).top += top_delta;
            }
            dest.0.len = (dst_len + count) as i32;
            self.0.len = from_idx as i32;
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
unsafe fn method(window: *mut c_void, index: usize, character: u8) -> bool {
    unsafe {
        let name = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDMETHOD)
            .cast::<*const u8>();
        *name != 0 && *name.add(index) == character
    }
}
macro_rules! export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Actual Native fold/window storage and allocator obey their original contracts.
pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
export!(reovim_fold_clone,(from:*mut GArray,to:*mut GArray)->(),{clone_tree_safe(FoldList::from_ref(&*from),&mut FoldListMut::from_mut(&mut *to))});
export!(reovim_fold_find,(array:*const GArray,line:i32,result:*mut *mut Fold)->bool,{
    let list = FoldList::from_ref(&*array);
    if list.as_slice().is_empty() {
        result.write(ptr::null_mut());
        false
    } else {
        let base = (*array).data.cast::<Fold>();
        match list.find(line) {
            Ok(idx) => { result.write(base.add(idx)); true }
            Err(idx) => { result.write(base.add(idx)); false }
        }
    }
});
export!(reovim_fold_level_window,(window:*mut c_void,line:i32)->i32,{
    let ga = &*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
        .field(reovim_state::typed_refs::win::FOLDS)
        .cast::<GArray>();
    level_safe(FoldList::from_ref(ga), line)
});
export!(reovim_fold_open_nested,(fold:*mut Fold)->(),{open_nested_safe(&mut *fold)});
export!(reovim_fold_delete_entry,(window:*mut c_void,array:*mut GArray,index:i32,recursive:bool)->(),{let _=window;delete_entry_safe(&mut FoldListMut::from_mut(&mut *array),index as usize,recursive)});
export!(reovim_fold_delete_tree,(buffer:*mut c_void,array:*mut GArray)->(),{let _=buffer;delete_tree_safe(&mut FoldListMut::from_mut(&mut *array))});
export!(reovim_fold_deepest_tree,(array:*mut GArray)->i32,{deepest_safe(FoldList::from_ref(&*array).as_slice())});
export!(reovim_fold_small_maybe,(array:*mut GArray)->(),{small_maybe_safe(FoldListMut::from_mut(&mut *array).as_mut_slice())});
export!(reovim_fold_insert,(array:*mut GArray,index:i32)->(),{FoldListMut::from_mut(&mut *array).insert_slot(index as usize)});
export!(reovim_fold_split,(buffer:*mut c_void,array:*mut GArray,index:i32,top:i32,bottom:i32)->(),{let _=buffer;split_safe(&mut FoldListMut::from_mut(&mut *array),index as usize,top,bottom);*host::changed()=true;});
export!(reovim_fold_remove,(window:*mut c_void,array:*mut GArray,top:i32,bottom:i32)->(),{let _=window;if remove_safe(&mut FoldListMut::from_mut(&mut *array),top,bottom,*host::state()&MODE_INSERT!=0){*host::changed()=true;}});
export!(reovim_fold_reverse,(array:*mut GArray,start:i32,end:i32)->(),{
    if start < end {
        FoldListMut::from_mut(&mut *array).as_mut_slice()[start as usize..=end as usize].reverse();
    }
});
export!(reovim_fold_truncate,(window:*mut c_void,fold:*mut Fold,end:i32)->(),{let _=window;if truncate_safe(&mut *fold,end,*host::state()&MODE_INSERT!=0){*host::changed()=true;}});
export!(reovim_fold_merge,(window:*mut c_void,first:*mut Fold,array:*mut GArray,second:*mut Fold)->(),{
    let _ = window;
    let base = (*array).data.cast::<Fold>();
    let len = (*array).len as usize;
    let second_idx = second.offset_from(base) as usize;
    let mut list = FoldListMut::from_mut(&mut *array);
    if !base.is_null() && first >= base && first < base.add(len) {
        let first_idx = first.offset_from(base) as usize;
        merge_siblings_safe(&mut list, first_idx, second_idx);
    } else {
        merge_into_safe(&mut *first, &mut list, second_idx);
    }
    *host::changed() = true;
});
export!(reovim_fold_adjust_tree,(window:*mut c_void,array:*mut GArray,line1:i32,line2:i32,amount:i32,after:i32)->(),{let _=window;adjust_safe(&mut FoldListMut::from_mut(&mut *array),line1,line2,amount,after,*host::state()&MODE_INSERT!=0)});
export!(reovim_fold_adjust,(window:*mut c_void,line1:i32,line2:i32,amount:i32,after:i32)->(),{let mut line1=line1;let mut line2=line2;if amount==i32::MAX&&line2>=line1&&line2-line1>=-after{line2=line1-after-1;}line2=line2.max(line1);let insert_mode=*host::state()&MODE_INSERT!=0;if insert_mode&&amount==1&&line2==i32::MAX{line1-=1;}let ga=&mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();adjust_safe(&mut FoldListMut::from_mut(ga),line1,line2,amount,after,insert_mode)});
export!(reovim_fold_close_tree,(array:*mut GArray,line:i32,level:i32)->bool,{close_recursive_safe(FoldListMut::from_mut(&mut *array).as_mut_slice(),line,level)});
export!(reovim_fold_copy_state,(from:*mut c_void,to:*mut c_void)->(),{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLD_MANUAL)= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLD_MANUAL);*reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLDINVALID)= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLDINVALID);let src=&*reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();let dst=&mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();clone_tree_safe(FoldList::from_ref(src),&mut FoldListMut::from_mut(dst));});
export!(reovim_fold_clear,(window:*mut c_void)->(),{let ga=&mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();delete_tree_safe(&mut FoldListMut::from_mut(ga));*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDINVALID)=false;});
export!(reovim_fold_init,(window:*mut c_void)->(),{reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>().write(new_garray(mem::size_of::<Fold>() as i32,10))});
export!(reovim_fold_any,(window:*mut c_void)->i32,{let buffer= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::BUFFER);i32::from((*reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).field(reovim_state::typed_refs::buf::TERMINAL)).is_null()&&(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDENABLE)!=0)&&(!method(window,3,b'u')||(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>()).len!=0))});
export!(reovim_fold_method_manual,(window:*mut c_void)->bool,{method(window,3,b'u')});
export!(reovim_fold_method_indent,(window:*mut c_void)->bool,{method(window,0,b'i')});
export!(reovim_fold_method_expr,(window:*mut c_void)->bool,{method(window,1,b'x')});
export!(reovim_fold_method_marker,(window:*mut c_void)->bool,{method(window,2,b'r')});
export!(reovim_fold_method_syntax,(window:*mut c_void)->bool,{method(window,0,b's')});
export!(reovim_fold_method_diff,(window:*mut c_void)->bool,{method(window,0,b'd')});

/// Native services surrounding the Rust fold state machine.
unsafe fn check_update(window: *mut c_void) {
    unsafe {
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDINVALID)
        {
            boundary::reovim_fold_native_update(window, 1, i32::MAX);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDINVALID) = false;
        }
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
unsafe fn manual_window(
    window: *mut c_void,
    mut line: i32,
    opening: bool,
    recursive: bool,
    done_out: *mut i32,
) -> i32 {
    unsafe {
        let mut found = ptr::null_mut::<Fold>();
        let mut level = 0;
        let mut use_level = false;
        let mut found_fold = false;
        let mut next = i32::MAX;
        let mut offset = 0;
        let mut done = 0;
        check_update(window);
        let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        loop {
            let list = FoldList::from_ref(&*array);
            let idx = match list.find(line) {
                Ok(i) => i,
                Err(i) => {
                    if let Some(f) = list.as_slice().get(i) {
                        next = f.top + offset;
                    }
                    break;
                }
            };
            let fold = (*array).data.cast::<Fold>().add(idx);
            found_fold = true;
            if let Some(after_fold) = list.as_slice().get(idx + 1) {
                next = after_fold.top + offset;
            }
            if use_level || (*fold).flags == LEVEL {
                use_level = true;
                (*fold).flags = if i64::from(level)
                    >= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::FOLDLEVEL)
                {
                    1
                } else {
                    OPEN
                };
                for child in (*fold).children_mut() {
                    child.flags = LEVEL;
                }
            }
            if !opening && recursive {
                if (*fold).flags != 1 {
                    done |= 1;
                    (*fold).flags = 1;
                }
            } else if (*fold).flags == 1 {
                if opening {
                    (*fold).flags = OPEN;
                    done |= 1;
                    if recursive {
                        open_nested_safe(&mut *fold);
                    }
                }
                break;
            }
            found = fold;
            array = ptr::addr_of_mut!((*fold).nested);
            line -= (*fold).top;
            offset += (*fold).top;
            level += 1;
        }
        if found_fold {
            if !opening && !found.is_null() {
                (*found).flags = 1;
                done |= 1;
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
            if done & 1 != 0 {
                retired::changed_window_setting(window);
            }
            done |= 2;
        } else if done_out.is_null() && window == *host::current() {
            retired::reovim_fold_native_nofold_error();
        }
        if !done_out.is_null() {
            *done_out |= done;
        }
        next
    }
}
macro_rules! control_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native storage, option widths and callbacks obey their original contracts.
pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
control_export!(reovim_fold_check_update,(window:*mut c_void)->(),{check_update(window)});
control_export!(reovim_fold_check_small,(window:*mut c_void,fold:*mut Fold,offset:i32)->(),{
    let minlines = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
        .field(reovim_state::typed_refs::win::FOLDMINLINES);
    check_small_safe(&mut *fold, offset, minlines, |l| retired::plines_win_nofold(window, l));
});
control_export!(reovim_fold_check_closed,(window:*mut c_void,fold:*mut Fold,use_level:*mut bool,level:i32,maybe_small:*mut bool,offset:i32)->bool,{
    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
    let ctx = ClosedCheckCtx {
        level,
        offset,
        foldlevel: *wref.field(reovim_state::typed_refs::win::FOLDLEVEL),
        foldminlines: *wref.field(reovim_state::typed_refs::win::FOLDMINLINES),
    };
    check_closed_safe(&mut *fold, &mut *use_level, &mut *maybe_small, ctx, |l| {
        retired::plines_win_nofold(window, l)
    })
});
control_export!(reovim_fold_manual_window,(window:*mut c_void,line:i32,opening:bool,recursive:bool,done:*mut i32)->i32,{manual_window(window,line,opening,recursive,done)});
control_export!(reovim_fold_new_level_window,(window:*mut c_void)->(),{check_update(window);if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLD_MANUAL){let array=&mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();for f in FoldListMut::from_mut(array).as_mut_slice(){f.flags=LEVEL;}*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLD_MANUAL)=false;}retired::changed_window_setting(window);});
control_export!(reovim_fold_deepest_window,(window:*mut c_void)->i32,{check_update(window);let ga = &*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();deepest_safe(FoldList::from_ref(ga).as_slice())});
control_export!(reovim_fold_check_close,()->(),{if **host::foldclose()!=0{let window=*host::current();check_update(window);let ga = &mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();if close_recursive_safe(FoldListMut::from_mut(ga).as_mut_slice(),*field(window,retired::W_CURSOR),*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDLEVEL) as i32){retired::changed_window_setting(window);}}});
control_export!(reovim_fold_level,(line:i32)->i32,{let window=*host::current();if *host::invalid_top()==0{check_update(window);}else if line==*host::previous_line()&&*host::previous_level()>=0{return *host::previous_level();}else if line>=*host::invalid_top()&&line<=*host::invalid_bottom(){return -1;}
if reovim_fold_any(window)==0{0}else{let ga=&*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();level_safe(FoldList::from_ref(ga),line)}});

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
unsafe fn has_fold(
    window: *mut c_void,
    line: i32,
    first_out: *mut i32,
    last_out: *mut i32,
    cache: bool,
    info: *mut FoldInfo,
) -> bool {
    unsafe {
        if !*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDINVALID)
            && reovim_fold_any(window) == 0
        {
            if !info.is_null() {
                (*info).level = 0;
            }
            return false;
        }
        find_fold(window, line, first_out, last_out, cache, info)
    }
}
#[inline(never)]
unsafe fn find_fold(
    window: *mut c_void,
    line: i32,
    first_out: *mut i32,
    last_out: *mut i32,
    cache: bool,
    info: *mut FoldInfo,
) -> bool {
    unsafe {
        check_update(window);
        if reovim_fold_any(window) == 0 {
            if !info.is_null() {
                (*info).level = 0;
            }
            return false;
        }
        let mut folded = false;
        let mut first = 0;
        let mut last = 0;
        if cache {
            let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
            let entries_ptr = *wref
                .field(reovim_state::typed_refs::win::LINES)
                .cast::<*const WindowLine>();
            let valid_len = *wref.field(reovim_state::typed_refs::win::LINES_VALID);
            let entries = if valid_len <= 0 || entries_ptr.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(entries_ptr, valid_len as usize)
            };
            let index = cached_line_safe(entries, line);
            if index >= 0 {
                let entry = &entries[index as usize];
                first = entry.line;
                last = entry.fold_end;
                folded = entry.folded;
            }
        }
        let mut relative = line;
        let mut level = 0;
        let mut low_level = 0;
        let mut maybe_small = false;
        let mut use_level = false;
        if first == 0 {
            let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
            let foldlevel = *wref.field(reovim_state::typed_refs::win::FOLDLEVEL);
            let foldminlines = *wref.field(reovim_state::typed_refs::win::FOLDMINLINES);
            let mut array = wref
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            while let Ok(idx) = FoldList::from_ref(&*array).find(relative) {
                let fold = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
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
                    |l| retired::plines_win_nofold(window, l),
                );
                if folded {
                    last += fold.len - 1;
                    break;
                }
                relative -= fold.top;
                array = &raw mut fold.nested;
                level += 1;
            }
        }
        if !folded {
            if !info.is_null() {
                (*info).level = level;
                (*info).line = line - relative;
                (*info).low_level = if low_level == 0 { level } else { low_level };
            }
            return false;
        }
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::BUFFER);
        last = last.min(
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::LINES),
        );
        if !last_out.is_null() {
            *last_out = last;
        }
        if !first_out.is_null() {
            *first_out = first;
        }
        if !info.is_null() {
            (*info).level = level + 1;
            (*info).line = first;
            (*info).low_level = if low_level == 0 { level + 1 } else { low_level };
        }
        true
    }
}
unsafe fn fold_info(window: *mut c_void, line: i32) -> FoldInfo {
    unsafe {
        let mut info = FoldInfo::default();
        let mut last = 0;
        if has_fold(window, line, ptr::null_mut(), &mut last, false, &mut info) {
            info.lines = last - line + 1;
        }
        info
    }
}
unsafe fn manual(position: Position, opening: bool, recursive: bool, done: *mut i32) -> i32 {
    unsafe {
        let current = *host::current();
        if method(current, 0, b'd')
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .field(reovim_state::typed_refs::win::SCROLLBIND)
                != 0
        {
            let mut window = *host::first_window();
            while !window.is_null() {
                let current = *host::current();
                if window != current
                    && method(window, 0, b'd')
                    && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::SCROLLBIND)
                        != 0
                {
                    let line = retired::diff_lnum_win(*field(current, retired::W_CURSOR), window);
                    if line != 0 {
                        manual_window(window, line, opening, recursive, ptr::null_mut());
                    }
                }
                window = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::NEXT);
            }
        }
        manual_window(*host::current(), position.line, opening, recursive, done)
    }
}
unsafe fn repeat(position: Position, count: i32, opening: bool) {
    unsafe {
        for n in 0..count {
            let mut done = 0;
            manual(position, opening, false, &mut done);
            if done & 1 == 0 {
                if n == 0 && done & 2 == 0 {
                    retired::reovim_fold_native_nofold_error();
                }
                break;
            }
        }
    }
}
macro_rules! query_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Actual Native window cache, positions and service storage obey their original contracts.
pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
query_export!(reovim_fold_cache_entry,(window:*mut c_void,line:i32)->i32,{
    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
    let entries_ptr = *wref
        .field(reovim_state::typed_refs::win::LINES)
        .cast::<*const WindowLine>();
    let valid_len = *wref.field(reovim_state::typed_refs::win::LINES_VALID);
    let entries = if valid_len <= 0 || entries_ptr.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(entries_ptr, valid_len as usize)
    };
    cached_line_safe(entries, line)
});
query_export!(reovim_fold_has_window,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,{has_fold(window,line,first,last,cache,info)});
query_export!(reovim_fold_has,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32)->bool,{has_fold(window,line,first,last,true,ptr::null_mut())});
query_export!(reovim_fold_info,(window:*mut c_void,line:i32)->FoldInfo,{fold_info(window,line)});
query_export!(reovim_fold_line_folded,(window:*mut c_void,line:i32)->bool,{fold_info(window,line).lines!=0});
query_export!(reovim_fold_adjust_cursor,(window:*mut c_void)->(),{let line=field::<i32>(window,retired::W_CURSOR);has_fold(window,*line,line,ptr::null_mut(),true,ptr::null_mut());});
query_export!(reovim_fold_manual,(position:Position,opening:bool,recursive:bool,done:*mut i32)->i32,{manual(position,opening,recursive,done)});
query_export!(reovim_fold_repeat,(position:Position,count:i32,opening:i32)->(),{repeat(position,count,opening!=0)});
query_export!(reovim_fold_open,(position:Position,count:i32)->(),{repeat(position,count,true)});
query_export!(reovim_fold_close,(position:Position,count:i32)->(),{repeat(position,count,false)});
query_export!(reovim_fold_open_recursive,(position:Position)->(),{manual(position,true,true,ptr::null_mut());});
query_export!(reovim_fold_close_recursive,(position:Position)->(),{manual(position,false,true,ptr::null_mut());});
query_export!(reovim_fold_open_cursor,()->(),{check_update(*host::current());if reovim_fold_any(*host::current())!=0{loop{let mut done=0;let pos=*reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current()).field(reovim_state::typed_refs::win::CURSOR);manual(pos,true,false,&mut done);if done&1==0{break;}}}});
query_export!(reovim_fold_new_level,()->(),{reovim_fold_new_level_window(*host::current());let current=*host::current();if method(current,0,b'd')&&*reovim_state::typed_refs::WindowRef::from_raw_unchecked(current).field(reovim_state::typed_refs::win::SCROLLBIND)!=0{let mut window=*host::first_window();while !window.is_null(){let current=*host::current();if window!=current&&method(window,0,b'd')&&*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::SCROLLBIND)!=0{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDLEVEL)= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current).field(reovim_state::typed_refs::win::FOLDLEVEL);reovim_fold_new_level_window(window);}window= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::NEXT);}}});
query_export!(reovim_fold_range,(first:Position,last:Position,opening:i32,recursive:i32,visual:bool)->(),{
    let mut done=0;
    let mut line=first.line;
    while line<=last.line {
        let mut next=line;
        let pos=Position{line,col:0,extra:0};
        if opening!=0&&recursive==0 {
            has_fold(*host::current(),line,ptr::null_mut(),&mut next,true,ptr::null_mut());
        }
        manual(pos,opening!=0,recursive!=0,&mut done);
        if opening==0&&recursive==0 {
            has_fold(*host::current(),line,ptr::null_mut(),&mut next,true,ptr::null_mut());
        }
        line=next+1;
    }
    if done==0 { retired::reovim_fold_native_nofold_error(); }
    if visual { retired::redraw_curbuf_later(UPD_INVERTED); }
});

unsafe fn create_fold(window: *mut c_void, mut start: Position, mut end: Position) {
    unsafe {
        if start.line > end.line {
            mem::swap(&mut start, &mut end);
        }
        if method(window, 2, b'r') {
            boundary::reovim_fold_native_create_markers(window, start, end);
            return;
        }
        let mut first = start.line;
        let mut last = end.line;
        let mut use_level = false;
        let mut closed = false;
        let mut depth = 0;
        check_update(window);
        let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        let mut index = 0usize;
        if (*array).len != 0 {
            loop {
                match FoldList::from_ref(&*array).find(first) {
                    Ok(idx) => {
                        let fold = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
                        if fold.top + fold.len > last {
                            first -= fold.top;
                            last -= fold.top;
                            if use_level || fold.flags == LEVEL {
                                use_level = true;
                                if i64::from(depth)
                                    >= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                        window,
                                    )
                                    .field(reovim_state::typed_refs::win::FOLDLEVEL)
                                {
                                    closed = true;
                                }
                            } else if fold.flags == 1 {
                                closed = true;
                            }
                            array = &raw mut fold.nested;
                            depth += 1;
                        } else {
                            index = idx;
                            break;
                        }
                    }
                    Err(idx) => {
                        index = idx;
                        break;
                    }
                }
            }
            if (*array).len == 0 {
                index = 0;
            }
        }
        let mut index = index as i32;
        garray::grow(array, 1);
        let fold = (*array).data.cast::<Fold>().add(index as usize);
        let mut nested = new_garray(mem::size_of::<Fold>() as i32, 10);
        let mut contained = 0;
        while index + contained < (*array).len && (*fold.add(contained as usize)).top <= last {
            contained += 1;
        }
        if contained > 0 {
            garray::grow(&mut nested, contained);
            first = first.min((*fold).top);
            let final_fold = fold.add((contained - 1) as usize);
            last = last.max((*final_fold).top + (*final_fold).len - 1);
            ptr::copy(fold, nested.data.cast::<Fold>(), contained as usize);
            nested.len += contained;
            index += contained;
            for j in 0..contained as usize {
                (*nested.data.cast::<Fold>().add(j)).top -= first;
            }
        }
        if index < (*array).len {
            ptr::copy(
                (*array).data.cast::<Fold>().add(index as usize),
                fold.add(1),
                ((*array).len - index) as usize,
            );
        }
        (*array).len = (*array).len + 1 - contained;
        (*fold).nested = nested;
        (*fold).top = first;
        (*fold).len = last - first + 1;
        if use_level
            && !closed
            && i64::from(depth)
                < *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::FOLDLEVEL)
        {
            repeat(start, 1, false);
        }
        if !use_level {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
        }
        (*fold).flags = 1;
        (*fold).small = NONE;
        retired::changed_window_setting(window);
    }
}
unsafe fn delete_fold(window: *mut c_void, start: i32, end: i32, recursive: bool, visual: bool) {
    unsafe {
        let mut maybe_small = false;
        let mut depth = 0;
        let mut line = start;
        let mut did_one = false;
        let mut first_line = i32::MAX;
        let mut last_line = 0;
        check_update(window);
        while line <= end {
            let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            let mut found_array = ptr::null_mut();
            let mut found = ptr::null_mut::<Fold>();
            let mut found_offset = 0;
            let mut offset = 0;
            let mut use_level = false;
            let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
            let foldlevel = *wref.field(reovim_state::typed_refs::win::FOLDLEVEL);
            let foldminlines = *wref.field(reovim_state::typed_refs::win::FOLDMINLINES);
            while let Ok(idx) = FoldList::from_ref(&*array).find(line - offset) {
                let fold = (*array).data.cast::<Fold>().add(idx);
                found_array = array;
                found = fold;
                found_offset = offset;
                if check_closed_safe(
                    &mut *fold,
                    &mut use_level,
                    &mut maybe_small,
                    ClosedCheckCtx {
                        level: depth,
                        offset,
                        foldlevel,
                        foldminlines,
                    },
                    |l| retired::plines_win_nofold(window, l),
                ) {
                    break;
                }
                array = ptr::addr_of_mut!((*fold).nested);
                offset += (*fold).top;
                depth += 1;
            }
            if found_array.is_null() {
                line += 1;
            } else {
                line = (*found).top + (*found).len + found_offset;
                if method(window, 3, b'u') {
                    let del_idx = found.offset_from((*found_array).data.cast()) as usize;
                    delete_entry_safe(
                        &mut FoldListMut::from_mut(&mut *found_array),
                        del_idx,
                        recursive,
                    );
                } else {
                    first_line = first_line.min((*found).top + found_offset);
                    last_line = last_line.max(line);
                    if !did_one {
                        boundary::reovim_fold_native_parse_markers(window);
                    }
                    boundary::reovim_fold_native_delete_markers(
                        window,
                        found,
                        recursive,
                        found_offset,
                    );
                }
                did_one = true;
                retired::changed_window_setting(window);
            }
        }
        if !did_one {
            retired::reovim_fold_native_nofold_error();
            if visual {
                retired::redraw_buf_later(
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast(),
                    UPD_INVERTED,
                );
            }
        } else {
            retired::check_cursor_col(window);
        }
        if last_line > 0 {
            retired::changed_lines(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                first_line,
                0,
                last_line,
                0,
                false,
            );
            let count = i64::from(last_line - first_line);
            self::retired::buf_updates_send_changes(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                first_line,
                count,
                count,
            );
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
unsafe fn move_to(updown: bool, direction: i32, count: i32) -> i32 {
    unsafe {
        let mut result = 0;
        check_update(*host::current());
        for _ in 0..count {
            let mut offset = 0;
            let cw = *host::current();
            let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(cw);
            let foldlevel = *wref.field(reovim_state::typed_refs::win::FOLDLEVEL);
            let foldminlines = *wref.field(reovim_state::typed_refs::win::FOLDMINLINES);
            let mut array = wref
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            if (*array).len == 0 {
                break;
            }
            let mut use_level = false;
            let mut maybe_small = false;
            let mut found_line = *field::<i32>(cw, retired::W_CURSOR);
            let mut depth = 0;
            let mut last = false;
            loop {
                let mut before_first = false;
                let arr_len = (*array).len as usize;
                let idx = match FoldList::from_ref(&*array)
                    .find(*field::<i32>(cw, retired::W_CURSOR) - offset)
                {
                    Ok(i) => i,
                    Err(i) => {
                        if !updown || arr_len == 0 {
                            break;
                        }
                        last = true;
                        if direction == retired::FORWARD {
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
                    let fold = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
                    if check_closed_safe(
                        fold,
                        &mut use_level,
                        &mut maybe_small,
                        ClosedCheckCtx {
                            level: depth,
                            offset,
                            foldlevel,
                            foldminlines,
                        },
                        |l| retired::plines_win_nofold(cw, l),
                    ) {
                        last = true;
                    }
                    if last && !updown {
                        break;
                    }
                }
                let cursor = *field::<i32>(cw, retired::W_CURSOR);
                let slice = FoldList::from_ref(&*array).as_slice();
                if updown {
                    if direction == retired::FORWARD {
                        let next_idx = if before_first { idx } else { idx + 1 };
                        if let Some(next) = slice.get(next_idx) {
                            let line = next.top + offset;
                            if line > cursor {
                                found_line = line;
                            }
                        }
                    } else if idx > 0 {
                        let previous = &slice[idx - 1];
                        let line = previous.top + offset + previous.len - 1;
                        if line < cursor {
                            found_line = line;
                        }
                    }
                } else if direction == retired::FORWARD {
                    let fold = &slice[idx];
                    let line = fold.top + offset + fold.len - 1;
                    if line > cursor {
                        found_line = line;
                    }
                } else {
                    let fold = &slice[idx];
                    let line = fold.top + offset;
                    if line < cursor {
                        found_line = line;
                    }
                }
                if last {
                    break;
                }
                let fold_mut = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
                offset += fold_mut.top;
                array = &raw mut fold_mut.nested;
                depth += 1;
            }
            if found_line != *field::<i32>(cw, retired::W_CURSOR) {
                if result == 0 {
                    retired::setpcmark();
                }
                let position = reovim_state::typed_refs::WindowRef::from_raw_unchecked(cw)
                    .field(reovim_state::typed_refs::win::CURSOR);
                (*position).line = found_line;
                (*position).col = 0;
                result = 1;
            } else {
                break;
            }
        }
        result
    }
}
unsafe fn update_folds(window: *mut c_void, top: i32, bottom: i32) {
    unsafe {
        if reovim_base::editor_globals::disable_fold_update() != 0
            || (*host::state() & MODE_INSERT != 0 && !method(window, 0, b'i'))
            || *host::diff_redraw()
        {
            return;
        }
        let array = &mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDS)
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
        if method(window, 0, b'i')
            || method(window, 1, b'x')
            || method(window, 2, b'r')
            || method(window, 0, b'd')
            || method(window, 0, b's')
        {
            let previous = *host::interrupted();
            *host::interrupted() = false;
            boundary::reovim_fold_native_engine(window, top, bottom);
            *host::interrupted() |= previous;
        }
    }
}
macro_rules! mutation_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native fold storage, live window ownership and callback state follow the original contracts.
pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
mutation_export!(reovim_fold_create,(window:*mut c_void,start:Position,end:Position)->(),{create_fold(window,start,end)});
mutation_export!(reovim_fold_delete,(window:*mut c_void,start:i32,end:i32,recursive:i32,visual:bool)->(),{delete_fold(window,start,end,recursive!=0,visual)});
mutation_export!(reovim_fold_move_range,(window:*mut c_void,array:*mut GArray,first:i32,last:i32,destination:i32)->(),{let _=window;if move_range_safe(&mut FoldListMut::from_mut(&mut *array),first,last,destination,*host::state()&MODE_INSERT!=0){*host::changed()=true;}});
mutation_export!(reovim_fold_move_to,(updown:bool,direction:i32,count:i32)->i32,{move_to(updown,direction,count)});
mutation_export!(reovim_fold_update,(window:*mut c_void,top:i32,bottom:i32)->(),{update_folds(window,top,bottom)});
mutation_export!(reovim_fold_update_all,(window:*mut c_void)->(),{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDINVALID)=true;retired::redraw_later(window,retired::UPD_NOT_VALID);});
mutation_export!(reovim_fold_update_after_insert,()->(),{let window=*host::current();if method(window,3,b'u')||method(window,0,b's')||method(window,1,b'x'){return;}reovim_fold_update_all(*host::current());reovim_fold_open_cursor();});
mutation_export!(reovim_fold_manual_allowed,(create:bool)->i32,{let window=*host::current();if method(window,3,b'u')||method(window,2,b'r'){1}else{self::retired::reovim_fold_native_manual_error(create);0}});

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

unsafe fn parse_markers(window: *mut c_void) {
    // SAFETY: `window` is a live `win_T` whose `w_p_fmr` points to a NUL-terminated option string.
    unsafe {
        let start = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDMARKER);
        let fmr = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let (start_len, end_offset, end_len) =
            parse_foldmarker_option(fmr).unwrap_or((fmr.len(), fmr.len(), 0));
        *retired::foldstartmarkerlen.get() = start_len;
        *retired::foldendmarker.get() = start.add(end_offset);
        *retired::foldendmarkerlen.get() = end_len;
    }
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

unsafe fn add_marker(buffer: *mut c_void, position: Position, marker: *const u8, length: usize) {
    // SAFETY: `buffer` is a live `buf_T`, `marker` points to `length` readable bytes, and
    // `commentstring` / line storage are NUL-terminated C strings.
    unsafe {
        let comment = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::COMMENTSTRING);
        let comment_bytes = core::ffi::CStr::from_ptr(comment.cast()).to_bytes();
        let mut is_comment = false;
        let line = retired::ml_get_buf(buffer, position.line);
        let line_length = retired::ml_get_buf_len(buffer, position.line) as usize;
        if retired::u_save(position.line - 1, position.line + 1) != 1 {
            return;
        }
        retired::skip_comment(line, false, false, &mut is_comment);
        let line_bytes = core::slice::from_raw_parts(line, line_length);
        let marker_bytes = core::slice::from_raw_parts(marker, length);
        let (built, added) =
            build_line_with_marker(line_bytes, marker_bytes, comment_bytes, is_comment);
        let newline = reovim_base::array_host::alloc(built.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(built.as_ptr(), newline, built.len());
        *newline.add(built.len()) = 0;
        retired::ml_replace_buf(buffer, position.line, newline, false, false);
        if added != 0 {
            retired::extmark_splice_cols(
                buffer,
                position.line - 1,
                line_length as i32,
                0,
                added as i32,
                retired::EXTMARK_UNDO,
            );
        }
    }
}
unsafe fn delete_marker(
    buffer: *mut c_void,
    line_number: i32,
    marker: *const u8,
    marker_length: usize,
) {
    // SAFETY: `buffer` is a live `buf_T`, `marker` points to `marker_length` readable bytes,
    // and `commentstring` / line storage are NUL-terminated C strings.
    unsafe {
        if line_number
            > *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::LINES)
        {
            return;
        }
        let comment = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::COMMENTSTRING);
        let line = retired::ml_get_buf(buffer, line_number);
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let marker_bytes = core::slice::from_raw_parts(marker, marker_length);
        let comment_bytes = core::ffi::CStr::from_ptr(comment.cast()).to_bytes();
        if let Some((column, length)) =
            find_fold_marker_span(line_bytes, marker_bytes, comment_bytes)
            && retired::u_save(line_number - 1, line_number + 1) == 1
        {
            let newline = reovim_base::array_host::alloc(
                retired::ml_get_buf_len(buffer, line_number) as usize - length + 1,
            )
            .cast::<u8>();
            ptr::copy_nonoverlapping(line, newline, column);
            ptr::copy_nonoverlapping(
                line.add(column + length),
                newline.add(column),
                line_bytes.len() - (column + length) + 1,
            );
            retired::ml_replace_buf(buffer, line_number, newline, false, false);
            retired::extmark_splice_cols(
                buffer,
                line_number - 1,
                column as i32,
                length as i32,
                0,
                retired::EXTMARK_UNDO,
            );
        }
    }
}
unsafe fn create_markers(window: *mut c_void, start: Position, end: Position) {
    unsafe {
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::BUFFER);
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::MODIFIABLE)
            == 0
        {
            retired::reovim_fold_native_marker_error();
            return;
        }
        parse_markers(window);
        add_marker(
            buffer,
            start,
            *field(window, retired::W_P_FMR),
            *retired::foldstartmarkerlen.get(),
        );
        add_marker(
            buffer,
            end,
            *retired::foldendmarker.get(),
            *retired::foldendmarkerlen.get(),
        );
        retired::changed_lines(buffer, start.line, 0, end.line, 0, false);
        let count = i64::from(1 + end.line - start.line);
        self::retired::buf_updates_send_changes(buffer, start.line, count, count);
    }
}
unsafe fn delete_markers(window: *mut c_void, fold: *mut Fold, recursive: bool, offset: i32) {
    unsafe {
        if recursive {
            for i in 0..(*fold).nested.len as usize {
                delete_markers(
                    window,
                    (*fold).nested.data.cast::<Fold>().add(i),
                    true,
                    offset + (*fold).top,
                );
            }
        }
        delete_marker(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            (*fold).top + offset,
            *field(window, retired::W_P_FMR),
            *retired::foldstartmarkerlen.get(),
        );
        delete_marker(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            (*fold).top + offset + (*fold).len - 1,
            *retired::foldendmarker.get(),
            *retired::foldendmarkerlen.get(),
        );
    }
}
unsafe fn marker_level(info: *mut FoldLine) {
    // SAFETY: `info` is a live `FoldLine` with a live window/buffer, parsed marker globals,
    // and a NUL-terminated line from `ml_get_buf`.
    unsafe {
        let initial = (*info).level;
        let start_marker_ptr =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked((*info).window)
                .field(reovim_state::typed_refs::win::FOLDMARKER)
                .cast::<*const u8>();
        let start_marker =
            core::slice::from_raw_parts(start_marker_ptr, *retired::foldstartmarkerlen.get());
        let end_marker = core::slice::from_raw_parts(
            *retired::foldendmarker.get(),
            *retired::foldendmarkerlen.get(),
        );
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked((*info).window)
            .field(reovim_state::typed_refs::win::BUFFER);
        let line_ptr = retired::ml_get_buf(buffer, (*info).line + (*info).offset);
        let line_bytes = core::ffi::CStr::from_ptr(line_ptr.cast()).to_bytes();
        let scan =
            scan_fold_marker_level(line_bytes, start_marker, end_marker, initial, |offset| {
                retired::utfc_ptr2len(line_ptr.add(offset)) as usize
            });
        (*info).level = scan.level;
        (*info).next_level = scan.next_level;
        (*info).start = scan.start;
    }
}
macro_rules! marker_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native marker option, line storage, undo and extmark services obey their original contracts.
 pub(super) unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
marker_export!(reovim_fold_marker_level,(info:*mut FoldLine)->(),{marker_level(info)});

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
}

pub mod engine;

pub mod finish;

pub mod text;

pub mod boundary;

pub mod retired;
