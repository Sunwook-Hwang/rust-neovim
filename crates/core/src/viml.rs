//! VimL parser input and inline vectors keep Native allocation and ABI ownership.
pub mod expressions;
pub(crate) mod retired;
use crate::value::mbyte::{self, Conversion, MbyteHost};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, size_of},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Line {
    pub(crate) data: *const u8,
    pub(crate) size: usize,
    pub(crate) allocated: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub(crate) line: usize,
    pub(crate) column: usize,
}
#[repr(C)]
pub struct Vector<T, const N: usize> {
    pub(crate) size: usize,
    capacity: usize,
    pub(crate) items: *mut T,
    inline: [MaybeUninit<T>; N],
}
#[repr(C)]
pub struct StateItem {
    kind: i32,
    data: i32,
}
#[repr(C)]
pub struct Reader {
    get_line: Option<unsafe extern "C" fn(*mut c_void, *mut Line)>,
    cookie: *mut c_void,
    lines: Vector<Line, 4>,
    conversion: Conversion,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Highlight {
    pub(crate) start: Position,
    pub(crate) end: usize,
    pub(crate) group: *const u8,
}
#[repr(C)]
pub struct State {
    pub(crate) reader: Reader,
    pub(crate) position: Position,
    pub(crate) stack: Vector<StateItem, 16>,
    pub(crate) colors: *mut Vector<Highlight, 16>,
    pub(crate) can_continue: bool,
}
#[repr(C)]
pub struct Host {
    pub(crate) mbyte: *const MbyteHost,
    pub(crate) malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    pub(crate) realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    pub(crate) free: unsafe extern "C" fn(*mut c_void),
    pub(crate) check: unsafe extern "C" fn(bool),
}
pub(crate) unsafe fn initialize<T, const N: usize>(vector: *mut Vector<T, N>) {
    unsafe {
        (*vector).size = 0;
        (*vector).capacity = N;
        (*vector).items = ptr::addr_of_mut!((*vector).inline).cast();
    }
}
pub(crate) unsafe fn push<T: Copy, const N: usize>(vector: *mut Vector<T, N>, item: T, h: &Host) {
    unsafe {
        if (*vector).size == (*vector).capacity {
            let capacity = (*vector).capacity.wrapping_mul(2);
            let bytes = capacity.wrapping_mul(size_of::<T>());
            let inline = ptr::addr_of_mut!((*vector).inline).cast::<T>();
            let items = if (*vector).items == inline {
                let items = (h.malloc)(bytes).cast::<T>();
                ptr::copy_nonoverlapping(inline, items, (*vector).size);
                items
            } else {
                (h.realloc)((*vector).items.cast(), bytes).cast::<T>()
            };
            (*vector).items = items;
            (*vector).capacity = capacity;
        }
        ptr::write((*vector).items.add((*vector).size), item);
        (*vector).size = (*vector).size.wrapping_add(1);
    }
}
pub(crate) unsafe fn destroy<T, const N: usize>(vector: *mut Vector<T, N>, h: &Host) {
    unsafe {
        if (*vector).items != ptr::addr_of_mut!((*vector).inline).cast() {
            (h.free)((*vector).items.cast());
            (*vector).items = ptr::null_mut();
        }
    }
}
/// # Safety
/// Cookie points to the caller's live cursor into an array of ParserLine records.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_simple_line(cookie: *mut c_void, line: *mut Line) {
    unsafe {
        let cursor = cookie.cast::<*const Line>();
        *line = **cursor;
        *cursor = (*cursor).add(1);
    }
}
/// # Safety
/// Reader is initialized; getter may update shared state, so fields are read after it returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_reader_line(
    reader: *mut Reader,
    output: *mut Line,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let mut line = MaybeUninit::<Line>::uninit();
        ((*reader).get_line.expect("parser line getter"))((*reader).cookie, line.as_mut_ptr());
        let mut line = line.assume_init();
        if (*reader).conversion.kind != 0 && line.size != 0 {
            let mut converted = Line {
                data: ptr::null(),
                size: line.size,
                allocated: true,
            };
            converted.data = mbyte::reovim_string_convert_ext(
                ptr::addr_of!((*reader).conversion),
                line.data.cast_mut(),
                &mut converted.size,
                ptr::null_mut(),
                h.mbyte,
            );
            if line.allocated {
                (h.free)(line.data.cast_mut().cast());
            }
            line = converted;
        }
        push(ptr::addr_of_mut!((*reader).lines), line, h);
        *output = line;
    }
}
/// # Safety
/// Position is on the final buffered line, or at its successor before obtaining a new line.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_remaining_line(
    state: *mut State,
    output: *mut Line,
    host: *const Host,
) -> bool {
    unsafe {
        if (*state).position.line == (*state).reader.lines.size {
            reovim_viml_reader_line(ptr::addr_of_mut!((*state).reader), output, host);
        } else {
            *output = *(*state)
                .reader
                .lines
                .items
                .add((*state).reader.lines.size.wrapping_sub(1));
        }
        ((*host).check)((*state).position.line == (*state).reader.lines.size.wrapping_sub(1));
        if !(*output).data.is_null() {
            (*output).data = (*output).data.add((*state).position.column);
            (*output).size = (*output).size.wrapping_sub((*state).position.column);
        }
        !(*output).data.is_null()
    }
}
/// # Safety
/// Owns buffered allocated lines and the vector allocations established during parsing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_destroy(state: *mut State, host: *const Host) {
    unsafe {
        let h = &*host;
        let mut i = 0;
        while i < (*state).reader.lines.size {
            let line = *(*state).reader.lines.items.add(i);
            if line.allocated {
                (h.free)(line.data.cast_mut().cast());
            }
            i += 1;
        }
        destroy(ptr::addr_of_mut!((*state).reader.lines), h);
        destroy(ptr::addr_of_mut!((*state).stack), h);
    }
}
/// # Safety
/// Initializes in place because inline vector pointers refer into the output state itself.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_init(
    state: *mut State,
    get_line: unsafe extern "C" fn(*mut c_void, *mut Line),
    cookie: *mut c_void,
    colors: *mut Vector<Highlight, 16>,
) {
    unsafe {
        ptr::write_bytes(state, 0, 1);
        (*state).reader.get_line = Some(get_line);
        (*state).reader.cookie = cookie;
        (*state).reader.conversion.factor = 1;
        (*state).colors = colors;
        initialize(ptr::addr_of_mut!((*state).reader.lines));
        initialize(ptr::addr_of_mut!((*state).stack));
    }
}
/// # Safety
/// State position and byte increment follow the Native parser advance contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_advance(state: *mut State, length: usize, host: *const Host) {
    unsafe {
        ((*host).check)((*state).position.line == (*state).reader.lines.size.wrapping_sub(1));
        let line = *(*state)
            .reader
            .lines
            .items
            .add((*state).reader.lines.size.wrapping_sub(1));
        let column = (*state).position.column.wrapping_add(length);
        if column >= line.size {
            (*state).position.line = (*state).position.line.wrapping_add(1);
            (*state).position.column = 0;
        } else {
            (*state).position.column = column;
        }
    }
}
/// # Safety
/// Highlight ranges arrive in the original non-overlapping parser order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_highlight(
    state: *mut State,
    start: Position,
    length: usize,
    group: *const u8,
    host: *const Host,
) {
    unsafe {
        let colors = (*state).colors;
        if colors.is_null() || length == 0 {
            return;
        }
        let ordered = (*colors).size == 0 || {
            let last = &*(*colors).items.add((*colors).size - 1);
            last.start.line < start.line || last.end <= start.column
        };
        ((*host).check)(ordered);
        push(
            colors,
            Highlight {
                start,
                end: start.column.wrapping_add(length),
                group,
            },
            &*host,
        );
    }
}

crate::foundations::layout!(
    reovim_final_layout_13,
    Host {
        mbyte,
        malloc,
        realloc,
        free,
        check
    }
);

crate::foundations::layout!(
    reovim_final_layout_47,
    Line {
        data,
        size,
        allocated
    }
);

crate::foundations::layout!(reovim_final_layout_48, Position { line, column });

crate::foundations::layout!(reovim_final_layout_49, StateItem { kind, data });

crate::foundations::layout!(
    reovim_final_layout_50,
    Reader {
        get_line,
        cookie,
        lines,
        conversion
    }
);

crate::foundations::layout!(reovim_final_layout_51, Highlight { start, end, group });

crate::foundations::layout!(
    reovim_final_layout_52,
    State {
        reader,
        position,
        stack,
        colors,
        can_continue
    }
);
