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

unsafe fn clone_tree(from: *mut GArray, to: *mut GArray) {
    // SAFETY: `from` and `to` are disjoint valid `GArray` pointers.
    unsafe {
        to.write(new_garray((*from).itemsize, (*from).growsize));
        if (*from).len == 0 {
            return;
        }
        garray::grow(to, (*from).len);
        for i in 0..(*from).len as usize {
            let src = (*from).data.cast::<Fold>().add(i);
            let dst = (*to).data.cast::<Fold>().add(i);
            (*dst).top = (*src).top;
            (*dst).len = (*src).len;
            (*dst).flags = (*src).flags;
            (*dst).small = (*src).small;
            if (*src).nested.len == 0 {
                // Empty children only initialize their destination; no host service runs.
                ptr::addr_of_mut!((*dst).nested)
                    .write(new_garray((*src).nested.itemsize, (*src).nested.growsize));
            } else {
                clone_tree(
                    ptr::addr_of_mut!((*src).nested),
                    ptr::addr_of_mut!((*dst).nested),
                );
            }
            (*to).len += 1;
        }
    }
}
unsafe fn find(array: *const GArray, line: i32, result: *mut *mut Fold) -> bool {
    // SAFETY: `array` is a valid `GArray` of `Fold`s and `result` is writable.
    unsafe {
        let len = (*array).len as usize;
        if len == 0 {
            result.write(ptr::null_mut());
            return false;
        }
        let base = (*array).data.cast::<Fold>();
        let slice = core::slice::from_raw_parts(base, len);
        match find_fold_index(slice, line) {
            Ok(idx) => {
                result.write(base.add(idx));
                true
            }
            Err(idx) => {
                result.write(base.add(idx));
                false
            }
        }
    }
}
unsafe fn level(window: *mut c_void, mut line: i32) -> i32 {
    unsafe {
        let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        let mut count = 0;
        let mut fold = ptr::null_mut();
        while find(array, line, &mut fold) {
            array = ptr::addr_of_mut!((*fold).nested);
            line -= (*fold).top;
            count += 1;
        }
        count
    }
}
impl Fold {
    #[inline]
    fn children(&self) -> &[Fold] {
        if self.nested.len <= 0 || self.nested.data.is_null() {
            &[]
        } else {
            // SAFETY: A live `Fold`'s `nested` `GArray` exclusively owns `len` initialized `Fold` entries.
            unsafe {
                core::slice::from_raw_parts(
                    self.nested.data.cast::<Fold>(),
                    self.nested.len as usize,
                )
            }
        }
    }

    #[inline]
    fn children_mut(&mut self) -> &mut [Fold] {
        if self.nested.len <= 0 || self.nested.data.is_null() {
            &mut []
        } else {
            // SAFETY: Exclusive `&mut self` grants exclusive mutable access to `self.nested`.
            unsafe {
                core::slice::from_raw_parts_mut(
                    self.nested.data.cast::<Fold>(),
                    self.nested.len as usize,
                )
            }
        }
    }
}

fn open_nested_safe(fold: &mut Fold) {
    for child in fold.children_mut() {
        open_nested_safe(child);
        child.flags = OPEN;
    }
}
unsafe fn delete_tree(array: *mut GArray) {
    unsafe {
        for i in 0..(*array).len as usize {
            let fold = (*array).data.cast::<Fold>().add(i);
            delete_tree(ptr::addr_of_mut!((*fold).nested));
        }
        garray::clear(array);
    }
}
unsafe fn delete_entry(array: *mut GArray, index: i32, recursive: bool) {
    unsafe {
        let mut fold = (*array).data.cast::<Fold>().add(index as usize);
        if recursive || (*fold).nested.len == 0 {
            delete_tree(ptr::addr_of_mut!((*fold).nested));
            (*array).len -= 1;
            if index < (*array).len {
                ptr::copy(fold.add(1), fold, ((*array).len - index) as usize);
            }
        } else {
            let moved = (*fold).nested.len;
            garray::grow(array, moved - 1);
            fold = (*array).data.cast::<Fold>().add(index as usize);
            let nested = (*fold).nested.data.cast::<Fold>();
            for i in 0..moved as usize {
                let child = nested.add(i);
                (*child).top += (*fold).top;
                if (*fold).flags == LEVEL {
                    (*child).flags = LEVEL;
                }
                if (*fold).small == NONE {
                    (*child).small = NONE;
                }
            }
            if index + 1 < (*array).len {
                ptr::copy(
                    fold.add(1),
                    fold.add(moved as usize),
                    ((*array).len - index - 1) as usize,
                );
            }
            ptr::copy(nested, fold, moved as usize);
            reovim_base::array_host::free(nested.cast());
            (*array).len += moved - 1;
        }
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
unsafe fn insert(array: *mut GArray, index: i32) {
    unsafe {
        garray::grow(array, 1);
        let fold = (*array).data.cast::<Fold>().add(index as usize);
        if (*array).len > 0 && index < (*array).len {
            ptr::copy(fold, fold.add(1), ((*array).len - index) as usize);
        }
        (*array).len += 1;
        ptr::addr_of_mut!((*fold).nested).write(new_garray(mem::size_of::<Fold>() as i32, 10));
    }
}
unsafe fn split(array: *mut GArray, index: i32, top: i32, bottom: i32) {
    unsafe {
        insert(array, index + 1);
        let fold = (*array).data.cast::<Fold>().add(index as usize);
        let next = fold.add(1);
        (*next).top = bottom + 1;
        assert!((*next).top > bottom);
        (*next).len = (*fold).len - ((*next).top - (*fold).top);
        (*next).flags = (*fold).flags;
        (*next).small = NONE;
        (*fold).small = NONE;
        let first = ptr::addr_of_mut!((*fold).nested);
        let second = ptr::addr_of_mut!((*next).nested);
        let mut nested = ptr::null_mut();
        find(first, bottom + 1 - (*fold).top, &mut nested);
        if !nested.is_null() {
            let length = (*first).len - nested.offset_from((*first).data.cast()) as i32;
            if length > 0 {
                garray::grow(second, length);
                let destination = (*second).data.cast::<Fold>();
                ptr::copy(nested, destination, length as usize);
                for i in 0..length as usize {
                    (*destination.add(i)).top -= (*next).top - (*fold).top;
                }
                (*second).len = length;
                (*first).len -= length;
            }
        }
        (*fold).len = top - (*fold).top;
        *host::changed() = true;
    }
}
unsafe fn adjust(array: *mut GArray, line1: i32, line2: i32, amount: i32, after: i32) {
    unsafe {
        if (*array).len == 0 {
            return;
        }
        let top = if *host::state() & MODE_INSERT != 0 && amount == 1 && line2 == i32::MAX {
            line1 + 1
        } else {
            line1
        };
        let mut fold = ptr::null_mut();
        find(array, line1, &mut fold);
        let mut index = fold.offset_from((*array).data.cast()) as i32;
        while index < (*array).len {
            fold = (*array).data.cast::<Fold>().add(index as usize);
            let last = (*fold).top + (*fold).len - 1;
            if last < line1 {
                index += 1;
                continue;
            }
            if (*fold).top > line2 {
                if after == 0 {
                    break;
                }
                (*fold).top += after;
            } else if (*fold).top >= top && last <= line2 {
                if amount == i32::MAX {
                    delete_entry(array, index, true);
                    continue;
                }
                (*fold).top += amount;
            } else if (*fold).top < top {
                adjust(
                    ptr::addr_of_mut!((*fold).nested),
                    line1 - (*fold).top,
                    line2 - (*fold).top,
                    amount,
                    after,
                );
                if last <= line2 {
                    if amount == i32::MAX {
                        (*fold).len = line1 - (*fold).top;
                    } else {
                        (*fold).len += amount;
                    }
                } else {
                    (*fold).len += after;
                }
            } else if amount == i32::MAX {
                adjust(
                    ptr::addr_of_mut!((*fold).nested),
                    0,
                    line2 - (*fold).top,
                    amount,
                    after + ((*fold).top - top),
                );
                (*fold).len -= line2 - (*fold).top + 1;
                (*fold).top = line1;
            } else {
                adjust(
                    ptr::addr_of_mut!((*fold).nested),
                    0,
                    line2 - (*fold).top,
                    amount,
                    after - amount,
                );
                (*fold).len += after - amount;
                (*fold).top += amount;
            }
            index += 1;
        }
    }
}
unsafe fn remove(array: *mut GArray, top: i32, bottom: i32) {
    unsafe {
        if bottom < top {
            return;
        }
        loop {
            if (*array).len == 0 {
                break;
            }
            let mut fold = ptr::null_mut();
            if find(array, top, &mut fold) && (*fold).top < top {
                remove(
                    ptr::addr_of_mut!((*fold).nested),
                    top - (*fold).top,
                    bottom - (*fold).top,
                );
                if (*fold).top + (*fold).len - 1 > bottom {
                    split(
                        array,
                        fold.offset_from((*array).data.cast()) as i32,
                        top,
                        bottom,
                    );
                } else {
                    (*fold).len = top - (*fold).top;
                }
                *host::changed() = true;
                continue;
            }
            if (*array).data.is_null()
                || fold >= (*array).data.cast::<Fold>().add((*array).len as usize)
                || (*fold).top > bottom
            {
                break;
            }
            if (*fold).top >= top {
                *host::changed() = true;
                if (*fold).top + (*fold).len - 1 > bottom {
                    adjust(
                        ptr::addr_of_mut!((*fold).nested),
                        0,
                        bottom - (*fold).top,
                        i32::MAX,
                        (*fold).top - bottom - 1,
                    );
                    (*fold).len -= bottom - (*fold).top + 1;
                    (*fold).top = bottom + 1;
                    break;
                }
                delete_entry(array, fold.offset_from((*array).data.cast()) as i32, true);
            }
        }
    }
}
unsafe fn merge(first: *mut Fold, array: *mut GArray, second: *mut Fold) {
    unsafe {
        let left = ptr::addr_of_mut!((*first).nested);
        let right = ptr::addr_of_mut!((*second).nested);
        let (mut a, mut b) = (ptr::null_mut(), ptr::null_mut());
        if find(left, (*first).len - 1, &mut a) && find(right, 0, &mut b) {
            merge(a, right, b);
        }
        if (*right).len > 0 {
            let count = (*right).len;
            garray::grow(left, count);
            let destination = (*left).data.cast::<Fold>().add((*left).len as usize);
            ptr::copy((*right).data.cast::<Fold>(), destination, count as usize);
            for i in 0..count as usize {
                (*destination.add(i)).top += (*first).len;
            }
            (*left).len += count;
            (*right).len = 0;
        }
        (*first).len += (*second).len;
        delete_entry(array, second.offset_from((*array).data.cast()) as i32, true);
        *host::changed() = true;
    }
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
export!(reovim_fold_clone,(from:*mut GArray,to:*mut GArray)->(),{clone_tree(from,to)});
export!(reovim_fold_find,(array:*const GArray,line:i32,result:*mut *mut Fold)->bool,{find(array,line,result)});
export!(reovim_fold_level_window,(window:*mut c_void,line:i32)->i32,{level(window,line)});
export!(reovim_fold_open_nested,(fold:*mut Fold)->(),{open_nested_safe(&mut *fold)});
export!(reovim_fold_delete_entry,(window:*mut c_void,array:*mut GArray,index:i32,recursive:bool)->(),{let _=window;delete_entry(array,index,recursive)});
export!(reovim_fold_delete_tree,(buffer:*mut c_void,array:*mut GArray)->(),{let _=buffer;delete_tree(array)});
export!(reovim_fold_deepest_tree,(array:*mut GArray)->i32,{let slice = if (*array).len <= 0 || (*array).data.is_null() { &[] } else { core::slice::from_raw_parts((*array).data.cast::<Fold>(), (*array).len as usize) }; deepest_safe(slice)});
export!(reovim_fold_small_maybe,(array:*mut GArray)->(),{let slice = if (*array).len <= 0 || (*array).data.is_null() { &mut [] } else { core::slice::from_raw_parts_mut((*array).data.cast::<Fold>(), (*array).len as usize) }; small_maybe_safe(slice)});
export!(reovim_fold_insert,(array:*mut GArray,index:i32)->(),{insert(array,index)});
export!(reovim_fold_split,(buffer:*mut c_void,array:*mut GArray,index:i32,top:i32,bottom:i32)->(),{let _=buffer;split(array,index,top,bottom)});
export!(reovim_fold_remove,(window:*mut c_void,array:*mut GArray,top:i32,bottom:i32)->(),{let _=window;remove(array,top,bottom)});
export!(reovim_fold_reverse,(array:*mut GArray,start:i32,end:i32)->(),{let mut start=start;let mut end=end;while start<end{ptr::swap((*array).data.cast::<Fold>().add(start as usize),(*array).data.cast::<Fold>().add(end as usize));start+=1;end-=1;}});
export!(reovim_fold_truncate,(window:*mut c_void,fold:*mut Fold,end:i32)->(),{let _=window;let end=end+1;remove(ptr::addr_of_mut!((*fold).nested),end-(*fold).top,i32::MAX);(*fold).len=end-(*fold).top;});
export!(reovim_fold_merge,(window:*mut c_void,first:*mut Fold,array:*mut GArray,second:*mut Fold)->(),{let _=window;merge(first,array,second)});
export!(reovim_fold_adjust_tree,(window:*mut c_void,array:*mut GArray,line1:i32,line2:i32,amount:i32,after:i32)->(),{let _=window;adjust(array,line1,line2,amount,after)});
export!(reovim_fold_adjust,(window:*mut c_void,line1:i32,line2:i32,amount:i32,after:i32)->(),{let mut line1=line1;let mut line2=line2;if amount==i32::MAX&&line2>=line1&&line2-line1>=-after{line2=line1-after-1;}line2=line2.max(line1);if *host::state()&MODE_INSERT!=0&&amount==1&&line2==i32::MAX{line1-=1;}adjust(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast(),line1,line2,amount,after)});
export!(reovim_fold_close_tree,(array:*mut GArray,line:i32,level:i32)->bool,{let slice = if (*array).len <= 0 || (*array).data.is_null() { &mut [] } else { core::slice::from_raw_parts_mut((*array).data.cast::<Fold>(), (*array).len as usize) }; close_recursive_safe(slice,line,level)});
export!(reovim_fold_copy_state,(from:*mut c_void,to:*mut c_void)->(),{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLD_MANUAL)= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLD_MANUAL);*reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLDINVALID)= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLDINVALID);clone_tree(reovim_state::typed_refs::WindowRef::from_raw_unchecked(from).field(reovim_state::typed_refs::win::FOLDS).cast(),reovim_state::typed_refs::WindowRef::from_raw_unchecked(to).field(reovim_state::typed_refs::win::FOLDS).cast());});
export!(reovim_fold_clear,(window:*mut c_void)->(),{delete_tree(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast());*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDINVALID)=false;});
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
unsafe fn check_small(window: *mut c_void, fold: *mut Fold, offset: i32) {
    unsafe {
        if (*fold).small != NONE {
            return;
        }
        small_maybe_safe((*fold).children_mut());
        if i64::from((*fold).len)
            > *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDMINLINES)
        {
            (*fold).small = 0;
        } else {
            let mut count = 0;
            for n in 0..(*fold).len {
                count += retired::plines_win_nofold(window, (*fold).top + offset + n);
                if i64::from(count)
                    > *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::FOLDMINLINES)
                {
                    (*fold).small = 0;
                    return;
                }
            }
            (*fold).small = 1;
        }
    }
}
unsafe fn check_closed(
    window: *mut c_void,
    fold: *mut Fold,
    use_level: *mut bool,
    level: i32,
    maybe_small: *mut bool,
    offset: i32,
) -> bool {
    unsafe {
        let mut closed = false;
        if *use_level || (*fold).flags == LEVEL {
            *use_level = true;
            closed = i64::from(level)
                >= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::FOLDLEVEL);
        } else if (*fold).flags == 1 {
            closed = true;
        }
        if (*fold).small == NONE {
            *maybe_small = true;
        }
        if closed {
            if *maybe_small {
                (*fold).small = NONE;
            }
            check_small(window, fold, offset);
            if (*fold).small == 1 {
                closed = false;
            }
        }
        closed
    }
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
            let mut fold = ptr::null_mut();
            if !find(array, line, &mut fold) {
                if !fold.is_null() && fold < (*array).data.cast::<Fold>().add((*array).len as usize)
                {
                    next = (*fold).top + offset;
                }
                break;
            }
            found_fold = true;
            if fold.add(1) < (*array).data.cast::<Fold>().add((*array).len as usize) {
                next = (*fold.add(1)).top + offset;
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
                for j in 0..(*fold).nested.len as usize {
                    (*(*fold).nested.data.cast::<Fold>().add(j)).flags = LEVEL;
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
control_export!(reovim_fold_check_small,(window:*mut c_void,fold:*mut Fold,offset:i32)->(),{check_small(window,fold,offset)});
control_export!(reovim_fold_check_closed,(window:*mut c_void,fold:*mut Fold,use_level:*mut bool,level:i32,maybe_small:*mut bool,offset:i32)->bool,{check_closed(window,fold,use_level,level,maybe_small,offset)});
control_export!(reovim_fold_manual_window,(window:*mut c_void,line:i32,opening:bool,recursive:bool,done:*mut i32)->i32,{manual_window(window,line,opening,recursive,done)});
control_export!(reovim_fold_new_level_window,(window:*mut c_void)->(),{check_update(window);if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLD_MANUAL){let array=reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();for i in 0..(*array).len as usize{(*(*array).data.cast::<Fold>().add(i)).flags=LEVEL;}*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLD_MANUAL)=false;}retired::changed_window_setting(window);});
control_export!(reovim_fold_deepest_window,(window:*mut c_void)->i32,{check_update(window);let ga = &*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();let slice = if ga.len <= 0 || ga.data.is_null() { &[] } else { core::slice::from_raw_parts(ga.data.cast::<Fold>(), ga.len as usize) };deepest_safe(slice)});
control_export!(reovim_fold_check_close,()->(),{if **host::foldclose()!=0{let window=*host::current();check_update(window);let ga = &mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDS).cast::<GArray>();let slice = if ga.len <= 0 || ga.data.is_null() { &mut [] } else { core::slice::from_raw_parts_mut(ga.data.cast::<Fold>(), ga.len as usize) };if close_recursive_safe(slice,*field(window,retired::W_CURSOR),*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).field(reovim_state::typed_refs::win::FOLDLEVEL) as i32){retired::changed_window_setting(window);}}});
control_export!(reovim_fold_level,(line:i32)->i32,{let window=*host::current();if *host::invalid_top()==0{check_update(window);}else if line==*host::previous_line()&&*host::previous_level()>=0{return *host::previous_level();}else if line>=*host::invalid_top()&&line<=*host::invalid_bottom(){return -1;}
if reovim_fold_any(window)==0{0}else{level(window,line)}});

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
unsafe fn cached_line(window: *mut c_void, line: i32) -> i32 {
    unsafe {
        let entries = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::LINES)
            .cast::<*const WindowLine>();
        for i in 0..*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::LINES_VALID)
        {
            let entry = &*entries.add(i as usize);
            if entry.valid {
                if line < entry.line {
                    return -1;
                }
                if line <= entry.fold_end {
                    return i;
                }
            }
        }
        -1
    }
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
            let index = cached_line(window, line);
            if index >= 0 {
                let entry = &*(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::LINES)
                    .cast::<*const WindowLine>())
                .add(index as usize);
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
            let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            loop {
                let mut fold = ptr::null_mut();
                if !find(array, relative, &mut fold) {
                    break;
                }
                if relative == (*fold).top && low_level == 0 {
                    low_level = level + 1;
                }
                first += (*fold).top;
                last += (*fold).top;
                folded = check_closed(
                    window,
                    fold,
                    &mut use_level,
                    level,
                    &mut maybe_small,
                    line - relative,
                );
                if folded {
                    last += (*fold).len - 1;
                    break;
                }
                array = ptr::addr_of_mut!((*fold).nested);
                relative -= (*fold).top;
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
query_export!(reovim_fold_cache_entry,(window:*mut c_void,line:i32)->i32,{cached_line(window,line)});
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
        let mut index = 0;
        if (*array).len != 0 {
            let mut fold = ptr::null_mut();
            loop {
                if !find(array, first, &mut fold) {
                    break;
                }
                if (*fold).top + (*fold).len > last {
                    array = ptr::addr_of_mut!((*fold).nested);
                    first -= (*fold).top;
                    last -= (*fold).top;
                    if use_level || (*fold).flags == LEVEL {
                        use_level = true;
                        if i64::from(depth)
                            >= *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .field(reovim_state::typed_refs::win::FOLDLEVEL)
                        {
                            closed = true;
                        }
                    } else if (*fold).flags == 1 {
                        closed = true;
                    }
                    depth += 1;
                } else {
                    break;
                }
            }
            if (*array).len != 0 {
                index = fold.offset_from((*array).data.cast()) as i32;
            }
        }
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
            loop {
                let mut fold = ptr::null_mut();
                if !find(array, line - offset, &mut fold) {
                    break;
                }
                found_array = array;
                found = fold;
                found_offset = offset;
                if check_closed(
                    window,
                    fold,
                    &mut use_level,
                    depth,
                    &mut maybe_small,
                    offset,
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
                    delete_entry(
                        found_array,
                        found.offset_from((*found_array).data.cast()) as i32,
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
unsafe fn truncate(fold: *mut Fold, end: i32) {
    unsafe {
        let end = end + 1;
        remove(
            ptr::addr_of_mut!((*fold).nested),
            end - (*fold).top,
            i32::MAX,
        );
        (*fold).len = end - (*fold).top;
    }
}
unsafe fn move_range(array: *mut GArray, line1: i32, line2: i32, destination: i32) {
    unsafe {
        let range = line2 - line1 + 1;
        let movement = destination - line2;
        let mut fold = ptr::null_mut();
        let at_start = find(array, line1 - 1, &mut fold);
        if at_start {
            let end = (*fold).top + (*fold).len - 1;
            if end > destination {
                move_range(
                    ptr::addr_of_mut!((*fold).nested),
                    line1 - (*fold).top,
                    line2 - (*fold).top,
                    destination - (*fold).top,
                );
                return;
            } else if end > line2 {
                adjust(
                    ptr::addr_of_mut!((*fold).nested),
                    line1 - (*fold).top,
                    line2 - (*fold).top,
                    i32::MAX,
                    -range,
                );
                (*fold).len -= range;
            } else {
                truncate(fold, line1 - 1);
            }
            fold = fold.add(1);
        }
        let base = (*array).data.cast::<Fold>();
        let limit = if (*array).len > 0 {
            base.add((*array).len as usize)
        } else {
            base
        };
        if (*array).len == 0 || fold >= limit || (*fold).top > destination {
            return;
        }
        if (*fold).top > line2 {
            while fold < limit && (*fold).top + (*fold).len - 1 <= destination {
                (*fold).top -= range;
                fold = fold.add(1);
            }
            if fold < limit && (*fold).top <= destination {
                truncate(fold, destination);
                (*fold).top -= range;
            }
            return;
        }
        if (*fold).top + (*fold).len - 1 > destination {
            adjust(
                ptr::addr_of_mut!((*fold).nested),
                line2 + 1 - (*fold).top,
                destination - (*fold).top,
                i32::MAX,
                -movement,
            );
            (*fold).len -= movement;
            (*fold).top += movement;
            return;
        }
        let first = fold.offset_from(base) as usize;
        let mut middle = 0;
        while fold < limit && (*fold).top <= destination {
            if (*fold).top <= line2 {
                if (*fold).top + (*fold).len - 1 > line2 {
                    truncate(fold, line2);
                }
                (*fold).top += movement;
                fold = fold.add(1);
                continue;
            }
            if middle == 0 {
                middle = fold.offset_from(base) as usize;
            }
            if (*fold).top + (*fold).len - 1 > destination {
                truncate(fold, destination);
            }
            (*fold).top -= range;
            fold = fold.add(1);
        }
        let end = fold.offset_from(base) as usize;
        if middle == 0 {
            return;
        }
        let folds = core::slice::from_raw_parts_mut(base, (*array).len as usize);
        folds[first..end].rotate_left(middle - first);
    }
}
unsafe fn move_to(updown: bool, direction: i32, count: i32) -> i32 {
    unsafe {
        let mut result = 0;
        check_update(*host::current());
        for _ in 0..count {
            let mut offset = 0;
            let mut array =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current())
                    .field(reovim_state::typed_refs::win::FOLDS)
                    .cast::<GArray>();
            if (*array).len == 0 {
                break;
            }
            let mut use_level = false;
            let mut maybe_small = false;
            let mut found_line = *field::<i32>(*host::current(), retired::W_CURSOR);
            let mut depth = 0;
            let mut last = false;
            loop {
                let mut fold = ptr::null_mut();
                let mut before_first = false;
                if !find(
                    array,
                    *field::<i32>(*host::current(), retired::W_CURSOR) - offset,
                    &mut fold,
                ) {
                    if !updown || (*array).len == 0 {
                        break;
                    }
                    let base = (*array).data.cast::<Fold>();
                    if direction == retired::FORWARD {
                        if fold.offset_from(base) >= (*array).len as isize {
                            break;
                        }
                        if fold == base {
                            before_first = true;
                        } else {
                            fold = fold.sub(1);
                        }
                    } else if fold == base {
                        break;
                    }
                    last = true;
                }
                if !last {
                    if check_closed(
                        *host::current(),
                        fold,
                        &mut use_level,
                        depth,
                        &mut maybe_small,
                        offset,
                    ) {
                        last = true;
                    }
                    if last && !updown {
                        break;
                    }
                }
                let cursor = *field::<i32>(*host::current(), retired::W_CURSOR);
                if updown {
                    if direction == retired::FORWARD {
                        let next = if before_first { fold } else { fold.add(1) };
                        if next.offset_from((*array).data.cast()) < (*array).len as isize {
                            let line = (*next).top + offset;
                            if line > cursor {
                                found_line = line;
                            }
                        }
                    } else if fold > (*array).data.cast::<Fold>() {
                        let previous = fold.sub(1);
                        let line = (*previous).top + offset + (*previous).len - 1;
                        if line < cursor {
                            found_line = line;
                        }
                    }
                } else if direction == retired::FORWARD {
                    let line = (*fold).top + offset + (*fold).len - 1;
                    if line > cursor {
                        found_line = line;
                    }
                } else {
                    let line = (*fold).top + offset;
                    if line < cursor {
                        found_line = line;
                    }
                }
                if last {
                    break;
                }
                array = ptr::addr_of_mut!((*fold).nested);
                offset += (*fold).top;
                depth += 1;
            }
            if found_line != *field::<i32>(*host::current(), retired::W_CURSOR) {
                if result == 0 {
                    retired::setpcmark();
                }
                let position =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current())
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
        let array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        if (*array).len > 0 {
            let mut fold = ptr::null_mut();
            find(array, top.min(bottom), &mut fold);
            let limit = (*array).data.cast::<Fold>().add((*array).len as usize);
            while fold < limit && (*fold).top <= top.max(bottom) {
                (*fold).small = NONE;
                fold = fold.add(1);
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
mutation_export!(reovim_fold_move_range,(window:*mut c_void,array:*mut GArray,first:i32,last:i32,destination:i32)->(),{let _=window;move_range(array,first,last,destination)});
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
}

pub mod engine;

pub mod finish;

pub mod text;

pub mod boundary;

pub mod retired;
