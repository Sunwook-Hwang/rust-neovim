//! Position comparisons and adjacent-entry selection traverse the Rust-owned chain.
use super::{control::ControlHost, Entry, List};
use crate::value::mbyte::Position;
use core::ptr;
unsafe fn after(e: *const Entry, p: *const Position, linewise: bool, inclusive: bool) -> bool {
    unsafe {
        if linewise {
            return if inclusive {
                (*e).line >= (*p).line
            } else {
                (*e).line > (*p).line
            };
        }
        (*e).line > (*p).line
            || ((*e).line == (*p).line
                && if inclusive {
                    (*e).column >= (*p).col
                } else {
                    (*e).column > (*p).col
                })
    }
}
unsafe fn before(e: *const Entry, p: *const Position, linewise: bool, inclusive: bool) -> bool {
    unsafe {
        if linewise {
            return if inclusive {
                (*e).line <= (*p).line
            } else {
                (*e).line < (*p).line
            };
        }
        (*e).line < (*p).line
            || ((*e).line == (*p).line
                && if inclusive {
                    (*e).column <= (*p).col
                } else {
                    (*e).column < (*p).col
                })
    }
}
unsafe fn first_buffer(h: &ControlHost, l: *mut List, number: i32, index: *mut i32) -> *mut Entry {
    unsafe {
        let mut e = (*l).first;
        let mut i = 1;
        while !*h.interrupted && i <= (*l).count && !e.is_null() {
            if (*e).buffer == number {
                break;
            }
            i += 1;
            e = (*e).next
        }
        *index = i;
        e
    }
}
unsafe fn first_line(h: &ControlHost, mut e: *mut Entry, index: *mut i32) -> *mut Entry {
    unsafe {
        while !*h.interrupted
            && !(*e).previous.is_null()
            && (*e).buffer == (*(*e).previous).buffer
            && (*e).line == (*(*e).previous).line
        {
            e = (*e).previous;
            *index = (*index).wrapping_sub(1)
        }
        e
    }
}
unsafe fn last_line(h: &ControlHost, mut e: *mut Entry, index: *mut i32) -> *mut Entry {
    unsafe {
        while !*h.interrupted
            && !(*e).next.is_null()
            && (*e).buffer == (*(*e).next).buffer
            && (*e).line == (*(*e).next).line
        {
            e = (*e).next;
            *index = (*index).wrapping_add(1)
        }
        e
    }
}
unsafe fn find_after(
    _h: &ControlHost,
    number: i32,
    p: *const Position,
    linewise: bool,
    mut e: *mut Entry,
    index: *mut i32,
) -> *mut Entry {
    unsafe {
        if after(e, p, linewise, false) {
            return e;
        }
        while !(*e).next.is_null()
            && (*(*e).next).buffer == number
            && before((*e).next, p, linewise, true)
        {
            e = (*e).next;
            *index = (*index).wrapping_add(1)
        }
        if (*e).next.is_null() || (*(*e).next).buffer != number {
            return ptr::null_mut();
        }
        e = (*e).next;
        *index = (*index).wrapping_add(1);
        e
    }
}
unsafe fn find_before(
    h: &ControlHost,
    number: i32,
    p: *const Position,
    linewise: bool,
    mut e: *mut Entry,
    index: *mut i32,
) -> *mut Entry {
    unsafe {
        while !(*e).next.is_null()
            && (*(*e).next).buffer == number
            && before((*e).next, p, linewise, false)
        {
            e = (*e).next;
            *index = (*index).wrapping_add(1)
        }
        if after(e, p, linewise, true) {
            return ptr::null_mut();
        }
        if linewise {
            e = first_line(h, e, index)
        }
        e
    }
}
unsafe fn closest(
    h: &ControlHost,
    l: *mut List,
    number: i32,
    p: *const Position,
    direction: i32,
    linewise: bool,
    index: *mut i32,
) -> *mut Entry {
    unsafe {
        *index = 0;
        let e = first_buffer(h, l, number, index);
        if e.is_null() {
            return ptr::null_mut();
        }
        if direction == 1 {
            find_after(h, number, p, linewise, e, index)
        } else {
            find_before(h, number, p, linewise, e, index)
        }
    }
}
unsafe fn below(h: &ControlHost, mut e: *mut Entry, mut n: i32, linewise: bool, index: *mut i32) {
    unsafe {
        loop {
            let positive = n > 0;
            n = n.wrapping_sub(1);
            if !positive || *h.interrupted {
                break;
            }
            let saved = *index;
            if linewise {
                e = last_line(h, e, index)
            }
            if (*e).next.is_null() || (*(*e).next).buffer != (*e).buffer {
                if linewise {
                    *index = saved
                }
                break;
            }
            e = (*e).next;
            *index = (*index).wrapping_add(1);
        }
    }
}
unsafe fn above(h: &ControlHost, mut e: *mut Entry, mut n: i32, linewise: bool, index: *mut i32) {
    unsafe {
        loop {
            let positive = n > 0;
            n = n.wrapping_sub(1);
            if !positive || *h.interrupted {
                break;
            }
            if (*e).previous.is_null() || (*(*e).previous).buffer != (*e).buffer {
                break;
            }
            e = (*e).previous;
            *index = (*index).wrapping_sub(1);
            if linewise {
                e = first_line(h, e, index)
            }
        }
    }
}
unsafe fn adjacent(
    h: &ControlHost,
    l: *mut List,
    number: i32,
    p: *mut Position,
    n: i32,
    direction: i32,
    linewise: bool,
) -> i32 {
    unsafe {
        let mut index = 0;
        let e = closest(h, l, number, p, direction, linewise, &mut index);
        if e.is_null() {
            return 0;
        }
        let n = n.wrapping_sub(1);
        if n > 0 {
            if direction == 1 {
                below(h, e, n, linewise, &mut index)
            } else {
                above(h, e, n, linewise, &mut index)
            }
        }
        index
    }
}
unsafe fn nth_valid(h: &ControlHost, l: *mut List, n: usize, files: bool) -> usize {
    unsafe {
        if !super::reovim_qf_list_valid(l) {
            return 1;
        }
        assert!((*l).count >= 0);
        let mut previous = 0;
        let mut valid = 0;
        let mut i = 1;
        let mut e = (*l).first;
        while !*h.interrupted && i <= (*l).count && !e.is_null() {
            if (*e).valid != 0 {
                if files {
                    if (*e).buffer > 0 && (*e).buffer != previous {
                        valid += 1;
                        previous = (*e).buffer
                    }
                } else {
                    valid += 1
                }
            }
            if valid == n {
                break;
            }
            i += 1;
            e = (*e).next;
        }
        if i <= (*l).count {
            i as usize
        } else {
            1
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Entries, positions, index outputs and interrupt state follow the original chain contract.
#[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ControlHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_first_buffer,first_buffer,(l:*mut List,number:i32,index:*mut i32)->*mut Entry);
export!(reovim_qf_first_line,first_line,(e:*mut Entry,index:*mut i32)->*mut Entry);
export!(reovim_qf_last_line,last_line,(e:*mut Entry,index:*mut i32)->*mut Entry);
macro_rules! comparison {
    ($name:ident,$inner:ident,$inclusive:expr) => {
        /// # Safety
        /// Entry and position pointers refer to live initialized Native records.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            e: *const Entry,
            p: *const Position,
            linewise: bool,
        ) -> bool {
            unsafe { $inner(e, p, linewise, $inclusive) }
        }
    };
}
comparison!(reovim_qf_after, after, false);
comparison!(reovim_qf_before, before, false);
comparison!(reovim_qf_on_after, after, true);
comparison!(reovim_qf_on_before, before, true);
export!(reovim_qf_find_after,find_after,(number:i32,p:*const Position,linewise:bool,e:*mut Entry,index:*mut i32)->*mut Entry);
export!(reovim_qf_find_before,find_before,(number:i32,p:*const Position,linewise:bool,e:*mut Entry,index:*mut i32)->*mut Entry);
export!(reovim_qf_closest,closest,(l:*mut List,number:i32,p:*const Position,direction:i32,linewise:bool,index:*mut i32)->*mut Entry);
export!(reovim_qf_below,below,(e:*mut Entry,n:i32,linewise:bool,index:*mut i32)->());
export!(reovim_qf_above,above,(e:*mut Entry,n:i32,linewise:bool,index:*mut i32)->());
export!(reovim_qf_adjacent,adjacent,(l:*mut List,number:i32,p:*mut Position,n:i32,direction:i32,linewise:bool)->i32);
export!(reovim_qf_nth_file_or_entry,nth_valid,(l:*mut List,n:usize,files:bool)->usize);
/// # Safety
/// Output has room for capacity elements and is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_adjacent_layout(out: *mut usize, capacity: usize) -> usize {
    let a = [
        core::mem::size_of::<Position>(),
        core::mem::align_of::<Position>(),
        core::mem::offset_of!(Position, line),
        core::mem::offset_of!(Position, col),
        core::mem::offset_of!(Position, extra),
    ];
    if capacity >= a.len() {
        unsafe { ptr::copy_nonoverlapping(a.as_ptr(), out, a.len()) }
    }
    a.len()
}
