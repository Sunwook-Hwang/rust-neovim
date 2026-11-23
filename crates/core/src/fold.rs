//! Fold trees retain Native window storage and allocator ownership.
use crate::garray::{self, ArrayHost, GArray};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Fold {
    pub top: i32,
    pub len: i32,
    pub nested: GArray,
    pub flags: i8,
    pub small: i32,
}
#[repr(C)]
pub struct Host {
    pub arrays: *const ArrayHost,
    pub changed: *mut bool,
    pub state: *const i32,
    pub insert_mode: i32,
    pub folds: usize,
    pub manual: usize,
    pub invalid: usize,
    pub method: usize,
    pub enabled: usize,
    pub buffer: usize,
    pub terminal: usize,
}
const OPEN: i8 = 0;
const LEVEL: i8 = 2;
const NONE: i32 = -1;
unsafe fn field<T>(window: *mut c_void, offset: usize) -> *mut T {
    unsafe { window.byte_add(offset).cast() }
}
unsafe fn init(array: *mut GArray, itemsize: i32, growsize: i32) {
    unsafe {
        array.write(GArray {
            len: 0,
            maxlen: 0,
            itemsize,
            growsize,
            data: ptr::null_mut(),
        })
    }
}
unsafe fn clone_tree(h: &Host, from: *mut GArray, to: *mut GArray) {
    unsafe {
        init(to, (*from).itemsize, (*from).growsize);
        if (*from).len == 0 {
            return;
        }
        garray::grow(h.arrays, to, (*from).len);
        for i in 0..(*from).len as usize {
            let src = (*from).data.cast::<Fold>().add(i);
            let dst = (*to).data.cast::<Fold>().add(i);
            (*dst).top = (*src).top;
            (*dst).len = (*src).len;
            (*dst).flags = (*src).flags;
            (*dst).small = (*src).small;
            if (*src).nested.len == 0 {
                // Empty children only initialize their destination; no host service runs.
                init(
                    ptr::addr_of_mut!((*dst).nested),
                    (*src).nested.itemsize,
                    (*src).nested.growsize,
                );
            } else {
                clone_tree(
                    h,
                    ptr::addr_of_mut!((*src).nested),
                    ptr::addr_of_mut!((*dst).nested),
                );
            }
            (*to).len += 1;
        }
    }
}
unsafe fn find(array: *const GArray, line: i32, result: *mut *mut Fold) -> bool {
    unsafe {
        if (*array).len == 0 {
            result.write(ptr::null_mut());
            return false;
        }
        let base = (*array).data.cast::<Fold>();
        let (mut low, mut high) = (0, (*array).len - 1);
        while low <= high {
            let middle = low + (high - low) / 2;
            let fold = base.add(middle as usize);
            if (*fold).top > line {
                high = middle - 1;
            } else if (*fold).top + (*fold).len <= line {
                low = middle + 1;
            } else {
                result.write(fold);
                return true;
            }
        }
        result.write(base.add(low as usize));
        false
    }
}
unsafe fn level(h: &Host, window: *mut c_void, mut line: i32) -> i32 {
    unsafe {
        let mut array = field::<GArray>(window, h.folds);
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
unsafe fn open_nested(fold: *mut Fold) {
    unsafe {
        let array = ptr::addr_of_mut!((*fold).nested);
        for i in 0..(*array).len as usize {
            let child = (*array).data.cast::<Fold>().add(i);
            open_nested(child);
            (*child).flags = OPEN;
        }
    }
}
unsafe fn delete_tree(h: &Host, array: *mut GArray) {
    unsafe {
        for i in 0..(*array).len as usize {
            let fold = (*array).data.cast::<Fold>().add(i);
            delete_tree(h, ptr::addr_of_mut!((*fold).nested));
        }
        garray::clear(h.arrays, array);
    }
}
unsafe fn delete_entry(h: &Host, array: *mut GArray, index: i32, recursive: bool) {
    unsafe {
        let mut fold = (*array).data.cast::<Fold>().add(index as usize);
        if recursive || (*fold).nested.len == 0 {
            delete_tree(h, ptr::addr_of_mut!((*fold).nested));
            (*array).len -= 1;
            if index < (*array).len {
                ptr::copy(fold.add(1), fold, ((*array).len - index) as usize);
            }
        } else {
            let moved = (*fold).nested.len;
            garray::grow(h.arrays, array, moved - 1);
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
            ((*h.arrays).free)(nested.cast());
            (*array).len += moved - 1;
        }
    }
}
unsafe fn deepest(array: *const GArray) -> i32 {
    unsafe {
        let mut maximum = 0;
        for i in 0..(*array).len as usize {
            let fold = (*array).data.cast::<Fold>().add(i);
            let depth = if (*fold).nested.len == 0 {
                1
            } else {
                deepest(ptr::addr_of!((*fold).nested)) + 1
            };
            maximum = maximum.max(depth);
        }
        maximum
    }
}
unsafe fn small_maybe(array: *mut GArray) {
    unsafe {
        if (*array).len == 0 {
            return;
        }
        // No callbacks or retained borrows; the array exclusively owns these folds.
        for fold in
            core::slice::from_raw_parts_mut((*array).data.cast::<Fold>(), (*array).len as usize)
        {
            fold.small = NONE;
        }
    }
}
unsafe fn insert(h: &Host, array: *mut GArray, index: i32) {
    unsafe {
        garray::grow(h.arrays, array, 1);
        let fold = (*array).data.cast::<Fold>().add(index as usize);
        if (*array).len > 0 && index < (*array).len {
            ptr::copy(fold, fold.add(1), ((*array).len - index) as usize);
        }
        (*array).len += 1;
        init(
            ptr::addr_of_mut!((*fold).nested),
            mem::size_of::<Fold>() as i32,
            10,
        );
    }
}
unsafe fn split(h: &Host, array: *mut GArray, index: i32, top: i32, bottom: i32) {
    unsafe {
        insert(h, array, index + 1);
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
                garray::grow(h.arrays, second, length);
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
        *h.changed = true;
    }
}
unsafe fn adjust(h: &Host, array: *mut GArray, line1: i32, line2: i32, amount: i32, after: i32) {
    unsafe {
        if (*array).len == 0 {
            return;
        }
        let top = if *h.state & h.insert_mode != 0 && amount == 1 && line2 == i32::MAX {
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
                    delete_entry(h, array, index, true);
                    continue;
                }
                (*fold).top += amount;
            } else if (*fold).top < top {
                adjust(
                    h,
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
                    h,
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
                    h,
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
unsafe fn remove(h: &Host, array: *mut GArray, top: i32, bottom: i32) {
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
                    h,
                    ptr::addr_of_mut!((*fold).nested),
                    top - (*fold).top,
                    bottom - (*fold).top,
                );
                if (*fold).top + (*fold).len - 1 > bottom {
                    split(
                        h,
                        array,
                        fold.offset_from((*array).data.cast()) as i32,
                        top,
                        bottom,
                    );
                } else {
                    (*fold).len = top - (*fold).top;
                }
                *h.changed = true;
                continue;
            }
            if (*array).data.is_null()
                || fold >= (*array).data.cast::<Fold>().add((*array).len as usize)
                || (*fold).top > bottom
            {
                break;
            }
            if (*fold).top >= top {
                *h.changed = true;
                if (*fold).top + (*fold).len - 1 > bottom {
                    adjust(
                        h,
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
                delete_entry(
                    h,
                    array,
                    fold.offset_from((*array).data.cast()) as i32,
                    true,
                );
            }
        }
    }
}
unsafe fn merge(h: &Host, first: *mut Fold, array: *mut GArray, second: *mut Fold) {
    unsafe {
        let left = ptr::addr_of_mut!((*first).nested);
        let right = ptr::addr_of_mut!((*second).nested);
        let (mut a, mut b) = (ptr::null_mut(), ptr::null_mut());
        if find(left, (*first).len - 1, &mut a) && find(right, 0, &mut b) {
            merge(h, a, right, b);
        }
        if (*right).len > 0 {
            let count = (*right).len;
            garray::grow(h.arrays, left, count);
            let destination = (*left).data.cast::<Fold>().add((*left).len as usize);
            ptr::copy((*right).data.cast::<Fold>(), destination, count as usize);
            for i in 0..count as usize {
                (*destination.add(i)).top += (*first).len;
            }
            (*left).len += count;
            (*right).len = 0;
        }
        (*first).len += (*second).len;
        delete_entry(
            h,
            array,
            second.offset_from((*array).data.cast()) as i32,
            true,
        );
        *h.changed = true;
    }
}
unsafe fn close_recursive(array: *mut GArray, line: i32, level: i32) -> bool {
    unsafe {
        let mut changed = false;
        for i in 0..(*array).len as usize {
            let fold = (*array).data.cast::<Fold>().add(i);
            if (*fold).flags == OPEN {
                if level <= 0 && (line < (*fold).top || line >= (*fold).top + (*fold).len) {
                    (*fold).flags = LEVEL;
                    changed = true;
                } else {
                    changed |= close_recursive(
                        ptr::addr_of_mut!((*fold).nested),
                        line - (*fold).top,
                        level - 1,
                    );
                }
            }
        }
        changed
    }
}
unsafe fn method(h: &Host, window: *mut c_void, index: usize, character: u8) -> bool {
    unsafe {
        let name = *field::<*const u8>(window, h.method);
        *name != 0 && *name.add(index) == character
    }
}
macro_rules! export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Actual Native fold/window storage and allocator obey their original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const Host)->$ret{unsafe{let $host=&*host;$body}}
};}
export!(reovim_fold_clone,(from:*mut GArray,to:*mut GArray)->(),h,{clone_tree(h,from,to)});
export!(reovim_fold_find,(array:*const GArray,line:i32,result:*mut *mut Fold)->bool,_h,{find(array,line,result)});
export!(reovim_fold_level_window,(window:*mut c_void,line:i32)->i32,h,{level(h,window,line)});
export!(reovim_fold_open_nested,(fold:*mut Fold)->(),_h,{open_nested(fold)});
export!(reovim_fold_delete_entry,(window:*mut c_void,array:*mut GArray,index:i32,recursive:bool)->(),h,{let _=window;delete_entry(h,array,index,recursive)});
export!(reovim_fold_delete_tree,(buffer:*mut c_void,array:*mut GArray)->(),h,{let _=buffer;delete_tree(h,array)});
export!(reovim_fold_deepest_tree,(array:*mut GArray)->i32,_h,{deepest(array)});
export!(reovim_fold_small_maybe,(array:*mut GArray)->(),_h,{small_maybe(array)});
export!(reovim_fold_insert,(array:*mut GArray,index:i32)->(),h,{insert(h,array,index)});
export!(reovim_fold_split,(buffer:*mut c_void,array:*mut GArray,index:i32,top:i32,bottom:i32)->(),h,{let _=buffer;split(h,array,index,top,bottom)});
export!(reovim_fold_remove,(window:*mut c_void,array:*mut GArray,top:i32,bottom:i32)->(),h,{let _=window;remove(h,array,top,bottom)});
export!(reovim_fold_reverse,(array:*mut GArray,start:i32,end:i32)->(),_h,{let mut start=start;let mut end=end;while start<end{ptr::swap((*array).data.cast::<Fold>().add(start as usize),(*array).data.cast::<Fold>().add(end as usize));start+=1;end-=1;}});
export!(reovim_fold_truncate,(window:*mut c_void,fold:*mut Fold,end:i32)->(),h,{let _=window;let end=end+1;remove(h,ptr::addr_of_mut!((*fold).nested),end-(*fold).top,i32::MAX);(*fold).len=end-(*fold).top;});
export!(reovim_fold_merge,(window:*mut c_void,first:*mut Fold,array:*mut GArray,second:*mut Fold)->(),h,{let _=window;merge(h,first,array,second)});
export!(reovim_fold_adjust_tree,(window:*mut c_void,array:*mut GArray,line1:i32,line2:i32,amount:i32,after:i32)->(),h,{let _=window;adjust(h,array,line1,line2,amount,after)});
export!(reovim_fold_adjust,(window:*mut c_void,line1:i32,line2:i32,amount:i32,after:i32)->(),h,{let mut line1=line1;let mut line2=line2;if amount==i32::MAX&&line2>=line1&&line2-line1>=-after{line2=line1-after-1;}line2=line2.max(line1);if *h.state&h.insert_mode!=0&&amount==1&&line2==i32::MAX{line1-=1;}adjust(h,field(window,h.folds),line1,line2,amount,after)});
export!(reovim_fold_close_tree,(array:*mut GArray,line:i32,level:i32)->bool,_h,{close_recursive(array,line,level)});
export!(reovim_fold_copy_state,(from:*mut c_void,to:*mut c_void)->(),h,{*field::<bool>(to,h.manual)= *field::<bool>(from,h.manual);*field::<bool>(to,h.invalid)= *field::<bool>(from,h.invalid);clone_tree(h,field(from,h.folds),field(to,h.folds));});
export!(reovim_fold_clear,(window:*mut c_void)->(),h,{delete_tree(h,field(window,h.folds));*field::<bool>(window,h.invalid)=false;});
export!(reovim_fold_init,(window:*mut c_void)->(),h,{init(field(window,h.folds),mem::size_of::<Fold>() as i32,10)});
export!(reovim_fold_any,(window:*mut c_void)->i32,h,{let buffer= *field::<*mut c_void>(window,h.buffer);i32::from((*field::<*mut c_void>(buffer,h.terminal)).is_null()&&(*field::<i32>(window,h.enabled)!=0)&&(!method(h,window,3,b'u')||(*field::<GArray>(window,h.folds)).len!=0))});
export!(reovim_fold_method_manual,(window:*mut c_void)->bool,h,{method(h,window,3,b'u')});
export!(reovim_fold_method_indent,(window:*mut c_void)->bool,h,{method(h,window,0,b'i')});
export!(reovim_fold_method_expr,(window:*mut c_void)->bool,h,{method(h,window,1,b'x')});
export!(reovim_fold_method_marker,(window:*mut c_void)->bool,h,{method(h,window,2,b'r')});
export!(reovim_fold_method_syntax,(window:*mut c_void)->bool,h,{method(h,window,0,b's')});
export!(reovim_fold_method_diff,(window:*mut c_void)->bool,h,{method(h,window,0,b'd')});
crate::foundations::layout!(
    reovim_fold_layout,
    Fold {
        top,
        len,
        nested,
        flags,
        small
    },
    Host {
        arrays,
        changed,
        state,
        insert_mode,
        folds,
        manual,
        invalid,
        method,
        enabled,
        buffer,
        terminal
    }
);

/// Native services surrounding the Rust fold state machine.
#[repr(C)]
pub struct ControlHost {
    pub tree: *const Host,
    pub current: *const *mut c_void,
    pub foldclose: *const *const u8,
    pub invalid_top: *const i32,
    pub invalid_bottom: *const i32,
    pub previous_line: *const i32,
    pub previous_level: *const i32,
    pub foldlevel: usize,
    pub minimum: usize,
    pub cursor_line: usize,
    pub update: unsafe extern "C-unwind" fn(*mut c_void, i32, i32),
    pub changed_window: unsafe extern "C-unwind" fn(*mut c_void),
    pub screen_lines: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub nofold_error: unsafe extern "C-unwind" fn(),
}
unsafe fn check_update(h: &ControlHost, window: *mut c_void) {
    unsafe {
        let tree = &*h.tree;
        if *field::<bool>(window, tree.invalid) {
            (h.update)(window, 1, i32::MAX);
            *field::<bool>(window, tree.invalid) = false;
        }
    }
}
unsafe fn check_small(h: &ControlHost, window: *mut c_void, fold: *mut Fold, offset: i32) {
    unsafe {
        if (*fold).small != NONE {
            return;
        }
        small_maybe(ptr::addr_of_mut!((*fold).nested));
        if i64::from((*fold).len) > *field::<i64>(window, h.minimum) {
            (*fold).small = 0;
        } else {
            let mut count = 0;
            for n in 0..(*fold).len {
                count += (h.screen_lines)(window, (*fold).top + offset + n);
                if i64::from(count) > *field::<i64>(window, h.minimum) {
                    (*fold).small = 0;
                    return;
                }
            }
            (*fold).small = 1;
        }
    }
}
unsafe fn check_closed(
    h: &ControlHost,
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
            closed = i64::from(level) >= *field::<i64>(window, h.foldlevel);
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
            check_small(h, window, fold, offset);
            if (*fold).small == 1 {
                closed = false;
            }
        }
        closed
    }
}
unsafe fn manual_window(
    h: &ControlHost,
    window: *mut c_void,
    mut line: i32,
    opening: bool,
    recursive: bool,
    done_out: *mut i32,
) -> i32 {
    unsafe {
        let tree = &*h.tree;
        let mut found = ptr::null_mut::<Fold>();
        let mut level = 0;
        let mut use_level = false;
        let mut found_fold = false;
        let mut next = i32::MAX;
        let mut offset = 0;
        let mut done = 0;
        check_update(h, window);
        let mut array = field::<GArray>(window, tree.folds);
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
                (*fold).flags = if i64::from(level) >= *field::<i64>(window, h.foldlevel) {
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
                        open_nested(fold);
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
            *field::<bool>(window, tree.manual) = true;
            if done & 1 != 0 {
                (h.changed_window)(window);
            }
            done |= 2;
        } else if done_out.is_null() && window == *h.current {
            (h.nofold_error)();
        }
        if !done_out.is_null() {
            *done_out |= done;
        }
        next
    }
}
macro_rules! control_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Native storage, option widths and callbacks obey their original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const ControlHost)->$ret{unsafe{let $host=&*host;$body}}
};}
control_export!(reovim_fold_check_update,(window:*mut c_void)->(),h,{check_update(h,window)});
control_export!(reovim_fold_check_small,(window:*mut c_void,fold:*mut Fold,offset:i32)->(),h,{check_small(h,window,fold,offset)});
control_export!(reovim_fold_check_closed,(window:*mut c_void,fold:*mut Fold,use_level:*mut bool,level:i32,maybe_small:*mut bool,offset:i32)->bool,h,{check_closed(h,window,fold,use_level,level,maybe_small,offset)});
control_export!(reovim_fold_manual_window,(window:*mut c_void,line:i32,opening:bool,recursive:bool,done:*mut i32)->i32,h,{manual_window(h,window,line,opening,recursive,done)});
control_export!(reovim_fold_new_level_window,(window:*mut c_void)->(),h,{check_update(h,window);let tree=&*h.tree;if *field::<bool>(window,tree.manual){let array=field::<GArray>(window,tree.folds);for i in 0..(*array).len as usize{(*(*array).data.cast::<Fold>().add(i)).flags=LEVEL;}*field::<bool>(window,tree.manual)=false;}(h.changed_window)(window);});
control_export!(reovim_fold_deepest_window,(window:*mut c_void)->i32,h,{check_update(h,window);deepest(field::<GArray>(window,(*h.tree).folds))});
control_export!(reovim_fold_check_close,()->(),h,{if **h.foldclose!=0{let window=*h.current;check_update(h,window);if close_recursive(field(window,(*h.tree).folds),*field(window,h.cursor_line),*field::<i64>(window,h.foldlevel) as i32){(h.changed_window)(window);}}});
control_export!(reovim_fold_level,(line:i32)->i32,h,{let window=*h.current;if *h.invalid_top==0{check_update(h,window);}else if line==*h.previous_line&&*h.previous_level>=0{return *h.previous_level;}else if line>=*h.invalid_top&&line<=*h.invalid_bottom{return -1;}
if reovim_fold_any(window,h.tree)==0{0}else{level(&*h.tree,window,line)}});
crate::foundations::layout!(
    reovim_fold_control_layout,
    ControlHost {
        tree,
        current,
        foldclose,
        invalid_top,
        invalid_bottom,
        previous_line,
        previous_level,
        foldlevel,
        minimum,
        cursor_line,
        update,
        changed_window,
        screen_lines,
        nofold_error
    }
);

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
#[repr(C)]
pub struct QueryHost {
    pub control: *const ControlHost,
    pub first_window: *const *mut c_void,
    pub lines: usize,
    pub lines_valid: usize,
    pub line_count: usize,
    pub next_window: usize,
    pub scrollbind: usize,
    pub diff_line: unsafe extern "C-unwind" fn(i32, *mut c_void) -> i32,
    pub redraw: unsafe extern "C-unwind" fn(i32),
    pub inverted: i32,
}
unsafe fn cached_line(h: &QueryHost, window: *mut c_void, line: i32) -> i32 {
    unsafe {
        let entries = *field::<*const WindowLine>(window, h.lines);
        for i in 0..*field::<i32>(window, h.lines_valid) {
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
    h: &QueryHost,
    window: *mut c_void,
    line: i32,
    first_out: *mut i32,
    last_out: *mut i32,
    cache: bool,
    info: *mut FoldInfo,
) -> bool {
    unsafe {
        let control = &*h.control;
        if !*field::<bool>(window, (*control.tree).invalid)
            && reovim_fold_any(window, control.tree) == 0
        {
            if !info.is_null() {
                (*info).level = 0;
            }
            return false;
        }
        find_fold(h, window, line, first_out, last_out, cache, info)
    }
}
#[inline(never)]
unsafe fn find_fold(
    h: &QueryHost,
    window: *mut c_void,
    line: i32,
    first_out: *mut i32,
    last_out: *mut i32,
    cache: bool,
    info: *mut FoldInfo,
) -> bool {
    unsafe {
        let control = &*h.control;
        let tree = &*control.tree;
        check_update(control, window);
        if reovim_fold_any(window, control.tree) == 0 {
            if !info.is_null() {
                (*info).level = 0;
            }
            return false;
        }
        let mut folded = false;
        let mut first = 0;
        let mut last = 0;
        if cache {
            let index = cached_line(h, window, line);
            if index >= 0 {
                let entry = &*(*field::<*const WindowLine>(window, h.lines)).add(index as usize);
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
            let mut array = field::<GArray>(window, tree.folds);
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
                    control,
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
        let buffer = *field::<*mut c_void>(window, tree.buffer);
        last = last.min(*field::<i32>(buffer, h.line_count));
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
unsafe fn fold_info(h: &QueryHost, window: *mut c_void, line: i32) -> FoldInfo {
    unsafe {
        let mut info = FoldInfo::default();
        let mut last = 0;
        if has_fold(
            h,
            window,
            line,
            ptr::null_mut(),
            &mut last,
            false,
            &mut info,
        ) {
            info.lines = last - line + 1;
        }
        info
    }
}
unsafe fn manual(
    h: &QueryHost,
    position: Position,
    opening: bool,
    recursive: bool,
    done: *mut i32,
) -> i32 {
    unsafe {
        let control = &*h.control;
        let tree = &*control.tree;
        let current = *control.current;
        if method(tree, current, 0, b'd') && *field::<i32>(current, h.scrollbind) != 0 {
            let mut window = *h.first_window;
            while !window.is_null() {
                let current = *control.current;
                if window != current
                    && method(tree, window, 0, b'd')
                    && *field::<i32>(window, h.scrollbind) != 0
                {
                    let line = (h.diff_line)(*field(current, control.cursor_line), window);
                    if line != 0 {
                        manual_window(control, window, line, opening, recursive, ptr::null_mut());
                    }
                }
                window = *field::<*mut c_void>(window, h.next_window);
            }
        }
        manual_window(
            control,
            *control.current,
            position.line,
            opening,
            recursive,
            done,
        )
    }
}
unsafe fn repeat(h: &QueryHost, position: Position, count: i32, opening: bool) {
    unsafe {
        for n in 0..count {
            let mut done = 0;
            manual(h, position, opening, false, &mut done);
            if done & 1 == 0 {
                if n == 0 && done & 2 == 0 {
                    ((*h.control).nofold_error)();
                }
                break;
            }
        }
    }
}
macro_rules! query_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Actual Native window cache, positions and service storage obey their original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const QueryHost)->$ret{unsafe{let $host=&*host;$body}}
};}
query_export!(reovim_fold_cache_entry,(window:*mut c_void,line:i32)->i32,h,{cached_line(h,window,line)});
query_export!(reovim_fold_has_window,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,h,{has_fold(h,window,line,first,last,cache,info)});
query_export!(reovim_fold_has,(window:*mut c_void,line:i32,first:*mut i32,last:*mut i32)->bool,h,{has_fold(h,window,line,first,last,true,ptr::null_mut())});
query_export!(reovim_fold_info,(window:*mut c_void,line:i32)->FoldInfo,h,{fold_info(h,window,line)});
query_export!(reovim_fold_line_folded,(window:*mut c_void,line:i32)->bool,h,{fold_info(h,window,line).lines!=0});
query_export!(reovim_fold_adjust_cursor,(window:*mut c_void)->(),h,{let line=field::<i32>(window,(*h.control).cursor_line);has_fold(h,window,*line,line,ptr::null_mut(),true,ptr::null_mut());});
query_export!(reovim_fold_manual,(position:Position,opening:bool,recursive:bool,done:*mut i32)->i32,h,{manual(h,position,opening,recursive,done)});
query_export!(reovim_fold_repeat,(position:Position,count:i32,opening:i32)->(),h,{repeat(h,position,count,opening!=0)});
query_export!(reovim_fold_open,(position:Position,count:i32)->(),h,{repeat(h,position,count,true)});
query_export!(reovim_fold_close,(position:Position,count:i32)->(),h,{repeat(h,position,count,false)});
query_export!(reovim_fold_open_recursive,(position:Position)->(),h,{manual(h,position,true,true,ptr::null_mut());});
query_export!(reovim_fold_close_recursive,(position:Position)->(),h,{manual(h,position,false,true,ptr::null_mut());});
query_export!(reovim_fold_open_cursor,()->(),h,{let control=&*h.control;check_update(control,*control.current);if reovim_fold_any(*control.current,control.tree)!=0{loop{let mut done=0;let pos=*field::<Position>(*control.current,control.cursor_line);manual(h,pos,true,false,&mut done);if done&1==0{break;}}}});
query_export!(reovim_fold_new_level,()->(),h,{let control=&*h.control;let tree=&*control.tree;reovim_fold_new_level_window(*control.current,h.control);let current=*control.current;if method(tree,current,0,b'd')&&*field::<i32>(current,h.scrollbind)!=0{let mut window=*h.first_window;while !window.is_null(){let current=*control.current;if window!=current&&method(tree,window,0,b'd')&&*field::<i32>(window,h.scrollbind)!=0{*field::<i64>(window,control.foldlevel)= *field::<i64>(current,control.foldlevel);reovim_fold_new_level_window(window,h.control);}window= *field::<*mut c_void>(window,h.next_window);}}});
query_export!(reovim_fold_range,(first:Position,last:Position,opening:i32,recursive:i32,visual:bool)->(),h,{
    let mut done=0;
    let mut line=first.line;
    while line<=last.line {
        let mut next=line;
        let pos=Position{line,col:0,extra:0};
        if opening!=0&&recursive==0 {
            has_fold(h,*(*h.control).current,line,ptr::null_mut(),&mut next,true,ptr::null_mut());
        }
        manual(h,pos,opening!=0,recursive!=0,&mut done);
        if opening==0&&recursive==0 {
            has_fold(h,*(*h.control).current,line,ptr::null_mut(),&mut next,true,ptr::null_mut());
        }
        line=next+1;
    }
    if done==0 { ((*h.control).nofold_error)(); }
    if visual { (h.redraw)(h.inverted); }
});

crate::foundations::layout!(
    reovim_fold_query_layout,
    WindowLine {
        line,
        size,
        valid,
        folded,
        fold_end,
        last_line
    },
    FoldInfo {
        line,
        level,
        low_level,
        lines
    },
    Position { line, col, extra },
    QueryHost {
        control,
        first_window,
        lines,
        lines_valid,
        line_count,
        next_window,
        scrollbind,
        diff_line,
        redraw,
        inverted
    }
);

#[repr(C)]
pub struct MutationHost {
    pub query: *const QueryHost,
    pub disabled: *const i32,
    pub diff_redraw: *const bool,
    pub interrupted: *mut bool,
    pub create_markers: unsafe extern "C-unwind" fn(*mut c_void, Position, Position),
    pub parse_markers: unsafe extern "C-unwind" fn(*mut c_void),
    pub delete_markers: unsafe extern "C-unwind" fn(*mut c_void, *mut Fold, bool, i32),
    pub update_engine: unsafe extern "C-unwind" fn(*mut c_void, i32, i32),
    pub redraw_window: unsafe extern "C-unwind" fn(*mut c_void, i32),
    pub redraw_buffer: unsafe extern "C-unwind" fn(*mut c_void, i32),
    pub cursor_column: unsafe extern "C-unwind" fn(*mut c_void),
    pub changed_lines: unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, bool),
    pub notify_lines: unsafe extern "C-unwind" fn(*mut c_void, i32, i64, i64),
    pub manual_error: unsafe extern "C-unwind" fn(bool),
    pub mark_cursor: unsafe extern "C-unwind" fn(),
    pub not_valid: i32,
    pub forward: i32,
}
unsafe fn create_fold(
    h: &MutationHost,
    window: *mut c_void,
    mut start: Position,
    mut end: Position,
) {
    unsafe {
        let query = &*h.query;
        let control = &*query.control;
        let tree = &*control.tree;
        if start.line > end.line {
            mem::swap(&mut start, &mut end);
        }
        if method(tree, window, 2, b'r') {
            (h.create_markers)(window, start, end);
            return;
        }
        let mut first = start.line;
        let mut last = end.line;
        let mut use_level = false;
        let mut closed = false;
        let mut depth = 0;
        check_update(control, window);
        let mut array = field::<GArray>(window, tree.folds);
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
                        if i64::from(depth) >= *field::<i64>(window, control.foldlevel) {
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
        garray::grow(tree.arrays, array, 1);
        let fold = (*array).data.cast::<Fold>().add(index as usize);
        let mut nested = mem::MaybeUninit::<GArray>::uninit();
        init(nested.as_mut_ptr(), mem::size_of::<Fold>() as i32, 10);
        let mut nested = nested.assume_init();
        let mut contained = 0;
        while index + contained < (*array).len && (*fold.add(contained as usize)).top <= last {
            contained += 1;
        }
        if contained > 0 {
            garray::grow(tree.arrays, &mut nested, contained);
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
        if use_level && !closed && i64::from(depth) < *field::<i64>(window, control.foldlevel) {
            repeat(query, start, 1, false);
        }
        if !use_level {
            *field::<bool>(window, tree.manual) = true;
        }
        (*fold).flags = 1;
        (*fold).small = NONE;
        (control.changed_window)(window);
    }
}
unsafe fn delete_fold(
    h: &MutationHost,
    window: *mut c_void,
    start: i32,
    end: i32,
    recursive: bool,
    visual: bool,
) {
    unsafe {
        let query = &*h.query;
        let control = &*query.control;
        let tree = &*control.tree;
        let mut maybe_small = false;
        let mut depth = 0;
        let mut line = start;
        let mut did_one = false;
        let mut first_line = i32::MAX;
        let mut last_line = 0;
        check_update(control, window);
        while line <= end {
            let mut array = field::<GArray>(window, tree.folds);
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
                    control,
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
                if method(tree, window, 3, b'u') {
                    delete_entry(
                        tree,
                        found_array,
                        found.offset_from((*found_array).data.cast()) as i32,
                        recursive,
                    );
                } else {
                    first_line = first_line.min((*found).top + found_offset);
                    last_line = last_line.max(line);
                    if !did_one {
                        (h.parse_markers)(window);
                    }
                    (h.delete_markers)(window, found, recursive, found_offset);
                }
                did_one = true;
                (control.changed_window)(window);
            }
        }
        if !did_one {
            (control.nofold_error)();
            if visual {
                (h.redraw_buffer)(*field(window, tree.buffer), query.inverted);
            }
        } else {
            (h.cursor_column)(window);
        }
        if last_line > 0 {
            (h.changed_lines)(
                *field(window, tree.buffer),
                first_line,
                0,
                last_line,
                0,
                false,
            );
            let count = i64::from(last_line - first_line);
            (h.notify_lines)(*field(window, tree.buffer), first_line, count, count);
        }
    }
}
unsafe fn truncate(h: &Host, fold: *mut Fold, end: i32) {
    unsafe {
        let end = end + 1;
        remove(
            h,
            ptr::addr_of_mut!((*fold).nested),
            end - (*fold).top,
            i32::MAX,
        );
        (*fold).len = end - (*fold).top;
    }
}
unsafe fn reverse(array: *mut GArray, mut first: usize, mut last: usize) {
    unsafe {
        while first < last {
            ptr::swap(
                (*array).data.cast::<Fold>().add(first),
                (*array).data.cast::<Fold>().add(last),
            );
            first += 1;
            last -= 1;
        }
    }
}
unsafe fn move_range(h: &Host, array: *mut GArray, line1: i32, line2: i32, destination: i32) {
    unsafe {
        let range = line2 - line1 + 1;
        let movement = destination - line2;
        let mut fold = ptr::null_mut();
        let at_start = find(array, line1 - 1, &mut fold);
        if at_start {
            let end = (*fold).top + (*fold).len - 1;
            if end > destination {
                move_range(
                    h,
                    ptr::addr_of_mut!((*fold).nested),
                    line1 - (*fold).top,
                    line2 - (*fold).top,
                    destination - (*fold).top,
                );
                return;
            } else if end > line2 {
                adjust(
                    h,
                    ptr::addr_of_mut!((*fold).nested),
                    line1 - (*fold).top,
                    line2 - (*fold).top,
                    i32::MAX,
                    -range,
                );
                (*fold).len -= range;
            } else {
                truncate(h, fold, line1 - 1);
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
                truncate(h, fold, destination);
                (*fold).top -= range;
            }
            return;
        }
        if (*fold).top + (*fold).len - 1 > destination {
            adjust(
                h,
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
                    truncate(h, fold, line2);
                }
                (*fold).top += movement;
                fold = fold.add(1);
                continue;
            }
            if middle == 0 {
                middle = fold.offset_from(base) as usize;
            }
            if (*fold).top + (*fold).len - 1 > destination {
                truncate(h, fold, destination);
            }
            (*fold).top -= range;
            fold = fold.add(1);
        }
        let end = fold.offset_from(base) as usize;
        if middle == 0 {
            return;
        }
        reverse(array, first, end - 1);
        reverse(array, first, first + end - middle - 1);
        reverse(array, first + end - middle, end - 1);
    }
}
unsafe fn move_to(h: &MutationHost, updown: bool, direction: i32, count: i32) -> i32 {
    unsafe {
        let query = &*h.query;
        let control = &*query.control;
        let tree = &*control.tree;
        let mut result = 0;
        check_update(control, *control.current);
        for _ in 0..count {
            let mut offset = 0;
            let mut array = field::<GArray>(*control.current, tree.folds);
            if (*array).len == 0 {
                break;
            }
            let mut use_level = false;
            let mut maybe_small = false;
            let mut found_line = *field::<i32>(*control.current, control.cursor_line);
            let mut depth = 0;
            let mut last = false;
            loop {
                let mut fold = ptr::null_mut();
                let mut before_first = false;
                if !find(
                    array,
                    *field::<i32>(*control.current, control.cursor_line) - offset,
                    &mut fold,
                ) {
                    if !updown || (*array).len == 0 {
                        break;
                    }
                    let base = (*array).data.cast::<Fold>();
                    if direction == h.forward {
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
                        control,
                        *control.current,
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
                let cursor = *field::<i32>(*control.current, control.cursor_line);
                if updown {
                    if direction == h.forward {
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
                } else if direction == h.forward {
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
            if found_line != *field::<i32>(*control.current, control.cursor_line) {
                if result == 0 {
                    (h.mark_cursor)();
                }
                let position = field::<Position>(*control.current, control.cursor_line);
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
unsafe fn update_folds(h: &MutationHost, window: *mut c_void, top: i32, bottom: i32) {
    unsafe {
        let control = &*(*h.query).control;
        let tree = &*control.tree;
        if *h.disabled != 0
            || (*tree.state & tree.insert_mode != 0 && !method(tree, window, 0, b'i'))
            || *h.diff_redraw
        {
            return;
        }
        let array = field::<GArray>(window, tree.folds);
        if (*array).len > 0 {
            let mut fold = ptr::null_mut();
            find(array, top.min(bottom), &mut fold);
            let limit = (*array).data.cast::<Fold>().add((*array).len as usize);
            while fold < limit && (*fold).top <= top.max(bottom) {
                (*fold).small = NONE;
                fold = fold.add(1);
            }
        }
        if method(tree, window, 0, b'i')
            || method(tree, window, 1, b'x')
            || method(tree, window, 2, b'r')
            || method(tree, window, 0, b'd')
            || method(tree, window, 0, b's')
        {
            let previous = *h.interrupted;
            *h.interrupted = false;
            (h.update_engine)(window, top, bottom);
            *h.interrupted |= previous;
        }
    }
}
macro_rules! mutation_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Native fold storage, live window ownership and callback state follow the original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const MutationHost)->$ret{unsafe{let $host=&*host;$body}}
};}
mutation_export!(reovim_fold_create,(window:*mut c_void,start:Position,end:Position)->(),h,{create_fold(h,window,start,end)});
mutation_export!(reovim_fold_delete,(window:*mut c_void,start:i32,end:i32,recursive:i32,visual:bool)->(),h,{delete_fold(h,window,start,end,recursive!=0,visual)});
mutation_export!(reovim_fold_move_range,(window:*mut c_void,array:*mut GArray,first:i32,last:i32,destination:i32)->(),h,{let _=window;move_range(&*(*(*h.query).control).tree,array,first,last,destination)});
mutation_export!(reovim_fold_move_to,(updown:bool,direction:i32,count:i32)->i32,h,{move_to(h,updown,direction,count)});
mutation_export!(reovim_fold_update,(window:*mut c_void,top:i32,bottom:i32)->(),h,{update_folds(h,window,top,bottom)});
mutation_export!(reovim_fold_update_all,(window:*mut c_void)->(),h,{*field::<bool>(window,(*(*(*h.query).control).tree).invalid)=true;(h.redraw_window)(window,h.not_valid);});
mutation_export!(reovim_fold_update_after_insert,()->(),h,{let query=&*h.query;let control=&*query.control;let tree=&*control.tree;let window=*control.current;if method(tree,window,3,b'u')||method(tree,window,0,b's')||method(tree,window,1,b'x'){return;}reovim_fold_update_all(*control.current,h as *const MutationHost);reovim_fold_open_cursor(h.query);});
mutation_export!(reovim_fold_manual_allowed,(create:bool)->i32,h,{let control=&*(*h.query).control;let tree=&*control.tree;let window=*control.current;if method(tree,window,3,b'u')||method(tree,window,2,b'r'){1}else{(h.manual_error)(create);0}});
crate::foundations::layout!(
    reovim_fold_mutation_layout,
    MutationHost {
        query,
        disabled,
        diff_redraw,
        interrupted,
        create_markers,
        parse_markers,
        delete_markers,
        update_engine,
        redraw_window,
        redraw_buffer,
        cursor_column,
        changed_lines,
        notify_lines,
        manual_error,
        mark_cursor,
        not_valid,
        forward
    }
);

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
#[repr(C)]
pub struct MarkerHost {
    pub mutation: *const MutationHost,
    pub comment: usize,
    pub modifiable: usize,
    pub markers: usize,
    pub start_length: *mut usize,
    pub end_marker: *mut *mut u8,
    pub end_length: *mut usize,
    pub line: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8,
    pub line_length: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub save: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    pub skip_comment: unsafe extern "C-unwind" fn(*mut u8, bool, bool, *mut bool) -> *mut u8,
    pub replace: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut u8, bool, bool) -> i32,
    pub splice: unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32),
    pub error: unsafe extern "C-unwind" fn(),
    pub cluster_length: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub undo_mode: i32,
}
unsafe extern "C" {
    #[link_name = "strstr"]
    fn marker_strstr(string: *const u8, needle: *const u8) -> *mut u8;
    #[link_name = "strncmp"]
    fn marker_compare_native(
        a: *const core::ffi::c_char,
        b: *const core::ffi::c_char,
        length: usize,
    ) -> i32;
    #[link_name = "atoi"]
    fn marker_number(string: *const u8) -> i32;
}
unsafe fn marker_compare(a: *const u8, b: *const u8, length: usize) -> i32 {
    unsafe { marker_compare_native(a.cast(), b.cast(), length) }
}
unsafe fn parse_markers(h: &MarkerHost, window: *mut c_void) {
    unsafe {
        let start = *field::<*mut u8>(window, h.markers);
        let mut end = start;
        while *end != b',' {
            end = end.add(1);
        }
        *h.start_length = end.offset_from(start) as usize;
        end = end.add(1);
        *h.end_marker = end;
        *h.end_length = garray::string_len(end);
    }
}
unsafe fn add_marker(
    h: &MarkerHost,
    buffer: *mut c_void,
    position: Position,
    marker: *const u8,
    length: usize,
) {
    unsafe {
        let comment = *field::<*mut u8>(buffer, h.comment);
        let placeholder = marker_strstr(comment, c"%s".as_ptr().cast());
        let mut is_comment = false;
        let line = (h.line)(buffer, position.line);
        let line_length = (h.line_length)(buffer, position.line) as usize;
        if (h.save)(position.line - 1, position.line + 1) != 1 {
            return;
        }
        (h.skip_comment)(line, false, false, &mut is_comment);
        let comment_length = garray::string_len(comment);
        let tree = &*(*(*(*h.mutation).query).control).tree;
        let newline =
            ((*tree.arrays).alloc)(line_length + length + comment_length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(line, newline, garray::string_len(line) + 1);
        let added = if placeholder.is_null() || is_comment {
            ptr::copy_nonoverlapping(marker, newline.add(line_length), length);
            *newline.add(line_length + length) = 0;
            length
        } else {
            let prefix = placeholder.offset_from(comment) as usize;
            ptr::copy_nonoverlapping(comment, newline.add(line_length), comment_length + 1);
            ptr::copy_nonoverlapping(marker, newline.add(line_length + prefix), length);
            ptr::copy_nonoverlapping(
                placeholder.add(2),
                newline.add(line_length + prefix + length),
                // The first %s is within the already measured comment string.
                comment_length - prefix - 1,
            );
            length + comment_length - 2
        };
        (h.replace)(buffer, position.line, newline, false, false);
        if added != 0 {
            (h.splice)(
                buffer,
                position.line - 1,
                line_length as i32,
                0,
                added as i32,
                h.undo_mode,
            );
        }
    }
}
unsafe fn delete_marker(
    h: &MarkerHost,
    buffer: *mut c_void,
    line_number: i32,
    marker: *const u8,
    marker_length: usize,
) {
    unsafe {
        let query = &*(*h.mutation).query;
        if line_number > *field::<i32>(buffer, query.line_count) {
            return;
        }
        let comment = *field::<*mut u8>(buffer, h.comment);
        let line = (h.line)(buffer, line_number);
        let mut position = line;
        while *position != 0 {
            if marker_compare(position, marker, marker_length) != 0 {
                position = position.add(1);
                continue;
            }
            let mut length = marker_length;
            if (*position.add(length)).is_ascii_digit() {
                length += 1;
            }
            if *comment != 0 {
                let placeholder = marker_strstr(comment, c"%s".as_ptr().cast());
                if !placeholder.is_null() {
                    let prefix = placeholder.offset_from(comment) as usize;
                    if position.offset_from(line) >= prefix as isize
                        && marker_compare(position.sub(prefix), comment, prefix) == 0
                        && marker_compare(
                            position.add(length),
                            placeholder.add(2),
                            garray::string_len(placeholder.add(2)),
                        ) == 0
                    {
                        position = position.sub(prefix);
                        length += garray::string_len(comment) - 2;
                    }
                }
            }
            if (h.save)(line_number - 1, line_number + 1) == 1 {
                let tree = &*(*query.control).tree;
                let newline = ((*tree.arrays).alloc)(
                    (h.line_length)(buffer, line_number) as usize - length + 1,
                )
                .cast::<u8>();
                let column = position.offset_from(line) as usize;
                ptr::copy_nonoverlapping(line, newline, column);
                ptr::copy_nonoverlapping(
                    position.add(length),
                    newline.add(column),
                    garray::string_len(position.add(length)) + 1,
                );
                (h.replace)(buffer, line_number, newline, false, false);
                (h.splice)(
                    buffer,
                    line_number - 1,
                    column as i32,
                    length as i32,
                    0,
                    h.undo_mode,
                );
            }
            break;
        }
    }
}
unsafe fn create_markers(h: &MarkerHost, window: *mut c_void, start: Position, end: Position) {
    unsafe {
        let mutation = &*h.mutation;
        let tree = &*(*(*mutation.query).control).tree;
        let buffer = *field::<*mut c_void>(window, tree.buffer);
        if *field::<i32>(buffer, h.modifiable) == 0 {
            (h.error)();
            return;
        }
        parse_markers(h, window);
        add_marker(h, buffer, start, *field(window, h.markers), *h.start_length);
        add_marker(h, buffer, end, *h.end_marker, *h.end_length);
        (mutation.changed_lines)(buffer, start.line, 0, end.line, 0, false);
        let count = i64::from(1 + end.line - start.line);
        (mutation.notify_lines)(buffer, start.line, count, count);
    }
}
unsafe fn delete_markers(
    h: &MarkerHost,
    window: *mut c_void,
    fold: *mut Fold,
    recursive: bool,
    offset: i32,
) {
    unsafe {
        if recursive {
            for i in 0..(*fold).nested.len as usize {
                delete_markers(
                    h,
                    window,
                    (*fold).nested.data.cast::<Fold>().add(i),
                    true,
                    offset + (*fold).top,
                );
            }
        }
        let tree = &*(*(*(*h.mutation).query).control).tree;
        delete_marker(
            h,
            *field(window, tree.buffer),
            (*fold).top + offset,
            *field(window, h.markers),
            *h.start_length,
        );
        delete_marker(
            h,
            *field(window, tree.buffer),
            (*fold).top + offset + (*fold).len - 1,
            *h.end_marker,
            *h.end_length,
        );
    }
}
unsafe fn marker_level(h: &MarkerHost, info: *mut FoldLine) {
    unsafe {
        let initial = (*info).level;
        let start_marker = *field::<*const u8>((*info).window, h.markers);
        let start_byte = *start_marker;
        let end_marker = *h.end_marker;
        let end_byte = *end_marker;
        (*info).start = 0;
        (*info).next_level = (*info).level;
        let tree = &*(*(*(*h.mutation).query).control).tree;
        let buffer = *field::<*mut c_void>((*info).window, tree.buffer);
        let mut position = (h.line)(buffer, (*info).line + (*info).offset);
        while *position != 0 {
            if *position == start_byte
                && marker_compare(position.add(1), start_marker.add(1), *h.start_length - 1) == 0
            {
                position = position.add(*h.start_length);
                if (*position).is_ascii_digit() {
                    let number = marker_number(position);
                    if number > 0 {
                        (*info).level = number;
                        (*info).next_level = number;
                        (*info).start = (number - initial).max(1);
                    }
                } else {
                    (*info).level += 1;
                    (*info).next_level += 1;
                    (*info).start += 1;
                }
            } else if *position == end_byte
                && marker_compare(position.add(1), end_marker.add(1), *h.end_length - 1) == 0
            {
                position = position.add(*h.end_length);
                if (*position).is_ascii_digit() {
                    let number = marker_number(position);
                    if number > 0 {
                        (*info).level = number;
                        (*info).next_level = (number - 1).min(initial);
                    }
                } else {
                    (*info).next_level -= 1;
                }
            } else {
                // Match canonical utfc_ptr2len's ASCII short path; keep cluster semantics otherwise.
                let length = if *position < 0x80 && *position.add(1) < 0x80 {
                    1
                } else {
                    (h.cluster_length)(position) as usize
                };
                position = position.add(length);
            }
        }
        (*info).next_level = (*info).next_level.max(0);
    }
}
macro_rules! marker_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Native marker option, line storage, undo and extmark services obey their original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const MarkerHost)->$ret{unsafe{let $host=&*host;$body}}
};}
marker_export!(reovim_fold_parse_markers,(window:*mut c_void)->(),h,{parse_markers(h,window)});
marker_export!(reovim_fold_add_marker,(buffer:*mut c_void,position:Position,marker:*const u8,length:usize)->(),h,{add_marker(h,buffer,position,marker,length)});
marker_export!(reovim_fold_delete_marker,(buffer:*mut c_void,line:i32,marker:*const u8,length:usize)->(),h,{delete_marker(h,buffer,line,marker,length)});
marker_export!(reovim_fold_create_markers,(window:*mut c_void,start:Position,end:Position)->(),h,{create_markers(h,window,start,end)});
marker_export!(reovim_fold_delete_markers,(window:*mut c_void,fold:*mut Fold,recursive:bool,offset:i32)->(),h,{delete_markers(h,window,fold,recursive,offset)});
marker_export!(reovim_fold_marker_level,(info:*mut FoldLine)->(),h,{marker_level(h,info)});
crate::foundations::layout!(
    reovim_fold_marker_layout,
    FoldLine {
        window,
        line,
        offset,
        saved_line,
        level,
        next_level,
        start,
        end,
        previous_end
    },
    MarkerHost {
        mutation,
        comment,
        modifiable,
        markers,
        start_length,
        end_marker,
        end_length,
        line,
        line_length,
        save,
        skip_comment,
        replace,
        splice,
        error,
        cluster_length,
        undo_mode
    }
);

pub mod engine;

pub mod finish;

pub mod text;

pub mod boundary;

pub mod retired;
